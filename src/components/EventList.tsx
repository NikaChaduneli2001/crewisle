import type { ReactNode } from "react";
import { useNavigation } from "../store/navigation";
import type { ActivityEvent, Agent } from "../types";
import { ProviderMark } from "./ProviderMark";

export const time = new Intl.DateTimeFormat(undefined, { hour: "2-digit", minute: "2-digit" });
const day = new Intl.DateTimeFormat(undefined, { weekday: "long", day: "numeric", month: "long" });

/** Groups what is already newest first under the local day it happened on. */
export function groupByDay<T extends { createdAt: string }>(items: T[]) {
  const groups: { day: string; items: T[] }[] = [];
  for (const item of items) {
    const label = day.format(new Date(item.createdAt));
    const last = groups.at(-1);
    if (last?.day === label) last.items.push(item);
    else groups.push({ day: label, items: [item] });
  }
  return groups;
}

interface DayGroupsProps<T> {
  items: T[];
  children: (item: T) => ReactNode;
}

export function DayGroups<T extends { createdAt: string }>({ items, children }: DayGroupsProps<T>) {
  return (
    <div className="space-y-8">
      {groupByDay(items).map((group) => (
        <section key={group.day}>
          <h3 className="mb-2 px-1.5 font-round text-[15px] font-semibold text-muted">{group.day}</h3>
          <ul className="divide-y divide-line border-y border-line">{group.items.map(children)}</ul>
        </section>
      ))}
    </div>
  );
}

const TONES: Record<string, string> = {
  "agent.completed": "bg-ink",
  "agent.reported": "bg-ink",
  "approval.requested": "bg-waiting",
  "agent.question": "bg-waiting",
  "agent.retrying": "bg-waiting",
  "tool.failed": "bg-failed",
  "tool.blocked": "bg-failed",
  "agent.failed": "bg-failed",
  "agent.error": "bg-failed",
  "agent.disconnected": "bg-failed",
};

interface EventListProps {
  events: ActivityEvent[];
  /** To show whose tool did it. */
  agents?: Agent[];
  /** Leaves out the project's name where the page already shows it. */
  inProject?: boolean;
}

export function EventList({ events, agents, inProject }: EventListProps) {
  const openAgent = useNavigation((navigation) => navigation.openAgent);
  return (
    <DayGroups items={events}>
      {(event) => {
        const agent = agents?.find((it) => it.id === event.agentId);
        const place = [event.agentName, !inProject && event.projectName].filter(Boolean).join(" in ");
        return (
          <li key={event.id} className="flex items-baseline gap-3.5 px-1.5 py-2.5">
            <time dateTime={event.createdAt} className="shrink-0 text-faint tabular-nums">
              {time.format(new Date(event.createdAt))}
            </time>
            <span
              aria-hidden
              className={`size-[7px] shrink-0 -translate-y-px self-center rounded-full ${TONES[event.kind] ?? "bg-white/20"}`}
            />
            <span className="min-w-0 flex-1 truncate">{event.summary}</span>
            {event.certainty === "inferred" && <span className="text-waiting">Inferred</span>}
            {event.agentId ? (
              <button
                type="button"
                onClick={() => openAgent(event.agentId!)}
                className="flex max-w-60 items-center gap-2 text-muted hover:text-ink"
              >
                {agent && <ProviderMark provider={agent.provider} size={12} />}
                <span className="truncate">{place}</span>
              </button>
            ) : (
              <span className="truncate text-muted">{place}</span>
            )}
          </li>
        );
      }}
    </DayGroups>
  );
}
