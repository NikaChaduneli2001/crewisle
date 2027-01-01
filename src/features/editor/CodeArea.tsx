import { ChangeSet, Text } from "@codemirror/state";
import { EditorView } from "@codemirror/view";
import { useDeferredValue, useEffect, useLayoutEffect, useMemo, useRef } from "react";
import { getLineAuthor } from "../../services/backend";
import type { Spot } from "../../store/editor";
import { difference, findMarks, replace } from "../code/editor";
import { aWhileAgo } from "./ago";
import { openSession, useActive } from "./sessions";
import { setMarks, setNote, setWriters, type Writer } from "./signs";

/** So long the cursor has to stay in a line before it is asked who wrote it. */
const AUTHOR_AFTER = 350;
/** Of text that is not saved. More is not sent for each line. */
const MAX_SENT = 400_000;

interface Props {
  /** Tells this file here from all others. */
  name: string;
  agentId: string;
  path: string;
  text: string;
  /** What it is compared with to mark the lines that changed. Without it none are marked. */
  before?: string;
  /** What is on the disk, where the text is the person's own and not saved. */
  saved?: string;
  /** Told what the file says after each key. Without it the file can only be read. */
  onEdit?: (text: string) => void;
  writers: Writer[];
  /** It is the one with the keyboard. */
  isActive: boolean;
  onFocus: () => void;
  /** Returns where to go, if the file was opened for a place in it. */
  takeSpot: () => Spot | undefined;
  /** Another one each time such a place is set. */
  spot?: Spot;
}

/** A file in the large editor. Give it its name, and whether it can be edited, as its key. */
export function CodeArea(props: Props) {
  const { name, agentId, path, text, before, onEdit, writers, isActive, takeSpot, spot } = props;
  const place = useRef<HTMLDivElement>(null);
  const editor = useRef<EditorView>(null);
  const seen = useDeferredValue(text);
  const marks = useMemo(() => (before === undefined ? [] : findMarks(before, seen)), [before, seen]);
  const latest = useRef(props);
  latest.current = props;
  const first = useRef(marks[0]);
  const canEdit = !!onEdit;

  useLayoutEffect(() => {
    let timer = 0;
    const tell = () => {
      const view = editor.current;
      if (!view || !latest.current.isActive) return;
      const { path, text } = latest.current;
      useActive.setState({ active: { view, path, canEdit, text, ...cursorOf(view) } });
    };
    const ask = () => {
      clearTimeout(timer);
      timer = window.setTimeout(async () => {
        const { path, text, saved, before } = latest.current;
        const view = editor.current;
        if (!view || before === undefined || (saved !== undefined && text.length > MAX_SENT)) return;
        const { number: line } = view.state.doc.lineAt(view.state.selection.main.head);
        const author = await getLineAuthor(agentId, path, line, saved === undefined ? undefined : text).catch(() => null);
        if (!author || editor.current !== view || latest.current.text !== text) return;
        if (view.state.doc.lineAt(view.state.selection.main.head).number !== line) return;
        const note = author.commit ? `${author.author}, ${aWhileAgo(author.time)} · ${author.subject}` : "Not committed yet";
        view.dispatch({ effects: setNote.of({ line, text: note }) });
      }, AUTHOR_AFTER);
    };
    const { view, isKnown, close } = openSession(name, place.current!, path, text, canEdit, {
      onEdit: (text) => latest.current.onEdit?.(text),
      onFocus: () => {
        latest.current.onFocus();
        tell();
      },
      onCursor: () => {
        tell();
        ask();
      },
    });
    editor.current = view;
    const mark = first.current;
    if (!isKnown && mark && mark.from <= view.state.doc.lines) {
      const at = view.state.doc.line(mark.from).from;
      view.dispatch({ selection: { anchor: at }, effects: EditorView.scrollIntoView(at, { y: "center" }) });
    }
    if (latest.current.isActive && !isTyping()) view.focus();
    tell();
    ask();
    return () => {
      clearTimeout(timer);
      if (useActive.getState().active?.view === view) useActive.setState({ active: undefined });
      editor.current = null;
      close();
    };
  }, [name, path, canEdit, agentId]);

  // Before the next key, or that would be lost.
  useLayoutEffect(() => {
    if (editor.current) replace(editor.current, text);
    useActive.setState(({ active }) => (active && active.view === editor.current ? { active: { ...active, text } } : {}));
  }, [text]);

  useEffect(() => editor.current?.dispatch({ effects: setMarks.of(marks) }), [marks]);
  const written = JSON.stringify(writers);
  useEffect(() => {
    const { saved, text } = latest.current;
    const placed = (JSON.parse(written) as Writer[]).map((writer) =>
      saved === undefined ? writer : { ...writer, line: lineAfter(saved, text, writer.line) },
    );
    editor.current?.dispatch({ effects: setWriters.of(placed) });
  }, [written]);

  useEffect(() => {
    const view = editor.current;
    if (!isActive || !view) return;
    const spot = takeSpot();
    if (spot) {
      const line = view.state.doc.line(Math.min(Math.max(1, spot.line), view.state.doc.lines));
      const anchor = Math.min(line.to, line.from + (spot.at ?? 0));
      const head = Math.min(line.to, anchor + (spot.length ?? 0));
      view.dispatch({ selection: { anchor, head }, effects: EditorView.scrollIntoView(anchor, { y: "center" }) });
      view.focus();
    }
    useActive.setState({ active: { view, path, canEdit, text, ...cursorOf(view) } });
  }, [isActive, spot, path, canEdit]);

  return <div ref={place} aria-label={path} role="region" className="unzoomed h-full min-h-0" />;
}

function cursorOf({ state: { doc, selection } }: EditorView) {
  const line = doc.lineAt(selection.main.head);
  const chosen = selection.ranges.reduce((sum, { from, to }) => sum + to - from, 0);
  return { line: line.number, column: selection.main.head - line.from + 1, chosen };
}

/** Where a line of the file on the disk is in a text that is not saved. */
export function lineAfter(saved: string, text: string, line: number) {
  const doc = Text.of(saved.split("\n"));
  const changes = ChangeSet.of(difference(saved, text), doc.length);
  const at = changes.mapPos(doc.line(Math.min(Math.max(1, line), doc.lines)).from, 1);
  return changes.apply(doc).lineAt(at).number;
}

/** The keyboard is in a field, such as the one that files are searched with. */
const isTyping = () => document.activeElement?.matches("input, textarea") ?? false;
