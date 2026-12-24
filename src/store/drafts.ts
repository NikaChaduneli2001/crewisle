import { create } from "zustand";

/** Tasks that are written but not sent, by the agent they are for. They last while the app is open. */
const useDrafts = create<Record<string, string>>(() => ({}));

export const NEW_TASK = "new task";

export const setDraft = (key: string, text: string) => useDrafts.setState({ [key]: text });

export const clearDrafts = () => useDrafts.setState({}, true);

export function useDraft(key: string) {
  const text = useDrafts((drafts) => drafts[key] ?? "");
  return [text, (next: string) => setDraft(key, next)] as const;
}
