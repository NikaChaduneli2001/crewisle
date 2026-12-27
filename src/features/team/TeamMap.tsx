import { MessageSquare } from "lucide-react";
import type { Agent, Change, Message } from "../../types";
import { Counts } from "../code/Counts";
import { Doing, doneBy, Mark, nameOf, StatusDot } from "./members";
import { LEAD, lineBetween, placesFor } from "./places";
import { pairsOf } from "./talk";

interface Props {
  /** The lead first. */
  team: Agent[];
  messages: Message[];
  changed: Change[];
  files: Record<string, string>;
  selected?: string;
  onSelect: (id: string) => void;
  /** The two whose talk is open. */
  pair?: [string, string];
  onPair: (pair: [string, string]) => void;
}

const GLOW: Partial<Record<Agent["status"], string>> = {
  running: "ring-running/60 shadow-[0_0_34px_rgb(59_130_255/0.27)]",
  starting: "ring-running/60",
  failed: "ring-failed/60",
};

/** Who is in the team, who talks with whom and how much, and where it is stuck. */
export function TeamMap({ team, messages, changed, files, selected, onSelect, pair, onPair }: Props) {
  const [lead, ...helpers] = team;
  const places = placesFor(helpers.length);
  const at = new Map(team.map((agent, index) => [agent.id, index === 0 ? LEAD : places[index - 1]!]));
  const lines = pairsOf(messages).flatMap(({ ids, messages }) => {
    const [a, b] = ids.map((id) => at.get(id));
    if (!a || !b) return []; // One of them is gone.
    const isOpen = !!pair && ids.every((id) => pair.includes(id));
    return [{ ids, count: messages.length, isOpen, withLead: ids.includes(lead!.id), ...lineBetween(a, b) }];
  });
  const rows = Math.max(3, Math.ceil(helpers.length / 3) + 1);
  return (
    <div className="map min-h-0 flex-1 overflow-y-auto">
      <div className="relative h-full" style={{ minHeight: rows * 118 }}>
        {/* The places are in percent, and so are the lines. */}
        <svg aria-hidden viewBox="0 0 100 100" preserveAspectRatio="none" className="absolute inset-0 size-full" fill="none">
          {helpers.map((helper) => (
            <path
              key={helper.id}
              d={lineBetween(LEAD, at.get(helper.id)!).path}
              stroke="#ffffff26"
              strokeWidth="1.5"
              vectorEffect="non-scaling-stroke"
            />
          ))}
          {lines
            .filter((line) => !line.withLead || line.isOpen)
            .map(({ ids, path, isOpen }) => (
              <path
                key={ids.join(" ")}
                d={path}
                stroke={isOpen ? "#74dcff" : "#74dcff77"}
                strokeWidth={isOpen ? 3 : 2}
                vectorEffect="non-scaling-stroke"
              />
            ))}
        </svg>
        {lines.map(({ ids, count, middle, isOpen }) => {
          const names = ids.map((id) => nameOf(team.find((agent) => agent.id === id)!)).join(" and ");
          return (
            <button
              key={ids.join(" ")}
              type="button"
              aria-pressed={isOpen}
              aria-label={`${names}: ${count === 1 ? "1 message" : `${count} messages`}`}
              title={names}
              onClick={() => onPair(ids)}
              style={{ left: `${middle.x}%`, top: `${middle.y}%` }}
              className={`absolute flex h-7 -translate-1/2 items-center gap-1.5 rounded-full px-3 font-semibold tabular-nums ring-4 ring-[#090c13] ${
                isOpen ? "bg-running text-canvas" : "bg-[#151b27] text-muted hover:bg-[#1f2738] hover:text-ink"
              }`}
            >
              <MessageSquare size={12} aria-hidden />
              {count}
            </button>
          );
        })}
        {team.map((agent) => {
          const { x, y } = at.get(agent.id)!;
          const waits = !!agent.waitingSince;
          const done = doneBy(agent, changed, files);
          const isSelected = agent.id === selected;
          const edge = waits
            ? "bg-[#1d1812] ring-waiting shadow-[0_0_40px_rgb(255_131_71/0.27)]"
            : `bg-[#10141d] ${GLOW[agent.status] ?? "ring-white/11"}`;
          return (
            <button
              key={agent.id}
              type="button"
              aria-current={isSelected || undefined}
              title={agent.purpose ?? undefined}
              onClick={() => onSelect(agent.id)}
              style={{ left: `${x}%`, top: `${y}%` }}
              className={`absolute flex h-[98px] w-[min(262px,30%)] -translate-1/2 items-center gap-3 rounded-[20px] px-4 text-left ring-[1.5px] ring-inset hover:brightness-125 ${edge} ${
                isSelected ? "outline-2 outline-offset-3 outline-ink/60" : ""
              }`}
            >
              <Mark who={agent} size={40} />
              <span className="min-w-0 flex-1">
                <span className="flex items-center gap-2">
                  <span className="flex-1 truncate text-[14.5px] font-semibold">{nameOf(agent)}</span>
                  <StatusDot agent={agent} />
                </span>
                <span className={`block truncate text-[12.5px]/[19px] ${waits ? "text-waiting" : "text-muted"}`}>
                  <Doing agent={agent} />
                </span>
                <span className="flex gap-2 truncate text-[12px]/[18px] text-faint">
                  {agent.question ? (
                    <span className="truncate text-waiting">{agent.question}</span>
                  ) : done.count > 0 ? (
                    <>
                      {done.count === 1 ? "1 file" : `${done.count} files`}
                      <Counts added={done.added} removed={done.removed} />
                    </>
                  ) : (
                    <span className="truncate">
                      {agent.purpose ?? (helpers.length === 1 ? "Brought in 1 agent" : `Brought in ${helpers.length} agents`)}
                    </span>
                  )}
                </span>
              </span>
            </button>
          );
        })}
      </div>
    </div>
  );
}
