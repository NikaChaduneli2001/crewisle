import { Activity, Bot, Brain, CircleUser, Folder, Settings, type LucideIcon } from "lucide-react";
import { useLive } from "../hooks/useLive";
import { listApprovals, listMemory } from "../services/backend";
import { PAGES, useNavigation, type Page } from "../store/navigation";

const ITEMS: Record<Page, { label: string; icon: LucideIcon }> = {
  agents: { label: "Agents", icon: Bot },
  projects: { label: "Projects", icon: Folder },
  accounts: { label: "Accounts", icon: CircleUser },
  memory: { label: "Memory", icon: Brain },
  activity: { label: "Activity", icon: Activity },
  settings: { label: "Settings", icon: Settings },
};

/** The pages, at the top right of the window. A dot is on what waits for you. */
export function Navigation() {
  const { page, open } = useNavigation();
  const waiting = useLive(listApprovals, "approvals:changed").data?.length ?? 0;
  const memory = useLive(listMemory, "memory:changed").data ?? [];
  // What came up only once may never come up again, so it does not call for attention.
  const guesses = memory.filter((entry) => entry.status === "suggested" && entry.seen > 1).length;
  const badges: Partial<Record<Page, { count: number; meaning: string }>> = {
    agents: { count: waiting, meaning: "waiting for approval" },
    memory: { count: guesses, meaning: "to confirm" },
  };
  return (
    <nav aria-label="Pages" className="absolute top-2.5 right-4 z-10 flex">
      {PAGES.map((id, index) => {
        const { label, icon: Icon } = ITEMS[id];
        const badge = badges[id];
        const news = badge && badge.count > 0 ? `${badge.count} ${badge.meaning}` : undefined;
        return (
          <button
            key={id}
            type="button"
            aria-label={label}
            aria-current={page === id ? "page" : undefined}
            title={`${label} (⌘${index + 1})${news ? `, ${news}` : ""}`}
            onClick={() => open(id)}
            className={`relative grid h-8 w-8.5 place-items-center rounded-[11px] ${
              page === id ? "bg-white/8 text-ink" : "text-faint hover:text-ink"
            }`}
          >
            <Icon size={16} strokeWidth={1.9} aria-hidden />
            {news && (
              <span
                role="img"
                aria-label={news}
                className="absolute top-1 right-1 size-[7px] rounded-full bg-waiting"
              />
            )}
          </button>
        );
      })}
    </nav>
  );
}
