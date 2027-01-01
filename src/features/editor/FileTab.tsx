import { useCallback, useEffect, useState, type ReactNode } from "react";
import { useKept } from "../../hooks/useLive";
import { readFile } from "../../services/backend";
import { knows, useEdit } from "../../store/edits";
import { keepTab, openFile, takeSpot, useLayout, type Tab } from "../../store/editor";
import type { Agent, Item } from "../../types";
import { DiffView } from "../code/DiffView";
import { BehindBar, NOT_SHOWN, Remark } from "../code/FilePane";
import { nameOf } from "../code/tree";
import { textOf, useEditing } from "../code/useEditing";
import { kindOf } from "../results/kinds";
import { Picture } from "../results/Viewer";
import { BarButton, Crumbs } from "./Bar";
import { CodeArea } from "./CodeArea";
import { toneOf } from "./Ring";

interface Props {
  /** Tells the tab from the same file in the other group. */
  name: string;
  agentId: string;
  tab: Tab;
  /** What is not committed of it. */
  item?: Item;
  /** Another one after each look at the folder. With each the file is read again. */
  look: unknown;
  /** It is the one with the keyboard. */
  isActive: boolean;
  /** Those that work in this folder. */
  agents: Agent[];
  onFocus: () => void;
  onSaved: () => void;
}

/** A file as it is in the folder, to be changed. Give it the tab's name as its key. */
export function FileTab({ name, agentId, tab, item, look, isActive, agents, onFocus, onSaved }: Props) {
  const { path, isDiff = false, since } = tab;
  const { scope, oldPath } = since ?? { scope: "commit" as const, oldPath: item?.oldPath ?? null };
  // `look` is not used, but asks for a new one.
  const load = useCallback(() => readFile(agentId, scope, path, oldPath), [agentId, scope, path, oldPath, look]);
  const { data, isFormer, error, reload } = useKept(`file ${agentId} ${scope} ${path}\0${oldPath}`, load);
  // An edit is joined with what is new in the file, which must not be something older than it.
  const edited = useEdit(agentId, path);
  const sides = isFormer && data && edited && !knows(edited, data.version) ? undefined : data;
  const lookAgain = useCallback(() => {
    void reload();
    onSaved();
  }, [reload, onSaved]);
  const file = useEditing(agentId, path, sides, lookAgain, isActive);
  const { text, saved, isChanged, isBehind, busy } = file;
  const { spot } = useLayout(agentId);
  const [comparing, setComparing] = useState(false);
  useEffect(() => {
    if (!isBehind) setComparing(false);
  }, [isBehind]);
  const edit = file.change && ((text: string) => {
    keepTab(agentId, tab.key);
    file.change?.(text);
  });
  const writers = agents.filter(({ writing }) => writing?.now && writing.path === path);

  let content: ReactNode = null;
  if (error && !data) {
    content = <Remark>{error}</Remark>;
  } else if (sides) {
    const { before, after } = sides;
    const old = before.kind === "text" ? textOf(before) : undefined;
    const isGone = after.kind === "missing" && !isChanged;
    const mode = edit ? "edited" : "read";
    if (after.kind === "binary" && kindOf(path) === "picture") {
      content = (
        <div className="grid h-full place-items-center overflow-auto p-6">
          <Picture agentId={agentId} path={path} about={nameOf(path)} changed={Number(sides.version) || 0} />
        </div>
      );
    } else if (after.kind !== "text" && after.kind !== "missing") {
      content = <Remark>{NOT_SHOWN[after.kind]}</Remark>;
    } else if (isGone && old === undefined) {
      content = <Remark>This file is no longer there.</Remark>;
    } else if (isBehind && comparing) {
      content = <DiffView key={`${mode} comparing`} path={path} before={saved} after={text} split onEdit={edit} />;
    } else if (isDiff && before.kind !== "text" && before.kind !== "missing") {
      content = <Remark>{NOT_SHOWN[before.kind]}</Remark>;
    } else if (isDiff && (old ?? "") === text) {
      content = <Remark>{oldPath ? "It was only renamed." : `What it says is the same as ${since ? "before" : "in the last commit"}.`}</Remark>;
    } else if (isDiff) {
      const split = old !== undefined && !isGone;
      content = <DiffView key={`${mode} ${split}`} path={path} before={old ?? ""} after={text} split={split} onEdit={edit} />;
    } else {
      content = (
        <CodeArea
          key={`${mode} ${isGone}`}
          name={`${name}\0${mode} ${isGone}`}
          agentId={agentId}
          path={path}
          text={isGone ? (old ?? "") : text}
          // In a new file all lines are new, which needs no marks.
          before={isGone ? undefined : old}
          saved={isChanged ? saved : undefined}
          onEdit={edit}
          writers={writers.map((agent) => ({ name: agent.name, line: agent.writing!.line, tone: toneOf(agent) }))}
          isActive={isActive}
          onFocus={onFocus}
          takeSpot={() => takeSpot(agentId, path)}
          spot={spot?.path === path ? spot : undefined}
        />
      );
    }
  }
  const isReadOnly = sides?.after.kind === "text" && !edit;
  return (
    <>
      <Crumbs agentId={agentId} path={path} isActive={isActive} writers={writers}>
        {item?.kind === "deleted" && !isChanged && <span className="shrink-0 text-removed">Deleted. This is how it was</span>}
        {isReadOnly && <span title="It is a link, is protected, or is not in UTF-8.">Read only</span>}
        {isChanged && !isBehind && (
          <>
            <BarButton disabled={busy} onClick={() => void file.discard()}>
              Discard
            </BarButton>
            <BarButton title="⌘S" disabled={busy} onClick={() => void file.save()}>
              Save
            </BarButton>
          </>
        )}
        {(isDiff || item) && (
          <BarButton pressed={isDiff} onClick={() => openFile(agentId, { path, isDiff: !isDiff || undefined }, { keep: !tab.isPreview })}>
            {isDiff ? "Whole file" : "Only changes"}
          </BarButton>
        )}
      </Crumbs>
      {(file.error ?? (data && error)) && (
        <p role="alert" className="shrink-0 border-b border-line bg-failed/12 px-4 py-2 text-failed select-text">
          {file.error ?? error}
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
      <div className="min-h-0 flex-1" onPointerDown={onFocus}>
        {content}
      </div>
    </>
  );
}
