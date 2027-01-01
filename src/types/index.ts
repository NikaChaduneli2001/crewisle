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

/** How much something used at a time, which is in milliseconds since 1970. */
export interface Point {
  at: number;
  cpu: number;
  memory: number;
}

/** Who started something that listens on localhost. */
export type Origin =
  | {
      kind: "agent";
      /** Null if it is no longer there to be opened. */
      id: string | null;
      name: string;
      provider: Provider | null;
      /** What it worked on then. */
      task: string | null;
      /** It is not running any more, but this still is. */
      isLeft: boolean;
    }
  /** One of the person's own in Crewisle, in the folder of an agent. */
  | { kind: "terminal"; agentId: string | null }
  /** Claude Code or Codex, but not as an agent of Crewisle. */
  | { kind: "tool"; provider: Provider; app: string | null }
  | {
      kind: "app";
      name: string;
      /** It was started there, but no longer belongs to it. */
      isOver: boolean;
    }
  | { kind: "docker"; image: string }
  | { kind: "service"; name: string }
  | { kind: "itself" | "crewisle" | "system" | "unknown" };

export type Place =
  | { kind: "project"; id: string; name: string }
  /** One that is no project. */
  | { kind: "folder"; name: string }
  /** Apps and services, which work in no folder of the person. */
  | { kind: "programs" | "system" };

/** A program that listens on a port of this Mac, with all that belongs to it. */
export interface Server {
  id: string;
  /** The first one is what it is known by. */
  ports: number[];
  /** It can be reached from other devices too. */
  isOpen: boolean;
  connections: number;
  name: string;
  /** What was written to start it. */
  command: string;
  /** What listens, if that is not the command itself. */
  program: string | null;
  pid: number | null;
  processes: number;
  place: Place;
  folder: string | null;
  /** The folder within that of its place. */
  inner: string | null;
  origin: Origin;
  startedAt: string | null;
  /** Of one core, in percent. Null until it was looked at twice. */
  cpu: number | null;
  /** In bytes. */
  memory: number;
  /** The last half hour, as far as Crewisle was open. */
  curve: Point[];
  /** Whether a browser may have something to show for it. */
  opens: boolean;
  /** What ending it takes. Only what was started in Crewisle is ended without a question. */
  stop: "now" | "ask" | "data" | "quit" | "service" | "container" | "never";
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
  /** Its own plan. Empty for one that has made none. */
  steps: PlanStep[];
  /** Where in its folder it writes, or wrote last. */
  writing: Writing | null;
}

export interface PlanStep {
  text: string;
  state: "waiting" | "doing" | "done";
}

export interface Writing {
  path: string;
  /** Counted from 1. */
  line: number;
  /** It has not gone on to something else. */
  now: boolean;
}

export interface Branches {
  /** Null when a commit is checked out instead of a branch. */
  current: string | null;
  /** The one that the others are measured by. */
  main: string | null;
  branches: Branch[];
}

export interface Branch {
  name: string;
  /** Only a remote has it. */
  remote: boolean;
  /** Of its latest commit, in seconds since 1970. */
  time: number;
  subject: string;
  /** In commits, measured by the main one. */
  ahead: number | null;
  behind: number | null;
  /** Another folder that has it checked out. */
  elsewhere: string | null;
}

export interface Commit {
  id: string;
  author: string;
  /** In seconds since 1970. */
  time: number;
  subject: string;
  /** What the file was called then. */
  path: string;
}

/** Who wrote a line. */
export interface Author {
  /** Null for a line that is not committed yet. */
  commit: string | null;
  author: string;
  time: number;
  subject: string;
}

export interface Query {
  text: string;
  case: boolean;
  word: boolean;
  regex: boolean;
}

export interface Match {
  /** Counted from 1. */
  line: number;
  /** Where in the line it is, and how long. */
  at: number;
  length: number;
  before: string;
  found: string;
  after: string;
}

export interface Found {
  files: { path: string; matches: Match[] }[];
  count: number;
  /** There are more than are listed. */
  more: boolean;
}

export interface Replaced {
  files: number;
  count: number;
  /** Files that could not be written, or that changed meanwhile. */
  skipped: string[];
}

export interface Item {
  path: string;
  oldPath: string | null;
  kind: Change["kind"] | "conflict";
}

/** What a commit would hold. */
export interface Staging {
  isRepository: boolean;
  branch: string | null;
  /** The branch of the remote that it goes with, if it has been pushed before. */
  upstream: string | null;
  hasRemote: boolean;
  ahead: number;
  behind: number;
  staged: Item[];
  /** What is changed and not staged. A file can be in both. */
  unstaged: Item[];
}

export interface Committed {
  id: string;
  subject: string;
  files: number;
  /** Why it was not pushed, if it should have been. */
  notPushed: string | null;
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
