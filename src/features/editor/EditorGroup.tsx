import { Columns2, GitBranch, GitCommitHorizontal, History, X } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import { useLive } from "../../hooks/useLive";
import { listFileHistory } from "../../services/backend";
import { useUnsaved } from "../../store/edits";
import { chooseGroup, chooseTab, closeTab, keepTab, openFile, type Group, type Revision, type Tab } from "../../store/editor";
import type { Agent } from "../../types";
import { Letter, LETTERS } from "./FileTree";
import { UnsavedDot } from "../code/Counts";
import { nameOf } from "../code/tree";
import { aWhileAgo } from "./ago";
import { FileBadge } from "./FileBadge";
import { FileTab } from "./FileTab";
import { IconButton, Problem } from "./parts";
import { RevisionTab } from "./RevisionTab";
import { forgetSessions } from "./sessions";
import type { FolderState } from "./useFolder";

interface Props {
  agentId: string;
  index: number;
  group: Group;
  /** Files open in it, and it has the keyboard. */
  isActive: boolean;
  folder: FolderState;
  /** Those that work in this folder. */
  agents: Agent[];
}

/** Tells a tab here from the same one of another agent, or in the other group. */
const sessionOf = (agentId: string, index: number, key: string) => [agentId, index, key].join("\0");

/** Closes a tab. What was typed in it and is not saved stays, and is marked in the tree. */
export function close(agentId: string, index: number, key: string) {
  closeTab(agentId, index, key);
  const session = sessionOf(agentId, index, key);
  forgetSessions((name) => name.startsWith(`${session}\0`) || name === session);
}

/** What a tab is called that compares with something older than the last commit. */
const DIFFS = { task: "this task", branch: "whole branch" };

const hasRevision = (tab: Tab): tab is Tab & { of: Revision } => !!tab.of;

/** Open files, of which one is shown. */
export function EditorGroup({ agentId, index, group, isActive, folder, agents }: Props) {
  const { changed, staging, look, reload } = folder;
  const unsaved = useUnsaved(agentId);
  const tab = group.tabs.find((it) => it.key === group.active);
  const [hasHistory, setHistory] = useState(false);
  const focus = useCallback(() => chooseGroup(agentId, index), [agentId, index]);
  const saved = useCallback(() => void reload(), [reload]);
  const list = useRef<HTMLDivElement>(null);
  useEffect(() => {
    list.current?.querySelector("[aria-selected=true]")?.scrollIntoView?.({ block: "nearest", inline: "nearest" });
  }, [tab?.key]);
  useEffect(() => setHistory(false), [tab?.path]);

  return (
    <section
      aria-label={index === 0 ? "Open files" : "Open files beside"}
      className="relative flex min-w-0 flex-1 basis-0 flex-col bg-[#0a0d15] not-first:border-l not-first:border-line"
    >
      <div className="flex h-9 shrink-0 border-b border-line bg-[#07090f]">
        <div ref={list} role="tablist" aria-label="Files" className="flex min-w-0 flex-1 overflow-x-auto [scrollbar-width:none]">
          {group.tabs.map((it) => {
            const isShown = it === tab;
            const kind = it.of ? undefined : changed.get(it.path)?.kind;
            const isOpenTwice = group.tabs.some((other) => other !== it && !it.of && !other.of && !it.isDiff && !other.isDiff && nameOf(other.path) === nameOf(it.path));
            const Mark = it.of?.kind === "commit" ? GitCommitHorizontal : GitBranch;
            return (
              <div
                key={it.key}
                className={`group relative flex h-full shrink-0 items-center border-r border-line pr-1.5 ${
                  isShown ? "bg-[#0a0d15]" : "text-faint hover:text-muted"
                }`}
                onAuxClick={({ button }) => button === 1 && close(agentId, index, it.key)}
              >
                {isShown && <i aria-hidden className={`absolute inset-x-0 top-0 h-[2px] ${!isActive ? "bg-white/20" : it.of ? "bg-renamed" : "bg-accent"}`} />}
                <button
                  type="button"
                  role="tab"
                  aria-selected={isShown}
                  title={it.of ? `${it.path} in ${it.of.label}` : it.path}
                  onClick={() => chooseTab(agentId, index, it.key)}
                  onDoubleClick={() => keepTab(agentId, it.key)}
                  className="flex h-full max-w-72 items-center gap-1.5 pr-1 pl-3"
                >
                  <FileBadge path={it.path} />
                  <span className={`truncate ${it.isPreview ? "italic" : ""} ${kind ? LETTERS[kind].tone : ""}`}>{nameOf(it.path)}</span>
                  {isOpenTwice && <span className="truncate text-[11.5px] text-faint">{it.path.split("/").at(-2)}</span>}
                  {it.of && (
                    <span className="flex min-w-0 items-center gap-1 rounded bg-renamed/16 px-1.5 text-[11px] text-renamed">
                      <Mark size={10} aria-hidden className="shrink-0" />
                      <span className="truncate">{it.of.label}</span>
                    </span>
                  )}
                  {it.isDiff && <span className="text-[11px] text-faint">{it.since ? DIFFS[it.since.scope] : "changes"}</span>}
                  {kind && <Letter kind={kind} />}
                </button>
                <span className="grid size-6 place-items-center">
                  {!it.of && unsaved.includes(it.path) && (
                    <span className="col-1 row-1 flex group-hover:invisible">
                      <UnsavedDot />
                    </span>
                  )}
                  <span
                    className={`col-1 row-1 ${
                      !it.of && unsaved.includes(it.path) ? "opacity-0 group-hover:opacity-100 focus-within:opacity-100" : isShown ? "" : "opacity-50 group-hover:opacity-100"
                    }`}
                  >
                    <IconButton icon={X} label={`Close ${nameOf(it.path)}`} onClick={() => close(agentId, index, it.key)} />
                  </span>
                </span>
              </div>
            );
          })}
        </div>
        {tab && (
          <div className="flex shrink-0 items-center gap-0.5 px-1.5">
            <IconButton icon={Columns2} label="Show beside (⌘\)" onClick={() => openFile(agentId, tab, { beside: true, keep: true })} />
            <IconButton icon={History} label="Former versions of this file" pressed={hasHistory} onClick={() => setHistory(!hasHistory)} />
          </div>
        )}
      </div>
      {tab && hasHistory && <FileHistory agentId={agentId} path={tab.path} look={look} onClose={() => setHistory(false)} />}
      {!tab ? (
        <Nothing />
      ) : hasRevision(tab) ? (
        <RevisionTab
          key={tab.key}
          name={sessionOf(agentId, index, tab.key)}
          agentId={agentId}
          tab={tab}
          current={staging.branch}
          look={look}
          isActive={isActive}
          onFocus={focus}
        />
      ) : (
        <FileTab
          key={tab.key}
          name={sessionOf(agentId, index, tab.key)}
          agentId={agentId}
          tab={tab}
          item={changed.get(tab.path)}
          look={look}
          isActive={isActive}
          agents={agents}
          onFocus={focus}
          onSaved={saved}
        />
      )}
    </section>
  );
}

