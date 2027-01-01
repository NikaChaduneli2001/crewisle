import { listen } from "@tauri-apps/api/event";
import { ChevronDown, Columns2, Plus, Trash2, type LucideIcon } from "lucide-react";
import { Fragment, useCallback, useEffect, useRef, useState } from "react";
import { drag } from "../../components/drag";
import { useCommand } from "../../hooks/useCommand";
import { useLive } from "../../hooks/useLive";
import { useOnFocus } from "../../hooks/useOnFocus";
import { closeShell, errorMessage, getAgentGit, listShells } from "../../services/backend";
import { addShell, chooseShell, dropShell, findShells, MOST_BESIDE, showShells, useShells, widenShells } from "../../store/shells";
import type { Shell } from "../../types";
import { describe } from "../projects/GitSummary";
import { ShellView } from "../terminal/ShellView";

const HEIGHT = "crewisle.shellHeight";
const MIN_HEIGHT = 120;
const USUAL_HEIGHT = 220;
const MIN_WIDTH = 120;
const STEP = 24;
const LOOK_EVERY = 2000;

interface Props {
  agentId: string;
  /** Called when a command may have changed files. */
  onSettled: () => void;
  /** It fills its place from edge to edge, without round corners. */
  isFlat?: boolean;
}

/** Terminals below the code, for what the person does there: to push, to try something, or to let it run. */
export function ShellPanel({ agentId, onSettled, isFlat }: Props) {
  const { tabs, active, widths } = useShells(agentId);
  const [height, setHeight] = useState(() => Number(localStorage.getItem(HEIGHT)) || USUAL_HEIGHT);
  const loadGit = useCallback(() => getAgentGit(agentId), [agentId]);
  const { data: git, reload } = useLive(loadGit, "activity:appended");
  useOnFocus(reload);

  const count = tabs.flat().length;
  const running = useRunning(agentId, count);
  const programs = new Map(running?.map((it) => [it.number, it.program]));
  const tab = tabs.find((it) => it.includes(active)) ?? [];
  const isFull = tab.length >= MOST_BESIDE;
  const add = useCallback(() => addShell(agentId, false), [agentId]);
  const split = useCallback(() => addShell(agentId, true), [agentId]);
  useCommand("t", add);
  const root = useRef<HTMLElement>(null);
  // In the editor the same keys split the code, unless the keyboard is here.
  const splitByKeys = useCallback(() => {
    if (!isFlat || root.current?.contains(document.activeElement)) split();
  }, [isFlat, split]);
  useCommand("\\", splitByKeys);

  // After `exit`, or when it was ended.
  useEffect(() => {
    const ended = listen<{ agentId: string; number: number }>("shell:ended", ({ payload }) =>
      dropShell(payload.agentId, payload.number),
    );
    return () => void ended.then((unlisten) => unlisten());
  }, []);

  const resize = (next: number) => {
    const height = Math.max(MIN_HEIGHT, Math.round(next));
    setHeight(height);
    localStorage.setItem(HEIGHT, String(height));
  };
  /** Gives one what it takes from the one beside it. */
  const move = (handle: HTMLElement, left: number, right: number) => {
    const [a, b] = [handle.previousElementSibling, handle.nextElementSibling].map((it) => (it as HTMLElement).offsetWidth);
    const both = (widths[left] ?? 1) + (widths[right] ?? 1);
    return (by: number) => {
      const width = Math.max(MIN_WIDTH, Math.min(a! + b! - MIN_WIDTH, a! + by));
      const share = (both * width) / (a! + b!);
      widenShells(agentId, { [left]: share, [right]: both - share });
    };
  };
  const settled = () => {
    void reload();
    onSettled();
  };
  return (
    <section
      ref={root}
      aria-label="Terminal"
      style={{ height }}
      className={`relative flex max-h-[58%] shrink-0 flex-col overflow-hidden bg-canvas ${
        isFlat ? "border-t border-line" : "mt-2 animate-rise rounded-2xl ring-1 ring-white/8 ring-inset"
      }`}
    >
      <div
        role="separator"
        aria-label="Height of the terminal"
        aria-orientation="horizontal"
        aria-valuenow={height}
        tabIndex={0}
        className="absolute inset-x-0 top-0 z-10 h-1.5 cursor-row-resize hover:bg-white/10"
        onKeyDown={({ key }) => {
          if (key === "ArrowUp") resize(height + STEP);
          if (key === "ArrowDown") resize(height - STEP);
        }}
        onPointerDown={(event) => {
          const from = event.currentTarget.parentElement?.offsetHeight ?? height;
          drag(event, (_, down) => resize(from - down));
        }}
      />
      <header className="flex h-9 shrink-0 items-center gap-1 border-b border-line pr-2 pl-4">
        <h2 className="mr-2 font-medium">Terminal</h2>
        {count > 1 && (
          <div role="group" aria-label="Terminals" className="flex min-w-0 gap-1 overflow-x-auto [scrollbar-width:none]">
            {tabs.map((shells) => (
              <div
                key={shells[0]}
                className={`flex h-6 shrink-0 items-center rounded-full ${shells === tab ? "bg-white/12" : "bg-white/4 hover:bg-white/8"}`}
              >
                {shells.map((number, index) => (
                  <Fragment key={number}>
                    {index > 0 && <span aria-hidden className="h-3 w-px bg-white/20" />}
                    <button
                      type="button"
                      aria-label={[`Terminal ${number}`, programs.get(number)].filter(Boolean).join(", ")}
                      aria-pressed={number === active}
                      onClick={() => chooseShell(agentId, number)}
                      className="flex h-full items-center gap-1.5 rounded-full px-2.5 text-[12px] text-muted hover:text-ink aria-pressed:text-ink"
                    >
                      <span className="tabular-nums opacity-60">{number}</span>
                      {programs.get(number)}
                    </button>
                  </Fragment>
                ))}
              </div>
            ))}
          </div>
        )}
        <IconButton icon={Plus} label="New terminal (⌘T)" onClick={add} />
        <p className="mr-2 ml-1 min-w-0 flex-1 truncate text-right text-faint">{git && describe(git).text}</p>
        <IconButton
          icon={Columns2}
          label={isFull ? `No more than ${MOST_BESIDE} side by side` : "Split the terminal (⌘\\)"}
          disabled={isFull}
          onClick={split}
        />
        <IconButton
          icon={Trash2}
          label={count > 1 ? `End terminal ${active}` : "End this terminal"}
          onClick={() => void closeShell(agentId, active)}
        />
        <IconButton icon={ChevronDown} label="Hide the terminal (⌘J)" onClick={() => showShells(agentId, false)} />
      </header>
      <div className="flex min-h-0 flex-1">
        {running &&
          tab.map((number, index) => {
            const before = tab[index - 1];
            return (
              <Fragment key={number}>
                {before !== undefined && (
                  <div
                    role="separator"
                    aria-label={`Between terminal ${before} and ${number}`}
                    aria-orientation="vertical"
                    tabIndex={0}
                    className="relative z-10 w-px shrink-0 cursor-col-resize bg-line before:absolute before:inset-y-0 before:-inset-x-1 hover:before:bg-white/10"
                    onKeyDown={({ key, currentTarget }) => {
                      if (key === "ArrowLeft") move(currentTarget, before, number)(-STEP);
                      if (key === "ArrowRight") move(currentTarget, before, number)(STEP);
                    }}
                    onPointerDown={(event) => drag(event, move(event.currentTarget, before, number))}
                  />
                )}
                <Pane
                  agentId={agentId}
                  number={number}
                  isActive={number === active}
                  isMarked={number === active && tab.length > 1}
                  width={widths[number] ?? 1}
                  onSettled={settled}
                />
              </Fragment>
            );
          })}
      </div>
    </section>
  );
}

