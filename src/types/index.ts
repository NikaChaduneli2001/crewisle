// Mirrors the structs that the Rust commands return.

export type StartPage = "agents" | "last_opened";
export type ExecutionMode = "shared" | "worktree";
export type Island = "minimized" | "always" | "never";
export type Permissions = "destructive" | "ask" | "account";
/** Whose tool an account and its agents use: Claude Code or Codex. */
export type Provider = "claude" | "codex";
/** Only Codex has `ultra`. */
export type Effort = "low" | "medium" | "high" | "xhigh" | "max" | "ultra";

export interface Settings {
  startPage: StartPage;
  defaultExecutionMode: ExecutionMode;
  permissions: Permissions;
  island: Island;
  /** Whether agents add to the memory at all, and below what they may add. */
  learn: boolean;
  learnAboutYou: boolean;
  learnAboutProjects: boolean;
  learnFromWork: boolean;
  /** Whether an agent may bring in others for its task. */
  helpers: boolean;
  /** The model of those it brings in. Null is the same as its own. */
  helperModel: string | null;
  helperCodexModel: string | null;
  /** The same for a designer or a security audit on Claude. */
  demandingHelperModel: string | null;
  /** How much of a limit, in percent, a task may use before you are asked whether it may bring in more. Null never asks. */
  teamBudget: number | null;
  /** The model of new Claude agents. Null leaves it to the account. */
  defaultModel: string | null;
  /** How hard they think. Null leaves it to the account and the model. */
  defaultEffort: Effort | null;
  /** Both for new Codex agents. */
  defaultCodexModel: string | null;
  defaultCodexEffort: Effort | null;
  notifyNeedsYou: boolean;
  notifyDone: boolean;
  notifyFailed: boolean;
  /** After how many days the activity feed forgets. Null keeps everything. */
  keepActivityDays: number | null;
  claudePath: string | null;
  codexPath: string | null;
}

/** A terminal of the person, one of those in an agent's folder. */
export interface Shell {
  number: number;
  /** What runs in it now. */
  program: string | null;
}

export interface Tool {
  path: string | null;
  version: string | null;
  problem: string | null;
}

export interface Environment {
  claude: Tool;
  codex: Tool;
  git: Tool;
  dataDir: string;
  schemaVersion: number;
  appVersion: string;
}

export interface ActivityEvent {
  id: number;
  kind: string;
  certainty: "confirmed" | "inferred";
  summary: string;
  agentId: string | null;
  projectName: string | null;
  agentName: string | null;
  createdAt: string;
}

export type Topic = "questions" | "files" | "tools" | "problems" | "progress";

/** Whether macOS shows Crewisle's notifications. They are unavailable outside of an app bundle. */
export type NoticeAccess = "granted" | "denied" | "not_asked" | "unavailable" | "";

/** How much of a subscription limit was used when Claude Code or Codex last reported it. */
export interface Limit {
  period: "five_hour" | "day" | "seven_day" | "month";
  /** In percent. */
  used: number;
  resetsAt: string;
  reportedAt: string;
}

/** A model that a Codex account can choose. The best one, which is also the default, comes first. */
export interface CodexModel {
  id: string;
  name: string;
  hint: string;
  efforts: Effort[];
}

export interface Account {
  id: string;
  name: string;
  provider: Provider;
  configDir: string;
  authStatus: "unknown" | "signed_out" | "signed_in" | "error";
  email: string | null;
  plan: string | null;
  isDefault: boolean;
  projectCount: number;
  agentCount: number;
  checkedAt: string | null;
  limits: Limit[];
  signIn: { state: "in_progress" } | { state: "failed"; problem: string } | null;
}

export interface Project {
  id: string;
  name: string;
  path: string;
  accountIds: string[];
  agentCount: number;
  activeAgentCount: number;
  createdAt: string;
}

export type GitStatus =
  | {
      state: "repository";
      branch: string | null;
      hasCommits: boolean;
      changedFiles: number;
      ahead: number;
      behind: number;
    }
  | { state: "not_repository" }
  | { state: "missing_folder" }
  | { state: "unavailable"; problem: string };

/** Since when changes count: the start of the agent's task, without what is pushed or on another branch, the last commit, or the start of its branch. */
export type Since = "task" | "commit" | "branch";

export interface Change {
  path: string;
  /** What a renamed file was called before. */
  oldPath: string | null;
  kind: "added" | "modified" | "deleted" | "renamed";
  /** In lines. Null for what is not text. */
  added: number | null;
  removed: number | null;
}

export type Changes =
  | {
      state: "known";
      /** Not always what was asked for: the start of a task is only known if Crewisle saw it. */
      since: Since;
      /** Why something of the task is left out, if it is: it has been pushed, or another branch was checked out. */
      leftOut: "pushed" | "elsewhere" | null;
      /** The first of them, by path. */
      files: Change[];
      count: number;
      added: number;
      removed: number;
    }
  | { state: "not_repository" };

export type Content =
  | { kind: "text"; text: string }
  | { kind: "missing" }
  | { kind: "binary" }
  | { kind: "too_large" }
  | { kind: "submodule" };

