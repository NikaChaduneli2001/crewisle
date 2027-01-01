const [MINUTE, HOUR, DAY] = [60, 3600, 86_400];

/** How long ago something was, in short, such as "3 weeks". `time` is in seconds since 1970. */
export function howLong(time: number, now = Date.now() / 1000) {
  const since = Math.max(0, now - time);
  const count = (size: number, name: string) => {
    const number = Math.floor(since / size);
    return `${number} ${name}${number === 1 ? "" : "s"}`;
  };
  if (since < MINUTE) return "now";
  if (since < HOUR) return `${Math.floor(since / MINUTE)} min`;
  if (since < DAY) return count(HOUR, "hour");
  if (since < 14 * DAY) return count(DAY, "day");
  if (since < 60 * DAY) return count(7 * DAY, "week");
  if (since < 730 * DAY) return count(30.44 * DAY, "month");
  return count(365.25 * DAY, "year");
}

export const aWhileAgo = (time: number, now?: number) => {
  const long = howLong(time, now);
  return long === "now" ? "just now" : `${long} ago`;
};
