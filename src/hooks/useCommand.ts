import { useEffect } from "react";

const codeOf = (letter: string) => (letter === "\\" ? "Backslash" : `Key${letter.toUpperCase()}`);

/** A keyboard that types other letters, such as Georgian ones, has the shortcut on the same key. */
const isCommand = (event: KeyboardEvent, letter: string) =>
  event.metaKey &&
  !event.altKey &&
  !event.ctrlKey &&
  !event.shiftKey &&
  (event.key === letter || (event.key > "\x7f" && event.code === codeOf(letter)));

/** Runs `action` on ⌘ and a letter, wherever the focus is. */
export function useCommand(letter: string, action: () => void) {
  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (!isCommand(event, letter)) return;
      event.preventDefault();
      action();
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [letter, action]);
}