/** One file before and after. */
export interface Sides {
  before: Content;
  after: Content;
  /** Which state of the file `after` is. Null for one that is gone or can't be edited here. */
  version: string | null;
}

export interface Files {
  paths: string[];
  /** There are more than are listed. */
  more: boolean;
}

/** A file in the folder of a task without a project. */
export interface MadeFile {
  path: string;
  /** In bytes. */
  size: number;
  /** When it was last written, in milliseconds since 1970. */
  changed: number;
  /** It opens in its own app. Anything else is shown in the Finder. */
  opens: boolean;
}

export interface Made {
  /** The ones written last, the latest first. */
  files: MadeFile[];
  count: number;
}

export type AgentStatus =
  | "idle"
  | "starting"
  | "running"
  | "waiting_approval"
  | "waiting_input"
  | "completed"
  | "failed"
  | "stopped";

export interface Agent {
  id: string;
  name: string;
  /** Always there: a task without a project has a hidden one of its own. */
  projectId: string;
  /** Null for a task without a project. */
  projectName: string | null;
  /** The folder that was made for a task without a project, as people write it. */
  ownFolder: string | null;
  accountId: string;
  accountName: string;
  provider: Provider;
  executionMode: ExecutionMode;
  worktreePath: string | null;
  branch: string | null;
  /** What it is started with. Null leaves it to the account. */
  model: string | null;
  /** How hard it thinks. Null leaves it to the account and the model. */
  effort: Effort | null;
  /** What its tool last said it uses. */
  modelInUse: string | null;
  effortInUse: string | null;
  status: AgentStatus;
  /** The latest thing known about it. */
  activity: string | null;
  task: string | null;
  startedAt: string | null;
  canResume: boolean;
  /** Whether its process is running. */
  connected: boolean;
  /** It was started before its model or effort was changed. */
  choiceWaits: boolean;
  /** Its connection was lost, and it is told to go on in a moment. */
  retrying: boolean;
  /** What it asks in its terminal, which is no permission request. */
  question: string | null;
  /** Since when it waits for the person, with a question or a permission request. */
  waitingSince: string | null;
  /** The agent that brought it in. Null for one that the person made. */
  leadId: string | null;
  /** What in the task called for it, in that one's words. */
  purpose: string | null;
}

/** What the members of a team write each other and the person. */
export interface Message {
  id: number;
  /** `created` is none: the sender brought the recipient in. */
  kind: "created" | "task" | "question" | "answer" | "report" | "note";
  sender: "person" | "agent" | "crewisle";
  senderId: string | null;
  senderName: string | null;
  recipient: "person" | "agent" | "team";
  recipientId: string | null;
  recipientName: string | null;
  replyTo: number | null;
  text: string;
  /** Answers to choose from. */
  options: string[];
  /** Someone still waits for what comes of it. */
  isOpen: boolean;
  isDelivered: boolean;
  createdAt: string;
}

export interface Team {
  /** The oldest first. */
  messages: Message[];
  /** Which agent changed a file last, by the file's path. */
  files: Record<string, string>;
}

/** A copy of a picture or file that waits to be sent with a task. */
export interface Attachment {
  id: string;
  name: string;
  /** In bytes. */
  size: number;
  /** A small picture of it as a data URL, if it is one. */
  preview: string | null;
}

export interface AgentDraft {
  name: string;
  /** Null for a task without a project, which gets a folder of its own. */
  projectId: string | null;
  accountId: string;
  executionMode: ExecutionMode;
  model: string | null;
  effort: Effort | null;
}

export interface MemoryEntry {
  id: string;
  layer: "global" | "project" | "agent" | "session";
  projectId: string | null;
  projectName: string | null;
  agentId: string | null;
  agentName: string | null;
  category: string;
  title: string;
  content: string;
  /** Your own words that an agent learned it from. */
  said: string | null;
  origin: "explicit" | "inferred" | "manual";
  /** From 0 to 1. Only you can make a guess certain. */
  confidence: number;
  /** Agents are given what is active. `superseded` is what an agent gave up as no longer true. */
  status: "active" | "suggested" | "superseded";
  /** In how many sessions it came up. */
  seen: number;
  learnedBy: string | null;
  createdAt: string;
  updatedAt: string;
}

export interface MemoryDraft {
  category: string;
  title: string;
  content: string;
  projectId?: string;
  agentId?: string;
}

export type Verdict = "confirm" | "dismiss" | "restore";

export interface Approval {
  id: string;
  agentId: string;
  tool: string;
  title: string;
  detail: string;
  reason: string | null;
  createdAt: string;
}

/** A request that is over. */
export interface Decision {
  id: string;
  agentId: string;
  agentName: string;
  projectName: string | null;
  title: string;
  detail: string;
  /** `expired` when the agent went on or ended before an answer. */
  status: "approved" | "rejected" | "expired";
  /** `approvals` is the app itself. */
  via: "approvals" | "island" | "terminal" | null;
  createdAt: string;
  decidedAt: string;
}
