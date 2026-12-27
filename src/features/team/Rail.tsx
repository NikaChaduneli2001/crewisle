import { AtSign, Flag, MessagesSquare, type LucideIcon } from "lucide-react";
import type { Agent } from "../../types";
import { Doing, Mark, nameOf, StatusDot } from "./members";
import type { Show } from "./talk";

const SHOWS: [Show, string, LucideIcon][] = [
  ["all", "Everything", MessagesSquare],
  ["mine", "Only what is for me", AtSign],
  ["decisions", "Only decisions", Flag],
];

interface Props {
  team: Agent[];
  /** Whose terminal is open. */
  selected?: string;
  onSelect: (id: string) => void;
  show: Show;
  onShow: (show: Show) => void;
}

/** Who is in the team and at what, and what of their talk is shown. */
export function Rail({ team, selected, onSelect, show, onShow }: Props) {
  return (
    <div className="flex min-h-0 flex-1 flex-col gap-5 overflow-y-auto rounded-2xl bg-[#090c13] px-2 py-3 ring-1 ring-white/8 ring-inset">
      <nav aria-label="Team">
        <h2 className="px-2.5 pb-1.5 text-faint">Team</h2>
        {team.map((agent) => {
          const waits = !!agent.waitingSince;
          const tone = waits ? "bg-waiting/10 hover:bg-waiting/15" : agent.id === selected ? "bg-white/8" : "hover:bg-white/4";
          return (
            <button
              key={agent.id}
              type="button"
              aria-current={agent.id === selected || undefined}
              title={agent.purpose ?? undefined}
              onClick={() => onSelect(agent.id)}
              className={`flex w-full items-center gap-3 rounded-xl py-2 pr-3 pl-2.5 text-left ${tone} ${
                waits && agent.id === selected ? "ring-1 ring-waiting/40 ring-inset" : ""
              }`}
            >
              <Mark who={agent} size={34} />
              <span className="min-w-0 flex-1">
                <span className="block truncate font-semibold">{nameOf(agent)}</span>
                <span className={`block truncate text-[12px]/[17px] ${waits ? "text-waiting" : "text-faint"}`}>
                  <Doing agent={agent} />
                </span>
              </span>
              <StatusDot agent={agent} />
            </button>
          );
        })}
      </nav>
      <div role="group" aria-label="Show">
        <h2 className="px-2.5 pb-1.5 text-faint">Show</h2>
        {SHOWS.map(([id, label, Icon]) => (
          <button
            key={id}
            type="button"
            aria-pressed={id === show}
            onClick={() => onShow(id)}
            className={`flex w-full items-center gap-2.5 rounded-xl px-2.5 py-1.5 text-left ${
              id === show ? "bg-white/8" : "text-muted hover:bg-white/4 hover:text-ink"
            }`}
          >
            <Icon size={15} aria-hidden className="shrink-0" />
            <span className="truncate">{label}</span>
          </button>
        ))}
      </div>
    </div>
  );
}
