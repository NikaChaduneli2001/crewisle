import { ChevronDown, Files, GitBranch, GitCommitHorizontal, Minimize2, Search, Settings, SquareTerminal, type LucideIcon } from "lucide-react";
import { useCallback, useEffect, useMemo, useState, type PointerEvent } from "react";
import { drag } from "../../components/drag";
import { paced } from "../../hooks/paced";
import { useCommand } from "../../hooks/useCommand";
import { useKept, useLive } from "../../hooks/useLive";
import { listAgents, listBranches } from "../../services/backend";
import { activeTab, chooseTab, getLayout, openFile, showAgents, showSide, useLayout, type Side } from "../../store/editor";
import { useNavigation } from "../../store/navigation";
import { showShells, useShellShown } from "../../store/shells";
import type { Agent } from "../../types";
import { ShellPanel } from "../code/ShellPanel";
import { AgentsSide } from "./AgentsSide";
import { BranchesSide } from "./BranchesSide";
import { ChangesSide } from "./ChangesSide";
import { close, EditorGroup } from "./EditorGroup";
import { FilesSide } from "./FilesSide";
import { Finder } from "./Finder";
import { Ring } from "./Ring";
import { searchFor, SearchSide } from "./SearchSide";
import { getActive } from "./sessions";
import { StatusBar } from "./StatusBar";
import { isSameFolder, useFolder, useHands } from "./useFolder";

const WIDTH = "crewisle.editorSide";
const [MIN_WIDTH, USUAL_WIDTH, MAX_WIDTH, STEP] = [190, 264, 560, 16];
/** More rings than this would take the room of the rest. */
const MAX_RINGS = 4;

const nameOfProject = (agent: Agent) => agent.projectName ?? agent.name;

/** The code of an agent's folder over the whole window, with everything an editor has. */
export function EditorWindow({ agentId }: { agentId: string }) {
  const { data: agents, error } = useLive(listAgents, "agents:changed");
  const leave = useNavigation((navigation) => navigation.leaveEditor);
  const owner = agents?.find((agent) => agent.id === agentId);
  const isGone = agents && !owner;
  useEffect(() => {
    if (isGone) leave();
  }, [isGone, leave]);
  if (!owner) return <main className="h-full bg-[#07090f] p-16 text-failed">{error}</main>;
  return <Editor key={agentId} owner={owner} all={agents!} onLeave={leave} />;
}

