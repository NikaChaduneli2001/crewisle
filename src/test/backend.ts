// Stands in for the Rust side, whose own tests cover what it really stores and rejects.

import { emit } from "@tauri-apps/api/event";
import { clearMocks, mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import { act, cleanup } from "@testing-library/react";
import { afterEach, beforeEach } from "vitest";
import { forgetKept } from "../hooks/useLive";
import { clearDrafts } from "../store/drafts";
import { clearLayouts } from "../store/editor";
import { clearEdits } from "../store/edits";
import { useNavigation, type Page } from "../store/navigation";
import { hideShells } from "../store/shells";
import type { Account, ActivityEvent, Agent, Approval, Attachment, Branch, Branches, Change, Changes, CodexModel, Commit, Decision, Files, Found, GitStatus, Item, Limit, Made, MadeFile, MemoryEntry, Message, NoticeAccess, Project, Server, Settings, Shell, Sides, Staging, Team } from "../types";

// Each handler knows the arguments of its own command.
type Handler = (args: any) => unknown;

export const event = (id: number, createdAt: string): ActivityEvent => ({
  id,
  kind: "app.started",
  certainty: "confirmed",
  summary: `Event ${id}`,
  agentId: null,
  projectName: null,
  agentName: null,
  createdAt,
});

export const account = (id: string, extra: Partial<Account> = {}): Account => ({
  id,
  name: id,
  provider: "claude",
  configDir: `/accounts/${id}`,
  authStatus: "signed_out",
  email: null,
  plan: null,
  isDefault: false,
  projectCount: 0,
  agentCount: 0,
  checkedAt: null,
  limits: [],
  signIn: null,
  ...extra,
});

export const limit = (period: Limit["period"], used: number, resetsAt = "2099-01-01T10:00:00.000Z"): Limit => ({
  period,
  used,
  resetsAt,
  reportedAt: "2026-01-01T10:00:00.000Z",
});

export const project = (id: string, extra: Partial<Project> = {}): Project => ({
  id,
  name: id,
  path: `/code/${id}`,
  accountIds: [],
  agentCount: 0,
  activeAgentCount: 0,
  createdAt: "2026-01-01T10:00:00.000Z",
  ...extra,
});

export const agent = (id: string, extra: Partial<Agent> = {}): Agent => ({
  id,
  name: id,
  projectId: "Talk",
  projectName: "Talk",
  ownFolder: null,
  accountId: "Work",
  accountName: "Work",
  provider: "claude",
  executionMode: "shared",
  worktreePath: null,
  branch: null,
  model: null,
  effort: null,
  modelInUse: null,
  effortInUse: null,
  status: "idle",
  activity: null,
  task: null,
  startedAt: null,
  canResume: false,
  connected: false,
  choiceWaits: false,
  retrying: false,
  question: null,
  waitingSince: null,
  leadId: null,
  purpose: null,
  steps: [],
  writing: null,
  ...extra,
});

/** Something that listens at this port, started in VS Code unless told otherwise. */
export const server = (port: number, name: string, extra: Partial<Server> = {}): Server => ({
  id: `${port}:1`,
  ports: [port],
  isOpen: false,
  connections: 0,
  name,
  command: "npm run dev",
  program: null,
  pid: port + 40_000,
  processes: 1,
  place: { kind: "project", id: "Shop", name: "Shop" },
  folder: "~/code/shop",
  inner: null,
  origin: { kind: "app", name: "VS Code", isOver: false },
  startedAt: new Date(Date.now() - 5 * 60_000).toISOString(),
  cpu: 2,
  memory: 200 * 1024 ** 2,
  curve: [],
  opens: true,
  stop: "ask",
  ...extra,
});

/** From one to the other, of whom "You" is the person and "Lead" the agent of that id. */
export const message = (id: number, from: string, to: string, text: string, extra: Partial<Message> = {}): Message => ({
  id,
  kind: "note",
  sender: from === "You" ? "person" : "agent",
  senderId: from === "You" ? null : from,
  senderName: from === "You" ? null : from,
  recipient: to === "You" ? "person" : "agent",
  recipientId: to === "You" ? null : to,
  recipientName: to === "You" ? null : to,
  replyTo: null,
  text,
  options: [],
  isOpen: false,
  isDelivered: true,
  createdAt: new Date(Date.UTC(2026, 0, 1, 10, id)).toISOString(),
  ...extra,
});

export const attachment = (name: string, preview: string | null = null): Attachment => ({ id: name, name, size: 1200, preview });

export const change = (path: string, extra: Partial<Change> = {}): Change => ({
  path,
  oldPath: null,
  kind: "modified",
  added: 2,
  removed: 1,
  ...extra,
});

export const item = (path: string, kind: Item["kind"] = "modified"): Item => ({ path, oldPath: null, kind });

export const branch = (name: string, extra: Partial<Branch> = {}): Branch => ({
  name,
  remote: false,
  time: Date.now() / 1000 - 3 * 86_400,
  subject: `The latest in ${name}`,
  ahead: 0,
  behind: 0,
  elsewhere: null,
  ...extra,
});

export const changes = (...files: Change[]): Changes => {
  const sum = (key: "added" | "removed") => files.reduce((all, file) => all + (file[key] ?? 0), 0);
  return { state: "known", since: "task", leftOut: null, files, count: files.length, added: sum("added"), removed: sum("removed") };
};

/** The later in the list, the older it is. */
export const made = (...paths: string[]): Made => ({
  files: paths.map((path, index): MadeFile => ({ path, size: 1200, changed: 1000 - index, opens: !path.endsWith(".py") })),
  count: paths.length,
});

export const memory = (title: string, extra: Partial<MemoryEntry> = {}): MemoryEntry => ({
  id: title,
  layer: "global",
  projectId: null,
  projectName: null,
  agentId: null,
  agentName: null,
  category: "coding",
  title,
  content: `About ${title}`,
  said: null,
  origin: "inferred",
  confidence: 1,
  status: "active",
  seen: 1,
  learnedBy: null,
  createdAt: "2026-01-01T10:00:00.000Z",
  updatedAt: "2026-01-01T10:00:00.000Z",
  ...extra,
});

const initial = () => ({
  settings: { startPage: "agents", defaultExecutionMode: "shared", permissions: "destructive", island: "always", learn: true, learnAboutYou: true, learnAboutProjects: true, learnFromWork: true, helpers: true, helperModel: "sonnet", helperCodexModel: null, demandingHelperModel: null, teamBudget: 15, defaultModel: null, defaultEffort: null, defaultCodexModel: null, defaultCodexEffort: null, notifyNeedsYou: true, notifyDone: true, notifyFailed: true, keepActivityDays: 90, claudePath: null, codexPath: null } as Settings,
  events: [event(1, "2026-01-01T10:00:00.000Z")],
  accounts: [] as Account[],
  codexModels: [
    { id: "gpt-6.2-sol", name: "GPT-6.2 Sol", hint: "For hard work.", efforts: ["low", "high", "max", "ultra"] },
    { id: "gpt-5.5", name: "GPT-5.5", hint: "For everyday work.", efforts: ["low", "medium", "high"] },
  ] as CodexModel[],
  projects: [] as Project[],
  agents: [] as Agent[],
  servers: [] as Server[],
  team: { messages: [], files: {} } as Team,
  approvals: [] as Approval[],
  decisions: [] as Decision[],
  noticeAccess: "granted" as NoticeAccess,
  memory: [] as MemoryEntry[],
  git: { state: "repository", branch: "main", hasCommits: true, changedFiles: 2, ahead: 1, behind: 0 } as GitStatus,
  shells: [] as Shell[],
  changes: changes(),
  files: { paths: [], more: false } as Files,
  made: made(),
  /** What the files in the folder of a task without a project say, by their paths. */
  contents: {} as Record<string, string>,
  /** One file, whichever is asked for. */
  sides: { before: { kind: "text", text: "old" }, after: { kind: "text", text: "new" }, version: "1" } as Sides,
  staging: { isRepository: true, branch: "main", upstream: "origin/main", hasRemote: true, ahead: 0, behind: 0, staged: [], unstaged: [] } as Staging,
  branches: { current: "main", main: "main", branches: [branch("main")] } as Branches,
  /** What is on another branch, and what differs there. */
  branchFiles: { paths: [], more: false } as Files,
  branchChanges: [] as Change[],
  history: [] as Commit[],
  found: { files: [], count: 0, more: false } as Found,
  /** How many files the window says are not saved. */
  unsaved: 0,
  /** What the native folder picker and confirmation dialog answer. */
  picked: null as string | string[] | null,
  confirmed: true,
  /** Replaces the answer of single commands; one that throws makes the command fail. */
  overrides: {} as Record<string, Handler>,
  /** Every command that changes something, in order. */
  calls: [] as [string, unknown][],
});

export let backend = initial();

const READS: Record<string, Handler> = {
  get_settings: () => backend.settings,
  list_activity: () => backend.events,
  list_accounts: () => backend.accounts,
  list_codex_models: () => backend.codexModels,
  list_projects: () => backend.projects,
  list_agents: () => backend.agents,
  list_servers: () => backend.servers,
  get_team: () => backend.team,
  list_approvals: () => backend.approvals,
  list_decisions: () => backend.decisions,
  get_notice_access: () => backend.noticeAccess,
  get_project_git: () => backend.git,
  get_agent_git: () => backend.git,
  list_shells: () => backend.shells,
  list_changes: () => backend.changes,
  list_files: () => backend.files,
  read_file: () => backend.sides,
  list_made: ({ limit }) => ({ ...backend.made, files: backend.made.files.slice(0, limit) }),
  read_made: ({ path }) => new TextEncoder().encode(backend.contents[path] ?? "").buffer,
  get_staging: () => backend.staging,
  list_branches: () => backend.branches,
  list_branch_files: () => backend.branchFiles,
  compare_branch: () => backend.branchChanges,
  read_branch_file: () => backend.sides,
  list_file_history: () => backend.history,
  get_line_author: () => null,
  search_code: () => backend.found,
  note_unsaved: ({ count }) => void (backend.unsaved = count),
  list_memory: () => backend.memory.filter((entry) => entry.layer !== "session"),
  list_memory_sessions: ({ agentId }) => backend.memory.filter((it) => it.layer === "session" && it.agentId === agentId),
  search_memory: ({ text }) => backend.memory.filter((entry) => entry.title.includes(text)),
  preview_memory: () => "# Memory",
  get_environment: () => ({
    claude: { path: "/bin/claude", version: "2.1.0 (Claude Code)", problem: null },
    codex: { path: null, version: null, problem: "Not found" },
    git: { path: null, version: null, problem: "Not found" },
    dataDir: "/data", schemaVersion: 1, appVersion: "0.1.0",
  }),
  "plugin:dialog|open": () => backend.picked,
  "plugin:dialog|save": () => backend.picked,
  "plugin:dialog|message": ({ buttons }) => (backend.confirmed ? buttons.OkCancelCustom[0] : "Cancel"),
};

const WRITES: Record<string, Handler> = {
  save_file: ({ text, version }) => {
    if (version !== backend.sides.version) return null;
    backend.sides = { ...backend.sides, after: { kind: "text", text }, version: `${version}+` };
    return backend.sides.version;
  },
  make_file: ({ path, isFolder }) => {
    if (!isFolder) backend.files = { ...backend.files, paths: [...backend.files.paths, path] };
  },
  rename_file: ({ from, to }) => {
    backend.files = { ...backend.files, paths: backend.files.paths.map((path) => (path === from ? to : path)) };
  },
  trash_file: ({ path }) => {
    backend.files = { ...backend.files, paths: backend.files.paths.filter((it) => it !== path) };
  },
  stage_files: ({ paths, staged }) => {
    const { staged: inside, unstaged: outside } = backend.staging;
    const moved = (staged ? outside : inside).filter((it) => paths.includes(it.path));
    const stay = (items: Item[]) => items.filter((it) => !moved.includes(it));
    backend.staging = staged
      ? { ...backend.staging, staged: [...inside, ...moved], unstaged: stay(outside) }
      : { ...backend.staging, staged: stay(inside), unstaged: [...outside, ...moved] };
  },
  write_commit_message: () => "Say it in one line",
  commit_changes: ({ message }) => {
    const { staged, unstaged, ahead } = backend.staging;
    const files = (staged.length > 0 ? staged : unstaged).length;
    backend.staging = { ...backend.staging, ahead: ahead + 1, staged: [], unstaged: staged.length > 0 ? unstaged : [] };
    return { id: "c0ffee", subject: message.split("\n")[0], files, notPushed: null };
  },
  push_commits: () => void (backend.staging = { ...backend.staging, ahead: 0 }),
  undo_commit: () => "Say it in one line",
  replace_code: ({ paths }) => ({ files: paths.length, count: paths.length, skipped: [] }),
  update_settings: ({ patch }) => {
    backend.settings = { ...backend.settings, ...patch };
    void emit("settings:changed");
    return backend.settings;
  },
  add_account: ({ name, provider }) => {
    const added = account(name, { provider });
    backend.accounts = [...backend.accounts, added];
    void emit("accounts:changed");
    return added;
  },
  create_agent: ({ draft }) => {
    const alone = { projectId: "own", projectName: null, ownFolder: `~/Crewisle/${draft.name}` };
    const added = agent("new", { ...draft, ...(draft.projectId ? {} : alone) });
    backend.agents = [...backend.agents, added];
    void emit("agents:changed");
    return added;
  },
  attach_files: ({ paths }) => paths.map((path: string) => attachment(path.split("/").at(-1)!)),
  attach_pasted: ({ name }) => attachment(name, "data:image/png;base64,AA=="),
  add_project: ({ path }) => {
    const added = project("added", { path });
    backend.projects = [...backend.projects, added];
    void emit("projects:changed");
    return added;
  },
};

export function useBackend() {
  beforeEach(() => {
    useNavigation.getState().open("agents");
    clearDrafts();
    hideShells();
    clearEdits();
    clearLayouts();
    forgetKept();
    localStorage.clear();
    backend = initial();
    mockWindows("main");
    mockIPC(
      (command, args) => {
        const read = READS[command];
        if (!read) backend.calls.push([command, args]);
        return (backend.overrides[command] ?? read ?? WRITES[command])?.(args);
      },
      { shouldMockEvents: true },
    );
  });

  afterEach(async () => {
    cleanup();
    await new Promise((resolve) => setTimeout(resolve)); // Listeners unsubscribe asynchronously.
    clearMocks();
  });
}

/** What Tauri tells the window when files are dragged over it. */
export const drag = (step: "enter" | "leave" | "drop", ...paths: string[]) =>
  act(() => emit(`tauri://drag-${step}`, { paths, position: { x: 0, y: 0 } }));

export const startOn = (page: Page) => useNavigation.getState().open(page);
