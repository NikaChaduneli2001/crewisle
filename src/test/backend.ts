// Stands in for the Rust side, whose own tests cover what it really stores and rejects.

import { emit } from "@tauri-apps/api/event";
import { clearMocks, mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import { act, cleanup } from "@testing-library/react";
import { afterEach, beforeEach } from "vitest";
import { forgetKept } from "../hooks/useLive";
import { clearDrafts } from "../store/drafts";
import { clearEdits } from "../store/edits";
import { useNavigation, type Page } from "../store/navigation";
import { hideShells } from "../store/shells";
import type { Account, ActivityEvent, Agent, Approval, Attachment, Change, Changes, CodexModel, Decision, Files, GitStatus, Limit, MemoryEntry, NoticeAccess, Project, Settings, Sides } from "../types";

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

export const changes = (...files: Change[]): Changes => {
  const sum = (key: "added" | "removed") => files.reduce((all, file) => all + (file[key] ?? 0), 0);
  return { state: "known", since: "task", files, count: files.length, added: sum("added"), removed: sum("removed") };
};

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
  settings: { startPage: "agents", defaultExecutionMode: "shared", permissions: "destructive", island: "always", learn: true, learnAboutYou: true, learnAboutProjects: true, learnFromWork: true, defaultModel: null, defaultEffort: null, defaultCodexModel: null, defaultCodexEffort: null, notifyNeedsYou: true, notifyDone: true, notifyFailed: true, keepActivityDays: 90, claudePath: null, codexPath: null } as Settings,
  events: [event(1, "2026-01-01T10:00:00.000Z")],
  accounts: [] as Account[],
  codexModels: [
    { id: "gpt-6.2-sol", name: "GPT-6.2 Sol", hint: "For hard work.", efforts: ["low", "high", "max", "ultra"] },
    { id: "gpt-5.5", name: "GPT-5.5", hint: "For everyday work.", efforts: ["low", "medium", "high"] },
  ] as CodexModel[],
  projects: [] as Project[],
  agents: [] as Agent[],
  approvals: [] as Approval[],
  decisions: [] as Decision[],
  noticeAccess: "granted" as NoticeAccess,
  memory: [] as MemoryEntry[],
  git: { state: "repository", branch: "main", hasCommits: true, changedFiles: 2, ahead: 1, behind: 0 } as GitStatus,
  changes: changes(),
  files: { paths: [], more: false } as Files,
  /** One file, whichever is asked for. */
  sides: { before: { kind: "text", text: "old" }, after: { kind: "text", text: "new" }, version: "1" } as Sides,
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
  list_approvals: () => backend.approvals,
  list_decisions: () => backend.decisions,
  get_notice_access: () => backend.noticeAccess,
  get_project_git: () => backend.git,
  get_agent_git: () => backend.git,
  list_changes: () => backend.changes,
  list_files: () => backend.files,
  read_file: () => backend.sides,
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
    const added = agent("new", draft);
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
