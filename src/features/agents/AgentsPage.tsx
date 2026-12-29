import { useState } from "react";
import { Choice } from "../../components/Controls";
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
  const { agentId, file, newTask, open, openAgent } = useNavigation();
  const action = useAction();
  const [tries, setTries] = useState(0);

  const opened = agents?.find((agent) => agent.id === agentId);
  if (agents && opened) {
    // One that was brought in is shown with the others that work on the same task.
    const lead = agents.find((agent) => agent.id === opened.leadId) ?? opened;
    return (
      <AgentView
        key={lead.id}
        agent={lead}
        helpers={agents.filter((agent) => agent.leadId === lead.id)}
        openedId={opened.id}
        file={file}
        onOpen={openAgent}
        onClose={() => open("agents")}
      />
    );
  }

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
        setTries((tries) => tries + 1); // What was chosen for it is not for the next one.
        throw cause;
      }
      setDraft(agent.id, "");
      openAgent(agent.id);
    });
  return (
    <Page
      title="Agents"
      error={error}
      footer={
        agents && (
          <NewTask
            key={tries}
            agents={agents}
            summons={newTask}
            busy={action.busy}
            problem={action.error && <Notice>{action.error}</Notice>}
            onSubmit={add}
          />
        )
      }
    >
      {agents?.length === 0 && <FirstSteps />}
      {agents && agents.length > 0 && <FilteredAgents agents={agents} />}
    </Page>
  );
}

const FILTERS = {
  project: {
    label: "Everything",
    key: (agent: Agent) => (agent.ownFolder ? "none" : agent.projectId),
    name: (agent: Agent) => agent.projectName ?? "No project",
  },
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
  const matches = (agent: Agent) =>
    FILTER_NAMES.every((filter) => !chosen[filter] || FILTERS[filter].key(agent) === chosen[filter]);
  // A team is one entry, which goes by any of its agents.
  const shown = agents.filter(
    (agent) => matches(agent) || agents.some((it) => (it.leadId === agent.id || it.id === agent.leadId) && matches(it)),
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
