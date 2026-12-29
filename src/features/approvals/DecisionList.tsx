import { DayGroups, time } from "../../components/EventList";
import { useNavigation } from "../../store/navigation";
import type { Decision } from "../../types";

const ANSWERS = {
  approved: ["Approved", "text-ink"],
  rejected: ["Rejected", "text-failed"],
  expired: ["Not answered", "text-faint"],
} as const;
const PLACES = { approvals: "in the app", island: "on the island", terminal: "in the terminal" };

/** What agents asked for, and what you answered. */
export function DecisionList({ decisions }: { decisions: Decision[] }) {
  const openAgent = useNavigation((navigation) => navigation.openAgent);
  return (
    <DayGroups items={decisions}>
      {(decision) => {
        const [answer, tone] = ANSWERS[decision.status];
        return (
          <li key={decision.id} className="flex items-start gap-4 px-1.5 py-2.5">
            <time dateTime={decision.createdAt} className="shrink-0 text-faint tabular-nums">
              {time.format(new Date(decision.createdAt))}
            </time>
            <div className="min-w-0 flex-1">
              <p>{decision.title}</p>
              {decision.detail && (
                <p className="mt-0.5 font-mono text-[12px] break-words text-muted select-text">{decision.detail}</p>
              )}
            </div>
            <div className="shrink-0 text-right">
              <p>
                <span className={tone}>{answer}</span>
                {decision.via && <span className="text-muted"> {PLACES[decision.via]}</span>}
              </p>
              <button
                type="button"
                onClick={() => openAgent(decision.agentId)}
                className="mt-0.5 text-muted hover:text-ink"
              >
                {decision.agentName}
                {decision.projectName && ` in ${decision.projectName}`}
              </button>
            </div>
          </li>
        );
      }}
    </DayGroups>
  );
}
