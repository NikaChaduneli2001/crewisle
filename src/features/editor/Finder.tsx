import { CornerDownLeft, GitBranch } from "lucide-react";
import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { chooseBranch, getLayout, openFile, activeTab } from "../../store/editor";
import type { Branch } from "../../types";
import { folderOf, nameOf } from "../code/tree";
import { FileBadge } from "./FileBadge";
import { best } from "./fuzzy";
import { getActive } from "./sessions";
import { findSymbols } from "./symbols";
import { MARKS } from "./useSymbols";

const MAX_FOUND = 60;
const MAX_BRANCHES = 5;

interface Entry {
  key: string;
  icon: ReactNode;
  name: string;
  note?: string;
  choose: (beside: boolean) => void;
}

interface Props {
  agentId: string;
  /** What stands in it at first: nothing for files, "@" for names in the file, ":" for its lines. */
  initial: string;
  paths: string[];
  branches: Branch[];
  onClose: () => void;
}

/** Goes to a file, a branch, or a place in the file that is open. */
export function Finder({ agentId, initial, paths, branches, onClose }: Props) {
  const [text, setText] = useState(initial);
  const [at, setAt] = useState(0);
  const list = useRef<HTMLDivElement>(null);
  // Before the field takes the keyboard.
  const [active] = useState(getActive);
  const [former] = useState(() => document.activeElement);

  const found = useMemo<Entry[]>(() => {
    const layout = getLayout(agentId);
    const tab = activeTab(layout);
    const go = (line: number) => active && tab && openFile(agentId, tab, { spot: { line } });
    if (text.startsWith(":")) {
      const line = Number.parseInt(text.slice(1), 10);
      const last = active?.text.split("\n").length ?? 0;
      if (!active || !(line > 0)) return [];
      return [{ key: "line", icon: <CornerDownLeft size={13} />, name: `Line ${Math.min(line, last)}`, note: active.path, choose: () => go(line) }];
    }
    if (text.startsWith("@")) {
      const symbols = active ? findSymbols(active.text, active.path) : [];
      return best(text.slice(1), symbols, (symbol) => symbol.name, MAX_FOUND).map((symbol) => {
        const [mark, color] = MARKS[symbol.kind];
        return {
          key: `${symbol.line} ${symbol.name}`,
          icon: <b className="font-mono text-[11px]" style={{ color }}>{mark}</b>,
          name: symbol.name,
          note: `Line ${symbol.line}`,
          choose: () => go(symbol.line),
        };
      });
    }
    // "login.ts:24" goes to the line too.
    const [, wanted = "", line] = /^(.*?)(?::(\d*))?$/.exec(text) ?? [];
    const open = layout.groups.flatMap(({ tabs }) => tabs).filter((it) => !it.of && it !== tab).map((it) => it.path);
    const files = wanted.trim() ? paths : [...new Set([...open, ...paths])];
    const toFile = (path: string): Entry => ({
      key: `file ${path}`,
      icon: <FileBadge path={path} />,
      name: nameOf(path),
      note: folderOf(path),
      choose: (beside) => openFile(agentId, { path }, { keep: true, beside, spot: line ? { line: Number(line) } : undefined }),
    });
    const toBranch = ({ name, time }: Branch): Entry => ({
      key: `branch ${name}`,
      icon: <GitBranch size={13} className="text-renamed" />,
      name,
      note: "Look at this branch",
      choose: () => chooseBranch(agentId, { id: name, label: name, kind: "branch", time }),
    });
    return [
      ...best(wanted, files, (path) => path, MAX_FOUND).map(toFile),
      ...(wanted.trim() ? best(wanted, branches, (branch) => branch.name, MAX_BRANCHES).map(toBranch) : []),
    ];
  }, [agentId, active, text, paths, branches]);

  useEffect(() => {
    list.current?.querySelector("[aria-selected=true]")?.scrollIntoView?.({ block: "nearest" });
  }, [at, found]);

  const leave = () => {
    onClose();
    if (former instanceof HTMLElement) former.focus();
  };
  const choose = (entry: Entry | undefined, beside: boolean) => {
    if (!entry) return;
    onClose();
    // The code takes the keyboard when it shows the place.
    active?.view.focus();
    entry.choose(beside);
  };
  return (
    <div className="absolute inset-0 z-40" onPointerDown={({ target, currentTarget }) => target === currentTarget && leave()}>
      <div
        role="dialog"
        aria-label="Find"
        className="mx-auto mt-2 flex max-h-[70%] w-[min(600px,calc(100%-48px))] flex-col overflow-hidden rounded-2xl bg-raised shadow-2xl ring-1 shadow-black/70 ring-white/14"
      >
        <input
          autoFocus
          role="combobox"
          aria-label="Find a file, a symbol, a branch"
          aria-expanded
          aria-controls="finder-list"
          aria-activedescendant={found[at] && `finder-${at}`}
          placeholder="Find a file or a branch. @ for names in this file, : for a line"
          value={text}
          spellCheck={false}
          onChange={(event) => {
            setText(event.target.value);
            setAt(0);
          }}
          onKeyDown={(event) => {
            const step = { ArrowDown: 1, ArrowUp: -1 }[event.key];
            if (step && found.length > 0) {
              event.preventDefault();
              setAt((at + step + found.length) % found.length);
            }
            if (event.key === "Enter" && !event.nativeEvent.isComposing) {
              event.preventDefault();
              choose(found[at], event.metaKey);
            }
            if (event.key === "Escape") {
              event.stopPropagation();
              leave();
            }
          }}
          className="h-11 shrink-0 bg-transparent px-4 text-[14px] outline-none select-text placeholder:text-faint"
        />
        <div ref={list} id="finder-list" role="listbox" aria-label="What was found" className="min-h-0 overflow-y-auto border-t border-line p-1.5">
          {found.length === 0 && <p className="px-3 py-2 text-faint">{text.startsWith(":") ? "Write the number of a line." : "Nothing was found."}</p>}
          {found.map((entry, index) => (
            <div
              key={entry.key}
              id={`finder-${index}`}
              role="option"
              aria-selected={index === at}
              onPointerMove={() => index !== at && setAt(index)}
              onClick={(event) => choose(entry, event.metaKey)}
              className="flex h-7 items-center gap-2 rounded-lg px-2.5 aria-selected:bg-white/10"
            >
              <span aria-hidden className="grid w-5 shrink-0 place-items-center">{entry.icon}</span>
              <span className="shrink-0">{entry.name}</span>
              <span className="min-w-0 flex-1 truncate text-[12px] text-faint">{entry.note}</span>
            </div>
          ))}
        </div>
      </div>
    </div>
  );
}
