import { useDeferredValue, useMemo } from "react";
import { useActive } from "./sessions";
import { findSymbols, symbolsAround, type Symbol } from "./symbols";

/** What was found last. Two parts of the window show it, and the cursor moves often. */
let latest: { text: string; path: string; lines: string[]; symbols: Symbol[] } | undefined;

function look(text: string, path: string) {
  if (latest?.text !== text || latest.path !== path) {
    latest = { text, path, lines: text.split("\n"), symbols: findSymbols(text, path) };
  }
  return latest;
}

/** What the file with the keyboard defines, and which of it the cursor is in. */
export function useSymbols() {
  const active = useActive((state) => state.active);
  const text = useDeferredValue(active?.text ?? "");
  const path = active?.path ?? "";
  const line = active?.line ?? 1;
  const { symbols, lines } = look(text, path);
  const around = useMemo(() => symbolsAround(symbols, lines, line), [symbols, lines, line]);
  return { path, symbols, around };
}

export const MARKS: Record<Symbol["kind"], [string, string]> = {
  function: ["ƒ", "#74dcff"],
  class: ["C", "#7be0cb"],
  interface: ["I", "#7be0cb"],
  type: ["T", "#7be0cb"],
  value: ["v", "#b9cdf5"],
  heading: ["#", "#8fa6c9"],
};
