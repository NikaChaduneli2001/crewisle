import { FolderClosed, Pencil } from "lucide-react";
import { useCallback, useEffect, useState, type ReactNode } from "react";
import { Choice, NameField } from "../../components/Controls";
import { Notice } from "../../components/Notice";
import { ProviderMark, PROVIDERS } from "../../components/ProviderMark";
import { useLive } from "../../hooks/useLive";
import { getProjectGit, getSettings, listAccounts, listProjects } from "../../services/backend";
import { NEW_TASK, useDraft } from "../../store/drafts";
import { useNavigation } from "../../store/navigation";
import type { Account, Agent, AgentDraft, Effort, ExecutionMode, GitStatus, Permissions, Provider } from "../../types";
import { LimitRing, LimitText } from "../accounts/Limits";
import { useAttachments } from "../attachments/useAttachments";
import { EffortChoice, ModelChoice } from "../agents/ModelChoice";
import { useModels } from "../agents/models";
import { Composer } from "./Composer";

/** Where the last task was done, by the project's id. Empty is without a project. */
const LAST_PROJECT = "crewisle.lastProject";
const NO_PROJECT = "";

interface Props {
  agents: Agent[];
  /** Asks to write a task now, for a project if it was begun from one. */
  summons?: { projectId?: string };
  busy: boolean;
  /** Why the last try failed. */
  problem?: ReactNode;
  onSubmit: (draft: AgentDraft, task: string, files: string[]) => Promise<unknown>;
}

/** A task for a new agent: what it should do, and who does it where. */
export function NewTask({ agents, summons, busy, problem, onSubmit }: Props) {
  const projects = useLive(listProjects, "projects:changed").data;
  const accounts = useLive(listAccounts, "accounts:changed").data;
  const settings = useLive(getSettings, "settings:changed").data;
  const openProject = useNavigation((navigation) => navigation.openProject);
  const [task, setTask] = useDraft(NEW_TASK);
  const [name, setName] = useState("");
  const [naming, setNaming] = useState(false);
  const [projectId, setProjectId] = useState(() => localStorage.getItem(LAST_PROJECT) ?? NO_PROJECT);
  const [accountId, setAccountId] = useState<string>();
  const [mode, setMode] = useState<ExecutionMode>();
  const [chosenModel, setModel] = useState<string | null>();
  const [chosenEffort, setEffort] = useState<Effort | null>();
  const attachments = useAttachments();

  useEffect(() => {
    if (summons?.projectId) setProjectId(summons.projectId);
  }, [summons]);

  const project = projects?.find((it) => it.id === projectId);
  const loadGit = useCallback(
    async () => (project ? { projectId: project.id, status: await getProjectGit(project.id) } : undefined),
    [project?.id],
  );
  const { data: loaded, error: gitError } = useLive(loadGit);
  // Until this project's own status is known, neither place to work can be offered.
  const git = loaded?.projectId === project?.id ? loaded?.status : undefined;
  const usable = accounts?.filter((account) => !project || project.accountIds.includes(account.id)) ?? [];
  const account = usable.find((it) => it.id === accountId) ?? usable.find((it) => it.isDefault) ?? usable[0];
  const provider = account?.provider ?? "claude";
  const models = useModels(provider, account?.id);
  if (!projects || !settings || !accounts?.length) return null;

  const canIsolate = git?.state === "repository" && git.hasCommits;
  const here = agents.filter((agent) => (project ? agent.projectId === project.id : agent.ownFolder));
  const neighbors = project ? here.filter((agent) => agent.executionMode === "shared" && agent.connected) : [];
  const [defaultModel, defaultEffort] =
    provider === "codex"
      ? [settings.defaultCodexModel, settings.defaultCodexEffort]
      : [settings.defaultModel, settings.defaultEffort];
  const model = chosenModel === undefined ? defaultModel : chosenModel;
  const effort = chosenEffort === undefined ? defaultEffort : chosenEffort;
  const executionMode = canIsolate ? (mode ?? settings.defaultExecutionMode) : "shared";
  const suggested = suggestName(
    task,
    provider,
    here.map((agent) => agent.name),
  );
  const called = name || suggested;
  const useProject = (id: string) => {
    setProjectId(id);
    localStorage.setItem(LAST_PROJECT, id);
  };
  const useAccount = (id: string) => {
    setAccountId(id);
    // The other tool has other models.
    if (usable.find((it) => it.id === id)?.provider === provider) return;
    setModel(undefined);
    setEffort(undefined);
  };
  const cannotStart = busy || !account || (!!project && !git);
  const start = (task: string) => {
    if (!account) return;
    const draft = {
      name: called,
      projectId: project?.id ?? null,
      accountId: account.id,
      executionMode,
      model,
      effort,
    };
    void attachments.send((files) => onSubmit(draft, task, files));
  };

  const place = project ? (git ? explain(executionMode, git) : "Checking the folder…") : explainOwn(settings.permissions);
  const below = (
    <div className="flex items-start justify-between gap-8 px-[30px] pt-3 text-faint">
      {project && !account ? (
        <p className="text-waiting">
          No account works in {project.name} yet.{" "}
          <button type="button" onClick={() => openProject(project.id)} className="text-ink underline underline-offset-3">
            Choose its accounts
          </button>
        </p>
      ) : (
        <p>
          {place}
          {executionMode === "shared" && neighbors.length > 0 && (
            <span className="block text-waiting">
              {neighbors.length === 1 ? `${neighbors[0]?.name} is` : `${neighbors.length} other agents are`} working in
              this folder too. Changes made at the same time can conflict.
            </span>
          )}
          {!!account?.limits.length && (
            <span className="block">
              Used in {account.name}: <LimitText limits={account.limits} />
            </span>
          )}
        </p>
      )}
      {naming ? (
        <NameField
          label="Agent name"
          initial={called}
          onCancel={() => setNaming(false)}
          onSubmit={(name) => {
            setNaming(false);
            setName(name);
          }}
        />
      ) : task.trim() ? (
        <button
          type="button"
          title="What the agent is called. Click to change it"
          onClick={() => setNaming(true)}
          className="flex max-w-64 shrink-0 items-center gap-1.5 hover:text-ink"
        >
          <span className="truncate">{called}</span>
          <Pencil size={11} aria-hidden className="shrink-0" />
        </button>
      ) : (
        <button
          type="button"
          disabled={cannotStart || attachments.files.length > 0}
          onClick={() => start("")}
          className="shrink-0 hover:text-ink disabled:invisible"
        >
          Or start without a task, and write in its terminal
        </button>
      )}
    </div>
  );
  return (
    <div className="pb-7">
      {problem}
      {gitError && <Notice>{gitError}</Notice>}
      <Composer
        slim
        autoFocus
        summons={summons}
        label="New task"
        placeholder={project ? `What should be done in ${project.name}?` : "What should be done?"}
        text={task}
        onText={setTask}
        attachments={attachments}
        action="Start agent"
        disabled={cannotStart}
        onSend={() => start(task.trim())}
        more={
          account && (
            <>
              <Choice
                label="Account"
                value={account.id}
                options={usable.map((it) => [it.id, nameOf(it, usable)])}
                shown={account.name}
                before={<ProviderMark provider={provider} size={provider === "claude" ? 11 : 15} />}
                after={<LimitRing limits={account.limits} />}
                onChange={useAccount}
              />
              <ModelChoice key={provider} label="Model" models={models} value={model} onChange={setModel} />
              <EffortChoice alone label="Effort" models={models} model={model} value={effort} onChange={setEffort} />
              {canIsolate && (
                <Choice
                  label="Works in"
                  value={executionMode}
                  options={[
                    ["shared", "In the project folder"],
                    ["worktree", "In a separate worktree"],
                  ]}
                  shown={executionMode === "shared" ? "Folder" : "Worktree"}
                  onChange={setMode}
                />
              )}
            </>
          )
        }
        below={below}
      >
        <Choice
          strong
          label="Project"
          value={project?.id ?? NO_PROJECT}
          options={[[NO_PROJECT, "No project"], ...projects.map(({ id, name }) => [id, name] as const)]}
          before={<FolderClosed size={13} aria-hidden className="shrink-0" />}
          onChange={useProject}
        />
      </Composer>
    </div>
  );
}

