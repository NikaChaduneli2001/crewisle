import { syntaxTree } from "@codemirror/language";
import { Prec, type EditorState } from "@codemirror/state";
import { Decoration, ViewPlugin, type DecorationSet, type EditorView, type ViewUpdate } from "@codemirror/view";

const COLORS = ["#ffc773", "#d79bff", "#74aaff"];
const MARKS = COLORS.map((color) => Decoration.mark({ attributes: { style: `color: ${color}` } }));
const [OPEN, CLOSE] = ["([{", ")]}"];

export interface Bracket {
  at: number;
  /** How many others are open around it. */
  depth: number;
}

/** The brackets between two places. The language says which are some: those in text are none. */
export function bracketsIn(state: EditorState, from: number, to: number): Bracket[] {
  const tree = syntaxTree(state);
  let depth = 0;
  // Those that were opened before.
  for (let node = tree.resolveInner(from, 1).parent; node; node = node.parent) {
    for (let inner = node.firstChild; inner && inner.to <= from; inner = inner.nextSibling) {
      if (inner.name.length !== 1) continue;
      if (OPEN.includes(inner.name)) depth++;
      else if (CLOSE.includes(inner.name)) depth--;
    }
  }
  const found: Bracket[] = [];
  tree.iterate({
    from,
    to,
    enter: ({ name, from: at }) => {
      if (name.length !== 1 || at < from) return;
      if (OPEN.includes(name)) found.push({ at, depth: depth++ });
      else if (CLOSE.includes(name)) found.push({ at, depth: (depth = Math.max(0, depth - 1)) });
    },
  });
  return found;
}

const draw = (view: EditorView) =>
  Decoration.set(
    view.visibleRanges.flatMap(({ from, to }) =>
      bracketsIn(view.state, from, to).map(({ at, depth }) => MARKS[depth % MARKS.length]!.range(at, at + 1)),
    ),
  );

const plugin = ViewPlugin.fromClass(
  class {
    decorations: DecorationSet;
    constructor(view: EditorView) {
      this.decorations = draw(view);
    }
    update({ docChanged, viewportChanged, startState, state, view }: ViewUpdate) {
      if (docChanged || viewportChanged || syntaxTree(startState) !== syntaxTree(state)) this.decorations = draw(view);
    }
  },
  { decorations: (plugin) => plugin.decorations },
);

/**
 * Brackets that belong together have the same color, and those inside them another. What comes first
 * is drawn innermost, so that it counts for more than the color of the language.
 */
export const coloredBrackets = Prec.highest(plugin);
