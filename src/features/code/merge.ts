import { Chunk } from "@codemirror/merge";
import { Text } from "@codemirror/state";
import type { Edit } from "../../store/edits";
import { BY_LINES } from "./compare";

/** A file as it is on the disk. */
export interface FileState {
  text: string;
  /** Null if the file is gone, or can't be edited here. */
  version: string | null;
}

/** Lines of one text that say something else in another, from a character to one. */
function changesOf(from: string, to: string) {
  const [a, b] = [Text.of(from.split("\n")), Text.of(to.split("\n"))];
  // Each line has an end this way, also the last one.
  return Chunk.build(a, b, BY_LINES).map(({ fromA, toA, fromB, toB }) => ({
    from: fromA,
    to: toA,
    insert: `${to}\n`.slice(fromB, toB),
  }));
}

/** Joins what two sides made of the same text. If they changed the same lines, or ones beside each other, it can't. */
export function merge(base: string, mine: string, theirs: string): string | undefined {
  const changes = [...changesOf(base, mine), ...changesOf(base, theirs)].sort((a, b) => a.from - b.from || a.to - b.to);
  const whole = `${base}\n`;
  let [merged, at] = ["", -1];
  for (const { from, to, insert } of changes) {
    if (from <= at) return undefined;
    merged += whole.slice(Math.max(at, 0), from) + insert;
    at = to;
  }
  return (merged + whole.slice(Math.max(at, 0))).slice(0, -1);
}

/**
 * What is left of an edit when the file is looked at again. An agent may have changed it
 * meanwhile: if that can't be joined, the edit stays as it is, and so does its version.
 */
export function follow(edit: Edit, file: FileState): Edit | undefined {
  if (edit.former?.includes(file.version)) return edit; // This look is older than what was saved.
  if (edit.text === file.text) return undefined;
  if (edit.version === file.version) return edit.former ? { ...edit, former: undefined } : edit;
  if (file.version === null && edit.text !== edit.base) return edit;
  const text = merge(edit.base, edit.text, file.text);
  if (text === undefined) return edit;
  return text === file.text ? undefined : { text, base: file.text, version: file.version };
}
