import { ChevronDown, ChevronRight, Folder as FolderIcon, FolderOpen } from "lucide-react";
import { useEffect, useMemo, useRef, useState, type MouseEvent, type ReactNode } from "react";
import type { Item } from "../../types";
import { UnsavedDot } from "../code/Counts";
import { foldersAbove, nameOf, toTree, type Folder } from "../code/tree";
import { FileBadge } from "./FileBadge";

/** In pixels. */
const [INDENT, STEP] = [10, 12];

export const LETTERS: Record<Item["kind"], { letter: string; label: string; tone: string }> = {
  added: { letter: "A", label: "New", tone: "text-added" },
  modified: { letter: "M", label: "Changed", tone: "text-modified" },
  deleted: { letter: "D", label: "Deleted", tone: "text-removed" },
  renamed: { letter: "R", label: "Renamed", tone: "text-renamed" },
  conflict: { letter: "!", label: "Has a conflict", tone: "text-waiting" },
};

export function Letter({ kind }: { kind: Item["kind"] }) {
  const { letter, label, tone } = LETTERS[kind];
  return (
    <span role="img" aria-label={label} title={label} className={`w-3 shrink-0 text-center font-mono text-[11px] font-semibold ${tone}`}>
      {letter}
    </span>
  );
}

/** A place in the tree where a name is being written. */
export interface Naming {
  /** The folder that something new is made in, or what is renamed. */
  path: string;
  what: "file" | "folder" | "name";
}

interface Props {
  label: string;
  paths: string[];
  /** Empty folders, which no file tells of. */
  folders?: string[];
  changed?: Map<string, { kind: Item["kind"] }>;
  unsaved?: string[];
  shown?: string;
  /** Goes before the letter. */
  noteOf?: (path: string) => ReactNode;
  onOpen: (path: string, keep: boolean) => void;
  onMenu?: (event: MouseEvent, path: string, isFolder: boolean) => void;
  naming?: Naming;
  onName?: (name: string | undefined) => void;
}

