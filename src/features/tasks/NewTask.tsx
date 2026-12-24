import { useCallback, useState, type ReactNode } from "react";
import { Button, Choice, FIELD } from "../../components/Controls";
import { Sky } from "../../components/Island";
import { Notice } from "../../components/Notice";
import { Back, Empty, Top } from "../../components/Page";
import { ProviderMark, PROVIDERS } from "../../components/ProviderMark";
import { useLive } from "../../hooks/useLive";
import { getProjectGit, getSettings, listAccounts, listProjects } from "../../services/backend";
import { NEW_TASK, useDraft } from "../../store/drafts";
import { useNavigation } from "../../store/navigation";
import type { Account, Agent, AgentDraft, Effort, ExecutionMode, GitStatus, Provider } from "../../types";
import { LimitRing, LimitText } from "../accounts/Limits";
import { useAttachments } from "../attachments/useAttachments";
import { EffortChoice, ModelChoice } from "../agents/ModelChoice";
import { EFFORT_HINTS, useModels } from "../agents/models";
import { Composer } from "./Composer";

interface Props {
  agents: Agent[];
  /** The project it is begun from. */
  from?: string;
  busy: boolean;
  /** Why the last try failed. */
  problem?: ReactNode;
  onSubmit: (draft: AgentDraft, task: string, files: string[]) => Promise<unknown>;
}

