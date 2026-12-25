import { useEffect } from "react";

/** Files and Git change outside Crewisle too, so they are read again when its window is focused. */
export function useOnFocus(reload: () => unknown) {
  useEffect(() => {
    const onFocus = () => void reload();
    window.addEventListener("focus", onFocus);
    return () => window.removeEventListener("focus", onFocus);
  }, [reload]);
}
