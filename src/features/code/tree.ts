export interface Folder {
  path: string;
  /** Folders with nothing but one other folder in them share a line, such as `src/main`. */
  name: string;
  folders: Folder[];
  files: string[];
}

const { compare } = new Intl.Collator(undefined, { numeric: true, sensitivity: "base" });

export const nameOf = (path: string) => path.slice(path.lastIndexOf("/") + 1);
export const folderOf = (path: string) => path.slice(0, Math.max(0, path.lastIndexOf("/")));

export function toTree(paths: Iterable<string>): Folder {
  const root: Folder = { path: "", name: "", folders: [], files: [] };
  const known = new Map([["", root]]);
  const open = (path: string): Folder => {
    const existing = known.get(path);
    if (existing) return existing;
    const folder: Folder = { path, name: nameOf(path), folders: [], files: [] };
    known.set(path, folder);
    open(folderOf(path)).folders.push(folder);
    return folder;
  };
  for (const path of paths) open(folderOf(path)).files.push(path);
  return arrange(root);
}

function arrange(folder: Folder): Folder {
  folder.folders = folder.folders.map((inner) => arrange(shorten(inner))).sort((a, b) => compare(a.name, b.name));
  folder.files.sort((a, b) => compare(nameOf(a), nameOf(b)));
  return folder;
}

function shorten(folder: Folder): Folder {
  let last = folder;
  let { name } = folder;
  while (last.files.length === 0 && last.folders.length === 1) {
    last = last.folders[0]!;
    name += `/${last.name}`;
  }
  return { ...last, name };
}

/** Every folder that a file is in. */
export function foldersAbove(path: string): string[] {
  const parts = path.split("/").slice(0, -1);
  return parts.map((_, index) => parts.slice(0, index + 1).join("/"));
}