const OWN = "Works in a new folder of its own";

function explainOwn(permissions: Permissions) {
  if (permissions === "destructive") return `${OWN}, and asks before it changes anything outside it.`;
  return permissions === "ask" ? `${OWN}, and asks before each change.` : `${OWN}.`;
}

/** With whose account it is, where there are both kinds. */
function nameOf({ name, provider }: Account, all: Account[]) {
  return all.some((other) => other.provider !== provider) ? `${name} (${PROVIDERS[provider].name})` : name;
}

/** The first words of the task, or without one the tool, that no other agent there is called. */
export function suggestName(task: string, provider: Provider, taken: string[]) {
  const words = task
    .trim()
    .split(/\s+/)
    .slice(0, 3)
    .join(" ")
    .slice(0, 32)
    .replace(/[\s.,:;!?]+$/, "");
  const base = words ? words.charAt(0).toUpperCase() + words.slice(1) : PROVIDERS[provider].name;
  let name = base;
  for (let count = 2; taken.includes(name); count++) name = `${base} ${count}`;
  return name;
}

export function explain(mode: ExecutionMode, git: GitStatus) {
  if (mode === "shared") {
    const base = "Changes appear in the project folder as they are made.";
    if (git.state === "repository" && !git.hasCommits) return `${base} A worktree needs at least one commit.`;
    if (git.state === "not_repository") return `${base} A worktree needs a Git repository.`;
    return base;
  }
  const base = "Gets its own folder and a new branch, starting from the last commit. You decide what to merge.";
  if (git.state !== "repository" || git.changedFiles === 0) return base;
  const files = git.changedFiles === 1 ? "1 changed file is" : `${git.changedFiles} changed files are`;
  return `${base} Your ${files} not committed, so the agent won't see them.`;
}
