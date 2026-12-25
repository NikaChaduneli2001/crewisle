import { confirm } from "@tauri-apps/plugin-dialog";
import { useRef, useState } from "react";
import { Button, Menu, NameField } from "../../components/Controls";
import { Sky } from "../../components/Island";
import { Notice } from "../../components/Notice";
import { Back, Empty, Top } from "../../components/Page";
import { ProviderMark, PROVIDERS } from "../../components/ProviderMark";
import { useAction } from "../../hooks/useAction";
import { useLive } from "../../hooks/useLive";
import {
  assignTask,
  errorMessage,
  listAccounts,
  listApprovals,
  releaseFiles,
  removeAgent,
  renameAgent,
  restartAgent,
  setAgentEffort,
  setAgentModel,
  startAgent,
  stopAgent,
  typeFiles,
} from "../../services/backend";
import { setDraft, useDraft } from "../../store/drafts";
import { forgetEdits, useUnsaved } from "../../store/edits";
import { showShell } from "../../store/shells";
import type { Agent } from "../../types";
import { LimitRing, LimitText } from "../accounts/Limits";
import { RequestIsland } from "../approvals/Request";
import { holdPasted, useAttachments } from "../attachments/useAttachments";
import { Counts } from "../code/Counts";
import { useChanges } from "../code/useChanges";
import { Workspace, type Tab } from "../code/Workspace";
import { Composer } from "../tasks/Composer";
import { TerminalView } from "../terminal/TerminalView";
import { STATUS_TONES, StatusText } from "./AgentStatus";
import { EffortChoice, ModelChoice } from "./ModelChoice";
import { runsOn, useModels } from "./models";

