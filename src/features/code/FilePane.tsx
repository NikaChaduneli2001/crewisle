import { Eye, FileCode, Save, Undo2, type LucideIcon } from "lucide-react";
import { useCallback, useEffect, useState, type ReactNode } from "react";
import { Button } from "../../components/Controls";
import { useKept } from "../../hooks/useLive";
import { readFile } from "../../services/backend";
import { knows, useEdit } from "../../store/edits";
import type { Change, Content, Since } from "../../types";
import { CodeView } from "./CodeView";
import { Counts, UnsavedDot } from "./Counts";
import { DiffView } from "./DiffView";
import { folderOf, nameOf } from "./tree";
import { textOf, useEditing } from "./useEditing";

export const NOT_SHOWN: Record<Exclude<Content["kind"], "text" | "missing">, string> = {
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
  look: unknown;
  /** Shows only what changed, on two sides or one. Without it the whole file is shown. */
  diff?: "split" | "unified";
  /** Shows all of it, in the editor. */
  onWholeFile?: () => void;
  /** Shows it as it is meant to be read. */
  onRead?: () => void;
  /** Called with each change the person makes. */
  onEdit: () => void;
  /** Called when the file on the disk may be another. */
  onSaved: () => void;
}

/** One file, with its name above it. Give it the file as its key. */
export function FilePane({ agentId, since, path, change, look, diff, onWholeFile, onRead, onEdit, onSaved }: Props) {
  const oldPath = change?.oldPath ?? null;
  // `look` is not used, but asks for a new one.
  const load = useCallback(() => readFile(agentId, since, path, oldPath), [agentId, since, path, oldPath, look]);
  const { data, isFormer, error, reload } = useKept(`file ${agentId} ${since} ${path}\0${oldPath}`, load);
  // An edit is joined with what is new in the file, which must not be something older than it.
  const edited = useEdit(agentId, path);
  const sides = isFormer && data && edited && !knows(edited, data.version) ? undefined : data;
  const lookAgain = useCallback(() => {
    void reload();
    onSaved();
  }, [reload, onSaved]);
  const file = useEditing(agentId, path, sides, lookAgain);
  const { text, isChanged, isBehind } = file;
  const [comparing, setComparing] = useState(false);
  useEffect(() => {
    if (!isBehind) setComparing(false);
  }, [isBehind]);
  const edit = file.change && ((text: string) => {
    onEdit();
    file.change?.(text);
  });

  let content: ReactNode = null;
  if (error) {
    content = <Remark>{error}</Remark>;
  } else if (sides) {
    const { before, after } = sides;
    const old = before.kind === "text" ? textOf(before) : undefined;
    const isGone = after.kind === "missing" && !isChanged;
    const odd = [after, before].find((side) => side.kind !== "text" && side.kind !== "missing");
    const key = edit ? "edited" : "read";
    if (odd) {
      content = <Remark>{NOT_SHOWN[odd.kind as keyof typeof NOT_SHOWN]}</Remark>;
    } else if (isBehind && comparing) {
      content = <DiffView key={`${key} comparing`} path={path} before={file.saved} after={text} split onEdit={edit} />;
    } else if (old === undefined && isGone) {
      content = <Remark>This file is no longer there.</Remark>;
    } else if (diff && !isChanged && (old ?? "") === text) {
      content = <Remark>{change?.oldPath ? "It was only renamed." : "What it says is the same as before."}</Remark>;
    } else if (diff) {
      // With one side alone, the other one would only take room.
      const split = diff === "split" && old !== undefined && !isGone;
      content = (
        <DiffView key={`${key} ${split}`} path={path} before={old ?? ""} after={text} split={split} onEdit={edit} />
      );
    } else if (isGone) {
      content = <CodeView key="gone" path={path} text={old ?? ""} />;
    } else {
      // In a new file all lines are new, which needs no marks.
      content = <CodeView key={key} path={path} text={text} before={old} onEdit={edit} />;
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
        {isChanged && <UnsavedDot />}
        {diff && change && <Counts added={change.added} removed={change.removed} />}
        {sides?.after.kind === "text" && !edit && (
          <span className="shrink-0 text-faint" title="It is a link, is protected, or is not in UTF-8.">
            Read only
          </span>
        )}
        <span className="flex-1" />
        <div className="flex shrink-0 items-center gap-1">
          {isChanged && !isBehind && (
            <>
              <HeaderButton icon={Undo2} disabled={file.busy} onClick={() => void file.discard()}>
                Discard
              </HeaderButton>
              <HeaderButton icon={Save} title="⌘S" disabled={file.busy} onClick={() => void file.save()}>
                Save
              </HeaderButton>
            </>
          )}
          {onRead && !isChanged && (
            <HeaderButton icon={Eye} onClick={onRead}>
              Read
            </HeaderButton>
          )}
          {onWholeFile && (
            <HeaderButton icon={FileCode} onClick={onWholeFile}>
              Whole file
            </HeaderButton>
          )}
        </div>
      </header>
      {file.error && (
        <p role="alert" className="shrink-0 border-b border-line bg-failed/12 px-4 py-2 text-failed select-text">
          {file.error}
        </p>
      )}
      {isBehind && (
        <BehindBar
          isGone={sides?.after.kind === "missing"}
          comparing={comparing}
          onCompare={sides?.after.kind === "text" ? () => setComparing(!comparing) : undefined}
          onDiscard={() => void file.discard()}
          onSave={() => void file.save()}
        />
      )}
      <div className="min-h-0 flex-1">{content}</div>
    </section>
  );
}

interface BehindProps {
  isGone: boolean;
  comparing: boolean;
  onCompare?: () => void;
  onDiscard: () => void;
  onSave: () => void;
}

/** Someone else changed the same lines of a file, so the person has to choose. */
export const BehindBar = ({ isGone, comparing, onCompare, onDiscard, onSave }: BehindProps) => (
  <div role="alert" className="flex shrink-0 items-center gap-2 border-b border-line bg-waiting/10 py-1.5 pr-2 pl-4">
    <p className="min-w-0 flex-1 text-waiting">
      {isGone
        ? "This file was deleted while you were changing it."
        : comparing
          ? "On the left is the file as it is now, on the right is yours."
          : "Someone else changed the same lines meanwhile."}
    </p>
    {onCompare && (
      <Button aria-pressed={comparing} onClick={onCompare}>
        {comparing ? "Back" : "Compare"}
      </Button>
    )}
    <Button onClick={onDiscard}>Discard mine</Button>
    <Button onClick={onSave}>Save mine</Button>
  </div>
);

export const Remark = ({ children }: { children: ReactNode }) => <p className="px-5 py-4 text-muted">{children}</p>;

interface HeaderButtonProps {
  icon: LucideIcon;
  title?: string;
  disabled?: boolean;
  onClick: () => void;
  /** When its text is shown, where there may be no room for it. */
  text?: string;
  children: string;
}

export const HeaderButton = ({ icon: Icon, text = "", children, ...props }: HeaderButtonProps) => (
  <button
    type="button"
    aria-label={children}
    {...props}
    className="flex shrink-0 items-center gap-1.5 rounded-full px-2 py-1 text-muted hover:bg-white/8 hover:text-ink disabled:opacity-50"
  >
    <Icon size={14} aria-hidden />
    <span className={text}>{children}</span>
  </button>
);
