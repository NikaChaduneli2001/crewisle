import { confirm } from "@tauri-apps/plugin-dialog";
import { useCallback, type ReactNode } from "react";
import { Button } from "../../components/Controls";
import { useKept } from "../../hooks/useLive";
import { readBranchFile } from "../../services/backend";
import { isUnsaved, setEdit, useEdit } from "../../store/edits";
import { openFile, type Revision, type Tab } from "../../store/editor";
import { DiffView } from "../code/DiffView";
import { NOT_SHOWN, Remark } from "../code/FilePane";
import { textOf } from "../code/useEditing";
import { aWhileAgo } from "./ago";
import { CodeArea } from "./CodeArea";

interface Props {
  name: string;
  agentId: string;
  tab: Tab & { of: Revision };
  /** The branch that is checked out. */
  current: string | null;
  look: unknown;
  isActive: boolean;
  onFocus: () => void;
}

const nothing = () => undefined;

/** A file as it is on another branch, or was at a commit. It is only looked at. */
export function RevisionTab({ name, agentId, tab, current, look, isActive, onFocus }: Props) {
  const { path, of, isDiff = false } = tab;
  // `look` is not used, but asks for a new one: the file here is the other side of it.
  const load = useCallback(() => readBranchFile(agentId, of.id, path), [agentId, of.id, path, look]);
  const { data, error } = useKept(`file ${agentId} ${of.id}\0${path}`, load);
  const edit = useEdit(agentId, path);
  const here = current ?? "this folder";

  const takeOver = async () => {
    if (data?.before.kind !== "text") return;
    if (isUnsaved(edit)) {
      const isSure = await confirm("What you changed in it and did not save would be lost.", {
        title: `Put this in place of your ${path}?`,
        kind: "warning",
        okLabel: "Replace",
      });
      if (!isSure) return;
    }
    // As if it were typed, so it can be looked at before it is saved.
    setEdit(agentId, path, { text: textOf(data.before), base: textOf(data.after), version: data.version });
    openFile(agentId, { path }, { keep: true });
  };

  let content: ReactNode = null;
  if (error) {
    content = <Remark>{error}</Remark>;
  } else if (data) {
    const { before, after } = data;
    const odd = [before, ...(isDiff ? [after] : [])].find((side) => side.kind !== "text" && side.kind !== "missing");
    if (odd) content = <Remark>{NOT_SHOWN[odd.kind as keyof typeof NOT_SHOWN]}</Remark>;
    else if (isDiff && textOf(before) === textOf(after) && before.kind === after.kind) content = <Remark>It is the same here.</Remark>;
    else if (isDiff) {
      const split = before.kind === "text" && after.kind === "text";
      content = <DiffView key={String(split)} path={path} before={textOf(before)} after={textOf(after)} split={split} />;
    } else if (before.kind === "missing") content = <Remark>There is no such file in {of.label}.</Remark>;
    else {
      content = (
        <CodeArea name={name} agentId={agentId} path={path} text={textOf(before)} writers={[]} isActive={isActive} onFocus={onFocus} takeSpot={nothing} />
      );
    }
  }
  const canTake = data?.before.kind === "text" && (data.version !== null || data.after.kind === "missing");
  return (
    <>
      <div className="flex min-h-10 shrink-0 items-center gap-2 border-b border-line bg-renamed/8 py-1 pr-2 pl-4">
        <p className="min-w-0 flex-1 truncate">
          {isDiff ? (
            <>
              On the left as it was in <b className="text-renamed">{of.label}</b>
              <span className="text-muted">, on the right as it is here.</span>
            </>
          ) : (
            <>
              As it was in <b className="text-renamed">{of.label}</b>{" "}
              <span className="text-muted">{aWhileAgo(of.time)}. You only look: nothing is switched.</span>
            </>
          )}
        </p>
        <span className="flex shrink-0 gap-1.5 [&_button]:h-7 [&_button]:px-3 [&_button]:text-[12px]">
          <Button onClick={() => openFile(agentId, { path, of, isDiff: !isDiff || undefined }, { keep: !tab.isPreview })}>
            {isDiff ? "Only look at it" : `Compare with ${here}`}
          </Button>
          <Button disabled={!canTake} title="Puts it into your file, which you then save" onClick={() => void takeOver()}>
            Take this file over
          </Button>
        </span>
      </div>
      <div className="min-h-0 flex-1" onPointerDown={onFocus}>
        {content}
      </div>
    </>
  );
}
