import { useCallback, useState } from "react";
import { errorMessage } from "../services/backend";

/** Runs one user action at a time and keeps the message of the last one that failed. */
export function useAction() {
  const [error, setError] = useState<string>();
  const [busy, setBusy] = useState(false);

  const run = useCallback(async (action: () => Promise<unknown>) => {
    setBusy(true);
    setError(undefined);
    try {
      await action();
      return true;
    } catch (cause) {
      setError(errorMessage(cause));
      return false;
    } finally {
      setBusy(false);
    }
  }, []);

  return { run, error, busy };
}
