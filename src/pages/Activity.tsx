import { useCallback, useState } from "react";
import { Button, Choice } from "../components/Controls";
import { EventList } from "../components/EventList";
import { Empty, Page } from "../components/Page";
import { DecisionList } from "../features/approvals/DecisionList";
import { useLive } from "../hooks/useLive";
import { listActivity, listAgents, listDecisions, listProjects } from "../services/backend";
import type { Agent, Topic } from "../types";

const STEP = 50;
const MAX = 500; // The most the backend returns.

type View = "" | Topic | "decisions";
const VIEWS: [View, string][] = [
  ["", "Everything"],
  ["decisions", "Approval history"],
  ["questions", "Requests and questions"],
  ["problems", "Problems"],
  ["files", "Changed files"],
  ["tools", "Commands and tools"],
  ["progress", "Tasks and sessions"],
];

export function ActivityPage() {
  const projects = useLive(listProjects, "projects:changed").data ?? [];
  const agents = useLive(listAgents, "agents:changed").data ?? [];
  const [view, setView] = useState<View>("");
  const [projectId, setProjectId] = useState("");
  const [agentId, setAgentId] = useState("");
  const here = agents.filter((agent) => !projectId || agent.projectId === projectId);
  const filter = { projectId: projectId || undefined, agentId: agentId || undefined };

  return (
    <Page title="Activity">
      <div className="mb-6 flex gap-2">
        <Choice label="What to show" value={view} options={VIEWS} onChange={setView} />
        {projects.length > 1 && (
          <Choice
            label="Filter by project"
            value={projectId}
            options={[["", "All projects"], ...projects.map(({ id, name }) => [id, name] as const)]}
            onChange={(id) => {
              setProjectId(id);
              setAgentId("");
            }}
          />
        )}
        {here.length > 0 && (
          <Choice
            label="Filter by agent"
            value={agentId}
            options={[["", "All agents"], ...here.map(({ id, name }) => [id, name] as const)]}
            onChange={setAgentId}
          />
        )}
      </div>
      {/* Another choice starts at the top again. */}
      {view === "decisions" ? (
        <Decisions key={projectId + agentId} {...filter} />
      ) : (
        <Events key={view + projectId + agentId} topic={view || undefined} agents={agents} {...filter} />
      )}
    </Page>
  );
}

interface Filter {
  projectId?: string;
  agentId?: string;
}

function Events({ projectId, agentId, topic, agents }: Filter & { topic?: Topic; agents: Agent[] }) {
  const [limit, setLimit] = useState(STEP);
  const load = useCallback(
    () => listActivity(limit, { projectId, agentId, topic }),
    [limit, projectId, agentId, topic],
  );
  const { data, error } = useLive(load, "activity:appended");
  const isFiltered = projectId || agentId || topic;
  return (
    <>
      {error && <p className="text-failed">{error}</p>}
      {data?.length === 0 &&
        (isFiltered ? (
          <p className="px-1.5 text-muted">Nothing matches these filters.</p>
        ) : (
          <Empty title="Nothing has happened yet">Events from every agent are listed here.</Empty>
        ))}
      {data && <EventList events={data} agents={agents} />}
      <More count={data?.length} limit={limit} onMore={() => setLimit(limit + STEP)} />
    </>
  );
}

function Decisions({ projectId, agentId }: Filter) {
  const [limit, setLimit] = useState(STEP);
  const load = useCallback(() => listDecisions(limit, { projectId, agentId }), [limit, projectId, agentId]);
  const { data, error } = useLive(load, "approvals:changed");
  return (
    <>
      {error && <p className="text-failed">{error}</p>}
      {data?.length === 0 && (
        <Empty title="No requests yet">What agents asked your approval for is kept here, with your answer.</Empty>
      )}
      {data && data.length > 0 && <DecisionList decisions={data} />}
      <More count={data?.length} limit={limit} onMore={() => setLimit(limit + STEP)} />
    </>
  );
}

function More({ count, limit, onMore }: { count?: number; limit: number; onMore: () => void }) {
  if (count !== limit || limit >= MAX) return null;
  return (
    <div className="mt-5 flex">
      <Button onClick={onMore}>Show older</Button>
    </div>
  );
}
