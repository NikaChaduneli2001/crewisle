import { useState } from "react";
import { Button, Choice } from "../../components/Controls";
import { Notice } from "../../components/Notice";
import { Page } from "../../components/Page";
import { useAction } from "../../hooks/useAction";
import { useLive } from "../../hooks/useLive";
import { assignTask, createAgent, listAgents, listApprovals, startAgent } from "../../services/backend";
import { NEW_TASK, setDraft } from "../../store/drafts";
import { useNavigation } from "../../store/navigation";
import type { Agent, AgentDraft } from "../../types";
import { RequestRow } from "../approvals/Request";
import { NewTask } from "../tasks/NewTask";
import { AgentList } from "./AgentList";
import { STATUS_LABELS } from "./AgentStatus";
import { AgentView } from "./AgentView";
import { FirstSteps } from "./FirstSteps";

export function AgentsPage() {
  const { data: agents, error } = useLive(listAgents, "agents:changed");
  const { agentId, newTask, open, openAgent, openNewTask } = useNavigation();
  const action = useAction();

  const opened = agents?.find((agent) => agent.id === agentId);
  if (opened) return <AgentView key={opened.id} agent={opened} onClose={() => open("agents")} />;

  const add = (draft: AgentDraft, task: string, files: string[]) =>
    action.run(async () => {
      const agent = await createAgent(draft);
      // From here on the agent exists. If it can't start, it is in the list beside the reason,
      // and the task waits on its own page.
      setDraft(NEW_TASK, "");
      setDraft(agent.id, task);
      try {
        await (task ? assignTask(agent.id, task, files) : startAgent(agent.id, true));
      } catch (cause) {
        open("agents");
        throw cause;
      }
      setDraft(agent.id, "");
      openAgent(agent.id);
    });
  const problem = action.error && <Notice>{action.error}</Notice>;

  if (newTask) {
    return (
      <NewTask agents={agents ?? []} from={newTask.projectId} busy={action.busy} problem={problem} onSubmit={add} />
    );
  }
  return (
    <Page
      title="Agents"
      error={error}
      action={
        agents &&
        agents.length > 0 && (
          <Button primary title="⌘N" onClick={() => openNewTask()}>
            New task
          </Button>
        )
      }
    >
      {problem}
      {agents?.length === 0 && <FirstSteps />}
      {agents && agents.length > 0 && <FilteredAgents agents={agents} />}
    </Page>
  );
}

const FILTERS = {
  project: { label: "All projects", key: (agent: Agent) => agent.projectId, name: (agent: Agent) => agent.projectName },
  account: { label: "All accounts", key: (agent: Agent) => agent.accountId, name: (agent: Agent) => agent.accountName },
  status: {
    label: "Any status",
    key: (agent: Agent) => agent.status,
    name: (agent: Agent) => STATUS_LABELS[agent.status],
  },
};
type Filter = keyof typeof FILTERS;
const FILTER_NAMES = Object.keys(FILTERS) as Filter[];

function FilteredAgents({ agents }: { agents: Agent[] }) {
  const approvals = useLive(listApprovals, "approvals:changed").data ?? [];
  const [chosen, setChosen] = useState<Partial<Record<Filter, string>>>({});
  const shown = agents.filter((agent) =>
    FILTER_NAMES.every((filter) => !chosen[filter] || FILTERS[filter].key(agent) === chosen[filter]),
  );
  const requests = approvals.flatMap((approval) => {
    const agent = shown.find((it) => it.id === approval.agentId);
    return agent ? [{ approval, agent }] : [];
  });
  // Its request already stands for an agent that waits for an answer.
  const others = shown.filter((agent) => !requests.some((request) => request.agent === agent));
  return (
    <>
      {agents.length > 1 && (
        <div className="mb-4 flex gap-2">
          {FILTER_NAMES.map((filter) => {
            const { label, key, name } = FILTERS[filter];
            const options = new Map<string, string>(agents.map((agent) => [key(agent), name(agent)]));
            const value = chosen[filter] ?? "";
            // A status can go away while it is chosen. It stays listed until it is changed.
            if (filter === "status" && value) options.set(value, STATUS_LABELS[value as Agent["status"]]);
            return (
              <Choice
                key={filter}
                label={`Filter by ${filter}`}
                value={value}
                options={[["", label], ...options]}
                onChange={(next) => setChosen({ ...chosen, [filter]: next })}
              />
            );
          })}
        </div>
      )}
      {requests.length > 0 && (
        <section aria-label="Waiting for your approval" className="divide-y divide-line pb-1">
          {requests.map(({ approval, agent }) => (
            <RequestRow key={approval.id} approval={approval} agent={agent} />
          ))}
        </section>
      )}
      {others.length > 0 && <AgentList agents={others} />}
      {shown.length === 0 && <p className="px-1.5 text-muted">No agents match these filters.</p>}
    </>
  );
}
