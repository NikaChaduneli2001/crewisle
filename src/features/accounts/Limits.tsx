import { useEffect, useState } from "react";
import type { Limit } from "../../types";

const NAMES = { five_hour: "5 hours", day: "Day", seven_day: "Week", month: "Month" };
const clock = new Intl.DateTimeFormat(undefined, { hour: "2-digit", minute: "2-digit" });
const weekday = new Intl.DateTimeFormat(undefined, { weekday: "short", hour: "2-digit", minute: "2-digit" });
const DAY = 24 * 60 * 60 * 1000;

/** The time, kept current to the minute while something shows it. */
function useNow() {
  const [now, setNow] = useState(Date.now);
  useEffect(() => {
    const timer = setInterval(() => setNow(Date.now()), 60_000);
    return () => clearInterval(timer);
  }, []);
  return now;
}

function moment(time: string, now: number) {
  const date = new Date(time);
  return (Math.abs(date.getTime() - now) < DAY ? clock : weekday).format(date);
}

/** What was used in a period that is over says nothing about the present one. */
const isOver = (limit: Limit, now: number) => new Date(limit.resetsAt).getTime() <= now;

const tone = (used: number) => (used >= 95 ? "failed" : used >= 80 ? "waiting" : "muted");
const TEXT = { failed: "text-failed", waiting: "text-waiting", muted: "text-muted" };

/** The color of the bar at its end, from cold to warm. Its steps are those of `--background-image-heat`. */
function heat(used: number) {
  const steps = [
    [0, 116, 220, 255],
    [36, 59, 130, 255],
    [60, 255, 131, 71],
    [100, 255, 199, 115],
  ] as const;
  const at = Math.max(
    1,
    steps.findIndex(([start]) => used <= start),
  );
  const [from, to] = [steps[at - 1]!, steps[at] ?? steps[3]];
  const share = Math.min(1, (used - from[0]) / (to[0] - from[0]));
  const [red, green, blue] = [1, 2, 3].map((part) => Math.round(from[part]! + (to[part]! - from[part]!) * share));
  return `rgb(${red} ${green} ${blue})`;
}

/** An account's limits as bars, with when each starts again. */
export function LimitBars({ limits }: { limits: Limit[] }) {
  const now = useNow();
  const latest = limits
    .map((limit) => limit.reportedAt)
    .sort()
    .at(-1);
  if (!latest) return null;
  return (
    <div>
      <dl className="flex gap-9">
        {limits.map((limit) => {
          const over = isOver(limit, now);
          const used = over ? 0 : Math.min(100, Math.round(limit.used));
          return (
            <div key={limit.period} className="max-w-xs flex-1">
              <div className="flex items-baseline justify-between gap-3">
                <dt className="text-muted">{NAMES[limit.period]}</dt>
                <dd className={`font-medium tabular-nums ${used >= 80 ? TEXT[tone(used)] : ""}`}>
                  {over ? "Started again" : `${used}% used`}
                </dd>
              </div>
              <div
                role="meter"
                aria-label={`${NAMES[limit.period]} limit`}
                aria-valuemin={0}
                aria-valuemax={100}
                aria-valuenow={used}
                className="mt-2 h-[7px] rounded-full bg-white/8"
              >
                {/* The colors belong to the whole width, and only the used part of it is seen. */}
                <div className="h-full bg-heat" style={{ clipPath: `inset(0 ${100 - used}% 0 0 round 99px)` }} />
              </div>
              <p className="mt-1.5 text-faint">
                {over ? "Since" : "Starts again"} {moment(limit.resetsAt, now)}
              </p>
            </div>
          );
        })}
      </dl>
      <p className="mt-1.5 text-faint">As of {moment(latest, now)}, from the last answer an agent got</p>
    </div>
  );
}

/** How much of the limit that is closest to its end was used, as a ring. */
export function LimitRing({ limits }: { limits: Limit[] }) {
  const now = useNow();
  const used = Math.max(-1, ...limits.filter((limit) => !isOver(limit, now)).map((limit) => limit.used));
  if (used < 0) return null;
  const around = 2 * Math.PI * 6;
  return (
    <svg width="14" height="14" viewBox="0 0 16 16" fill="none" strokeWidth="2.6" aria-hidden className="shrink-0">
      <circle cx="8" cy="8" r="6" stroke="#ffffff24" />
      <circle
        cx="8"
        cy="8"
        r="6"
        stroke={heat(used)}
        strokeLinecap="round"
        strokeDasharray={`${(around * Math.min(used, 100)) / 100} ${around}`}
        transform="rotate(-90 8 8)"
      />
    </svg>
  );
}

const OF = { five_hour: "5 hours", day: "the day", seven_day: "the week", month: "the month" };

/** How much of the limit that comes back first is used, of the account where that is the most. */
export function NextLimit({ accounts }: { accounts: Limit[][] }) {
  const now = useNow();
  const [most] = accounts
    .flatMap((limits) => limits.find((limit) => !isOver(limit, now)) ?? [])
    .sort((a, b) => b.used - a.used);
  return (
    most && (
      <span className={`tabular-nums ${most.used >= 80 ? TEXT[tone(most.used)] : ""}`}>
        , {Math.round(most.used)}% of {OF[most.period]}
      </span>
    )
  );
}

/** The same in a few words, for where there is little room. */
export function LimitText({ limits }: { limits: Limit[] }) {
  const now = useNow();
  const current = limits.filter((limit) => !isOver(limit, now));
  if (current.length === 0) return null;
  return (
    <>
      {current.map((limit, index) => (
        <span key={limit.period} className={`tabular-nums ${TEXT[tone(limit.used)]}`}>
          {index > 0 && ", "}
          {NAMES[limit.period]} {Math.round(limit.used)}%
        </span>
      ))}
    </>
  );
}
