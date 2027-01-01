import { foldedRanges } from "@codemirror/language";
import { StateEffect, StateField, type EditorState, type Extension, type Range, type Text } from "@codemirror/state";
import { Decoration, EditorView, GutterMarker, WidgetType, gutter } from "@codemirror/view";
import type { Mark } from "../code/editor";

/** An agent at a line of the file. */
export interface Writer {
  name: string;
  /** Counted from 1. */
  line: number;
  tone: string;
}

/** Who wrote the line that the cursor is in. */
interface Note {
  line: number;
  text: string;
}

export const setMarks = StateEffect.define<Mark[]>();
export const setWriters = StateEffect.define<Writer[]>();
export const setNote = StateEffect.define<Note | undefined>();

class LineMark extends GutterMarker {
  constructor(readonly kind: Mark["kind"]) {
    super();
    this.elementClass = `is-${kind}`;
  }
}
const LINE_MARKS = { added: new LineMark("added"), modified: new LineMark("modified"), deleted: new LineMark("deleted") };

export const marksField = StateField.define<Mark[]>({
  create: () => [],
  update: (marks, { effects }) => effects.reduce((latest, effect) => (effect.is(setMarks) ? effect.value : latest), marks),
});

const marksBeside = gutter({
  class: "cm-marks",
  lineMarker: ({ state }, { from }) => {
    const { number } = state.doc.lineAt(from);
    const mark = state.field(marksField).find((mark) => mark.from <= number && number <= mark.to);
    return mark ? LINE_MARKS[mark.kind] : null;
  },
  lineMarkerChange: ({ startState, state }) => startState.field(marksField) !== state.field(marksField),
});

class Flag extends WidgetType {
  constructor(readonly writer: Writer) {
    super();
  }
  override eq({ writer }: Flag) {
    return writer.name === this.writer.name && writer.tone === this.writer.tone;
  }
  toDOM() {
    const flag = document.createElement("span");
    flag.className = "cm-agentFlag";
    flag.appendChild(document.createElement("span")).textContent = this.writer.name;
    return flag;
  }
}

const lineIn = (doc: Text, line: number) => doc.line(Math.min(Math.max(1, line), doc.lines));

/** Each stays at its line while others above it come and go. */
export const writersField = StateField.define<Writer[]>({
  create: () => [],
  update: (writers, { effects, docChanged, changes, startState, newDoc }) => {
    const told = effects.findLast((effect) => effect.is(setWriters));
    if (told) return told.value;
    if (!docChanged) return writers;
    const move = (line: number) => newDoc.lineAt(changes.mapPos(lineIn(startState.doc, line).from)).number;
    return writers.map((writer) => ({ ...writer, line: move(writer.line) }));
  },
  provide: (field) =>
    EditorView.decorations.compute([field, "doc"], (state) => {
      const { doc } = state;
      const drawn: Range<Decoration>[] = [];
      for (const writer of state.field(field)) {
        const at = lineIn(doc, writer.line);
        const style = `--tone: ${writer.tone}`;
        for (const near of [at.number - 1, at.number, at.number + 1]) {
          if (near < 1 || near > doc.lines) continue;
          const name = near === at.number ? "cm-agentLine" : "cm-agentNear";
          drawn.push(Decoration.line({ class: name, attributes: { style } }).range(doc.line(near).from));
        }
        drawn.push(Decoration.widget({ widget: new Flag(writer), side: 1 }).range(at.to));
      }
      return Decoration.set(drawn, true);
    }),
});

class Author extends WidgetType {
  constructor(readonly text: string) {
    super();
  }
  override eq({ text }: Author) {
    return text === this.text;
  }
  toDOM() {
    const note = document.createElement("span");
    note.className = "cm-author";
    note.textContent = this.text;
    return note;
  }
}

/** Where a line ends on the screen, after what is folded in it. */
function endOf(state: EditorState, end: number): number {
  let last = end;
  foldedRanges(state).between(end, end, (_, to) => {
    last = Math.max(last, state.doc.lineAt(to).to);
  });
  return last === end ? end : endOf(state, last);
}

const noteField = StateField.define<Note | undefined>({
  create: () => undefined,
  update: (note, { effects, newDoc, docChanged, selection }) => {
    const told = effects.findLast((effect) => effect.is(setNote));
    if (told) return told.value;
    const isElsewhere = selection && newDoc.lineAt(selection.main.head).number !== note?.line;
    return docChanged || isElsewhere ? undefined : note;
  },
  provide: (field) =>
    EditorView.decorations.from(field, (note) => (view) => {
      if (!note || note.line > view.state.doc.lines) return Decoration.none;
      const widget = Decoration.widget({ widget: new Author(note.text), side: 2 });
      return Decoration.set([widget.range(endOf(view.state, view.state.doc.line(note.line).to))]);
    }),
});

/** What is told beside the code: changed lines, agents, and who wrote a line. */
export const SIGNS: Extension = [marksField, marksBeside, writersField, noteField];
