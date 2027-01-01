import { confirm } from "@tauri-apps/plugin-dialog";
import { ChevronDown, ChevronRight, FilePlus, FolderPlus } from "lucide-react";
import { useMemo, useState, type MouseEvent } from "react";
import { create } from "zustand";
import { ProviderMark } from "../../components/ProviderMark";
import { useAction } from "../../hooks/useAction";
import { useStored } from "../../hooks/useStored";
import { makeFile, renameFile, trashFile } from "../../services/backend";
import { setEdit, useUnsaved } from "../../store/edits";
import { activeTab, dropTabs, moveTabs, openFile, useLayout } from "../../store/editor";
import type { Agent } from "../../types";
import { folderOf, nameOf } from "../code/tree";
import { FileTree, type Naming } from "./FileTree";
import { Heading, IconButton, Problem, useContextMenu } from "./parts";
import { moveEdits } from "./saving";
import type { FolderState } from "./useFolder";
import { MARKS, useSymbols } from "./useSymbols";

/** Folders that were made here and have nothing in them yet, which no list of files tells of. */
const useMade = create<Record<string, string[]>>(() => ({}));
const NONE: string[] = [];

interface Props {
  agentId: string;
  folder: FolderState;
  /** Which agent changed each file last. */
  hands: Record<string, string>;
  agents: Agent[];
}

const join = (folder: string, name: string) => (folder ? `${folder}/${name}` : name);

/** Everything in the folder, and what the file on screen defines. */
export function FilesSide({ agentId, folder, hands, agents }: Props) {
  const { files, changed, reload } = folder;
  const { run, error } = useAction();
  const { open, menu } = useContextMenu();
  const unsaved = useUnsaved(agentId);
  const made = useMade((all) => all[agentId] ?? NONE);
  const layout = useLayout(agentId);
  const tab = activeTab(layout);
  const shown = tab?.of ? undefined : tab?.path;
  const [naming, setNaming] = useState<Naming>();
  const paths = useMemo(
    () => [...new Set([...(files?.paths ?? []), ...changed.keys(), ...unsaved])],
    [files, changed, unsaved],
  );

  const keep = (path: string, keepMade: boolean) =>
    useMade.setState((all) => {
      const others = (all[agentId] ?? NONE).filter((it) => it !== path);
      return { [agentId]: keepMade ? [...others, path] : others };
    });
  const begin = (what: "file" | "folder", path = shown ? folderOf(shown) : "") => setNaming({ what, path });
  const finish = (name?: string) => {
    setNaming(undefined);
    if (!naming || !name) return;
    const { what, path } = naming;
    void run(async () => {
      if (what === "name") {
        const to = join(folderOf(path), name);
        await renameFile(agentId, path, to);
        moveEdits(agentId, unsaved, path, to);
        moveTabs(agentId, path, to);
        if (made.includes(path)) {
          keep(path, false);
          keep(to, true);
        }
      } else {
        const full = join(path, name);
        await makeFile(agentId, full, what === "folder");
        if (what === "folder") keep(full, true);
        else openFile(agentId, { path: full }, { keep: true });
      }
      await reload();
    });
  };
  const trash = async (path: string, isFolder: boolean) => {
    const isSure = await confirm(isFolder ? "Everything in it goes along. You can put it back from there." : "You can put it back from there.", {
      title: `Move ${nameOf(path)} to the Trash?`,
      kind: "warning",
      okLabel: "Move to Trash",
    });
    if (!isSure) return;
    await run(async () => {
      await trashFile(agentId, path);
      for (const it of unsaved) if (it === path || it.startsWith(`${path}/`)) setEdit(agentId, it);
      dropTabs(agentId, path);
      keep(path, false);
      await reload();
    });
  };

  const showMenu = (event: MouseEvent, path: string, isFolder: boolean) => {
    const inside = isFolder ? path : folderOf(path);
    const isGone = changed.get(path)?.kind === "deleted";
    open(event, [
      ...(!isFolder && !isGone ? [{ label: "Open beside", onSelect: () => openFile(agentId, { path }, { beside: true, keep: true }) }] : []),
      ...(!isFolder && changed.has(path)
        ? [{ label: "Show what changed", onSelect: () => openFile(agentId, { path, isDiff: true }) }]
        : []),
      { label: "New file", onSelect: () => begin("file", inside) },
      { label: "New folder", onSelect: () => begin("folder", inside) },
      ...(path
        ? [
            { label: "Copy path", onSelect: () => void run(() => navigator.clipboard.writeText(path)) },
            ...(isGone
              ? []
              : [
                  { label: "Rename", onSelect: () => setNaming({ what: "name", path }) },
                  { label: "Move to Trash", destructive: true, onSelect: () => void trash(path, isFolder) },
                ]),
          ]
        : []),
    ]);
  };
  const face = (path: string) => {
    const agent = changed.has(path) && agents.find((it) => it.id === hands[path]);
    return agent ? (
      <span title={`${agent.name} changed it last`} className="shrink-0">
        <ProviderMark provider={agent.provider} size={agent.provider === "claude" ? 8 : 12} />
      </span>
    ) : null;
  };

  return (
    <>
      <Heading title="Files">
        <IconButton icon={FilePlus} label="New file" onClick={() => begin("file")} />
        <IconButton icon={FolderPlus} label="New folder" onClick={() => begin("folder")} />
      </Heading>
      <Problem>{error ?? folder.error}</Problem>
      {files && (
        <FileTree
          label="Files"
          paths={paths}
          folders={made}
          changed={changed}
          unsaved={unsaved}
          shown={shown}
          noteOf={face}
          onOpen={(path, keep) => openFile(agentId, { path }, { keep })}
          onMenu={showMenu}
          naming={naming}
          onName={finish}
        />
      )}
      {files?.more && <p className="px-4 py-2 text-[12px] text-faint">There are more files than are listed here.</p>}
      <Outline hasFile={!!tab} onGo={(path, line) => openFile(agentId, { ...tab, path }, { spot: { line } })} />
      {menu}
    </>
  );
}

