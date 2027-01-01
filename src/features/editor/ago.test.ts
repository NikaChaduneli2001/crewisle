import { expect, test } from "vitest";
import { aWhileAgo, howLong } from "./ago";

const DAY = 86_400;

test("tells how long ago something was", () => {
  const since = (seconds: number) => howLong(10 * 365 * DAY - seconds, 10 * 365 * DAY);
  expect([30, 240, 3600, 5 * 3600, DAY, 13 * DAY, 21 * DAY, 62 * DAY, 800 * DAY].map(since)).toEqual([
    "now", "4 min", "1 hour", "5 hours", "1 day", "13 days", "3 weeks", "2 months", "2 years",
  ]);
  expect([aWhileAgo(1000, 1010), aWhileAgo(1000, 1300)]).toEqual(["just now", "5 min ago"]);
  // The clock of whoever committed it may go ahead of this one.
  expect(howLong(2000, 1000)).toBe("now");
});
