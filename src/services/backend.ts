import { invoke, type Channel } from "@tauri-apps/api/core";
import type {
  Account,
  ActivityEvent,
  Agent,
  AgentDraft,
  Approval,
  Attachment,
  Author,
  Branches,
  Change,
  Changes,
  CodexModel,
  Commit,
  Committed,
  Decision,
  Effort,
  Environment,
  Files,
  Found,
  GitStatus,
  Made,
  MemoryDraft,
  MemoryEntry,
  NoticeAccess,
  Project,
  Provider,
  Query,
  Replaced,
  Server,
  Settings,
  Shell,
  Sides,
  Since,
  Staging,
  Team,
  Topic,
  Verdict,
} from "../types";

export const getSettings = () => invoke<Settings>("get_settings");
export const updateSettings = (patch: Partial<Settings>) => invoke<Settings>("update_settings", { patch });
export const getEnvironment = () => invoke<Environment>("get_environment");
export const listActivity = (limit: number, filter: { projectId?: string; agentId?: string; topic?: Topic } = {}) =>
  invoke<ActivityEvent[]>("list_activity", { limit, ...filter });
export const getNoticeAccess = () => invoke<NoticeAccess>("get_notice_access");
export const openNoticeSettings = () => invoke<void>("open_notice_settings");

export const listAccounts = () => invoke<Account[]>("list_accounts");
/** What a Codex account can choose from. Without an id, those of the first one. */
export const listCodexModels = (id?: string) => invoke<CodexModel[]>("list_codex_models", { id });
export const addAccount = (name: string, provider: Provider) => invoke<Account>("add_account", { name, provider });
export const renameAccount = (id: string, name: string) => invoke<void>("rename_account", { id, name });
export const setDefaultAccount = (id: string) => invoke<void>("set_default_account", { id });
export const checkAccount = (id: string) => invoke<Account>("check_account", { id });
export const signInAccount = (id: string) => invoke<void>("sign_in_account", { id });
export const cancelSignIn = (id: string) => invoke<void>("cancel_sign_in", { id });
export const getSignInLine = (id: string) => invoke<string>("get_sign_in_line", { id });
export const signOutAccount = (id: string) => invoke<void>("sign_out_account", { id });
export const removeAccount = (id: string) => invoke<void>("remove_account", { id });

export const listProjects = () => invoke<Project[]>("list_projects");
export const getProjectGit = (id: string) => invoke<GitStatus>("get_project_git", { id });
export const addProject = (path: string) => invoke<Project>("add_project", { path });
export const renameProject = (id: string, name: string) => invoke<void>("rename_project", { id, name });
export const setProjectAccounts = (id: string, accountIds: string[]) =>
  invoke<void>("set_project_accounts", { id, accountIds });
/** Turns the folder of a task without a project into a project, by its hidden one. */
export const makeProject = (id: string) => invoke<void>("make_project", { id });
export const removeProject = (id: string) => invoke<void>("remove_project", { id });

/** Everything that listens on a port of this Mac, whoever started it. */
export const listServers = () => invoke<Server[]>("list_servers");
/** Done once it has ended. */
export const stopServer = (id: string) => invoke<void>("stop_server", { id });

export const listAgents = () => invoke<Agent[]>("list_agents");
export const createAgent = (draft: AgentDraft) => invoke<Agent>("create_agent", { draft });
/** Resumes the last conversation, or begins a new one when `fresh`. */
export const startAgent = (id: string, fresh = false) => invoke<void>("start_agent", { id, fresh });
export const stopAgent = (id: string) => invoke<void>("stop_agent", { id });
export const restartAgent = (id: string) => invoke<void>("restart_agent", { id });
/** `files` are numbers of attachments. */
export const assignTask = (id: string, task: string, files: string[] = []) =>
  invoke<void>("assign_task", { id, task, files });
