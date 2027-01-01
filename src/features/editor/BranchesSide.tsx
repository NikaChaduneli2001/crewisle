import { confirm } from "@tauri-apps/plugin-dialog";
import { GitBranch, Plus, X } from "lucide-react";
import { useCallback, useMemo, useState } from "react";
import { NameField } from "../../components/Controls";
import { useAction } from "../../hooks/useAction";
import { useKept } from "../../hooks/useLive";
import { compareBranch, listBranchFiles, switchBranch } from "../../services/backend";
import { useUnsaved } from "../../store/edits";
import { activeTab, chooseBranch, openFile, useLayout, type Revision } from "../../store/editor";
import type { Agent, Branch, Branches } from "../../types";
import { howLong } from "./ago";
import { FileTree } from "./FileTree";
import { Heading, IconButton, INPUT, Problem } from "./parts";
import { Ring } from "./Ring";

/** With more of them, there is a field to find one. */
const MANY = 8;

interface Props {
  agentId: string;
  branches?: Branches;
  error?: string;
  agents: Agent[];
  /** Another one when files changed. */
  look: unknown;
  onSwitched: () => void;
}

const commits = (count: number) => `${count} commit${count === 1 ? "" : "s"}`;

function noteOf({ name, ahead, behind, remote, elsewhere }: Branch, { current, main }: Branches) {
  if (name === current) return "checked out here";
  if (elsewhere) return "checked out in another folder";
  const where = remote ? "only on the remote" : undefined;
  if (name === main) return where ?? "the main one";
  const by =
    ahead === null || behind === null
      ? undefined
      : ahead > 0
        ? `${commits(ahead)} ahead`
        : behind > 0
          ? `in ${main}, ${commits(behind)} behind`
          : `the same as ${main}`;
  return [by, where].filter(Boolean).join(", ") || undefined;
}

/** All branches. One that is chosen shows its files, and the folder stays as it is. */
export function BranchesSide({ agentId, branches, error, agents, look, onSwitched }: Props) {
  const { branch: chosen } = useLayout(agentId);
  const unsaved = useUnsaved(agentId);
  const { run, error: problem, busy } = useAction();
  const [wanted, setWanted] = useState("");
  const [isNaming, setNaming] = useState(false);
  const all = branches?.branches ?? [];
  const shown = all.filter(({ name }) => name.toLowerCase().includes(wanted.trim().toLowerCase()));

  const change = async (name: string, make: boolean) => {
    if (!make && unsaved.length > 0) {
      const isSure = await confirm("They stay open here, and are not saved in either branch.", {
        title: `Switch to ${name} with files that are not saved?`,
        kind: "warning",
        okLabel: "Switch",
      });
      if (!isSure) return;
    }
    await run(async () => {
      await switchBranch(agentId, name, make);
      chooseBranch(agentId);
      onSwitched();
    });
  };
  return (
    <>
      <Heading title="Branches">
        <IconButton icon={Plus} label="New branch" onClick={() => setNaming(true)} />
      </Heading>
      <Problem>{problem ?? error}</Problem>
      {isNaming && (
        <div className="shrink-0 px-3 pb-2 [&_input]:w-full [&_input]:rounded-lg">
          <NameField
            label="Name of the new branch"
            placeholder={branches?.current ? `From ${branches.current}` : "Its name"}
            onSubmit={(name) => {
              setNaming(false);
              void change(name, true);
            }}
            onCancel={() => setNaming(false)}
          />
        </div>
      )}
      {all.length > MANY && (
        <div className="shrink-0 px-3 pb-2">
          <input
            aria-label="Find a branch"
            placeholder="Find a branch"
            value={wanted}
            spellCheck={false}
            onChange={(event) => setWanted(event.target.value)}
            className={INPUT}
          />
        </div>
      )}
      <div role="group" aria-label="Branches" className={`min-h-0 overflow-y-auto px-2 pb-2 ${chosen ? "max-h-[45%] shrink-0" : "flex-1"}`}>
        {branches && all.length === 0 && <p className="px-2 text-faint">There is no branch here yet.</p>}
        {shown.map((branch) => {
          const { name, time } = branch;
          const isCurrent = name === branches!.current;
          const worker = agents.find((agent) => agent.worktreePath && agent.branch === name);
          const waits = worker?.waitingSince;
          return (
            <button
              key={name}
              type="button"
              aria-pressed={name === chosen?.id}
              title={branch.subject}
              onClick={() => chooseBranch(agentId, isCurrent ? undefined : { id: name, label: name, kind: "branch", time })}
              className="flex w-full items-center gap-2.5 rounded-lg px-2.5 py-[6px] text-left hover:bg-white/5 aria-pressed:bg-white/10"
            >
              {worker ? (
                <Ring agent={worker} size={22} />
              ) : (
                <GitBranch size={15} aria-hidden className={`mx-[3.5px] shrink-0 ${isCurrent ? "text-accent" : "text-faint"}`} />
              )}
              <span className="min-w-0 flex-1">
                <span className="flex items-baseline gap-2">
                  <b className="min-w-0 flex-1 truncate font-medium">{name}</b>
                  <span className="shrink-0 text-[11.5px] text-faint">{howLong(time)}</span>
                </span>
                <span className={`block truncate text-[12px] ${waits ? "text-waiting" : "text-faint"}`}>
                  {worker ? `${worker.name} ${waits ? "waits for you" : "works there"}` : noteOf(branch, branches!)}
                </span>
              </span>
            </button>
          );
        })}
      </div>
      {chosen && (
        <Content
          key={chosen.id}
          agentId={agentId}
          branch={chosen}
          look={look}
          busy={busy}
          onSwitch={
            all.some((it) => it.name === chosen.id && !it.elsewhere) ? () => void change(chosen.id, false) : undefined
          }
        />
      )}
    </>
  );
}

