import { listen } from "@tauri-apps/api/event";
import { useEffect, useState } from "react";
import { Fallback } from "./components/Fallback";
import { Notice } from "./components/Notice";
import { Navigation } from "./components/Navigation";
import { AccountsPage } from "./features/accounts/AccountsPage";
import { AgentsPage } from "./features/agents/AgentsPage";
import { MemoryPage } from "./features/memory/MemoryPage";
import { ProjectsPage } from "./features/projects/ProjectsPage";
import { ActivityPage } from "./pages/Activity";
import { SettingsPage } from "./pages/Settings";
import { errorMessage, getSettings, noteUnsaved } from "./services/backend";
import { useUnsavedCount } from "./store/edits";
import { lastOpenedPage, pageForShortcut, useNavigation, type Page } from "./store/navigation";

const VIEWS: Record<Page, () => React.JSX.Element> = {
  agents: AgentsPage,
  projects: ProjectsPage,
  accounts: AccountsPage,
  memory: MemoryPage,
  activity: ActivityPage,
  settings: SettingsPage,
};

export function App() {
  const { page, open, openAgent, openNewTask } = useNavigation();
  const [ready, setReady] = useState(false);
  const [error, setError] = useState<string>();

  useEffect(() => {
    getSettings()
      .then((settings) => settings.startPage === "last_opened" && open(lastOpenedPage()))
      .catch((cause) => setError(errorMessage(cause)))
      .finally(() => setReady(true));
  }, [open]);

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      const target = pageForShortcut(event);
      if (!target) return;
      event.preventDefault();
      if (target !== "new task") open(target);
      else if (!useNavigation.getState().newTask) openNewTask(useNavigation.getState().projectId);
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [open, openNewTask]);

  useEffect(() => {
    const opened = listen<string>("agents:open", ({ payload }) => openAgent(payload));
    return () => void opened.then((unlisten) => unlisten());
  }, [openAgent]);

  const unsaved = useUnsavedCount();
  useEffect(() => void noteUnsaved(unsaved).catch((cause) => setError(errorMessage(cause))), [unsaved]);

  const View = VIEWS[page];
  return (
    <main className="relative h-full">
      {ready && (
        <Fallback key={page}>
          <View />
        </Fallback>
      )}
      <Navigation />
      {error && (
        <div className="absolute inset-x-10 bottom-4">
          <Notice>{error}</Notice>
        </div>
      )}
    </main>
  );
}
