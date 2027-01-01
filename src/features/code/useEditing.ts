import { confirm } from "@tauri-apps/plugin-dialog";
import { useCallback, useLayoutEffect, useMemo } from "react";
import { useAction } from "../../hooks/useAction";
import { useCommand } from "../../hooks/useCommand";
import { saveFile } from "../../services/backend";
import { getEdit, isUnsaved, knows, setEdit, useEdit } from "../../store/edits";
import type { Content, Sides } from "../../types";
import { unified } from "./editor";
import { follow, type FileState } from "./merge";

export const textOf = (content: Content) => (content.kind === "text" ? unified(content.text) : "");

/**
 * One file with what the person makes of it, while an agent may be at the same file. Where several
 * are on screen, ⌘S is only for the one that `hasKeyboard`.
 */
export function useEditing(agentId: string, path: string, sides: Sides | undefined, onSaved: () => void, hasKeyboard = true) {
  const { run, busy, error } = useAction();
  const kept = useEdit(agentId, path);
  const file = useMemo<FileState | undefined>(
    () => sides && { text: textOf(sides.after), version: sides.version },
    [sides],
  );
  const edit = useMemo(() => (kept && file ? follow(kept, file) : kept), [kept, file]);
  useLayoutEffect(() => {
    if (edit !== kept) setEdit(agentId, path, edit);
  }, [agentId, path, edit, kept]);

  const isChanged = isUnsaved(edit);
  const isKnown = !file || !edit || knows(edit, file.version);
  /** The file is another by now, in the same lines. */
  const isBehind = !busy && isChanged && !isKnown;

  const save = useCallback(
    () =>
      run(async () => {
        const mine = getEdit(agentId, path);
        if (!mine || !file) return;
        // The state that was last seen. When the edit is behind that, saving it is the person's choice.
        const seen = mine.former?.includes(file.version) ? mine.version : file.version;
        const version = await saveFile(agentId, path, mine.text, seen);
        const latest = getEdit(agentId, path);
        if (version === null) {
          if (latest) setEdit(agentId, path, { ...latest, former: undefined });
          onSaved();
          throw new Error("The file has changed just now, so yours was not saved. Look at it, and save again.");
        }
        // Without one, the file was already seen with what was saved.
        if (latest) {
          setEdit(agentId, path, { text: latest.text, base: mine.text, version, former: [...(mine.former ?? []), seen] });
        }
        onSaved();
      }),
    [run, agentId, path, file, onSaved],
  );
  const canSave = hasKeyboard && isChanged && !isBehind && !busy;
  useCommand("s", useCallback(() => void (canSave && save()), [canSave, save]));

  const discard = async () => {
    const confirmed = await confirm("The file stays as it is on the disk.", {
      title: `Discard what you changed in ${path}?`,
      kind: "warning",
      okLabel: "Discard",
    });
    if (confirmed) setEdit(agentId, path);
  };

  const canEdit = !!sides && (sides.version !== null || (isChanged && sides.after.kind === "missing"));
  const change = (text: string) => {
    if (file) setEdit(agentId, path, { base: file.text, version: file.version, ...getEdit(agentId, path), text });
  };
  return {
    text: edit?.text ?? file?.text ?? "",
    /** What the file says without the edit. */
    saved: file?.text ?? "",
    change: canEdit ? change : undefined,
    isChanged,
    isBehind,
    busy,
    error,
    save,
    discard,
  };
}
