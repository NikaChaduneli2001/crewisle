import { ChevronRight } from "lucide-react";
import type { ReactNode } from "react";
import { ProviderMark } from "../../components/ProviderMark";
import { openFile } from "../../store/editor";
import type { Agent } from "../../types";
import { toneOf } from "./Ring";
import { useSymbols } from "./useSymbols";

interface Props {
  agentId: string;
  path: string;
  /** It has the keyboard, so it is known where in the file the cursor is. */
  isActive: boolean;
  /** Who writes in this file now. */
  writers: Agent[];
  children?: ReactNode;
}

/** Where the file is, and where in it the cursor is. */
export function Crumbs({ agentId, path, isActive, writers, children }: Props) {
  const symbols = useSymbols();
  const around = isActive && symbols.path === path ? symbols.around : [];
  const parts = path.split("/");
  return (
    <div className="flex h-7 shrink-0 items-center gap-2 pr-2 pl-4 text-[12px] text-faint">
      <p className="flex min-w-0 flex-1 items-center gap-1 overflow-hidden whitespace-nowrap">
        {parts.map((part, index) => (
          <span key={index} className={`flex items-center gap-1 ${index === parts.length - 1 ? "text-muted" : ""}`}>
            {index > 0 && <ChevronRight size={11} aria-hidden />}
            {part}
          </span>
        ))}
        {around.map(({ name, line }) => (
          <span key={line} className="flex items-center gap-1">
            <ChevronRight size={11} aria-hidden />
            <button type="button" className="hover:text-ink" onClick={() => openFile(agentId, { path }, { keep: true, spot: { line } })}>
              {name}
            </button>
          </span>
        ))}
      </p>
      {writers.map((agent) => (
        <button
          key={agent.id}
          type="button"
          title="Show the place"
          style={{ color: toneOf(agent) }}
          className="flex shrink-0 items-center gap-1.5"
          onClick={() => openFile(agentId, { path }, { spot: { line: agent.writing?.line ?? 1 } })}
        >
          <span aria-hidden className="flex">
            <ProviderMark provider={agent.provider} size={agent.provider === "claude" ? 8 : 12} />
          </span>
          {agent.name} is writing here
        </button>
      ))}
      {children}
    </div>
  );
}

interface BarButtonProps {
  title?: string;
  pressed?: boolean;
  disabled?: boolean;
  onClick: () => void;
  children: ReactNode;
}

export const BarButton = ({ pressed, ...props }: BarButtonProps) => (
  <button
    type="button"
    aria-pressed={pressed}
    {...props}
    className="h-5.5 shrink-0 rounded-md bg-white/8 px-2 text-[12px] font-medium text-muted hover:bg-white/14 hover:text-ink disabled:opacity-50 aria-pressed:text-ink"
  />
);
