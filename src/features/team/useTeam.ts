import { useCallback } from "react";
import { useKept } from "../../hooks/useLive";
import { getTeam } from "../../services/backend";
import type { Team } from "../../types";

const NOBODY: Team = { messages: [], files: {} };

/** What the agents of a team wrote each other, and who changed what. It goes by the lead. */
export function useTeam(leadId: string) {
  const load = useCallback(() => getTeam(leadId), [leadId]);
  const { data = NOBODY, error } = useKept(`team ${leadId}`, load, "team:changed");
  return { ...data, error };
}
