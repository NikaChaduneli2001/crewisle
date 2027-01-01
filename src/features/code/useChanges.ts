import { useMemo } from "react";
import { paced } from "../../hooks/paced";
import { useKept } from "../../hooks/useLive";
import { useOnFocus } from "../../hooks/useOnFocus";
import { listChanges } from "../../services/backend";
import type { Since } from "../../types";

export const SINCE: Record<Since, string> = { task: "Since this task", commit: "Not committed", branch: "Whole branch" };

export type ChangesState = ReturnType<typeof useChanges>;

/** What an agent has changed since then, which follows its work. */
export function useChanges(agentId: string, since: Since) {
  const load = useMemo(
    () => paced(async () => ({ asked: since, changes: await listChanges(agentId, since) })),
    [agentId, since],
  );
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
    reload,
  };
}
