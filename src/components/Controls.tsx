import { ChevronsUpDown, Ellipsis } from "lucide-react";
import { useEffect, useRef, useState, type ComponentProps, type ReactNode } from "react";

export function Button({ primary, ...props }: ComponentProps<"button"> & { primary?: boolean }) {
  const tone = primary ? "bg-ink font-semibold text-canvas hover:bg-white" : "bg-white/9 font-medium hover:bg-white/14";
  return (
    <button
      type="button"
      {...props}
      className={`flex h-8 items-center gap-2 rounded-full px-[15px] whitespace-nowrap disabled:opacity-50 ${tone}`}
    />
  );
}

/** How a button looks that keeps something shown while it is pressed. */
export const TOGGLE =
  "flex h-8 shrink-0 items-center gap-2 rounded-full bg-white/6 px-3.5 font-medium text-muted hover:text-ink aria-pressed:bg-white/14 aria-pressed:text-ink";

export const Rows = ({ children }: { children: ReactNode }) => (
  <div className="divide-y divide-line border-y border-line">{children}</div>
);

export function Row({ label, hint, children }: { label: ReactNode; hint?: ReactNode; children?: ReactNode }) {
  return (
    <div className="flex min-h-13 items-center justify-between gap-8 px-1.5 py-2.5">
      <div className="min-w-0">
        <div className="text-[14px] font-medium">{label}</div>
        {hint && <div className="mt-0.5 max-w-md text-faint">{hint}</div>}
      </div>
      <div className="flex min-w-0 shrink-0 items-center gap-2">{children}</div>
    </div>
  );
}

type Option<T> = readonly [T, string];

const toOption = ([value, text]: Option<string>) => (
  <option key={value} value={value}>
    {text}
  </option>
);

interface ChoiceProps<T extends string> {
  /** Needed where no visible label belongs to it. */
  label?: string;
  value: T;
  options: Iterable<Option<T>>;
  /** More options, under headings. */
  groups?: Iterable<readonly [string, Iterable<Option<T>>]>;
  /** One that comes after the groups. */
  last?: Option<T>;
  disabled?: boolean;
  /** What the pill says, where that is not what the menu calls it. */
  shown?: string;
  /** Goes before and after the text. */
  before?: ReactNode;
  after?: ReactNode;
  /** It decides more than the others beside it. */
  strong?: boolean;
  onChange: (value: T) => void;
}

/** The system's own menu, behind a pill that is as wide as what is chosen. */
export function Choice<T extends string>(props: ChoiceProps<T>) {
  const { label, value, options, groups = [], last, disabled, shown, before, after, strong, onChange } = props;
  const lists = [...groups].map(([heading, entries]) => [heading, [...entries]] as const);
  const first = [...options];
  const chosen = [...first, ...lists.flatMap(([, entries]) => entries)].find(([it]) => it === value);
  return (
    <span
      className={`relative inline-flex h-[30px] max-w-72 min-w-0 items-center gap-[7px] rounded-full px-3 has-focus-visible:outline-2 has-focus-visible:outline-offset-2 has-focus-visible:outline-accent ${
        strong ? "bg-accent/12 text-accent" : "bg-white/7"
      } ${disabled ? "opacity-50" : strong ? "hover:bg-accent/20" : "hover:bg-white/12"}`}
    >
      {before}
      <span aria-hidden className="truncate">
        {shown ?? chosen?.[1]}
      </span>
      {after}
      <ChevronsUpDown size={12} aria-hidden className={`shrink-0 ${strong ? "" : "text-faint"}`} />
      <select
        aria-label={label}
        value={value}
        disabled={disabled}
        onChange={(event) => onChange(event.target.value as T)}
        className="absolute inset-0 size-full appearance-none rounded-full opacity-0"
      >
        {first.map(toOption)}
        {lists.map(([heading, entries]) => (
          <optgroup key={heading} label={heading}>
            {entries.map(toOption)}
          </optgroup>
        ))}
        {last && toOption(last)}
      </select>
    </span>
  );
}

interface SegmentsProps<T extends string> {
  label: string;
  value: T;
  options: { value: T; label: ReactNode }[];
  onChange: (value: T) => void;
}

/** A few views of the same thing, of which one is shown. */
export function Segments<T extends string>({ label, value, options, onChange }: SegmentsProps<T>) {
  return (
    <div role="group" aria-label={label} className="flex shrink-0 rounded-full bg-white/6 p-[3px]">
      {options.map((option) => (
        <button
          key={option.value}
          type="button"
          aria-pressed={option.value === value}
          onClick={() => onChange(option.value)}
          className={`flex h-[26px] items-center gap-2 rounded-full px-3.5 font-medium whitespace-nowrap ${
            option.value === value ? "bg-white/14" : "text-muted hover:text-ink"
          }`}
        >
          {option.label}
        </button>
      ))}
    </div>
  );
}

