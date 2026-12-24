import { create } from "zustand";

export const PAGES = ["agents", "projects", "accounts", "memory", "activity", "settings"] as const;
export type Page = (typeof PAGES)[number];

const LAST_PAGE = "crewisle.lastPage";

export function lastOpenedPage(): Page {
  const stored = localStorage.getItem(LAST_PAGE);
  return PAGES.find((page) => page === stored) ?? "agents";
}

/** Cmd+1 to Cmd+6 open the pages in their order, Cmd+N a new task, and Cmd+, Settings. */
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
  /** The project that is open, on the Projects page. */
  projectId?: string;
  /** A new task is being written there, for a project if it was begun from one. */
  newTask?: { projectId?: string };
}

interface Navigation extends Place {
  open: (page: Page) => void;
  openAgent: (id: string) => void;
  openProject: (id: string) => void;
  openNewTask: (projectId?: string) => void;
}

export const useNavigation = create<Navigation>((set) => {
  const go = (place: Place) => {
    localStorage.setItem(LAST_PAGE, place.page);
    set({ agentId: undefined, projectId: undefined, newTask: undefined, ...place });
  };
  return {
    page: "agents",
    open: (page) => go({ page }),
    openAgent: (agentId) => go({ page: "agents", agentId }),
    openProject: (projectId) => go({ page: "projects", projectId }),
    openNewTask: (projectId) => go({ page: "agents", newTask: { projectId } }),
  };
});