/**
 * What runs in each shell, once it is known which there are. Nobody tells when that changes, so it
 * is looked up again and again while there are several to tell apart.
 */
function useRunning(agentId: string, count: number) {
  const [running, setRunning] = useState<Shell[]>();
  const isKnown = running !== undefined;
  useEffect(() => {
    let closed = false;
    const look = async () => {
      const shells = await listShells(agentId);
      if (closed) return;
      if (!isKnown) findShells(agentId, shells.map(({ number }) => number));
      setRunning(shells);
    };
    if (!isKnown || count > 1) void look();
    const timer = isKnown && count > 1 ? window.setInterval(look, LOOK_EVERY) : undefined;
    return () => {
      closed = true;
      clearInterval(timer);
    };
  }, [agentId, isKnown, count]);
  return running;
}

interface PaneProps {
  agentId: string;
  number: number;
  isActive: boolean;
  isMarked: boolean;
  width: number;
  onSettled: () => void;
}

function Pane({ agentId, number, isActive, isMarked, width, onSettled }: PaneProps) {
  const [problem, setProblem] = useState<string>();
  return (
    <div
      role="group"
      aria-label={`Terminal ${number}`}
      style={{ flexGrow: width, flexBasis: 0 }}
      className={`min-w-0 border-t py-1.5 pr-1.5 pl-3.5 ${isMarked ? "border-accent/70" : "border-transparent"}`}
      onFocus={() => chooseShell(agentId, number)}
    >
      {problem ? (
        <p className="text-failed">{problem}</p>
      ) : (
        <ShellView
          agentId={agentId}
          number={number}
          isActive={isActive}
          onProblem={(cause) => setProblem(errorMessage(cause))}
          onSettled={onSettled}
        />
      )}
    </div>
  );
}

interface IconButtonProps {
  icon: LucideIcon;
  label: string;
  disabled?: boolean;
  onClick: () => void;
}

const IconButton = ({ icon: Icon, label, disabled, onClick }: IconButtonProps) => (
  <button
    type="button"
    aria-label={label}
    title={label}
    disabled={disabled}
    onClick={onClick}
    className="grid size-7 shrink-0 place-items-center rounded-full text-faint hover:bg-white/8 hover:text-ink disabled:pointer-events-none disabled:opacity-40"
  >
    <Icon size={14} aria-hidden />
  </button>
);
