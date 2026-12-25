import { Compartment } from "@codemirror/state";
import { EditorView, GutterMarker, gutter } from "@codemirror/view";
import { useEffect, useMemo, useRef } from "react";
import { READER, difference, findMarks, languageOf, unified, type Mark } from "./editor";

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
}

/** A whole file. Give it the file as its key: only the text may change while it is shown. */
export function CodeView({ path, text, before }: Props) {
  const place = useRef<HTMLDivElement>(null);
  const editor = useRef<{ view: EditorView; beside: Compartment }>(null);
  const code = unified(text);
  const marks = useMemo(() => (before === undefined ? [] : findMarks(unified(before), code)), [before, code]);
  const lines = useMemo(() => code.split("\n").length, [code]);
  const latest = useRef({ code, marks });
  latest.current = { code, marks };

  useEffect(() => {
    let closed = false;
    void languageOf(path).then((language) => {
      if (closed || !place.current) return;
      const { code, marks } = latest.current;
      const beside = new Compartment();
      const extensions = [READER, beside.of(marksBeside(marks)), language];
      const view = new EditorView({ parent: place.current, doc: code, extensions });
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

  useEffect(() => {
    if (!editor.current) return;
    const { view, beside } = editor.current;
    view.dispatch({
      changes: difference(view.state.doc.toString(), code),
      effects: beside.reconfigure(marksBeside(marks)),
    });
  }, [code, marks]);

  return (
    <div className="relative h-full">
      <div ref={place} aria-label={path} role="region" className="h-full" />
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