/** The names in the file that is open, if all of it is shown. */
function Outline({ hasFile, onGo }: { hasFile: boolean; onGo: (path: string, line: number) => void }) {
  const { path, symbols, around } = useSymbols();
  const [isOpen, setOpen] = useStored("crewisle.outline", ["open", "closed"]);
  const Chevron = isOpen === "open" ? ChevronDown : ChevronRight;
  const current = around.at(-1);
  return (
    <section aria-label="Outline" className="flex max-h-[38%] shrink-0 flex-col border-t border-line">
      <button
        type="button"
        aria-expanded={isOpen === "open"}
        onClick={() => setOpen(isOpen === "open" ? "closed" : "open")}
        className="flex h-8 shrink-0 items-center gap-1 px-2.5 text-[11px] font-semibold tracking-[0.06em] text-muted uppercase hover:text-ink"
      >
        <Chevron size={13} aria-hidden /> Outline
      </button>
      {isOpen === "open" && (
        <div className="min-h-0 overflow-y-auto px-1.5 pb-2">
          {symbols.length === 0 && (
            <p className="px-5 pb-1 text-[12px] text-faint">
              {path ? "Nothing in this file has a name." : hasFile ? "It is listed when the whole file is shown." : "No file is open."}
            </p>
          )}
          {symbols.map((symbol) => {
            const [mark, color] = MARKS[symbol.kind];
            return (
              <button
                key={`${symbol.line} ${symbol.name}`}
                type="button"
                aria-current={symbol === current || undefined}
                onClick={() => onGo(path, symbol.line)}
                style={{ paddingLeft: 20 + symbol.indent * 5 }}
                className="flex h-[22px] w-full items-center gap-2 rounded-md pr-2 text-left text-muted hover:bg-white/5 aria-[current]:text-ink"
              >
                <b aria-hidden className="w-3 shrink-0 text-center font-mono text-[11px]" style={{ color }}>
                  {mark}
                </b>
                <span className="truncate">{symbol.name}</span>
              </button>
            );
          })}
        </div>
      )}
    </section>
  );
}
