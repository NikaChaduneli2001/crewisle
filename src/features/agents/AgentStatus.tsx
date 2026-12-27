import { useEffect, useState } from "react";
import type { Agent, AgentStatus as Status } from "../../types";

export const STATUS_LABELS: Record<Status, string> = {
  idle: "Idle",
  starting: "Starting",
  running: "Running",
  waiting_approval: "Waiting for approval",
  waiting_input: "Waiting for input",
  completed: "Completed",
  failed: "Failed",
  stopped: "Stopped",
};

export const STATUS_TONES: Record<Status, string> = {
  idle: "text-muted",
  starting: "text-running",
  running: "text-running",
  waiting_approval: "text-waiting",
  waiting_input: "text-waiting",
  completed: "text-ink",
  failed: "text-failed",
  stopped: "text-muted",
};

const MINUTE = 60_000;

/** How long it is since then, from the first full minute on. */
export function waited(since: string, now = Date.now()) {
  const minutes = Math.floor((now - Date.parse(since)) / MINUTE);
  if (!(minutes > 0)) return undefined;
  return minutes < 60 ? `${minutes} min` : `${Math.floor(minutes / 60)} h ${minutes % 60} min`;
}

/** The same, kept current while it is shown. */
export function useWaited(since: string | null) {
  const [now, setNow] = useState(Date.now);
  useEffect(() => {
    if (!since) return;
    setNow(Date.now());
    const timer = setInterval(() => setNow(Date.now()), MINUTE / 6);
    return () => clearInterval(timer);
  }, [since]);
  return since ? waited(since, now) : undefined;
}

/** What an agent is doing, and how long it has waited for the person. */
export function StatusText({ agent }: { agent: Agent }) {
  const time = useWaited(agent.waitingSince);
  const label = agent.question && agent.status === "waiting_input" ? "Has a question" : STATUS_LABELS[agent.status];
  return time ? `${label}, ${time}` : label;
}

/** The same in a sentence about it. */
export function WaitingText({ agent, name }: { agent: Agent; name: string }) {
  const time = useWaited(agent.waitingSince);
  const what = agent.status === "waiting_approval" ? "waits for approval" : agent.question ? "has a question" : "waits for you";
  return `${name} ${what}${time ? `, ${time}` : ""}`;
}

export const isWorking = (status: Status) => status === "running" || status === "starting";
