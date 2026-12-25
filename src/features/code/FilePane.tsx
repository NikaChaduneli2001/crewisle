import { FileDiff, FileCode, type LucideIcon } from "lucide-react";
import { useCallback, type ReactNode } from "react";
import { useLive } from "../../hooks/useLive";
import { readFile } from "../../services/backend";
import type { Change, Content, Since } from "../../types";
import { CodeView } from "./CodeView";
import { Counts } from "./Counts";
import { DiffView } from "./DiffView";
import { folderOf, nameOf } from "./tree";

const NOT_SHOWN: Record<Exclude<Content["kind"], "text" | "missing">, string> = {
  binary: "This file is not text, so there is nothing to read here.",
  too_large: "This file is too large to show here.",
  submodule: "This is another repository inside this one.",
};

interface Props {
  agentId: string;
  since: Since;
  path: string;
  /** What happened to the file, if anything. */
  change?: Change;
  /** The latest look at the agent's folder. With each one the file is read again. */
  version: unknown;
  /** Shows only what changed, on two sides or one. Without it the whole file is shown. */
  diff?: "split" | "unified";
  /** Goes to the other way to look at the file. */
  onSwitch?: () => void;
}

/** One file, with its name above it. */
export function FilePane({ agentId, since, path, change, version, diff, onSwitch }: Props) {
  const oldPath = change?.oldPath ?? null;
  const load = useCallback(
    async () => ({ path, sides: await readFile(agentId, since, path, oldPath) }),
    // `version` is not used, but asks for a new look.
    [agentId, since, path, oldPath, version],
  );
  const { data, error } = useLive(load);
  const sides = data?.path === path ? data.sides : undefined;

  let content: ReactNode = null;
  if (error) {
    content = <Remark>{error}</Remark>;
  } else if (sides) {
    const { before, after } = sides;
    const odd = [after, before].find((side) => side.kind !== "text" && side.kind !== "missing");
    if (odd) {
      content = <Remark>{NOT_SHOWN[odd.kind as keyof typeof NOT_SHOWN]}</Remark>;
    } else if (before.kind === "missing" && after.kind === "missing") {
      content = <Remark>This file is no longer there.</Remark>;
    } else if (diff && textOf(before) === textOf(after)) {
      content = <Remark>{change?.oldPath ? "It was only renamed." : "What it says is the same as before."}</Remark>;
    } else if (diff) {
      // With one side alone, the other one would only take room.
      const split = diff === "split" && before.kind === "text" && after.kind === "text";
      content = (
        <DiffView key={`${path} ${split}`} path={path} before={textOf(before)} after={textOf(after)} split={split} />
      );
    } else if (after.kind === "missing") {
      content = <CodeView key={`${path} deleted`} path={path} text={textOf(before)} />;
    } else {
      // In a new file all lines are new, which needs no marks.
      content = (
        <CodeView key={path} path={path} text={textOf(after)} before={before.kind === "text" ? before.text : undefined} />
      );
    }
  }
  return (
    <section aria-label={path} className="flex min-w-0 flex-1 flex-col">
      <header className="flex h-10 shrink-0 items-center gap-3 border-b border-line px-4">
        <p className="min-w-0 truncate font-mono text-[12px] select-text" title={path}>
          {change?.oldPath && <span className="text-faint">{change.oldPath} → </span>}
          <span className="text-faint">{folderOf(path) && `${folderOf(path)}/`}</span>
          {nameOf(path)}
        </p>
        {diff && change && <Counts added={change.added} removed={change.removed} />}
        {!diff && change?.kind === "deleted" && <span className="shrink-0 text-removed">Deleted. This is how it was</span>}
        <span className="flex-1" />
        {onSwitch && (
          <SwitchButton icon={diff ? FileCode : FileDiff} onClick={onSwitch}>
            {diff ? "Whole file" : "Only changes"}
          </SwitchButton>
        )}
      </header>
      <div className="min-h-0 flex-1">{content}</div>
    </section>
  );
}

const textOf = (content: Content) => (content.kind === "text" ? content.text : "");

const Remark = ({ children }: { children: ReactNode }) => <p className="px-5 py-4 text-muted">{children}</p>;

const SwitchButton = ({ icon: Icon, onClick, children }: { icon: LucideIcon; onClick: () => void; children: string }) => (
  <button
    type="button"
    onClick={onClick}
    className="flex shrink-0 items-center gap-1.5 rounded-full px-2 py-1 text-muted hover:bg-white/8 hover:text-ink"
  >
    <Icon size={14} aria-hidden />
    {children}
  </button>
);