function Editor({ owner, all, onLeave }: { owner: Agent; all: Agent[]; onLeave: () => void }) {
  const { id: agentId, projectId } = owner;
  const layout = useLayout(agentId);
  const { groups, at, side, hasAgents } = layout;
  const tab = activeTab(layout);
  const folder = useFolder(agentId);
  const { files, staging, changed, look, reload } = folder;
  const open = useNavigation((navigation) => navigation.open);
  const hasShell = useShellShown(agentId);
  /** What the finder begins with, while it is open. */
  const [finding, setFinding] = useState<string>();

  const agents = useMemo(
    () => [owner, ...all.filter((it) => it !== owner && it.projectId === projectId && it.connected)],
    [owner, all, projectId],
  );
  const here = useMemo(() => agents.filter((agent) => isSameFolder(agent, owner)), [agents, owner]);
  const hands = useHands(here);

  const loadBranches = useMemo(() => paced(() => listBranches(agentId)), [agentId]);
  const branches = useKept(`branches ${agentId}`, loadBranches, "projects:changed");
  // While they are in sight, each look at the folder is one at them too. Otherwise only their number is.
  const news = side === "branches" ? look : `${staging.branch} ${staging.ahead}`;
  useEffect(() => void branches.reload(), [news, branches.reload]);
  const switched = useCallback(() => {
    void reload();
    void branches.reload();
  }, [reload, branches.reload]);

  const toggleSide = (next: Side) => showSide(agentId, side === next ? null : next);
  const toggleShell = useCallback(() => showShells(agentId, !hasShell), [agentId, hasShell]);
  useCommand("e", onLeave);
  useCommand("j", toggleShell);
  useCommand("p", useCallback(() => setFinding(""), []));
  useCommand("o", useCallback(() => setFinding("@"), []), true);
  useCommand("b", useCallback(() => showSide(agentId, getLayout(agentId).side ? null : "files"), [agentId]));
  useCommand(
    "f",
    useCallback(() => {
      const view = getActive()?.view;
      const chosen = view && view.hasFocus ? view.state.sliceDoc(view.state.selection.main.from, view.state.selection.main.to) : "";
      searchFor(agentId, chosen.includes("\n") ? undefined : chosen);
    }, [agentId]),
    true,
  );
  useCommand("\\", useCallback(() => {
    const tab = activeTab(getLayout(agentId));
    const isInTerminal = document.activeElement?.closest('[aria-label="Terminal"]');
    if (tab && !isInTerminal) openFile(agentId, tab, { beside: true, keep: true });
  }, [agentId]));
  useCommand("w", useCallback(() => {
    const layout = getLayout(agentId);
    const tab = activeTab(layout);
    if (tab) close(agentId, layout.at, tab.key);
  }, [agentId]));

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.ctrlKey && !event.metaKey && !event.altKey && event.key === "Tab") {
        const { groups, at } = getLayout(agentId);
        const { tabs, active } = groups[at]!;
        if (tabs.length < 2) return;
        event.preventDefault();
        const next = tabs.at((tabs.findIndex((tab) => tab.key === active) + (event.shiftKey ? -1 : 1)) % tabs.length)!;
        chooseTab(agentId, at, next.key);
      }
      if (event.ctrlKey && !event.metaKey && !event.altKey && event.code === "KeyG" && !event.shiftKey) {
        event.preventDefault();
        setFinding(":");
      }
      // In the code, a field or the terminal it has a meaning of its own.
      const isBusy = event.target instanceof Element && event.target.closest("input, textarea, [contenteditable], .xterm, [role=menu], [role=dialog]");
      if (event.key === "Escape" && !event.defaultPrevented && !isBusy) onLeave();
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [agentId, onLeave]);

  const [width, setWidth] = useState(() => Number(localStorage.getItem(WIDTH)) || USUAL_WIDTH);
  const widen = (next: number) => {
    const width = Math.min(MAX_WIDTH, Math.max(MIN_WIDTH, Math.round(next)));
    setWidth(width);
    localStorage.setItem(WIDTH, String(width));
  };

  const count = { files: 0, search: 0, branches: branches.data?.branches.length ?? 0, changes: changed.size };
  const waiting = agents.filter((agent) => agent.waitingSince).length;
  const paths = files?.paths ?? [];
  return (
    <main aria-label={`Editor of ${nameOfProject(owner)}`} className="relative flex h-full flex-col bg-[#07090f]">
      <header data-tauri-drag-region className="flex h-13 shrink-0 items-center gap-3 border-b border-line pr-3 pl-23">
        <div data-tauri-drag-region className="flex min-w-0 flex-1 basis-0 items-center gap-3">
          <h1 data-tauri-drag-region className="min-w-12 truncate font-round text-[15px] font-semibold">
            {nameOfProject(owner)}
          </h1>
          {staging.branch && (
            <button
              type="button"
              title="Branches"
              onClick={() => showSide(agentId, "branches")}
              className="flex h-7 min-w-0 items-center gap-1.5 rounded-lg bg-white/6 px-2.5 font-medium text-muted hover:text-ink"
            >
              <GitBranch size={13} aria-hidden className="shrink-0" />
              <span className="truncate">{staging.branch}</span>
              <ChevronDown size={12} aria-hidden className="shrink-0 text-faint" />
            </button>
          )}
        </div>
        <button
          type="button"
          onClick={() => setFinding("")}
          className="flex h-7 w-[min(400px,34%)] items-center gap-2 rounded-lg bg-white/6 px-3 text-faint ring-1 ring-white/7 ring-inset hover:bg-white/9"
        >
          <Search size={13} aria-hidden className="shrink-0" />
          <span className="min-w-0 flex-1 truncate text-left">Find a file, a symbol, a branch</span>
          <Key>⌘P</Key>
        </button>
        <div data-tauri-drag-region className="flex min-w-0 flex-1 basis-0 items-center justify-end gap-2">
          <button
            type="button"
            aria-pressed={hasAgents}
            title="How far the agents are"
            onClick={() => showAgents(agentId, !hasAgents)}
            className="flex h-7 shrink-0 items-center gap-2 rounded-lg bg-white/6 pr-2.5 pl-1.5 font-medium whitespace-nowrap text-muted hover:text-ink aria-pressed:bg-white/12 aria-pressed:text-ink"
          >
            <span aria-hidden className="flex -space-x-1">
              {agents.slice(0, MAX_RINGS).map((agent) => (
                <Ring key={agent.id} agent={agent} size={20} />
              ))}
            </span>
            {agents.length === 1 ? "1 agent" : `${agents.length} agents`}
            {waiting > 0 && <span role="img" aria-label={`${waiting} waiting for you`} className="size-[7px] rounded-full bg-waiting" />}
          </button>
          <button
            type="button"
            onClick={onLeave}
            className="flex h-7 shrink-0 items-center gap-1.5 rounded-lg bg-white/6 pr-1.5 pl-2.5 font-medium text-muted hover:text-ink"
          >
            <Minimize2 size={13} aria-hidden /> Leave <Key>⌘E</Key>
          </button>
        </div>
      </header>
      <div className="relative flex min-h-0 flex-1">
        <nav aria-label="Sides" className="flex w-12 shrink-0 flex-col items-center gap-1 border-r border-line pt-2 pb-2">
          {SIDES.map(({ id, label, keys, icon }) => (
            <RailButton
              key={id}
              icon={icon}
              label={label}
              keys={keys}
              count={count[id]}
              isShown={side === id}
              onClick={() => (id === "search" && side !== id ? searchFor(agentId) : toggleSide(id))}
            />
          ))}
          <RailButton icon={SquareTerminal} label="Terminal" keys="⌘J" isShown={hasShell} isBelow onClick={toggleShell} />
          <span className="flex-1" />
          <RailButton icon={Settings} label="Settings" onClick={() => open("settings")} />
        </nav>
        {side && (
          <aside aria-label={SIDES.find((it) => it.id === side)!.label} style={{ width }} className="relative flex shrink-0 flex-col border-r border-line">
            {side === "files" && <FilesSide agentId={agentId} folder={folder} hands={hands} agents={here} />}
            {side === "search" && <SearchSide agentId={agentId} look={look} onChanged={() => void reload()} />}
            {side === "branches" && (
              <BranchesSide
                agentId={agentId}
                branches={branches.data}
                error={branches.error}
                agents={agents}
                look={look}
                onSwitched={switched}
              />
            )}
            {side === "changes" && <ChangesSide agentId={agentId} folder={folder} agents={here} />}
            <div
              role="separator"
              aria-label="Width of the side"
              aria-orientation="vertical"
              aria-valuenow={width}
              tabIndex={0}
              className="absolute inset-y-0 -right-[3px] z-10 w-1.5 cursor-col-resize hover:bg-white/10"
              onKeyDown={({ key }) => {
                if (key === "ArrowRight") widen(width + STEP);
                if (key === "ArrowLeft") widen(width - STEP);
              }}
              onPointerDown={(event: PointerEvent) => drag(event, (right) => widen(width + right))}
            />
          </aside>
        )}
        <div className="flex min-w-0 flex-1 flex-col">
          <div className="flex min-h-0 flex-1">
            {groups.map((group, index) => (
              <EditorGroup key={index} agentId={agentId} index={index} group={group} isActive={index === at} folder={folder} agents={here} />
            ))}
          </div>
          {hasShell && <ShellPanel agentId={agentId} isFlat onSettled={() => void reload()} />}
        </div>
        {hasAgents && <AgentsSide owner={owner} agents={agents} />}
        {finding !== undefined && (
          <Finder
            key={finding}
            agentId={agentId}
            initial={finding}
            paths={paths}
            branches={branches.data?.branches ?? []}
            onClose={() => setFinding(undefined)}
          />
        )}
      </div>
      <StatusBar agentId={agentId} folder={folder} tab={tab} onLine={() => setFinding(":")} />
    </main>
  );
}