/** A task for a new agent: what it should do, and who does it where. */
export function NewTask({ agents, from, busy, problem, onSubmit }: Props) {
  const projects = useLive(listProjects, "projects:changed").data;
  const accounts = useLive(listAccounts, "accounts:changed").data;
  const settings = useLive(getSettings).data;
  const { open, openProject } = useNavigation();
  const [task, setTask] = useDraft(NEW_TASK);
  const [name, setName] = useState("");
  const [projectId, setProjectId] = useState(from);
  const [accountId, setAccountId] = useState<string>();
  const [mode, setMode] = useState<ExecutionMode>();
  const [chosenModel, setModel] = useState<string | null>();
  const [chosenEffort, setEffort] = useState<Effort | null>();
  const attachments = useAttachments();

  const project = projects?.find((it) => it.id === projectId) ?? projects?.[0];
  const loadGit = useCallback(
    async () => (project ? { projectId: project.id, status: await getProjectGit(project.id) } : undefined),
    [project?.id],
  );
  const { data: loaded, error: gitError } = useLive(loadGit);
  // Until this project's own status is known, neither place to work can be offered.
  const git = loaded?.projectId === project?.id ? loaded?.status : undefined;
  const usable = accounts?.filter((account) => project?.accountIds.includes(account.id)) ?? [];
  const account = usable.find((it) => it.id === accountId) ?? usable.find((it) => it.isDefault) ?? usable[0];
  const provider = account?.provider ?? "claude";
  const models = useModels(provider, account?.id);

  const back = from ? (
    <Back to={projects?.find((it) => it.id === from)?.name ?? "Project"} onClick={() => openProject(from)} />
  ) : (
    <Back to="Agents" onClick={() => open("agents")} />
  );
  if (!projects || !accounts || !settings) return <Top>{back}</Top>;
  if (!project || !account) {
    return (
      <>
        <Top>{back}</Top>
        <div className="mx-auto max-w-[860px] px-10 pt-5">
          {project ? (
            <Empty title={`No account works in ${project.name} yet`}>
              Choose which accounts agents can use there. You can change it at any time.
            </Empty>
          ) : (
            <Empty title="Add a project first">A project is a folder you work in. Agents only work in projects.</Empty>
          )}
          <div className="mt-2 flex px-1.5">
            <Button primary onClick={() => (project ? openProject(project.id) : open("projects"))}>
              {project ? `Open ${project.name}` : "Open Projects"}
            </Button>
          </div>
        </div>
      </>
    );
  }

  const canIsolate = git?.state === "repository" && git.hasCommits;
  const here = agents.filter((agent) => agent.projectId === project.id);
  const neighbors = here.filter((agent) => agent.executionMode === "shared" && agent.connected);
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
  const useAccount = (id: string) => {
    setAccountId(id);
    // The other tool has other models.
    if (usable.find((it) => it.id === id)?.provider === provider) return;
    setModel(undefined);
    setEffort(undefined);
  };
  const cannotStart = busy || !git;
  const start = (task: string) => {
    const draft = {
      name: name.trim() || suggested,
      projectId: project.id,
      accountId: account.id,
      executionMode,
      model,
      effort,
    };
    void attachments.send((files) => onSubmit(draft, task, files));
  };

  return (
    <div className="relative flex h-full flex-col">
      <Sky />
      <Top>{back}</Top>
      <div className="relative min-h-0 flex-1 overflow-y-auto">
        <div className="mx-auto max-w-[860px] px-10 pt-6 pb-8">
          <h1 className="mb-6 flex items-center gap-3 px-1.5 font-round text-[26px] font-semibold tracking-tight">
            New task in
            {projects.length > 1 ? (
              <Choice
                label="Project"
                value={project.id}
                options={projects.map(({ id, name }) => [id, name])}
                onChange={setProjectId}
              />
            ) : (
              ` ${project.name}`
            )}
          </h1>
          {problem}
          {gitError && <Notice>{gitError}</Notice>}
          <dl className="divide-y divide-line border-y border-line">
            <Detail label={<label htmlFor="agent-name">Name</label>}>
              <input
                id="agent-name"
                maxLength={80}
                placeholder={suggested}
                value={name}
                onChange={(event) => setName(event.target.value)}
                className={`${FIELD} -my-1.5 w-72 placeholder:text-ink/70`}
              />
              {!name && task.trim() && <span className="ml-3 text-faint">Taken from the task</span>}
            </Detail>
            <Detail label="Account">
              {account.limits.length > 0 ? (
                <LimitText limits={account.limits} />
              ) : (
                "Its limits show here once an agent has got an answer."
              )}
            </Detail>
            <Detail label="Model">
              {models.hint(model) ?? "What the account uses by default. You can change it later."}
            </Detail>
            <Detail label="Effort">
              {effort ? EFFORT_HINTS[effort] : "How hard it thinks. More uses up the limits faster."}
            </Detail>
            <Detail label="Works in">
              {git ? explain(executionMode, git) : "Checking the folder…"}
              {executionMode === "shared" && neighbors.length > 0 && (
                <span className="block text-waiting">
                  {neighbors.length === 1 ? `${neighbors[0]?.name} is` : `${neighbors.length} other agents are`} working
                  in this folder too. Changes made at the same time can conflict.
                </span>
              )}
            </Detail>
          </dl>
          <button
            type="button"
            disabled={cannotStart || attachments.files.length > 0 || !!task.trim()}
            onClick={() => start("")}
            className="mt-3.5 px-1.5 text-muted hover:text-ink disabled:invisible"
          >
            Or start without a task, and write in its terminal
          </button>
        </div>
      </div>
      <div className="relative mx-auto w-full max-w-[860px] shrink-0 px-10 pt-3 pb-8">
        <Composer
          autoFocus
          label="New task"
          placeholder={`What should be done in ${project.name}?`}
          text={task}
          onText={setTask}
          attachments={attachments}
          action="Start agent"
          disabled={cannotStart}
          onSend={() => start(task.trim())}
        >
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
          <Choice
            label="Works in"
            value={executionMode}
            disabled={!canIsolate}
            options={[
              ["shared", "In the project folder"],
              ["worktree", "In a separate worktree"],
            ]}
            onChange={setMode}
          />
        </Composer>
      </div>
    </div>
  );
}

const Detail = ({ label, children }: { label: ReactNode; children: ReactNode }) => (
  <div className="grid min-h-11 grid-cols-[7rem_minmax(0,1fr)] items-center gap-4 px-1.5 py-2.5">
    <dt className="font-medium">{label}</dt>
    <dd className="text-muted">{children}</dd>
  </div>
);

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