export function AgentView({ agent, onClose }: { agent: Agent; onClose: () => void }) {
  const { run, error, busy } = useAction();
  const [renaming, setRenaming] = useState(false);
  const [noTerminal, setNoTerminal] = useState<string | null>();
  const accounts = useLive(listAccounts, "accounts:changed").data;
  const limits = accounts?.find((account) => account.id === agent.accountId)?.limits ?? [];
  const requests = (useLive(listApprovals, "approvals:changed").data ?? []).filter((it) => it.agentId === agent.id);
  const request = requests[0];
  const [task, setTask] = useDraft(agent.id);
  const attachments = useAttachments();
  const field = useRef<HTMLTextAreaElement>(null);
  const session = agent.startedAt;
  const inUse = runsOn(agent);
  const models = useModels(agent.provider, agent.accountId);
  const { tool } = PROVIDERS[agent.provider];
  const [tab, setTab] = useState<Tab>("conversation");
  const changes = useChanges(agent.id);
  // What was there before the first task is not the agent's doing.
  const done = changes.lacksStart ? undefined : changes.known;

  const unsaved = useUnsaved(agent.id).length > 0;

  const remove = async () => {
    const lost = unsaved ? " What you changed in its code and did not save is lost." : "";
    const confirmed = await confirm(
      agent.worktreePath
        ? `Its history goes too. Its worktree is deleted if everything in it is committed, along with files Git ignores there. The branch ${agent.branch} stays.${lost}`
        : `Its history goes too. The project's files are not touched.${lost}`,
      { title: `Remove ${agent.name}?`, kind: "warning", okLabel: "Remove" },
    );
    if (!confirmed) return;
    await run(async () => {
      try {
        await removeAgent(agent.id, false);
      } catch (cause) {
        if (!agent.worktreePath) throw cause;
        const keep = await confirm(
          `${errorMessage(cause)}\n\nYou can remove the agent and keep the folder:\n${agent.worktreePath}`,
          { title: "The worktree was not deleted", kind: "warning", okLabel: "Keep folder, remove agent" },
        );
        if (!keep) return;
        await removeAgent(agent.id, true);
      }
      setDraft(agent.id, "");
      showShell(agent.id, false);
      forgetEdits(agent.id);
      onClose();
    });
  };

  /** Puts files into the terminal's prompt, for the person to write on. */
  const type = (pasted: File[]) =>
    run(async () => {
      const files = (await holdPasted(pasted)).map((file) => file.id);
      try {
        await typeFiles(agent.id, files);
      } catch (cause) {
        void releaseFiles(files);
        throw cause;
      }
    });

  const send = () =>
    attachments.send(async (files) => {
      if (!(await run(() => assignTask(agent.id, task.trim(), files)))) return;
      attachments.clear();
      setTask("");
    });

  return (
    <div className="relative flex h-full flex-col">
      <Top>
        <Back to="Agents" onClick={onClose} />
      </Top>
      <div className="mx-auto flex min-h-0 w-full max-w-[1240px] flex-1 flex-col px-8 pt-2">
        <header className="mb-4 flex items-center gap-4">
          <ProviderMark provider={agent.provider} size={agent.provider === "claude" ? 23 : 30} />
          <div className="min-w-0 flex-1">
            <div className="flex items-baseline gap-3">
              {renaming ? (
                <NameField
                  label="Agent name"
                  initial={agent.name}
                  onCancel={() => setRenaming(false)}
                  onSubmit={(name) => {
                    setRenaming(false);
                    void run(() => renameAgent(agent.id, name));
                  }}
                />
              ) : (
                <h1 className="truncate font-round text-[20px]/7 font-semibold">{agent.name}</h1>
              )}
              <span className={`shrink-0 ${STATUS_TONES[agent.status]}`}>
                <StatusText agent={agent} />
              </span>
            </div>
            {agent.task && <p className="truncate text-muted">{agent.task}</p>}
          </div>
          <div className="max-w-[45%] min-w-0 text-right text-faint">
            <p className="truncate leading-7">
              {agent.projectName}
              {agent.branch && <span className="select-text">, on {agent.branch}</span>}
              {inUse && `, ${inUse}`}
            </p>
            <p className="flex items-center justify-end gap-1.5 truncate">
              <LimitRing limits={limits} />
              <span>
                {agent.accountName} <LimitText limits={limits} />
              </span>
            </p>
          </div>
          <div className="flex shrink-0 items-center gap-1.5">
            {agent.connected ? (
              <Button disabled={busy} onClick={() => run(() => stopAgent(agent.id))}>
                Stop
              </Button>
            ) : (
              <Button primary disabled={busy} onClick={() => run(() => startAgent(agent.id))}>
                {agent.canResume ? "Resume" : "Start"}
              </Button>
            )}
            <Menu
              label={`Actions for ${agent.name}`}
              items={[
                { label: "Rename", onSelect: () => setRenaming(true) },
                ...(agent.connected
                  ? [{ label: "Restart", onSelect: () => void run(() => restartAgent(agent.id)) }]
                  : [
                      { label: "Start a new conversation", onSelect: () => void run(() => startAgent(agent.id, true)) },
                    ]),
                { label: "Remove…", destructive: true, onSelect: () => void remove() },
              ]}
            />
          </div>
        </header>
        {error && <Notice>{error}</Notice>}
        {agent.choiceWaits && (
          <div className="mb-4 flex items-center justify-between gap-6 rounded-2xl bg-white/6 px-4 py-2.5">
            <p>
              {inUse ? `It runs on ${inUse} now.` : "It is already running."} What you chose counts from its next start.
              <span className="block text-muted">
                Restarting continues the same conversation.
                {agent.status === "running" && " It is working now, and restarting would interrupt that."}
              </span>
            </p>
            <Button disabled={busy} onClick={() => run(() => restartAgent(agent.id))}>
              Restart now
            </Button>
          </div>
        )}
        {agent.retrying && (
          <p className="mb-4 rounded-2xl bg-waiting/10 px-4 py-2.5">
            {agent.activity}
            <span className="block text-muted">
              It goes on in the same conversation. Type in the terminal to take over instead.
            </span>
          </p>
        )}
        <Workspace agent={agent} tab={tab} onTab={setTab} changes={changes}>
          {session && noTerminal !== session ? (
            <>
              {!agent.connected && (
                <p className="mb-2 text-muted">This session has ended. What it printed is still below.</p>
              )}
              <TerminalView
                key={session}
                agentId={agent.id}
                readOnly={!agent.connected}
                onMissing={() => setNoTerminal(session)}
                onPasteFiles={(files) => void type(files)}
                onWaiting={() => field.current?.focus()}
              />
            </>
          ) : (
            <div className="min-h-0 flex-1">
              <Empty title={session ? "This agent is not running" : "This agent has not started yet"}>
                {agent.canResume
                  ? "Resume opens its last conversation and waits for you. Nothing is run again by itself."
                  : `Start opens ${tool} in its terminal.`}
              </Empty>
            </div>
          )}
        </Workspace>
      </div>
      <Sky warm={!!agent.waitingSince} />
      {/* The island has room of its own for one line, and grows over the terminal while a task is
          written, so that the terminal does not change its size each time. A request does get the
          room it needs. */}
      <div className={`relative mx-auto w-full max-w-[984px] shrink-0 px-8 pt-5 pb-7 ${request ? "" : "h-28"}`}>
        {request ? (
          <RequestIsland key={request.id} approval={request} more={requests.length - 1} />
        ) : (
          <div className="absolute inset-x-8 bottom-7">
            <Composer
              slim
              autoFocus={!!task}
              field={field}
              label="New task"
              placeholder={`Give ${agent.name} ${agent.task ? "its next" : "a"} task`}
              text={task}
              onText={setTask}
              attachments={attachments}
              action="Send"
              disabled={busy}
              onSend={() => void send()}
            >
              {!!done?.count && tab === "conversation" && (
                <button
                  type="button"
                  title="Show what changed"
                  onClick={() => setTab("changes")}
                  className="flex h-[30px] shrink-0 items-center gap-2 rounded-full bg-white/7 px-3 whitespace-nowrap hover:bg-white/12"
                >
                  {done.count === 1 ? "1 file" : `${done.count} files`}
                  <Counts added={done.added} removed={done.removed} />
                </button>
              )}
              <ModelChoice
                label="Model"
                models={models}
                value={agent.model}
                disabled={busy}
                onChange={(model) => void run(() => setAgentModel(agent.id, model))}
              />
              <EffortChoice
                alone
                label="Effort"
                models={models}
                model={agent.model}
                value={agent.effort}
                disabled={busy}
                onChange={(effort) => void run(() => setAgentEffort(agent.id, effort))}
              />
            </Composer>
          </div>
        )}
      </div>
    </div>
  );
}