const SIDES: { id: Side; label: string; keys?: string; icon: LucideIcon }[] = [
  { id: "files", label: "Files", icon: Files },
  { id: "search", label: "Search", keys: "⇧⌘F", icon: Search },
  { id: "branches", label: "Branches", icon: GitBranch },
  { id: "changes", label: "Changes", icon: GitCommitHorizontal },
];

const Key = ({ children }: { children: string }) => (
  <kbd className="rounded-[5px] bg-white/9 px-1.5 py-px font-sans text-[11px] text-faint">{children}</kbd>
);

interface RailButtonProps {
  icon: LucideIcon;
  label: string;
  keys?: string;
  count?: number;
  isShown?: boolean;
  /** It is not at the side, so nothing leads there. */
  isBelow?: boolean;
  onClick: () => void;
}

const RailButton = ({ icon: Icon, label, keys, count = 0, isShown, isBelow, onClick }: RailButtonProps) => (
  <button
    type="button"
    aria-label={count > 0 ? `${label}, ${count}` : label}
    aria-pressed={isShown}
    title={keys ? `${label} (${keys})` : label}
    onClick={onClick}
    className={`relative grid size-9 place-items-center rounded-xl ${isShown ? "bg-white/10 text-ink" : "text-faint hover:text-ink"}`}
  >
    {isShown && !isBelow && <i aria-hidden className="absolute -left-1.5 h-5 w-[3px] rounded-full bg-accent" />}
    <Icon size={18} strokeWidth={1.8} aria-hidden />
    {count > 0 && (
      <b
        aria-hidden
        className="absolute -right-0.5 -bottom-0.5 grid h-[15px] min-w-[15px] place-items-center rounded-full bg-deep px-1 text-[9.5px] text-white ring-2 ring-[#07090f]"
      >
        {count > 99 ? "99+" : count}
      </b>
    )}
  </button>
);
