import { Rows } from "../../components/Controls";
import { ProviderMark } from "../../components/ProviderMark";
import { useNavigation } from "../../store/navigation";
import type { Agent } from "../../types";
import { isWorking, STATUS_TONES, StatusText } from "./AgentStatus";

/** What waits for an answer comes first, then what is ready for a task, then what is at work. */
const rank = ({ status, waitingSince }: Agent) =>
  waitingSince ? 0 : status.startsWith("waiting") ? 1 : isWorking(status) ? 2 : 3;

/** `inProject` leaves out the project's name where the page already shows it. */
export function AgentList({ agents, inProject }: { agents: Agent[]; inProject?: boolean }) {
  const openAgent = useNavigation((navigation) => navigation.openAgent);
  return (
    <Rows>
      {[...agents]
        .sort((a, b) => rank(a) - rank(b))
        .map((agent) => {
          const working = isWorking(agent.status);
          return (
            <button
              key={agent.id}
              type="button"
              onClick={() => openAgent(agent.id)}
              className="flex w-full items-start gap-4 px-1.5 py-3.5 text-left hover:bg-white/3"
            >
              <span className="grid h-6 w-8 shrink-0 place-items-center">
                <ProviderMark provider={agent.provider} size={agent.provider === "claude" ? 19 : 24} />
              </span>
              <span className="min-w-0 flex-1">
                <span className="flex items-baseline gap-2.5">
                  <span className="truncate font-round text-[16px]/6 font-semibold">{agent.name}</span>
                  {!inProject && <span className="truncate text-faint">{agent.projectName}</span>}
                </span>
                {agent.task && <span className="block truncate text-muted">{agent.task}</span>}
                {!working && agent.activity && (
                  <span className={`mt-0.5 block truncate ${agent.question ? "text-waiting" : "text-faint"}`}>
                    {agent.activity}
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
          );
        })}
    </Rows>
  );
}
