import { create } from "zustand";

export const PAGES = ["agents", "projects", "localhost", "accounts", "memory", "activity", "settings"] as const;
export type Page = (typeof PAGES)[number];

const LAST_PAGE = "crewisle.lastPage";

export function lastOpenedPage(): Page {
  const stored = localStorage.getItem(LAST_PAGE);
  return PAGES.find((page) => page === stored) ?? "agents";
}

/** Cmd+1 to Cmd+7 open the pages in their order, Cmd+N a new task, and Cmd+, Settings. */
export function pageForShortcut(event: Pick<KeyboardEvent, "metaKey" | "altKey" | "ctrlKey" | "shiftKey" | "key">) {
  if (!event.metaKey || event.altKey || event.ctrlKey || event.shiftKey) return undefined;
  if (event.key === ",") return "settings";
  if (event.key === "n") return "new task";
  return /^[1-9]$/.test(event.key) ? PAGES[Number(event.key) - 1] : undefined;
}

interface Place {
  page: Page;
  /** The agent that is open, on the Agents page. */
  agentId?: string;
  /** What to show of what it has made. */
  file?: string;
  /** The project that is open, on the Projects page. */
  projectId?: string;
  /** A new task is to be written there, for a project if it was begun from one. Another one each time. */
  newTask?: { projectId?: string };
  /** The agent in whose folder the editor is open, over the page. */
  editor?: string;
}

interface Navigation extends Place {
  open: (page: Page) => void;
  openAgent: (id: string, file?: string) => void;
  openProject: (id: string) => void;
  openNewTask: (projectId?: string) => void;
  openEditor: (agentId: string) => void;
  /** Goes back to the page that it was opened from. */
  leaveEditor: () => void;
}

export const useNavigation = create<Navigation>((set) => {
  const go = (place: Place) => {
    localStorage.setItem(LAST_PAGE, place.page);
    set({ agentId: undefined, file: undefined, projectId: undefined, newTask: undefined, editor: undefined, ...place });
  };
  return {
    page: "agents",
    open: (page) => go({ page }),
    openAgent: (agentId, file) => go({ page: "agents", agentId, file }),
    openProject: (projectId) => go({ page: "projects", projectId }),
    openNewTask: (projectId) => go({ page: "agents", newTask: { projectId } }),
    openEditor: (editor) => set({ editor }),
    leaveEditor: () => set({ editor: undefined }),
  };
});