/** Takes copies, all or none. They wait until they are sent or released. */
export const attachFiles = (paths: string[]) => invoke<Attachment[]>("attach_files", { paths });
/** The same for something that is in no file. `data` is base64. */
export const attachPasted = (name: string, data: string) => invoke<Attachment>("attach_pasted", { name, data });
export const releaseFiles = (ids: string[]) => invoke<void>("release_files", { ids });
/** Puts files into the prompt of a running agent without sending it. */
export const typeFiles = (id: string, files: string[]) => invoke<void>("type_files", { id, files });
export const renameAgent = (id: string, name: string) => invoke<void>("rename_agent", { id, name });
/** Counts from the agent's next start. Null leaves it to the account. */
export const setAgentModel = (id: string, model: string | null) => invoke<void>("set_agent_model", { id, model });
export const setAgentEffort = (id: string, effort: Effort | null) => invoke<void>("set_agent_effort", { id, effort });
export const removeAgent = (id: string, keepFiles: boolean) => invoke<void>("remove_agent", { id, keepFiles });

/** A team goes by its lead. An agent without helpers has only its questions for the person there. */
export const getTeam = (leadId: string) => invoke<Team>("get_team", { id: leadId });
/** Tells all agents of a team that are running the same. */
export const tellTeam = (leadId: string, words: string, files: string[] = []) =>
  invoke<void>("tell_team", { id: leadId, words, files });
export const answerQuestion = (id: number, answer: string) => invoke<void>("answer_question", { id, answer });

export const listApprovals = () => invoke<Approval[]>("list_approvals");
export const listDecisions = (limit: number, filter: { projectId?: string; agentId?: string } = {}) =>
  invoke<Decision[]>("list_decisions", { limit, ...filter });
export const decideApproval = (id: string, approve: boolean) => invoke<void>("decide_approval", { id, approve });

/** Every note, without the sessions. */
export const listMemory = () => invoke<MemoryEntry[]>("list_memory");
export const listMemorySessions = (agentId: string) => invoke<MemoryEntry[]>("list_memory_sessions", { agentId });
export const searchMemory = (text: string) => invoke<MemoryEntry[]>("search_memory", { text });
export const addMemory = (draft: MemoryDraft) => invoke<void>("add_memory", { draft });
export const editMemory = (id: string, title: string, content: string) =>
  invoke<void>("edit_memory", { id, title, content });
export const judgeMemory = (id: string, verdict: Verdict) => invoke<void>("judge_memory", { id, verdict });
export const deleteMemory = (id: string) => invoke<void>("delete_memory", { id });
/** Forgets an agent's memory, a project's with its agents, or without either what is known about you. */
export const forgetMemory = (scope: { projectId?: string; agentId?: string }) => invoke<void>("forget_memory", scope);
/** What the agent would be told if it began a new conversation now. */
export const previewMemory = (projectId: string, agentId: string) =>
  invoke<string | null>("preview_memory", { projectId, agentId });
export const exportMemory = (path: string) => invoke<void>("export_memory", { path });
export const showMemoryFiles = () => invoke<void>("show_memory_files");

export const attachTerminal = (id: string, output: Channel<ArrayBuffer>) =>
  invoke<boolean>("attach_terminal", { id, output });
export const detachTerminal = (id: string, view: number) => invoke<void>("detach_terminal", { id, view });
export const writeTerminal = (id: string, keys: string) => invoke<void>("write_terminal", { id, keys });
export const resizeTerminal = (id: string, cols: number, rows: number) =>
  invoke<void>("resize_terminal", { id, cols, rows });

/** What an agent has changed in its folder. */
export const listChanges = (id: string, since: Since) => invoke<Changes>("list_changes", { id, since });
/** All files in an agent's folder, without those that Git ignores. */
export const listFiles = (id: string) => invoke<Files>("list_files", { id });
export const readFile = (id: string, since: Since, path: string, oldPath: string | null = null) =>
  invoke<Sides>("read_file", { id, since, path, oldPath });
/**
 * Saves a file, and tells which state of it that is. `version` is the one that was seen, or null if
 * the file was gone. If it is another by now, nothing is written and the answer is null.
 */
export const saveFile = (id: string, path: string, text: string, version: string | null) =>
  invoke<string | null>("save_file", { id, path, text, version });
/** How many files have changes that are not saved, for quitting to ask about. */
export const noteUnsaved = (count: number) => invoke<void>("note_unsaved", { count });
export const getAgentGit = (id: string) => invoke<GitStatus>("get_agent_git", { id });

