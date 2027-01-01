import { ChevronDown, ChevronRight, Folder as FolderIcon, FolderOpen } from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import { UnsavedDot } from "../code/Counts";
import { foldersAbove, nameOf, toTree, type Folder } from "../code/tree";
import { iconOf } from "./kinds";

const MAX_FOUND = 200;
/** In pixels. A file has no chevron, and its icon is below that of a folder. */
const [INDENT, STEP, CHEVRON] = [8, 12, 21];
export const TREE = "flex w-60 shrink-0 flex-col border-r border-line";

interface TreeProps {
  paths: string[];
  more: boolean;
  unsaved: string[];
  shown?: string;
  onChoose: (path: string) => void;
}

/** The files of a folder, of which one is chosen. */
export function Tree({ paths, more, unsaved, shown, onChoose }: TreeProps) {
  const [wanted, setWanted] = useState("");
  const [open, setOpen] = useState(() => new Set(unsaved.flatMap(foldersAbove)));
  const root = useMemo(() => toTree(paths), [paths]);
  const text = wanted.trim().toLowerCase();
  const found = useMemo(() => (text ? paths.filter((path) => path.toLowerCase().includes(text)) : []), [paths, text]);

  // Wherever it was chosen, it can be seen in the tree.
  useEffect(() => {
    if (shown) setOpen((open) => new Set([...open, ...foldersAbove(shown)]));
  }, [shown]);

  const toggle = (path: string) =>
    setOpen((open) => {
      const next = new Set(open);
      if (!next.delete(path)) next.add(path);
      return next;
    });
  const file = (path: string, depth: number, label: string) => {
    const Icon = iconOf(path);
    return (
      <button
        key={path}
        type="button"
        aria-current={path === shown || undefined}
        title={path}
        onClick={() => onChoose(path)}
        style={{ paddingLeft: INDENT + depth * STEP + (text ? 0 : CHEVRON) }}
        className={`flex w-full items-center gap-2 rounded-lg py-[5px] pr-2.5 text-left text-muted ${
          path === shown ? "bg-white/9" : "hover:bg-white/5"
        }`}
      >
        <Icon size={14} strokeWidth={1.8} aria-hidden className="shrink-0" />
        <span className="flex-1 truncate">{label}</span>
        {unsaved.includes(path) && <UnsavedDot />}
      </button>
    );
  };
  const folder = (it: Folder, depth: number): React.ReactNode => {
    const isOpen = open.has(it.path);
    const [Chevron, Icon] = isOpen ? [ChevronDown, FolderOpen] : [ChevronRight, FolderIcon];
    return (
      <div key={it.path}>
        <button
          type="button"
          aria-expanded={isOpen}
          title={it.path}
          onClick={() => toggle(it.path)}
          style={{ paddingLeft: INDENT + depth * STEP }}
          className="flex w-full items-center gap-2 rounded-lg py-[5px] pr-2.5 text-left hover:bg-white/5"
        >
          <Chevron size={13} aria-hidden className="shrink-0 text-faint" />
          <Icon size={14} strokeWidth={1.8} aria-hidden className="shrink-0 text-muted" />
          <span className="truncate">{it.name}</span>
        </button>
        {isOpen && inside(it, depth + 1)}
      </div>
    );
  };
  const inside = (it: Folder, depth: number) => (
    <>
      {it.folders.map((inner) => folder(inner, depth))}
      {it.files.map((path) => file(path, depth, nameOf(path)))}
    </>
  );

  return (
    <nav aria-label="Files" className={TREE}>
      <input
        type="search"
        aria-label="Find a file"
        placeholder="Find a file"
        value={wanted}
        onChange={(event) => setWanted(event.target.value)}
        className="m-2 mb-0 shrink-0 appearance-none rounded-lg bg-white/7 px-2.5 py-1.5 select-text placeholder:text-faint"
      />
      <div className="min-h-0 flex-1 overflow-y-auto p-2">
        {text ? found.slice(0, MAX_FOUND).map((path) => file(path, 0, path)) : inside(root, 0)}
        {text && found.length === 0 && <p className="px-2.5 py-1.5 text-faint">No file is called that</p>}
        {(found.length > MAX_FOUND || (more && !text)) && <p className="px-2.5 py-1.5 text-faint">and more</p>}
      </div>
    </nav>
  );
}
