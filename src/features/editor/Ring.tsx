import { ProviderMark } from "../../components/ProviderMark";
import type { Agent } from "../../types";
import { isWorking } from "../agents/AgentStatus";

export const toneOf = ({ provider, waitingSince }: Agent) =>
  waitingSince ? "#ffc773" : provider === "codex" ? "#b9b0ff" : "#74dcff";

export const stepsDone = ({ steps }: Agent) => steps.filter((step) => step.state === "done").length;

/** An agent with how far it is in its plan. Without one it only shows that it works. */
export function Ring({ agent, size = 30 }: { agent: Agent; size?: number }) {
  const { steps } = agent;
  const round = 2 * Math.PI * 14;
  const share = steps.length > 0 ? stepsDone(agent) / steps.length : 0;
  const turns = steps.length === 0 && isWorking(agent.status);
  return (
    <span className="relative grid shrink-0 place-items-center" style={{ width: size, height: size }}>
      <svg viewBox="0 0 32 32" aria-hidden className={`absolute inset-0 -rotate-90 ${turns ? "animate-spin [animation-duration:2.4s]" : ""}`}>
        <circle cx="16" cy="16" r="14" fill="none" stroke="#ffffff1f" strokeWidth="3" />
        {(share > 0 || turns) && (
          <circle
            cx="16"
            cy="16"
            r="14"
            fill="none"
            stroke={toneOf(agent)}
            strokeWidth="3"
            strokeLinecap="round"
            strokeDasharray={`${round * (turns ? 0.25 : share)} ${round}`}
          />
        )}
      </svg>
      <ProviderMark provider={agent.provider} size={size * 0.32} />
    </span>
  );
}
