import { MergeView, getOriginalDoc, originalDocChangeEffect, unifiedMergeView } from "@codemirror/merge";
import { ChangeSet, type Extension } from "@codemirror/state";
import { EditorView } from "@codemirror/view";
import { useEffect, useLayoutEffect, useRef } from "react";
import { BY_LINES } from "./compare";
import { READER, difference, languageOf, replace, writer } from "./editor";

interface Props {
  path: string;
  before: string;
  after: string;
  /** Both beside each other, and not one below the other. */
  split: boolean;
  /** Told what the file says after each key. Without it the file can only be read. */
  onEdit?: (after: string) => void;
}

interface Shown {
  update: (before: string, after: string) => void;
  destroy: () => void;
}

const settings = (before: string, after: string) => ({
  collapseUnchanged: { margin: 3, minSize: 4 },
  diffConfig: BY_LINES,
  highlightChanges: !!before && !!after, // In a new file it would be each word.
});

function showSplit(parent: Element, before: string, after: string, mode: Extension, common: Extension): Shown {
  const merge = new MergeView({
    ...settings(before, after),
    parent,
    a: { doc: before, extensions: [READER, common] },
    b: { doc: after, extensions: [mode, common] },
  });
  return {
    update: (before, after) => {
      replace(merge.a, before);
      replace(merge.b, after);
    },
    destroy: () => merge.destroy(),
  };
}

function showUnified(parent: Element, before: string, after: string, mode: Extension, common: Extension): Shown {
  const merge = unifiedMergeView({ ...settings(before, after), original: before, mergeControls: false });
  const view = new EditorView({ parent, doc: after, extensions: [mode, common, merge] });
  return {
    update: (before, after) => {
      const old = getOriginalDoc(view.state).toString();
      if (old !== before) {
        const changes = ChangeSet.of(difference(old, before), old.length);
        view.dispatch({ effects: originalDocChangeEffect(view.state, changes) });
      }
      replace(view, after);
    },
    destroy: () => view.destroy(),
  };
}

/** What changed in a file. Give it the file, and whether it can be edited, as its key: only the texts may change while it is shown. */
export function DiffView({ path, before, after, split, onEdit }: Props) {
  const place = useRef<HTMLDivElement>(null);
  const shown = useRef<Shown>(null);
  const latest = useRef({ before, after, onEdit });
  latest.current = { before, after, onEdit };

  useEffect(() => {
    let closed = false;
    void languageOf(path).then((language) => {
      if (closed || !place.current) return;
      const show = split ? showSplit : showUnified;
      const { before, after, onEdit } = latest.current;
      const mode = onEdit ? writer(after, (after) => latest.current.onEdit?.(after)) : READER;
      shown.current = show(place.current, before, after, mode, [EditorView.lineWrapping, language]);
    });
    return () => {
      closed = true;
      shown.current?.destroy();
      shown.current = null;
    };
  }, [path, split]);

  // Before the next key, or that would be lost.
  useLayoutEffect(() => shown.current?.update(before, after), [before, after]);

  return (
    <div ref={place} aria-label={`Changes in ${path}`} role="region" className={`unzoomed h-full ${split ? "overflow-y-auto" : ""}`} />
  );
}