const KEYS = [
  ["Find a file", "⌘P"],
  ["Search in all files", "⇧⌘F"],
  ["Terminal", "⌘J"],
  ["Back to the agent", "⌘E"],
] as const;

const Nothing = () => (
  <div className="grid flex-1 place-items-center">
    <dl className="grid grid-cols-[auto_auto] items-center gap-x-6 gap-y-2.5 text-faint">
      {KEYS.map(([name, keys]) => (
        <div key={name} className="contents">
          <dt className="text-right">{name}</dt>
          <dd>
            <kbd className="rounded-md bg-white/9 px-2 py-0.5 font-sans text-[12px] text-muted">{keys}</kbd>
          </dd>
        </div>
      ))}
    </dl>
  </div>
);

interface HistoryProps {
  agentId: string;
  path: string;
  look: unknown;
  onClose: () => void;
}

/** The commits that changed a file, each to be looked at. */
function FileHistory({ agentId, path, look, onClose }: HistoryProps) {
  const load = useCallback(() => listFileHistory(agentId, path), [agentId, path, look]);
  const { data: commits, error } = useLive(load);
  const root = useRef<HTMLDivElement>(null);
  const close = useRef(onClose);
  close.current = onClose;
  useEffect(() => {
    const onPointerDown = ({ target }: PointerEvent) => {
      const isButton = target instanceof Element && target.closest("[aria-pressed=true]");
      if (!root.current?.contains(target as Node) && !isButton) close.current();
    };
    document.addEventListener("pointerdown", onPointerDown, true);
    return () => document.removeEventListener("pointerdown", onPointerDown, true);
  }, []);
  return (
    <div
      ref={root}
      role="region"
      aria-label={`Former versions of ${nameOf(path)}`}
      onKeyDown={(event) => {
        if (event.key !== "Escape") return;
        event.stopPropagation();
        onClose();
      }}
      className="absolute top-10 right-2 z-10 flex max-h-[60%] w-[360px] max-w-[calc(100%-16px)] flex-col rounded-xl bg-raised p-1.5 shadow-xl ring-1 shadow-black/60 ring-white/14"
    >
      <Problem>{error}</Problem>
      {commits?.length === 0 && <p className="px-2.5 py-1.5 text-faint">It was never committed.</p>}
      <div className="overflow-y-auto">
        {commits?.map((commit) => (
          <button
            key={commit.id}
            type="button"
            onClick={() => {
              const of: Revision = { id: commit.id, label: commit.id.slice(0, 7), kind: "commit", time: commit.time };
              openFile(agentId, { path: commit.path, of });
              onClose();
            }}
            className="block w-full rounded-lg px-2.5 py-1.5 text-left hover:bg-white/8 focus-visible:bg-white/8"
          >
            <span className="block truncate">{commit.subject}</span>
            <span className="block truncate text-[12px] text-faint">
              {commit.author}, {aWhileAgo(commit.time)}
            </span>
          </button>
        ))}
      </div>
    </div>
  );
}
