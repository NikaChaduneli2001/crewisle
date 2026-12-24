import { listen } from "@tauri-apps/api/event";
import { useCallback, useEffect, useRef, useState } from "react";
import { errorMessage } from "../services/backend";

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