interface CheckProps {
  label: string;
  checked: boolean;
  disabled?: boolean;
  onChange: (checked: boolean) => void;
}

export const Check = ({ label, checked, disabled, onChange }: CheckProps) => (
  <input
    type="checkbox"
    aria-label={label}
    checked={checked}
    disabled={disabled}
    onChange={(event) => onChange(event.target.checked)}
    className="toggle"
  />
);

interface NameFieldProps {
  label: string;
  initial?: string;
  placeholder?: string;
  onSubmit: (name: string) => void;
  onCancel: () => void;
}

/** How a field to write in looks. */
export const FIELD = "rounded-2xl bg-white/7 px-3.5 py-2 select-text placeholder:text-faint";

/** A name edited in place: Return or clicking away keeps it, Escape does not. */
export function NameField({ label, initial = "", placeholder, onSubmit, onCancel }: NameFieldProps) {
  const [value, setValue] = useState(initial);
  const done = useRef(false);
  const finish = (keep: boolean) => {
    if (done.current) return;
    done.current = true;
    const name = value.trim();
    if (keep && name && name !== initial) onSubmit(name);
    else onCancel();
  };
  return (
    <input
      autoFocus
      aria-label={label}
      value={value}
      placeholder={placeholder}
      maxLength={80}
      onFocus={(event) => event.target.select()}
      onChange={(event) => setValue(event.target.value)}
      onBlur={() => finish(true)}
      onKeyDown={(event) => {
        if (event.key === "Enter") {
          event.preventDefault(); // It would also send the form that the name is a part of.
          finish(true);
        }
        if (event.key === "Escape") finish(false);
      }}
      className={`${FIELD} w-64 py-1 font-sans text-[13px] font-normal`}
    />
  );
}

export interface MenuItem {
  label: string;
  onSelect: () => void;
  destructive?: boolean;
}

export function Menu({ label, items }: { label: string; items: MenuItem[] }) {
  const [open, setOpen] = useState(false);
  const root = useRef<HTMLDivElement>(null);
  const trigger = useRef<HTMLButtonElement>(null);

  useEffect(() => {
    if (!open) return;
    root.current?.querySelector<HTMLElement>("[role=menuitem]")?.focus();
    const onPointerDown = (event: PointerEvent) => {
      if (!root.current?.contains(event.target as Node)) setOpen(false);
    };
    document.addEventListener("pointerdown", onPointerDown);
    return () => document.removeEventListener("pointerdown", onPointerDown);
  }, [open]);

  const onKeyDown = (event: React.KeyboardEvent) => {
    if (!open) return;
    if (event.key === "Escape" || event.key === "Tab") {
      setOpen(false);
      trigger.current?.focus();
    }
    const step = { ArrowDown: 1, ArrowUp: -1 }[event.key];
    if (!step) return;
    event.preventDefault();
    const entries = [...(root.current?.querySelectorAll<HTMLElement>("[role=menuitem]") ?? [])];
    const current = entries.indexOf(document.activeElement as HTMLElement);
    entries.at((current + step) % entries.length)?.focus();
  };

  return (
    <div ref={root} className="relative" onKeyDown={onKeyDown}>
      <button
        ref={trigger}
        type="button"
        aria-label={label}
        aria-haspopup="menu"
        aria-expanded={open}
        onClick={() => setOpen(!open)}
        className="grid size-8 place-items-center rounded-full text-faint hover:bg-white/8 hover:text-ink"
      >
        <Ellipsis size={16} aria-hidden />
      </button>
      {open && (
        <div
          role="menu"
          aria-label={label}
          className="absolute top-full right-0 z-20 mt-1 min-w-48 rounded-[18px] bg-raised p-1.5 font-sans text-[13px] font-normal shadow-xl ring-1 shadow-black/60 ring-white/14"
        >
          {items.map((item) => (
            <button
              key={item.label}
              type="button"
              role="menuitem"
              onClick={() => {
                setOpen(false);
                item.onSelect();
              }}
              className={`block w-full rounded-xl px-3 py-[7px] text-left whitespace-nowrap hover:bg-white/8 focus:bg-white/8 focus:outline-none ${
                item.destructive ? "text-failed" : ""
              }`}
            >
              {item.label}
            </button>
          ))}
        </div>
      )}
    </div>
  );
}
