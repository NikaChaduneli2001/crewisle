import { HighlightStyle, syntaxHighlighting } from "@codemirror/language";
import type { Extension } from "@codemirror/state";
import { EditorView } from "@codemirror/view";
import { tagHighlighter, tags as t, type Tag } from "@lezer/highlight";

/** One color for each kind of word. The map beside the code is drawn in the same ones. */
const WORDS: Record<string, { tags: Tag[]; color: string; fontStyle?: string }> = {
  control: { tags: [t.controlKeyword, t.moduleKeyword, t.operatorKeyword], color: "#c9a2ff" },
  keyword: { tags: [t.keyword, t.definitionKeyword, t.modifier, t.self], color: "#8fb0ff" },
  string: { tags: [t.string, t.special(t.string), t.regexp, t.attributeValue], color: "#ffc773" },
  comment: { tags: [t.comment], color: "#727c93", fontStyle: "italic" },
  number: { tags: [t.number, t.bool, t.null, t.atom], color: "#ff9d6e" },
  type: { tags: [t.typeName, t.className, t.namespace, t.attributeName], color: "#7be0cb" },
  function: {
    tags: [t.function(t.variableName), t.function(t.propertyName), t.function(t.definition(t.variableName)), t.macroName, t.labelName],
    color: "#74dcff",
  },
  property: { tags: [t.propertyName, t.definition(t.propertyName)], color: "#b9cdf5" },
  variable: { tags: [t.variableName, t.definition(t.variableName)], color: "#eceef6" },
  tag: { tags: [t.tagName], color: "#8fb0ff" },
  meta: { tags: [t.meta, t.processingInstruction], color: "#8d96ab" },
  link: { tags: [t.link, t.url], color: "#74dcff" },
  heading: { tags: [t.heading], color: "#fff8ee" },
  operator: { tags: [t.operator], color: "#a9b1c3" },
  punctuation: { tags: [t.punctuation], color: "#8d96ab" },
};

const COLORS = HighlightStyle.define([
  ...Object.values(WORDS).map(({ tags, color, fontStyle }) => ({ tag: tags, color, fontStyle })),
  { tag: t.heading, color: "#fff8ee", fontWeight: "600" },
  { tag: t.emphasis, fontStyle: "italic" },
  { tag: t.strong, fontWeight: "600" },
]);

/** Gives the name of the kind for each word, for what draws them itself. */
export const KINDS = tagHighlighter(
  Object.entries(WORDS).flatMap(([name, { tags }]) => tags.map((tag) => ({ tag, class: name }))),
);
export const colorOf = (kinds: string) => WORDS[kinds.split(" ").at(-1) ?? ""]?.color ?? "#9aa3b8";

/** How wide the map beside the code is. `--map` is 0 where it would take the room of the code. */
const MAP_WIDTH = "calc(84px * var(--zoom, 1) * var(--map, 1))";

