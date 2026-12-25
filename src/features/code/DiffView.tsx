import { MergeView, getOriginalDoc, originalDocChangeEffect, unifiedMergeView } from "@codemirror/merge";
import { ChangeSet, type Extension } from "@codemirror/state";
import { EditorView } from "@codemirror/view";
import { useEffect, useRef } from "react";
import { READER, difference, languageOf, unified } from "./editor";

interface Props {
  path: string;
  before: string;
  after: string;
  /** Both beside each other, and not one below the other. */
  split: boolean;
}

interface Shown {
  update: (before: string, after: string) => void;
  destroy: () => void;
}

const settings = (before: string, after: string) => ({
  collapseUnchanged: { margin: 3, minSize: 4 },
  diffConfig: { scanLimit: 500, timeout: 1000 },
  highlightChanges: !!before && !!after, // In a new file it would be each word.
});

function replace(view: EditorView, text: string) {
  const old = view.state.doc.toString();
  if (old !== text) view.dispatch({ changes: difference(old, text) });
}

function showSplit(parent: Element, before: string, after: string, extensions: Extension): Shown {
  const merge = new MergeView({
    ...settings(before, after),
    parent,
    a: { doc: before, extensions },
    b: { doc: after, extensions },
  });
  return {
    update: (before, after) => {
      replace(merge.a, before);
      replace(merge.b, after);
    },
    destroy: () => merge.destroy(),
  };
}

function showUnified(parent: Element, before: string, after: string, extensions: Extension): Shown {
  const merge = unifiedMergeView({ ...settings(before, after), original: before, mergeControls: false });
  const view = new EditorView({ parent, doc: after, extensions: [extensions, merge] });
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

/** What changed in a file. Give it the file as its key: only the texts may change while it is shown. */
export function DiffView({ path, before, after, split }: Props) {
  const place = useRef<HTMLDivElement>(null);
  const shown = useRef<Shown>(null);
  const texts = useRef({ before, after });
  texts.current = { before: unified(before), after: unified(after) };

  useEffect(() => {
    let closed = false;
    void languageOf(path).then((language) => {
      if (closed || !place.current) return;
      const show = split ? showSplit : showUnified;
      const extensions = [READER, EditorView.lineWrapping, language];
      shown.current = show(place.current, texts.current.before, texts.current.after, extensions);
    });
    return () => {
      closed = true;
      shown.current?.destroy();
      shown.current = null;
    };
  }, [path, split]);

  useEffect(() => shown.current?.update(texts.current.before, texts.current.after), [before, after]);

  return (
    <div ref={place} aria-label={`Changes in ${path}`} role="region" className={`h-full ${split ? "overflow-y-auto" : ""}`} />
  );
}
