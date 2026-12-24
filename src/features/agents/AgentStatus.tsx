import type { AgentStatus as Status } from "../../types";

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

export const isWorking = (status: Status) => status === "running" || status === "starting";
