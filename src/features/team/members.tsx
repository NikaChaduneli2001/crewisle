import { User } from "lucide-react";
import { Eyes } from "../../components/Island";
import { ProviderMark } from "../../components/ProviderMark";
import type { Agent, AgentStatus, Change, Message } from "../../types";
import { STATUS_LABELS, StatusText } from "../agents/AgentStatus";

/** What an agent is called in its team. The others know the one that leads it by nothing else. */
export const nameOf = (agent: Agent) => (agent.leadId ? agent.name : "Lead");

const DOTS: Record<AgentStatus, string> = {
  idle: "bg-white/25",
  starting: "bg-running",
  running: "bg-running",
  waiting_approval: "bg-waiting",
  waiting_input: "bg-waiting",
  completed: "bg-added",
  failed: "bg-failed",
  stopped: "bg-white/25",
};

export const StatusDot = ({ agent }: { agent: Agent }) => (
  <span
    role="img"
    aria-label={STATUS_LABELS[agent.status]}
    title={STATUS_LABELS[agent.status]}
    className={`size-[7px] shrink-0 rounded-full ${agent.waitingSince ? "bg-waiting" : DOTS[agent.status]}`}
  />
);

/** What an agent is at, in one line. */
export const Doing = ({ agent }: { agent: Agent }) =>
  agent.question || !agent.activity ? <StatusText agent={agent} /> : agent.activity;

/** Who wrote something, or whom it is for. */
export type Who = Agent | "person" | "crewisle";

export function writerOf(message: Message, team: Agent[]): Who | undefined {
  return message.sender === "agent" ? team.find((agent) => agent.id === message.senderId) : message.sender;
}

/** A picture of someone on a tile. One that is gone has none. */
export function Mark({ who, size = 30 }: { who?: Who; size?: number }) {
  const isPerson = who === "person";
  return (
    <span
      aria-hidden
      className={`grid shrink-0 place-items-center rounded-[10px] ${isPerson ? "bg-ink text-canvas" : "bg-white/7"}`}
      style={{ width: size, height: size }}
    >
      {isPerson && <User size={size * 0.5} strokeWidth={2.2} />}
      {who === "crewisle" && <Eyes size={size * 0.3} />}
      {typeof who === "object" && (
        <ProviderMark provider={who.provider} size={size * (who.provider === "claude" ? 0.42 : 0.58)} />
      )}
    </span>
  );
}

/** What an agent has changed so far, of what is known to be its own. */
export function doneBy(agent: Agent, changed: Change[], files: Record<string, string>) {
  const own = changed.filter((change) => files[change.path] === agent.id);
  const sum = (key: "added" | "removed") => own.reduce((all, change) => all + (change[key] ?? 0), 0);
  return { count: own.length, added: sum("added"), removed: sum("removed") };
}
