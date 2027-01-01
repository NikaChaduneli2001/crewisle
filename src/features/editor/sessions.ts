import {
  acceptCompletion,
  autocompletion,
  closeBrackets,
  closeBracketsKeymap,
  completeAnyWord,
  completionKeymap,
  type Completion,
  type CompletionSource,
} from "@codemirror/autocomplete";
import { defaultKeymap, history, historyKeymap, indentWithTab } from "@codemirror/commands";
import { bracketMatching, codeFolding, foldGutter, foldKeymap, indentOnInput, indentUnit } from "@codemirror/language";
import { highlightSelectionMatches, search, searchKeymap } from "@codemirror/search";
import { Compartment, EditorState, type Extension } from "@codemirror/state";
import {
  EditorView,
  crosshairCursor,
  drawSelection,
  dropCursor,
  highlightActiveLine,
  highlightActiveLineGutter,
  highlightSpecialChars,
  keymap,
  lineNumbers,
  rectangularSelection,
} from "@codemirror/view";
import { create } from "zustand";
import { indentOf, languageOf, onTyped } from "../code/editor";
import { coloredBrackets } from "./brackets";
import { indentGuides } from "./guides";
import { LOOK } from "./look";
import { codeMap } from "./map";
import { SIGNS } from "./signs";

/** What the editor tells while it is on screen. Another look at the same file has another one. */
export interface Host {
  onEdit?: (text: string) => void;
  onCursor?: () => void;
  onFocus?: () => void;
}

/** A file as it was left: what can be undone, where the cursor is, what is folded and how far it is scrolled. */
interface Session {
  state: EditorState;
  scroll?: ReturnType<EditorView["scrollSnapshot"]>;
  host: Host;
  language: Compartment;
}

const MAX_SESSIONS = 40;
const sessions = new Map<string, Session>();

const arrow = (isOpen: boolean) => {
  const mark = document.createElement("span");
  mark.textContent = isOpen ? "⌄" : "›";
  mark.title = isOpen ? "Fold" : "Unfold";
  mark.className = isOpen ? "is-open" : "";
  return mark;
};

/** Opens as soon as it is pressed. Until it is let go, the line may have been drawn anew. */
const placeholder = (_: EditorView, unfold: (event: Event) => void) => {
  const mark = document.createElement("span");
  mark.textContent = "…";
  mark.title = "Unfold";
  mark.className = "cm-foldPlaceholder";
  mark.onmousedown = unfold;
  return mark;
};

/** All words of the file, without those that its language offers already. */
const otherWords: CompletionSource = async (context) => {
  const found = await completeAnyWord(context);
  const sources = context.state.languageDataAt<CompletionSource | Completion[]>("autocomplete", context.pos);
  const offered = await Promise.all(
    sources.filter((it) => it !== otherWords).map(async (it) => (typeof it === "function" ? (await it(context))?.options : it) ?? []),
  );
  const known = new Set(offered.flat().map((it) => (typeof it === "string" ? it : it.label)));
  return found && { ...found, options: found.options.filter((option) => !known.has(option.label)) };
};

function extensions(text: string, canEdit: boolean, host: Host): Extension {
  const edits = [
    history(),
    indentOnInput(),
    closeBrackets(),
    autocompletion({ icons: false }),
    EditorState.languageData.of(() => [{ autocomplete: otherWords }]),
    keymap.of([{ key: "Tab", run: acceptCompletion }, ...closeBracketsKeymap, ...completionKeymap, ...historyKeymap]),
    dropCursor(),
    onTyped((text) => host.onEdit?.(text)),
  ];
  return [
    canEdit ? edits : EditorState.readOnly.of(true),
    highlightSpecialChars(),
    lineNumbers(),
    highlightActiveLineGutter(),
    SIGNS,
    foldGutter({ markerDOM: arrow }),
    codeFolding({ placeholderDOM: placeholder }),
    EditorState.allowMultipleSelections.of(true),
    drawSelection(),
    rectangularSelection(),
    crosshairCursor(),
    highlightActiveLine(),
    highlightSelectionMatches(),
    bracketMatching(),
    search({ top: true }),
    indentUnit.of(indentOf(text)),
    keymap.of([...defaultKeymap, ...searchKeymap, ...foldKeymap, ...(canEdit ? [indentWithTab] : [])]),
    coloredBrackets,
    indentGuides,
    codeMap,
    LOOK,
    EditorView.updateListener.of(({ docChanged, selectionSet, focusChanged, view }) => {
      if (docChanged || selectionSet) host.onCursor?.();
      if (focusChanged && view.hasFocus) host.onFocus?.();
    }),
  ];
}

/** Opens an editor as it was left, or a new one. `key` tells this file here from all others. */
export function openSession(key: string, parent: Element, path: string, text: string, canEdit: boolean, host: Host) {
  const known = sessions.get(key);
  let session = known;
  if (!session) {
    const language = new Compartment();
    const own: Host = {};
    const state = EditorState.create({ doc: text, extensions: [extensions(text, canEdit, own), language.of([])] });
    session = { state, host: own, language };
  }
  sessions.delete(key);
  sessions.set(key, session);
  if (sessions.size > MAX_SESSIONS) sessions.delete(sessions.keys().next().value!);
  Object.assign(session.host, { onEdit: undefined, onCursor: undefined, onFocus: undefined }, host);

  const { state, scroll, language } = session;
  const view = new EditorView({ parent, state, scrollTo: scroll });
  let isOpen = true;
  if (!known) {
    void languageOf(path).then((found) => {
      if (isOpen) view.dispatch({ effects: language.reconfigure(found) });
      // It was left before its colors had come, so the next look at it starts anew.
      else if (sessions.get(key) === session) sessions.delete(key);
    });
  }
  const close = () => {
    isOpen = false;
    session.state = view.state;
    session.scroll = view.scrollSnapshot();
    session.host.onEdit = session.host.onCursor = session.host.onFocus = undefined;
    view.destroy();
  };
  return { view, isKnown: !!known, close };
}

/** Forgets files that were closed. */
export function forgetSessions(isGone: (key: string) => boolean) {
  for (const key of [...sessions.keys()]) if (isGone(key)) sessions.delete(key);
}

interface Active {
  view: EditorView;
  path: string;
  canEdit: boolean;
  text: string;
  line: number;
  column: number;
  /** How many letters are chosen. */
  chosen: number;
}

/** The editor that has, or had last, the keyboard. */
export const useActive = create<{ active?: Active }>(() => ({}));
export const getActive = () => useActive.getState().active;
