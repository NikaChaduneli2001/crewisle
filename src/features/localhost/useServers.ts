import { useEffect } from "react";
import { useKept } from "../../hooks/useLive";
import { listServers } from "../../services/backend";

const PACE = 2000;

/** What listens now, looked at again and again for as long as the window can be seen. */
export function useServers() {
  const servers = useKept("servers", listServers);
  const { reload } = servers;
  useEffect(() => {
    const timer = setInterval(() => {
      if (!document.hidden) void reload();
    }, PACE);
    return () => clearInterval(timer);
  }, [reload]);
  return servers;
}
