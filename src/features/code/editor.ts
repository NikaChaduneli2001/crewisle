import { defaultKeymap, history, historyKeymap, indentWithTab } from "@codemirror/commands";
import {
  HighlightStyle,
  LanguageDescription,
  bracketMatching,
  indentOnInput,
  indentUnit,
  syntaxHighlighting,
} from "@codemirror/language";
import { languages } from "@codemirror/language-data";
import { Chunk } from "@codemirror/merge";
import { search, searchKeymap } from "@codemirror/search";
import { Annotation, EditorState, Text, Transaction, type Extension } from "@codemirror/state";
import { EditorView, highlightSpecialChars, keymap, lineNumbers } from "@codemirror/view";
import { tags } from "@lezer/highlight";
import { BY_LINES, compare } from "./compare";

const COLORS = HighlightStyle.define([
  { tag: [tags.keyword, tags.operatorKeyword, tags.modifier, tags.tagName, tags.self], color: "#8fb0ff" },
  { tag: [tags.string, tags.special(tags.string), tags.regexp, tags.attributeValue], color: "#ffc773" },
  { tag: [tags.comment, tags.meta], color: "#8b94a9" },
  { tag: [tags.number, tags.bool, tags.null, tags.atom, tags.constant(tags.variableName)], color: "#ff9d6e" },
  { tag: [tags.typeName, tags.className, tags.namespace], color: "#b9b0ff" },
  { tag: [tags.function(tags.variableName), tags.function(tags.propertyName), tags.macroName], color: "#74dcff" },
  { tag: [tags.attributeName, tags.labelName], color: "#9ee4d0" },
  { tag: tags.heading, color: "#fff8ee", fontWeight: "600" },
  { tag: [tags.link, tags.url], color: "#74dcff" },
  { tag: tags.emphasis, fontStyle: "italic" },
  { tag: tags.strong, fontWeight: "600" },
]);

const ADDED = "#13291f";
const REMOVED = "#2e161d";
const EMPTY = "repeating-linear-gradient(135deg, #ffffff0a 0 1px, transparent 1px 7px)";
const SIGN = { display: "block", textAlign: "center", fontWeight: "600" };

const THEME = EditorView.theme(
  {
    "&": { height: "100%", color: "#dfe3ee", fontSize: "calc(12px * var(--zoom, 1))" },
    "&.cm-focused": { outline: "none" },
    ".cm-scroller": { fontFamily: "ui-monospace, 'SF Mono', Menlo, monospace", lineHeight: "calc(20px * var(--zoom, 1))" },
    ".cm-content": { padding: "8px 0", userSelect: "text", WebkitUserSelect: "text", cursor: "text" },
    ".cm-line": { padding: "0 14px 0 8px" },
    "& ::selection": { backgroundColor: "#3b82ff66" },
    ".cm-gutters": { backgroundColor: "transparent", border: "none", color: "#7f889d" },
    ".cm-lineNumbers .cm-gutterElement": { minWidth: "44px", padding: "0 6px 0 12px" },

    // Two sides, or one below the other.
    "&.cm-merge-a": { borderRight: "1px solid #ffffff14" },
    "&.cm-merge-a .cm-changedLine, .cm-deletedChunk": { backgroundColor: REMOVED },
    "&.cm-merge-b .cm-changedLine, .cm-inlineChangedLine": { backgroundColor: ADDED },
    "&.cm-merge-a .cm-changedText": { background: "#ff9aa42b", borderRadius: "3px" },
    ".cm-deletedChunk .cm-deletedText": { background: "#ff9aa42b" }, // Each word is an element of its own.
    "&.cm-merge-b .cm-changedText": { background: "#7fe3ac29", borderRadius: "3px" },
    ".cm-deletedChunk": { padding: "0" },
    ".cm-deletedChunk .cm-deletedLine": { padding: "0 14px 0 8px" },
    ".cm-changeGutter": { width: "16px", padding: "0" },
    "&.cm-merge-a .cm-changedLineGutter, .cm-deletedLineGutter": { background: REMOVED, color: "#ff9aa4" },
    "&.cm-merge-b .cm-changedLineGutter": { background: ADDED, color: "#7fe3ac" },
    "&.cm-merge-a .cm-changedLineGutter::before, .cm-deletedLineGutter::before": { ...SIGN, content: "'−'" },
    "&.cm-merge-b .cm-changedLineGutter::before": { ...SIGN, content: "'+'" },
    ".cm-mergeSpacer": { background: EMPTY },
    ".cm-collapsedLines": {
      padding: "5px 14px",
      background: "#ffffff0a",
      color: "#a9b1c3",
      fontFamily: "-apple-system, system-ui, sans-serif",
    },
    ".cm-collapsedLines:hover": { background: "#ffffff14", color: "#fff8ee" },
    ".cm-collapsedLines::before, .cm-collapsedLines::after": { content: "none" },

    // Beside the lines of a whole file.
    ".cm-marks .cm-gutterElement": { width: "3px", marginRight: "6px" },
    ".cm-marks .is-added": { background: "#7fe3ac" },
    ".cm-marks .is-modified": { background: "#74aaff" },
    ".cm-marks .is-deleted": { boxShadow: "inset 0 2px #ff9aa4" },

    ".cm-panels": { backgroundColor: "#11151f", color: "#fff8ee", borderBottom: "1px solid #ffffff14" },
    ".cm-panels.cm-panels-top": { borderBottom: "1px solid #ffffff14" },
    ".cm-search": { fontFamily: "-apple-system, system-ui, sans-serif", fontSize: "12px", padding: "7px 30px 7px 12px" },
    ".cm-textfield": { border: "none", borderRadius: "8px", background: "#ffffff14", padding: "3px 9px" },
    ".cm-button": { border: "none", borderRadius: "8px", background: "#ffffff17", color: "inherit" },
    ".cm-searchMatch": { backgroundColor: "#ffc77340", borderRadius: "2px" },
    ".cm-searchMatch-selected": { backgroundColor: "#ffc77380" },
    ".cm-specialChar": { color: "#ff7a87" },
  },
  { dark: true },
);

