import { Compartment } from "@codemirror/state";
import { EditorView, GutterMarker, gutter } from "@codemirror/view";
import { useDeferredValue, useEffect, useLayoutEffect, useMemo, useRef } from "react";
import { READER, findMarks, languageOf, replace, writer, type Mark } from "./editor";

class LineMark extends GutterMarker {
  constructor(readonly kind: Mark["kind"]) {
    super();
    this.elementClass = `is-${kind}`;
  }
}
const LINE_MARKS = { added: new LineMark("added"), modified: new LineMark("modified"), deleted: new LineMark("deleted") };
const COLORS = { added: "bg-added", modified: "bg-modified", deleted: "bg-removed" };

const marksBeside = (marks: Mark[]) =>
  gutter({
    class: "cm-marks",
    lineMarker: (view, line) => {
      const { number } = view.state.doc.lineAt(line.from);
      const mark = marks.find(({ from, to }) => from <= number && number <= to);
      return mark ? LINE_MARKS[mark.kind] : null;
    },
    lineMarkerChange: () => true,
  });

interface Props {
  path: string;
  text: string;
  /** What it is compared with to mark the lines that changed. Without it none are marked. */
  before?: string;
  /** Told what the file says after each key. Without it the file can only be read. */
  onEdit?: (text: string) => void;
}

/** A whole file. Give it the file, and whether it can be edited, as its key: only the texts may change while it is shown. */
export function CodeView({ path, text, before, onEdit }: Props) {
  const place = useRef<HTMLDivElement>(null);
  const editor = useRef<{ view: EditorView; beside: Compartment }>(null);
  // In a long file the marks may come a moment after what is typed.
  const seen = useDeferredValue(text);
  const marks = useMemo(() => (before === undefined ? [] : findMarks(before, seen)), [before, seen]);
  const lines = useMemo(() => seen.split("\n").length, [seen]);
  const latest = useRef({ text, marks, onEdit });
  latest.current = { text, marks, onEdit };

  useEffect(() => {
    let closed = false;
    void languageOf(path).then((language) => {
      if (closed || !place.current) return;
      const { text, marks, onEdit } = latest.current;
      const beside = new Compartment();
      const mode = onEdit ? writer(text, (text) => latest.current.onEdit?.(text)) : READER;
      const extensions = [mode, beside.of(marksBeside(marks)), language];
      const view = new EditorView({ parent: place.current, doc: text, extensions });
      editor.current = { view, beside };
      if (marks[0]) {
        const start = view.state.doc.line(marks[0].from).from;
        view.dispatch({ effects: EditorView.scrollIntoView(start, { y: "center" }) });
      }
    });
    return () => {
      closed = true;
      editor.current?.view.destroy();
      editor.current = null;
    };
  }, [path]);

  // Before the next key, or that would be lost.
  useLayoutEffect(() => {
    if (editor.current) replace(editor.current.view, text);
  }, [text]);

  useEffect(() => {
    if (!editor.current) return;
    const { view, beside } = editor.current;
    view.dispatch({ effects: beside.reconfigure(marksBeside(marks)) });
  }, [marks]);

  return (
    <div className="relative h-full">
      <div ref={place} aria-label={path} role="region" className="unzoomed h-full" />
      {/* Where in the file the changes are, as beside the scroll bar of other editors. */}
      <div aria-hidden className="pointer-events-none absolute inset-y-1 right-0.5 w-1">
        {marks.map(({ kind, from, to }) => (
          <span
            key={`${kind} ${from}`}
            className={`absolute inset-x-0 min-h-[3px] rounded-full ${COLORS[kind]}`}
            style={{ top: `${((from - 1) / lines) * 100}%`, height: `${((to - from + 1) / lines) * 100}%` }}
          />
        ))}
      </div>
    </div>
  );
}
