import { listen } from "@tauri-apps/api/event";
import { useCallback, useEffect, useRef, useState } from "react";
import { errorMessage } from "../services/backend";

/** What was loaded last, by its name. Only the latest few, as files can be large. */
const kept = new Map<string, unknown>();
const MAX_KEPT = 20;

function keep(name: string, data: unknown) {
  kept.delete(name);
  kept.set(name, data);
  if (kept.size > MAX_KEPT) kept.delete(kept.keys().next().value!);
}

export const forgetKept = () => kept.clear();

/**
 * Loads data from the backend and loads it again each time one of `events` fires. Events that
 * come during a load lead to one more, however many they are: agents at work send them faster
 * than a page can load.
 * `load` must keep its identity between renders.
 */
export function useLive<T>(load: () => Promise<T>, ...events: string[]) {
  const [data, setData] = useState<T>();
  const [error, setError] = useState<string>();
  const current = useRef<() => Promise<void>>(undefined);

  const key = events.join(" ");
  useEffect(() => {
    let closed = false;
    let again = false;
    let loading: Promise<void> | undefined;
    const loadAll = async () => {
      do {
        again = false;
        try {
          const next = await load();
          if (closed) return;
          setData(next);
          setError(undefined);
        } catch (cause) {
          if (!closed) setError(errorMessage(cause));
        }
      } while (again && !closed);
      loading = undefined;
    };
    const reload = () => {
      again = true;
      return (loading ??= loadAll());
    };

    current.current = reload;
    void reload();
    const subscriptions = key.split(" ").filter(Boolean).map((event) => listen(event, () => void reload()));
    return () => {
      closed = true;
      for (const subscription of subscriptions) void subscription.then((unlisten) => unlisten());
    };
  }, [load, key]);

  const reload = useCallback(async () => current.current?.(), []);
  return { data, error, reload };
}

/**
 * The same for what people leave and come back to: what was there the last time is shown at once,
 * while it is loaded again. Until that is done, it is `former`. `name` tells it from all else.
 */
export function useKept<T>(name: string, load: () => Promise<T>, ...events: string[]) {
  const [former] = useState(() => kept.get(name) as T | undefined);
  const loadAndKeep = useCallback(async () => {
    const data = await load();
    keep(name, data);
    return data;
  }, [name, load]);
  const live = useLive(loadAndKeep, ...events);
  return { ...live, data: live.data ?? former, isFormer: live.data === undefined };
}
