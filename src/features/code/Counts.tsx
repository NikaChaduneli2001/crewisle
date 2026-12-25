import type { Change } from "../../types";

/** How many lines came and went. */
export function Counts({ added, removed }: { added: number | null; removed: number | null }) {
  if (!added && !removed) return null;
  return (
    <span className="flex shrink-0 gap-1.5 font-mono text-[11.5px] tabular-nums">
      {!!added && (
        <span className="text-added">
          <span className="sr-only">Added </span>+{added}
        </span>
      )}
      {!!removed && (
        <span className="text-removed">
          <span className="sr-only">Removed </span>−{removed}
        </span>
      )}
    </span>
  );
}

export const UnsavedDot = () => (
  <span role="img" aria-label="Not saved" title="Not saved" className="size-[7px] shrink-0 rounded-full bg-ink" />
);

export const KINDS: Record<Change["kind"], { letter: string; label: string; tone: string }> = {
  added: { letter: "A", label: "New", tone: "text-added" },
  modified: { letter: "M", label: "Changed", tone: "text-modified" },
  deleted: { letter: "D", label: "Deleted", tone: "text-removed" },
  renamed: { letter: "R", label: "Renamed", tone: "text-renamed" },
};

export function KindLetter({ kind }: { kind: Change["kind"] }) {
  const { letter, label, tone } = KINDS[kind];
  return (
    <span role="img" aria-label={label} title={label} className={`w-3 shrink-0 text-center font-mono text-[11px] font-semibold ${tone}`}>
      {letter}
    </span>
  );
}
