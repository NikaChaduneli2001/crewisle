import type { LucideIcon } from "lucide-react";
import { useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import { zoom } from "../../components/zoom";

interface IconButtonProps {
  icon: LucideIcon;
  label: string;
  pressed?: boolean;
  disabled?: boolean;
  onClick: () => void;
}

export const IconButton = ({ icon: Icon, label, pressed, disabled, onClick }: IconButtonProps) => (
  <button
    type="button"
    aria-label={label}
    title={label}
    aria-pressed={pressed}
    disabled={disabled}
    onClick={(event) => {
      event.stopPropagation();
      onClick();
    }}
    className="grid size-6 shrink-0 place-items-center rounded-md text-faint hover:bg-white/10 hover:text-ink disabled:pointer-events-none disabled:opacity-40 aria-pressed:bg-white/12 aria-pressed:text-ink"
  >
    <Icon size={14} aria-hidden />
  </button>
);

/** The heading of a part at a side. */
export const Heading = ({ title, children }: { title: string; children?: ReactNode }) => (
  <header className="flex h-9 shrink-0 items-center gap-0.5 pr-2 pl-4">
    <h2 className="min-w-0 flex-1 truncate text-[11px] font-semibold tracking-[0.06em] text-muted uppercase">{title}</h2>
    {children}
  </header>
);

export const Problem = ({ children }: { children?: ReactNode }) =>
  children ? (
    <p role="alert" className="mx-3 mb-2 rounded-lg bg-failed/12 px-2.5 py-1.5 break-words whitespace-pre-wrap text-failed select-text">
      {children}
    </p>
  ) : null;

export const INPUT = "w-full min-w-0 rounded-lg bg-white/7 px-2.5 py-1.5 select-text placeholder:text-faint";

/** Makes a field as high as what is written in it. Its class limits that. */
export function useGrowing(text: string) {
  const field = useRef<HTMLTextAreaElement>(null);
  useLayoutEffect(() => {
    if (!field.current) return;
    field.current.style.height = "0";
    field.current.style.height = `${field.current.scrollHeight}px`;
  }, [text]);
  return field;
}

export interface Choice {
  label: string;
  onSelect: () => void;
  destructive?: boolean;
}

/** A menu where the mouse was pressed. */
export function useContextMenu() {
  const [menu, setMenu] = useState<{ x: number; y: number; choices: Choice[] }>();
  const open = (event: React.MouseEvent, choices: Choice[]) => {
    event.preventDefault();
    event.stopPropagation();
    const scale = zoom();
    setMenu({ x: event.clientX / scale, y: event.clientY / scale, choices });
  };
  return { open, menu: menu && <ContextMenu {...menu} onClose={() => setMenu(undefined)} /> };
}

function ContextMenu({ x, y, choices, onClose }: { x: number; y: number; choices: Choice[]; onClose: () => void }) {
  const root = useRef<HTMLDivElement>(null);
  const close = useRef(onClose);
  close.current = onClose;
  useEffect(() => {
    const before = document.activeElement;
    root.current?.querySelector<HTMLElement>("[role=menuitem]")?.focus();
    const onPointerDown = (event: PointerEvent) => {
      if (!root.current?.contains(event.target as Node)) close.current();
    };
    document.addEventListener("pointerdown", onPointerDown, true);
    return () => {
      document.removeEventListener("pointerdown", onPointerDown, true);
      if (before instanceof HTMLElement && document.activeElement === document.body) before.focus();
    };
  }, []);
  return (
    <div
      ref={root}
      role="menu"
      style={{ left: x, top: Math.min(y, window.innerHeight / zoom() - choices.length * 30 - 20) }}
      className="fixed z-50 min-w-44 rounded-xl bg-raised p-1 shadow-xl ring-1 shadow-black/60 ring-white/14"
      onKeyDown={(event) => {
        event.stopPropagation();
        if (event.key === "Escape" || event.key === "Tab") onClose();
        const step = { ArrowDown: 1, ArrowUp: -1 }[event.key];
        if (!step) return;
        event.preventDefault();
        const entries = [...(root.current?.querySelectorAll<HTMLElement>("[role=menuitem]") ?? [])];
        entries.at((entries.indexOf(document.activeElement as HTMLElement) + step) % entries.length)?.focus();
      }}
    >
      {choices.map(({ label, onSelect, destructive }) => (
        <button
          key={label}
          type="button"
          role="menuitem"
          onClick={() => {
            onClose();
            onSelect();
          }}
          className={`block w-full rounded-lg px-2.5 py-[5px] text-left whitespace-nowrap hover:bg-white/8 focus:bg-white/8 focus:outline-none ${
            destructive ? "text-failed" : ""
          }`}
        >
          {label}
        </button>
      ))}
    </div>
  );
}