/** Files in their folders. One is opened with a click, and stays open with two. */
export function FileTree(props: Props) {
  const { label, paths, folders = [], changed, unsaved = [], shown, noteOf, onOpen, onMenu, naming, onName } = props;
  const [open, setOpen] = useState(() => new Set(shown ? foldersAbove(shown) : []));
  const root = useMemo(() => {
    // A folder without files is known by a file without a name.
    const tree = toTree([...paths, ...folders.map((folder) => `${folder}/`)]);
    const clean = (it: Folder): Folder => ({ ...it, folders: it.folders.map(clean), files: it.files.filter((path) => !path.endsWith("/")) });
    return clean(tree);
  }, [paths, folders]);
  const touched = useMemo(
    () => new Set([...(changed?.keys() ?? [])].flatMap(foldersAbove)),
    [changed],
  );
  const list = useRef<HTMLDivElement>(null);

  // Wherever it was chosen, it can be seen in the tree.
  useEffect(() => {
    if (shown) setOpen((open) => new Set([...open, ...foldersAbove(shown)]));
  }, [shown]);
  useEffect(() => {
    if (naming && naming.what !== "name") setOpen((open) => new Set([...open, naming.path, ...foldersAbove(`${naming.path}/`)]));
  }, [naming]);
  useEffect(() => {
    list.current?.querySelector("[aria-current]")?.scrollIntoView?.({ block: "nearest" });
  }, [shown]);

  const toggle = (path: string) =>
    setOpen((open) => {
      const next = new Set(open);
      if (!next.delete(path)) next.add(path);
      return next;
    });
  const guides = (depth: number) => ({
    paddingLeft: INDENT + depth * STEP,
    backgroundImage: depth > 0 ? `repeating-linear-gradient(90deg, #ffffff12 0 1px, transparent 1px ${STEP}px)` : undefined,
    backgroundSize: `${depth * STEP}px 100%`,
    backgroundPosition: `${INDENT + 6}px 0`,
    backgroundRepeat: "no-repeat",
  });
  const field = (depth: number, initial = "") => (
    <NameInput key="name" depth={depth} initial={initial} label={naming?.what === "folder" ? "Name of the folder" : "Name of the file"} onDone={onName} />
  );

  const file = (path: string, depth: number) => {
    if (naming?.what === "name" && naming.path === path) return field(depth, nameOf(path));
    const kind = changed?.get(path)?.kind;
    return (
      <button
        key={path}
        type="button"
        aria-current={path === shown || undefined}
        title={path}
        onClick={() => onOpen(path, false)}
        onDoubleClick={() => onOpen(path, true)}
        onContextMenu={(event) => onMenu?.(event, path, false)}
        style={guides(depth)}
        className={`flex h-[23px] w-full items-center gap-1.5 rounded-md pr-2 text-left ${
          path === shown ? "bg-white/10" : "hover:bg-white/5"
        } ${kind ? LETTERS[kind].tone : "text-[#cfd5e2]"}`}
      >
        <span className="w-[13px] shrink-0" />
        <FileBadge path={path} />
        <span className={`flex-1 truncate ${kind === "deleted" ? "line-through" : ""}`}>{nameOf(path)}</span>
        {unsaved.includes(path) && <UnsavedDot />}
        {noteOf?.(path)}
        {kind && <Letter kind={kind} />}
      </button>
    );
  };
  const folder = (it: Folder, depth: number): ReactNode => {
    const isOpen = open.has(it.path);
    const [Chevron, Icon] = isOpen ? [ChevronDown, FolderOpen] : [ChevronRight, FolderIcon];
    return (
      <div key={it.path}>
        {naming?.what === "name" && naming.path === it.path ? (
          field(depth, nameOf(it.path))
        ) : (
          <button
            type="button"
            aria-expanded={isOpen}
            title={it.path}
            onClick={() => toggle(it.path)}
            onContextMenu={(event) => onMenu?.(event, it.path, true)}
            style={guides(depth)}
            className={`flex h-[23px] w-full items-center gap-1.5 rounded-md pr-2 text-left hover:bg-white/5 ${touched.has(it.path) ? "text-modified" : ""}`}
          >
            <Chevron size={13} aria-hidden className="shrink-0 text-faint" />
            <Icon size={14} strokeWidth={1.8} aria-hidden className="ml-[3px] shrink-0 text-muted" />
            <span className="truncate">{it.name}</span>
          </button>
        )}
        {isOpen && inside(it, depth + 1)}
      </div>
    );
  };
  const inside = (it: Folder, depth: number) => (
    <>
      {naming && naming.what !== "name" && naming.path === it.path && field(depth)}
      {it.folders.map((inner) => folder(inner, depth))}
      {it.files.map((path) => file(path, depth))}
    </>
  );
  return (
    <nav ref={list} aria-label={label} className="min-h-0 flex-1 overflow-y-auto px-1.5 pb-3" onContextMenu={(event) => onMenu?.(event, "", true)}>
      {inside(root, 0)}
    </nav>
  );
}

interface NameInputProps {
  depth: number;
  initial: string;
  label: string;
  onDone?: (name: string | undefined) => void;
}

/** Return keeps the name. Escape does not, and neither does clicking away from an empty one. */
function NameInput({ depth, initial, label, onDone }: NameInputProps) {
  const [name, setName] = useState(initial);
  const isOver = useRef(false);
  const finish = (keep: boolean) => {
    if (isOver.current) return;
    isOver.current = true;
    const wanted = name.trim();
    onDone?.(keep && wanted && wanted !== initial ? wanted : undefined);
  };
  return (
    <div style={{ paddingLeft: INDENT + depth * STEP + 19 }} className="py-px pr-1.5">
      <input
        autoFocus
        aria-label={label}
        value={name}
        spellCheck={false}
        onFocus={({ target }) => target.setSelectionRange(0, initial.lastIndexOf(".") > 0 ? initial.lastIndexOf(".") : initial.length)}
        onChange={(event) => setName(event.target.value)}
        onBlur={() => finish(true)}
        onKeyDown={(event) => {
          event.stopPropagation();
          if (event.key === "Enter") finish(true);
          if (event.key === "Escape") finish(false);
        }}
        className="h-[21px] w-full rounded bg-white/10 px-1.5 outline-1 outline-accent/70 select-text"
      />
    </div>
  );
}
