import { useCallback, useMemo } from "react";
import { paced } from "../../hooks/paced";
import { useKept, useLive } from "../../hooks/useLive";
import { useOnFocus } from "../../hooks/useOnFocus";
import { getStaging, getTeam, listFiles } from "../../services/backend";
import type { Agent, Item, Staging } from "../../types";

const NOTHING: Staging = {
  isRepository: true, branch: null, upstream: null, hasRemote: false, ahead: 0, behind: 0, staged: [], unstaged: [],
};

export type FolderState = ReturnType<typeof useFolder>;

/** Agents work in the same folder if they share the project's own, or a worktree. */
export const isSameFolder = (a: Agent, b: Agent) => a.projectId === b.projectId && a.worktreePath === b.worktreePath;

/** The files in an agent's folder and what of them is not committed, which follow the work there. */
export function useFolder(agentId: string) {
  const load = useMemo(
    () =>
      paced(async () => {
        const [files, staging] = await Promise.all([listFiles(agentId), getStaging(agentId)]);
        return { files, staging };
      }),
    [agentId],
  );
  const { data, error, reload: lookAgain } = useKept(`folder ${agentId}`, load, "activity:appended", "projects:changed");
  const reload = useCallback(() => {
    load.hurry();
    return lookAgain();
  }, [load, lookAgain]);
  useOnFocus(reload);
  const { files, staging = NOTHING } = data ?? {};
  const changed = useMemo(() => {
    const all = new Map<string, Item>();
    // What is staged counts less: the file is as the other says.
    for (const item of [...staging.staged, ...staging.unstaged]) {
      const known = all.get(item.path);
      all.set(item.path, known?.kind === "added" && item.kind === "modified" ? known : item);
    }
    return all;
  }, [staging]);
  /** `look` is another one after each look at the folder, whatever that found. */
  return { files, staging, changed, look: data, error, reload };
}

/** Which agent changed each file last, by the file's path. */
export function useHands(agents: Agent[]) {
  const teams = [...new Set(agents.map((it) => it.leadId ?? it.id))].sort().join(" ");
  const load = useCallback(async () => {
    const found = await Promise.all(teams.split(" ").filter(Boolean).map(getTeam));
    return Object.assign({}, ...found.map((team) => team.files)) as Record<string, string>;
  }, [teams]);
  return useLive(load, "team:changed").data ?? {};
}