const THEME = EditorView.theme(
  {
    "&": { height: "100%", color: "#dfe3ee", backgroundColor: "#0a0d15", fontSize: "calc(12.5px * var(--zoom, 1))" },
    "&.cm-focused": { outline: "none" },
    ".cm-scroller": {
      fontFamily: "ui-monospace, 'SF Mono', Menlo, monospace",
      lineHeight: "calc(21px * var(--zoom, 1))",
      marginRight: MAP_WIDTH,
    },
    ".cm-content": { padding: "6px 0 40vh", caretColor: "#fff8ee" },
    ".cm-line": { padding: "0 14px 0 4px" },
    ".cm-cursor": { borderLeft: "2px solid #fff8ee" },
    "&.cm-focused > .cm-scroller > .cm-selectionLayer .cm-selectionBackground, .cm-selectionBackground": { background: "#3b82ff55" },
    ".cm-activeLine": { backgroundColor: "#ffffff0b" },
    ".cm-gutters": { backgroundColor: "#0a0d15", border: "none", color: "#5d667c" },
    ".cm-activeLineGutter": { backgroundColor: "#ffffff0b", color: "#fff8ee" },
    ".cm-lineNumbers .cm-gutterElement": { minWidth: "46px", padding: "0 8px 0 14px" },
    ".cm-foldGutter": { width: "calc(16px * var(--zoom, 1))" },
    ".cm-foldGutter .cm-gutterElement": { color: "#727c93", cursor: "pointer", textAlign: "center" },
    ".cm-foldGutter .is-open": { opacity: "0", transition: "opacity 0.15s" },
    ".cm-gutters:hover .is-open": { opacity: "1" },
    ".cm-foldPlaceholder": { background: "#ffffff17", border: "none", color: "#a9b1c3", padding: "0 6px", margin: "0 3px" },
    ".cm-marks .cm-gutterElement": { width: "3px" },
    ".cm-marks .is-added": { background: "#7fe3ac" },
    ".cm-marks .is-modified": { background: "#74aaff" },
    ".cm-marks .is-deleted": { boxShadow: "inset 0 2px #ff9aa4" },
    ".cm-matchingBracket, &.cm-focused .cm-matchingBracket": { background: "#ffffff1f", outline: "1px solid #ffffff33", borderRadius: "2px" },
    ".cm-selectionMatch": { backgroundColor: "#ffffff1c", borderRadius: "2px" },
    ".cm-searchMatch": { backgroundColor: "#ffc77340", borderRadius: "2px" },
    ".cm-searchMatch-selected": { backgroundColor: "#ffc77388" },
    ".cm-specialChar": { color: "#ff7a87" },

    // Where an agent writes.
    ".cm-agentNear": { backgroundColor: "color-mix(in srgb, var(--tone) 9%, transparent)" },
    ".cm-agentLine": { backgroundColor: "color-mix(in srgb, var(--tone) 15%, transparent)" },
    ".cm-agentFlag": { position: "relative", borderLeft: "2px solid var(--tone)", marginLeft: "1px" },
    ".cm-agentFlag > span": {
      position: "absolute",
      left: "-2px",
      bottom: "100%",
      padding: "0 7px",
      borderRadius: "5px 5px 5px 0",
      background: "var(--tone)",
      color: "#05070c",
      font: "600 calc(10.5px * var(--zoom, 1))/calc(17px * var(--zoom, 1)) -apple-system, system-ui, sans-serif",
      whiteSpace: "nowrap",
      pointerEvents: "none",
      zIndex: "1",
    },
    ".cm-agentLine:first-child .cm-agentFlag > span": { bottom: "auto", top: "100%", borderRadius: "0 5px 5px 5px" },
    ".cm-author": {
      color: "#727c93",
      marginLeft: "3.5em",
      font: "calc(11.5px * var(--zoom, 1)) -apple-system, system-ui, sans-serif",
      pointerEvents: "none",
    },

    ".cm-map": { position: "absolute", right: "0", bottom: "0", width: MAP_WIDTH, overflow: "hidden", cursor: "default" },
    ".cm-map canvas": { position: "absolute", inset: "0", width: "100%", height: "100%" },
    ".cm-map > div": { position: "absolute", left: "0", right: "0", background: "#ffffff0d" },
    ".cm-map:hover > div": { background: "#ffffff17" },

    ".cm-panels": { backgroundColor: "#11151f", color: "#fff8ee", zIndex: "3" },
    ".cm-panels.cm-panels-top": { borderBottom: "1px solid #ffffff14" },
    ".cm-search, .cm-gotoLine": { fontFamily: "-apple-system, system-ui, sans-serif", fontSize: "calc(12px * var(--zoom, 1))", padding: "7px 30px 7px 12px" },
    ".cm-textfield": { border: "none", borderRadius: "8px", background: "#ffffff14", padding: "3px 9px" },
    ".cm-button": { border: "none", borderRadius: "8px", background: "#ffffff17", color: "inherit" },

    ".cm-tooltip": { background: "#161b28", border: "1px solid #ffffff1f", borderRadius: "10px", overflow: "hidden", boxShadow: "0 12px 34px #000a" },
    ".cm-tooltip.cm-tooltip-autocomplete > ul": { fontFamily: "ui-monospace, 'SF Mono', Menlo, monospace", fontSize: "calc(12px * var(--zoom, 1))", padding: "4px" },
    ".cm-tooltip.cm-tooltip-autocomplete > ul > li": { padding: "2px 8px", borderRadius: "6px" },
    ".cm-tooltip.cm-tooltip-autocomplete > ul > li[aria-selected]": { background: "#3b82ff66", color: "#fff8ee" },
    ".cm-completionMatchedText": { textDecoration: "none", color: "#74dcff" },
  },
  { dark: true },
);

export const LOOK: Extension = [syntaxHighlighting(COLORS), THEME];
