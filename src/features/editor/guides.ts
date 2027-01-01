import { getIndentUnit } from "@codemirror/language";
import { countColumn, type Line, type Text } from "@codemirror/state";
import { Decoration, ViewPlugin, type DecorationSet, type EditorView, type ViewUpdate } from "@codemirror/view";

const LINE = "#ffffff14";
/** How far to look for a line with something on it. */
const MAX_BLANK = 40;

const indentIn = ({ text }: Line, tab: number) => countColumn(text, tab, text.search(/\S|$/));
const isBlank = ({ text }: Line) => !/\S/.test(text);

/** How far a line is indented, in columns. A blank one is as its neighbors are. */
export function indentAt(doc: Text, number: number, tab: number) {
  const line = doc.line(number);
  if (!isBlank(line)) return indentIn(line, tab);
  const near = (step: 1 | -1) => {
    for (let at = number + step, left = MAX_BLANK; at >= 1 && at <= doc.lines && left > 0; at += step, left--) {
      const other = doc.line(at);
      if (!isBlank(other)) return indentIn(other, tab);
    }
    return 0;
  };
  return Math.min(near(-1), near(1));
}

const known = new Map<string, Decoration>();
function guides(columns: number, unit: number) {
  const key = `${columns} ${unit}`;
  const made =
    known.get(key) ??
    Decoration.line({
      attributes: {
        style:
          `background-image: repeating-linear-gradient(90deg, ${LINE} 0 1px, transparent 1px ${unit}ch);` +
          `background-size: ${columns}ch 100%; background-position: 4px 0; background-repeat: no-repeat`,
      },
    });
  known.set(key, made);
  return made;
}

function draw(view: EditorView) {
  const { state } = view;
  const [unit, tab] = [getIndentUnit(state), state.tabSize];
  const lines = [];
  for (const { from, to } of view.visibleRanges) {
    for (let at = from; at <= to; ) {
      const line = state.doc.lineAt(at);
      const columns = indentAt(state.doc, line.number, tab);
      if (columns > 0) lines.push(guides(columns, unit).range(line.from));
      at = line.to + 1;
    }
  }
  return Decoration.set(lines);
}

/** Thin lines that show how deep the code is indented. */
export const indentGuides = ViewPlugin.fromClass(
  class {
    decorations: DecorationSet;
    constructor(view: EditorView) {
      this.decorations = draw(view);
    }
    update({ docChanged, viewportChanged, view }: ViewUpdate) {
      if (docChanged || viewportChanged) this.decorations = draw(view);
    }
  },
  { decorations: (plugin) => plugin.decorations },
);
