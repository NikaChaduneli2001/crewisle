import { FolderClosed, Users } from "lucide-react";
import { Rows } from "../../components/Controls";
import { ProviderMark } from "../../components/ProviderMark";
import { useNavigation } from "../../store/navigation";
import type { Agent } from "../../types";
import { MadeChips } from "../results/MadeChips";
import { isWorking, STATUS_TONES, StatusText, WaitingText } from "./AgentStatus";

interface Props {
  /** Those that others brought in are not listed, but told of beside them. */
  agents: Agent[];
  /** Leaves out the project's name where the page already shows it. */
  inProject?: boolean;
}

export function AgentList({ agents, inProject }: Props) {
  const openAgent = useNavigation((navigation) => navigation.openAgent);
  const helpersOf = (lead: Agent) => agents.filter((agent) => agent.leadId === lead.id);
  const asking = (lead: Agent) => helpersOf(lead).find((helper) => helper.waitingSince);
  /** What waits for an answer comes first, then what is ready for a task, then what is at work. */
  const rank = (agent: Agent) =>
    agent.waitingSince || asking(agent) ? 0 : agent.status.startsWith("waiting") ? 1 : isWorking(agent.status) ? 2 : 3;
  return (
    <Rows>
      {agents
        .filter((agent) => !agent.leadId)
        .sort((a, b) => rank(a) - rank(b))
        .map((agent) => {
          const working = isWorking(agent.status);
          const helpers = helpersOf(agent).length;
          const helper = asking(agent);
          return (
            <div key={agent.id} className="hover:bg-white/3">
              <button
                type="button"
                onClick={() => openAgent(helper?.id ?? agent.id)}
                className="flex w-full items-start gap-4 px-1.5 py-3.5 text-left"
              >
                <span className="grid h-6 w-8 shrink-0 place-items-center">
                  <ProviderMark provider={agent.provider} size={agent.provider === "claude" ? 19 : 24} />
                </span>
                <span className="min-w-0 flex-1">
                  <span className="flex items-baseline gap-2.5">
                    <span className="truncate font-round text-[16px]/6 font-semibold">{agent.name}</span>
                    {!inProject && agent.projectName && (
                      <span className="flex min-w-0 items-center gap-1.5 self-center text-faint">
                        <FolderClosed size={12} aria-hidden className="shrink-0" />
                        <span className="truncate">{agent.projectName}</span>
                      </span>
                    )}
                    {helpers > 0 && (
                      <span className="flex shrink-0 items-center gap-1.5 self-center text-faint">
                        <Users size={13} aria-hidden /> {helpers + 1} agents
                      </span>
                    )}
                  </span>
                  {agent.task && <span className="block truncate text-muted">{agent.task}</span>}
                  {!working && agent.activity && (
                    <span className={`mt-0.5 block truncate ${agent.question ? "text-waiting" : "text-faint"}`}>
                      {agent.activity}
                    </span>
                  )}
                  {helper && (
                    <span className="mt-0.5 block truncate text-waiting">
                      <WaitingText agent={helper} name={helper.name} />
                      {helper.question && `: ${helper.question}`}
                    </span>
                  )}
                </span>
                <span className="max-w-[45%] shrink-0 text-right leading-6">
                  <span className={`block truncate ${STATUS_TONES[agent.status]}`}>
                    {(working && agent.activity) || <StatusText agent={agent} />}
                  </span>
                  <span className="block truncate leading-normal text-faint">
                    {[agent.accountName, agent.modelInUse].filter(Boolean).join(", ")}
                  </span>
                </span>
              </button>
              {agent.ownFolder && !working && (
                <MadeChips agentId={agent.id} status={agent.status} onOpen={(file) => openAgent(agent.id, file)} />
              )}
            </div>
          );
        })}
    </Rows>
  );
}
