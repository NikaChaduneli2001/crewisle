/** Where an agent stands on the map, in percent of its size. */
export interface Place {
  x: number;
  y: number;
}

/** A small team stands around its lead, so that no line crosses a third one. */
const LEAD: Place = { x: 50, y: 15 };
const AROUND: Place[][] = [
  [],
  [{ x: 50, y: 62 }],
  [{ x: 26, y: 62 }, { x: 74, y: 62 }],
  [{ x: 18, y: 50 }, { x: 82, y: 50 }, { x: 50, y: 82 }],
  [{ x: 18, y: 48 }, { x: 82, y: 48 }, { x: 32, y: 83 }, { x: 68, y: 83 }],
];
const IN_ROW = 3;

export interface Plan {
  /** The lead first. */
  places: Place[];
  /** How many rows there are, if the team is too large to stand around its lead. */
  rows?: number;
}

/** The places of a lead and its helpers. More than a few stand below it in rows of the same height. */
export function placesFor(helpers: number): Plan {
  const around = AROUND[helpers];
  if (around) return { places: [LEAD, ...around] };
  const rows = Math.ceil(helpers / IN_ROW) + 1;
  const middle = (row: number) => ((row + 0.5) * 100) / rows;
  const below = Array.from({ length: helpers }, (_, index) => {
    const row = Math.floor(index / IN_ROW);
    const here = Math.min(IN_ROW, helpers - row * IN_ROW);
    return { x: (100 / here) * ((index % IN_ROW) + 0.5), y: middle(row + 1) };
  });
  return { places: [{ x: 50, y: middle(0) }, ...below], rows };
}

/**
 * A line that leaves one downwards and reaches the other from above. Beside each other they hang through.
 * `middle` is where the number of messages stands. Between rows that is the gap above the lower one,
 * where it covers nobody.
 */
export function lineBetween(a: Place, b: Place, rows?: number) {
  const isBeside = Math.abs(a.y - b.y) < 1;
  const sag = isBeside ? (rows ? 66 / rows : 14) : 0;
  const bend = (a.y + b.y) / 2 + sag;
  const path = `M${a.x} ${a.y}C${a.x} ${bend} ${b.x} ${bend} ${b.x} ${b.y}`;
  if (!rows) return { path, middle: { x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 + sag * 0.75 } };
  const [upper, lower] = a.y < b.y ? [a, b] : [b, a];
  const gap = 50 / rows;
  if (isBeside) return { path, middle: { x: (a.x + b.x) / 2, y: a.y + gap } };
  // The line stands almost upright there.
  return { path, middle: { x: lower.x + (upper.x - lower.x) * share(gap / (lower.y - upper.y)), y: lower.y - gap } };
}

/** How far a line still is to the side of its end, where `left` of its height is left. */
function share(left: number) {
  // Its height goes by 1.5t - 1.5t² + t³ and its way to the side by 3t² - 2t³, both from the end.
  let [low, high] = [0, 1];
  for (let step = 0; step < 20; step++) {
    const t = (low + high) / 2;
    if (1.5 * t - 1.5 * t * t + t ** 3 < left) low = t;
    else high = t;
  }
  return 3 * low ** 2 - 2 * low ** 3;
}
