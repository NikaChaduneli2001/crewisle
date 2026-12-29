import { useMemo } from "react";
import { useKept } from "../../hooks/useLive";
import { useOnFocus } from "../../hooks/useOnFocus";
import { paced } from "../../hooks/paced";
import { listMade } from "../../services/backend";

export type MadeState = ReturnType<typeof useMade>;

/** What an agent has made in a folder of its own, which follows its work. Without an id there is none. */
export function useMade(agentId?: string) {
  const load = useMemo(() => paced(async () => (agentId ? listMade(agentId) : undefined)), [agentId]);
  const { data, error, reload } = useKept(`made ${agentId}`, load, ...(agentId ? ["activity:appended"] : []));
  useOnFocus(reload);
  return { made: data, error, reload };
}
