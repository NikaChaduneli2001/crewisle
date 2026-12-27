import { useSyncExternalStore } from "react";

/** The same as `--breakpoint-wide` in `styles.css`. */
const WIDE = "(min-width: 1400px)";

const query = () => window.matchMedia?.(WIDE);

function subscribe(changed: () => void) {
  const found = query();
  found?.addEventListener("change", changed);
  return () => found?.removeEventListener("change", changed);
}

/** Whether the window has room for something beside a conversation. */
export const useWide = () => useSyncExternalStore(subscribe, () => query()?.matches ?? false);
