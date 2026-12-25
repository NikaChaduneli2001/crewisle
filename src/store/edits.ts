import { create } from "zustand";
import { useShallow } from "zustand/react/shallow";

/** What the person made of a file. */
export interface Edit {
  text: string;
  /** What the file said when they began, or when it was saved last. */
  base: string;
  /** Which state of the file `base` is. Null for one that was gone. */
  version: string | null;
  /** States it had before it was saved, which a look at the file from just before still shows. */
  former?: (string | null)[];
}

/** By the agent in whose folder the file is, and by its path. They last while the app is open. */
const useEdits = create<Record<string, Record<string, Edit>>>(() => ({}));

/** Whether the edit was made with this state of the file in view, or one from after it. */
export const knows = (edit: Edit, version: string | null) =>
  edit.version === version || !!edit.former?.includes(version);

export const isUnsaved = (edit?: Edit) => !!edit && edit.text !== edit.base;

const unsavedIn = (files: Record<string, Edit> = {}) => Object.keys(files).filter((path) => isUnsaved(files[path]));

export const getEdit = (agentId: string, path: string) => useEdits.getState()[agentId]?.[path];

/** Without an edit, the file is as it is on the disk. */
export const setEdit = (agentId: string, path: string, edit?: Edit) =>
  useEdits.setState((edits) => {
    const { [path]: _, ...others } = edits[agentId] ?? {};
    return { [agentId]: edit ? { ...others, [path]: edit } : others };
  });

export const forgetEdits = (agentId: string) => useEdits.setState({ [agentId]: {} });

export const clearEdits = () => useEdits.setState({}, true);

export const useEdit = (agentId: string, path: string) => useEdits((edits) => edits[agentId]?.[path]);

/** The files of an agent with changes that are not saved. */
export const useUnsaved = (agentId: string) => useEdits(useShallow((edits) => unsavedIn(edits[agentId])));

export const useUnsavedCount = () =>
  useEdits((edits) => Object.values(edits).reduce((sum, files) => sum + unsavedIn(files).length, 0));
