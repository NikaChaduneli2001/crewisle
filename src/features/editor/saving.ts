import { saveFile } from "../../services/backend";
import { getEdit, isUnsaved, setEdit } from "../../store/edits";

/** Saves what is not saved yet, and returns the files that were changed by someone else meanwhile. */
export async function saveAll(agentId: string, paths: string[]) {
  const left: string[] = [];
  for (const path of paths) {
    const mine = getEdit(agentId, path);
    if (!mine || !isUnsaved(mine)) continue;
    const version = await saveFile(agentId, path, mine.text, mine.version);
    if (version === null) {
      left.push(path);
      continue;
    }
    const latest = getEdit(agentId, path);
    if (latest) {
      setEdit(agentId, path, { text: latest.text, base: mine.text, version, former: [...(mine.former ?? []), mine.version] });
    }
  }
  return left;
}

/** What is not saved follows a file or folder that was renamed. */
export function moveEdits(agentId: string, unsaved: string[], from: string, to: string) {
  for (const path of unsaved) {
    if (path !== from && !path.startsWith(`${from}/`)) continue;
    setEdit(agentId, to + path.slice(from.length), getEdit(agentId, path));
    setEdit(agentId, path);
  }
}
