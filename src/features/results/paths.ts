import { folderOf } from "../code/tree";

export const isWeb = (to: string) => /^(https?:|mailto:)/i.test(to);

/** Which file a link in another one leads to. None if that is outside of the folder they are in. */
export function beside(path: string, to: string) {
  const [plain = ""] = to.split(/[?#]/, 1);
  let name = plain;
  try {
    name = decodeURIComponent(plain);
  } catch {
    // It has a percent sign that stands for itself.
  }
  if (!name || name.startsWith("/") || /^[a-z][a-z\d+.-]*:/i.test(name)) return undefined;
  const parts = folderOf(path).split("/").filter(Boolean);
  for (const part of name.split("/")) {
    if (part === "..") {
      if (!parts.pop()) return undefined;
    } else if (part && part !== ".") parts.push(part);
  }
  return parts.join("/") || undefined;
}