// For the editor over the whole window.
export const listBranches = (id: string) => invoke<Branches>("list_branches", { id });
/** What is in the folder on another branch, or was at a commit. Nothing is checked out for it. */
export const listBranchFiles = (id: string, revision: string) => invoke<Files>("list_branch_files", { id, revision });
/** What makes the folder as it is now differ from there. */
export const compareBranch = (id: string, revision: string) => invoke<Change[]>("compare_branch", { id, revision });
/** A file as it is there, and as it is in the folder. */
export const readBranchFile = (id: string, revision: string, path: string) =>
  invoke<Sides>("read_branch_file", { id, revision, path });
/** Refused while an agent works in the folder. `make` makes a new one from what is checked out. */
export const switchBranch = (id: string, name: string, make: boolean) => invoke<void>("switch_branch", { id, name, make });
export const listFileHistory = (id: string, path: string) => invoke<Commit[]>("list_file_history", { id, path });
/** `text` is what the file says in the window, where that is not saved. */
export const getLineAuthor = (id: string, path: string, line: number, text?: string) =>
  invoke<Author | null>("get_line_author", { id, path, line, text });
export const searchCode = (id: string, query: Query) => invoke<Found>("search_code", { id, query });
export const replaceCode = (id: string, query: Query, replacement: string, paths: string[]) =>
  invoke<Replaced>("replace_code", { id, query, with: replacement, paths });
export const makeFile = (id: string, path: string, isFolder: boolean) => invoke<void>("make_file", { id, path, isFolder });
export const renameFile = (id: string, from: string, to: string) => invoke<void>("rename_file", { id, from, to });
export const trashFile = (id: string, path: string) => invoke<void>("trash_file", { id, path });
export const getStaging = (id: string) => invoke<Staging>("get_staging", { id });
export const stageFiles = (id: string, paths: string[], staged: boolean) => invoke<void>("stage_files", { id, paths, staged });
/** A small model of the agent's account writes it. Nothing is committed. */
export const writeCommitMessage = (id: string) => invoke<string>("write_commit_message", { id });
/** Commits what is staged, or everything if nothing is. */
export const commitChanges = (id: string, message: string, andPush: boolean) =>
  invoke<Committed>("commit_changes", { id, message, andPush });
export const pushCommits = (id: string) => invoke<void>("push_commits", { id });
/** Takes back a commit that was just made, and returns its message. */
export const undoCommit = (id: string, commit: string) => invoke<string>("undo_commit", { id, commit });

/** What is in the folder of a task without a project. */
export const listMade = (id: string, limit?: number) => invoke<Made>("list_made", { id, limit });
export const readMade = (id: string, path: string) => invoke<ArrayBuffer>("read_made", { id, path });
/** Opens a document in its own app, and shows anything else in the Finder. */
export const openMade = (id: string, path: string) => invoke<void>("open_made", { id, path });
/** Shows the whole folder in the Finder. */
export const showMade = (id: string) => invoke<void>("show_made", { id });
/** Copies a file to another place. */
export const exportMade = (id: string, path: string, to: string) => invoke<void>("export_made", { id, path, to });
/** Opens a web page or a new mail outside Crewisle. */
export const openLink = (url: string) => invoke<void>("open_link", { url });

/** The person's own shells in an agent's folder. */
export const listShells = (id: string) => invoke<Shell[]>("list_shells", { id });
/** Starts the shell if there is none of that number. */
export const openShell = (id: string, number: number, output: Channel<ArrayBuffer>) =>
  invoke<void>("open_shell", { id, number, output });
export const detachShell = (id: string, number: number, view: number) => invoke<void>("detach_shell", { id, number, view });
export const writeShell = (id: string, number: number, keys: string) => invoke<void>("write_shell", { id, number, keys });
export const resizeShell = (id: string, number: number, cols: number, rows: number) =>
  invoke<void>("resize_shell", { id, number, cols, rows });
export const closeShell = (id: string, number: number) => invoke<void>("close_shell", { id, number });

/** Commands reject with `{ code, message }`; anything else is a failure of the bridge itself. */
export function errorMessage(error: unknown): string {
  if (typeof error === "object" && error !== null && "message" in error) return String(error.message);
  return String(error);
}
