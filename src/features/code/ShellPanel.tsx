import { listen } from "@tauri-apps/api/event";
import { ChevronDown, Trash2, type LucideIcon } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { useLive } from "../../hooks/useLive";
import { useOnFocus } from "../../hooks/useOnFocus";
import { closeShell, errorMessage, getAgentGit } from "../../services/backend";
import { describe } from "../projects/GitSummary";
import { ShellView } from "../terminal/ShellView";

const HEIGHT = "crewisle.shellHeight";
const MIN_HEIGHT = 120;
const USUAL_HEIGHT = 220;
const STEP = 24;

interface Props {
  agentId: string;
  onHide: () => void;
  /** Called when a command may have changed files. */
  onSettled: () => void;
}

/** A small terminal below the code, for what the person does there: to push, or to try something. */
export function ShellPanel({ agentId, onHide, onSettled }: Props) {
  const [height, setHeight] = useState(() => Number(localStorage.getItem(HEIGHT)) || USUAL_HEIGHT);
  const [problem, setProblem] = useState<string>();
  const loadGit = useCallback(() => getAgentGit(agentId), [agentId]);
  const { data: git, reload } = useLive(loadGit, "activity:appended");
  useOnFocus(reload);

  // After `exit`, or when it was ended.
  useEffect(() => {
    const ended = listen<string>("shell:ended", ({ payload }) => payload === agentId && onHide());
    return () => void ended.then((unlisten) => unlisten());
  }, [agentId, onHide]);

  const resize = (next: number) => {
    const height = Math.max(MIN_HEIGHT, Math.round(next));
    setHeight(height);
    localStorage.setItem(HEIGHT, String(height));
  };
  return (
    <section
      aria-label="Terminal"
      style={{ height }}
      className="relative mt-2 flex max-h-[58%] shrink-0 animate-rise flex-col overflow-hidden rounded-2xl bg-canvas ring-1 ring-white/8 ring-inset"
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
          const handle = event.currentTarget;
          const from = event.clientY + (handle.parentElement?.offsetHeight ?? height);
          handle.setPointerCapture(event.pointerId);
          handle.onpointermove = (move) => resize(from - move.clientY);
          handle.onlostpointercapture = () => (handle.onpointermove = null);
        }}
      />
      <header className="flex h-9 shrink-0 items-center gap-3 border-b border-line pr-2 pl-4">
        <h2 className="font-medium">Terminal</h2>
        <p className="min-w-0 flex-1 truncate text-faint">{git && describe(git).text}</p>
        <IconButton icon={Trash2} label="End this terminal" onClick={() => void closeShell(agentId)} />
        <IconButton icon={ChevronDown} label="Hide the terminal (⌘J)" onClick={onHide} />
      </header>
      <div className="min-h-0 flex-1 py-1.5 pr-1.5 pl-3.5">
        {problem ? (
          <p className="text-failed">{problem}</p>
        ) : (
          <ShellView
            agentId={agentId}
            onProblem={(cause) => setProblem(errorMessage(cause))}
            onSettled={() => {
              void reload();
              onSettled();
            }}
          />
        )}
      </div>
    </section>
  );
}

const IconButton = ({ icon: Icon, label, onClick }: { icon: LucideIcon; label: string; onClick: () => void }) => (
  <button
    type="button"
    aria-label={label}
    title={label}
    onClick={onClick}
    className="grid size-7 shrink-0 place-items-center rounded-full text-faint hover:bg-white/8 hover:text-ink"
  >
    <Icon size={14} aria-hidden />
  </button>
);
