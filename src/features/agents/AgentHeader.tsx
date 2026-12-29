import { confirm } from "@tauri-apps/plugin-dialog";
import { FolderPlus } from "lucide-react";
import { useState } from "react";
import { Button, Menu, NameField } from "../../components/Controls";
import { ProviderMark } from "../../components/ProviderMark";
import { errorMessage, makeProject, removeAgent, renameAgent, restartAgent, showMade, startAgent, stopAgent } from "../../services/backend";
import { setDraft } from "../../store/drafts";
import { forgetEdits, useUnsaved } from "../../store/edits";
import { forgetShells } from "../../store/shells";
import type { Agent, Limit } from "../../types";
import { LimitRing, LimitText } from "../accounts/Limits";
import { nameOf } from "../team/members";
import { STATUS_TONES, StatusText, WaitingText } from "./AgentStatus";
import { runsOn } from "./models";

interface Props {
  agent: Agent;
  /** Those that it brought in. */
  helpers: Agent[];
  limits: Limit[];
  run: (action: () => Promise<unknown>) => Promise<boolean>;
  busy: boolean;
  /** Called when the agent is gone. */
  onClose: () => void;
}

const byWaiting = (a: Agent, b: Agent) => a.waitingSince!.localeCompare(b.waitingSince!);

/** Who is in the way of the work, if anyone, and otherwise how the agent itself is. */
function State({ agent, helpers }: { agent: Agent; helpers: Agent[] }) {
  const [first] = [agent, ...helpers].filter((it) => it.waitingSince).sort(byWaiting);
  if (!first || helpers.length === 0) {
    return (
      <span className={`shrink-0 ${STATUS_TONES[agent.status]}`}>
        <StatusText agent={agent} />
      </span>
    );
  }
  return (
    <span className="shrink-0 text-waiting">
      <WaitingText agent={first} name={nameOf(first)} />
    </span>
  );
}

/** Who an agent is, how it is, and what can be done with it. */
export function AgentHeader({ agent, helpers, limits, run, busy, onClose }: Props) {
  const [renaming, setRenaming] = useState(false);
  const unsaved = useUnsaved(agent.id).length > 0;
  const inUse = runsOn(agent);
  const leads = helpers.length > 0;

  const remove = async () => {
    const lost = unsaved ? " What you changed in its code and did not save is lost." : "";
    const team = leads ? " The agents it brought in go with it." : "";
    const confirmed = await confirm(
      agent.worktreePath
        ? `Its history goes too.${team} Its worktree is deleted if everything in it is committed, along with files Git ignores there. The branch ${agent.branch} stays.${lost}`
        : agent.ownFolder
          ? `Its history goes too.${team} What it made stays in ${agent.ownFolder}.${lost}`
          : `Its history goes too.${team} The project's files are not touched.${lost}`,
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
      forgetShells(agent.id);
      forgetEdits(agent.id);
      onClose();
    });
  };

  return (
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
          <State agent={agent} helpers={helpers} />
        </div>
        {agent.task && <p className="truncate text-muted">{agent.task}</p>}
      </div>
      <div className="max-w-[45%] min-w-0 text-right text-faint">
        <p className="truncate leading-7">
          {agent.projectName ?? "No project"}
          {agent.branch && <span className="select-text">, on {agent.branch}</span>}
          {inUse && !leads && `, ${inUse}`}
        </p>
        {leads ? (
          <p>{helpers.length === 1 ? "1 agent brought in for it" : `${helpers.length} agents brought in for it`}</p>
        ) : agent.ownFolder ? (
          <button
            type="button"
            title="Show its folder in the Finder"
            onClick={() => void run(() => showMade(agent.id))}
            className="max-w-full truncate hover:text-ink"
          >
            {agent.ownFolder}
          </button>
        ) : (
          <p className="flex items-center justify-end gap-1.5 truncate">
            <LimitRing limits={limits} />
            <span>
              {agent.accountName} <LimitText limits={limits} />
            </span>
          </p>
        )}
      </div>
      <div className="flex shrink-0 items-center gap-1.5">
        {agent.ownFolder && (
          <Button
            title="Its folder becomes a project, in which other agents can work too"
            disabled={busy}
            onClick={() => run(() => makeProject(agent.projectId))}
          >
            <FolderPlus size={15} aria-hidden />
            Make it a project
          </Button>
        )}
        {agent.connected ? (
          <Button disabled={busy} onClick={() => run(() => stopAgent(agent.id))}>
            {leads ? "Stop all" : "Stop"}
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
            ...(agent.connected ? [{ label: "Restart", onSelect: () => void run(() => restartAgent(agent.id)) }] : []),
            { label: "Remove…", destructive: true, onSelect: () => void remove() },
          ]}
        />
      </div>
    </header>
  );
}
