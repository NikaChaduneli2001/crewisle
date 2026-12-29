import { File, FileCode, FileImage, FileSpreadsheet, FileText, type LucideIcon } from "lucide-react";

/** How a file is shown: written out, as a table, a picture or code, or only by its name. */
export type FileKind = "markdown" | "table" | "picture" | "plain" | "code" | "other";

const KINDS: Record<Exclude<FileKind, "code">, string[]> = {
  markdown: ["md", "markdown"],
  table: ["csv", "tsv"],
  picture: ["png", "jpg", "jpeg", "gif", "webp", "avif", "bmp", "svg"],
  plain: ["txt", "log", "text"],
  other: [
    ..."pdf doc docx odt pages rtf epub xls xlsx ods numbers ppt pptx key".split(" "),
    ..."zip gz tar dmg heic tiff mp3 m4a wav aac mp4 mov avi sqlite db".split(" "),
  ],
};
const SHEETS = ["csv", "tsv", "xls", "xlsx", "ods", "numbers"];

export const endingOf = (path: string) => /\.([^./]+)$/.exec(path)?.[1]?.toLowerCase() ?? "";

export function kindOf(path: string): FileKind {
  const ending = endingOf(path);
  const [kind] = Object.entries(KINDS).find(([, endings]) => endings.includes(ending)) ?? ["code"];
  return kind as FileKind;
}

export function iconOf(path: string): LucideIcon {
  if (SHEETS.includes(endingOf(path))) return FileSpreadsheet;
  const kind = kindOf(path);
  if (kind === "picture") return FileImage;
  if (kind === "code") return FileCode;
  return kind === "other" && !["pdf", "doc", "docx", "odt", "pages", "rtf", "epub"].includes(endingOf(path)) ? File : FileText;
}

/** The one to show first: the latest that is meant to be read, and only then what was needed to make it. */
export const bestOf = <T extends { path: string }>(files: T[]) =>
  files.find(({ path }) => kindOf(path) !== "code") ?? files[0];
