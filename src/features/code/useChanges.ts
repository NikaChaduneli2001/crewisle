import { useMemo, useState } from "react";
import { useKept } from "../../hooks/useLive";
import { useOnFocus } from "../../hooks/useOnFocus";
import { listChanges } from "../../services/backend";
import type { Since } from "../../types";

/** An agent at work reports many steps a second, and each look at its folder takes a moment. */
const PAUSE = 1000;

export type ChangesState = ReturnType<typeof useChanges>;

/** What an agent has changed, which follows its work. */
export function useChanges(agentId: string) {
  const [since, setSince] = useState<Since>("task");
  const load = useMemo(() => {
    let next = 0;
    return async () => {
      const wait = next - Date.now();
      if (wait > 0) await new Promise((resolve) => setTimeout(resolve, wait));
      next = Date.now() + PAUSE;
      return { asked: since, changes: await listChanges(agentId, since) };
    };
  }, [agentId, since]);
  const { data, error, reload } = useKept(`changes ${agentId} ${since}`, load, "activity:appended");
  useOnFocus(reload);

  const known = data?.changes.state === "known" ? data.changes : undefined;
  return {
    known,
    /** Another one after each look at the folder, whatever that found. */
    look: data,
    isRepository: data?.changes.state !== "not_repository",
    /** Crewisle did not see the task begin, so it can't tell what came before it. */
    lacksStart: data?.asked === "task" && known !== undefined && known.since !== "task",
    error,
    since: known?.since ?? since,
    setSince,
    reload,
  };
}