const CODE: Extension = [
  // Shows characters that make code look like something else than what it does.
  highlightSpecialChars(),
  lineNumbers(),
  search({ top: true }),
  keymap.of(searchKeymap),
  syntaxHighlighting(COLORS),
  THEME,
];

/** For code that is only read. */
export const READER: Extension = [
  CODE,
  EditorState.readOnly.of(true),
  EditorView.editable.of(false),
  EditorView.contentAttributes.of({ tabindex: "0" }), // To search in it, and scroll with the keys.
];

/** One step of indentation as it is in this code, for new lines to go on with. */
export function indentOf(text: string) {
  const steps = text.match(/^(?:\t|(?: {2}| {4}| {8})(?=[^\s*]))/gm) ?? [];
  return steps.reduce((least, step) => (step.length < least.length ? step : least), steps[0] ?? "  ");
}

const fromOutside = Annotation.define<boolean>();

/** Tells what the text is after each change that was made in the editor itself. */
export const onTyped = (told: (text: string) => void): Extension =>
  EditorView.updateListener.of(({ docChanged, state, transactions }) => {
    if (docChanged && !transactions.some((it) => it.annotation(fromOutside))) told(state.doc.toString());
  });

/** For code that can be changed too. `onEdit` is told what it says then. */
export const writer = (text: string, onEdit: (text: string) => void): Extension => [
  CODE,
  history(),
  indentUnit.of(indentOf(text)),
  indentOnInput(),
  bracketMatching(),
  keymap.of([...defaultKeymap, ...historyKeymap, indentWithTab]),
  onTyped(onEdit),
];

/** Shows another text. Undoing leaves it alone, since nobody typed it. */
export function replace(view: EditorView, text: string) {
  const old = view.state.doc.toString();
  if (old === text) return;
  const annotations = [fromOutside.of(true), Transaction.addToHistory.of(false)];
  view.dispatch({ changes: difference(old, text), annotations });
}

/** The colors for a kind of file, by its name. A file of an unknown kind has none. */
export async function languageOf(path: string): Promise<Extension> {
  const name = path.split("/").at(-1) ?? path;
  try {
    return (await LanguageDescription.matchFilename(languages, name)?.load()) ?? [];
  } catch {
    return [];
  }
}

export const unified = (text: string) => text.replace(/\r\n?/g, "\n");

/** What has to be replaced to get from one text to another, so that the rest stays in its place. */
export const difference = (before: string, after: string) =>
  compare(before, after).map(({ fromA, toA, fromB, toB }) => ({
    from: fromA,
    to: toA,
    insert: after.slice(fromB, toB),
  }));

/** Lines that changed, counted from 1. For deleted ones, the line that is now in their place. */
export interface Mark {
  kind: "added" | "modified" | "deleted";
  from: number;
  to: number;
}

export function findMarks(before: string, after: string): Mark[] {
  const [a, b] = [Text.of(before.split("\n")), Text.of(after.split("\n"))];
  return Chunk.build(a, b, BY_LINES).map(({ fromA, toA, fromB, toB, endB }) => {
    const from = b.lineAt(Math.min(fromB, b.length)).number;
    if (fromB === toB) return { kind: "deleted", from, to: from };
    return { kind: fromA === toA ? "added" : "modified", from, to: b.lineAt(endB).number };
  });
}