interface ContentProps {
  agentId: string;
  branch: Revision;
  look: unknown;
  busy: boolean;
  onSwitch?: () => void;
}

/** The files of a branch that is only looked at. */
function Content({ agentId, branch, look, busy, onSwitch }: ContentProps) {
  const [onlyOther, setOnlyOther] = useState(false);
  const loadFiles = useCallback(() => listBranchFiles(agentId, branch.id), [agentId, branch.id]);
  const { data: files, error } = useKept(`branch ${agentId} ${branch.id}`, loadFiles);
  // `look` is not used, but asks for a new one.
  const loadOther = useCallback(() => compareBranch(agentId, branch.id), [agentId, branch.id, look]);
  const { data: other, error: otherError } = useKept(`branch changes ${agentId} ${branch.id}`, loadOther);
  const changed = useMemo(() => new Map(other?.map((it) => [it.path, it])), [other]);
  const paths = onlyOther ? [...changed.keys()] : (files?.paths ?? []);
  const tab = activeTab(useLayout(agentId));
  return (
    <section aria-label={`Files of ${branch.label}`} className="flex min-h-0 flex-1 flex-col border-t border-line pt-1">
      <Heading title={branch.label}>
        {onSwitch && (
          <button
            type="button"
            disabled={busy}
            title="Checks it out in this folder"
            onClick={onSwitch}
            className="h-6 shrink-0 rounded-md bg-white/8 px-2 text-[12px] font-medium hover:bg-white/14 disabled:opacity-50"
          >
            Switch to it
          </button>
        )}
        <IconButton icon={X} label="Look no longer" onClick={() => chooseBranch(agentId)} />
      </Heading>
      <div role="group" aria-label="Which files" className="flex shrink-0 gap-1 px-3 pb-1.5">
        {[false, true].map((isOther) => (
          <button
            key={String(isOther)}
            type="button"
            aria-pressed={onlyOther === isOther}
            onClick={() => setOnlyOther(isOther)}
            className="h-6 rounded-md px-2 text-[12px] text-faint hover:text-ink aria-pressed:bg-white/10 aria-pressed:text-ink"
          >
            {isOther ? `Different here${other ? ` ${other.length}` : ""}` : "All files"}
          </button>
        ))}
      </div>
      <Problem>{error ?? (onlyOther ? otherError : undefined)}</Problem>
      {onlyOther && other?.length === 0 && <p className="px-4 text-faint">This folder has the same files.</p>}
      {(files || onlyOther) && (
        <FileTree
          key={String(onlyOther)}
          label={`Files of ${branch.label}`}
          paths={paths}
          changed={onlyOther ? changed : undefined}
          shown={tab?.of?.id === branch.id ? tab.path : undefined}
          onOpen={(path, keep) => openFile(agentId, { path, of: branch, isDiff: onlyOther || undefined }, { keep })}
        />
      )}
      {files?.more && !onlyOther && <p className="px-4 py-2 text-[12px] text-faint">There are more files than are listed here.</p>}
    </section>
  );
}
