/** Where an agent stands on the map, in percent of its size. */
export interface Place {
  x: number;
  y: number;
}

export const LEAD: Place = { x: 50, y: 15 };

/** As many as an agent can bring in for one task. They stand around, so that no line crosses a third one. */
const AROUND: Record<number, Place[]> = {
  1: [{ x: 50, y: 62 }],
  2: [{ x: 26, y: 62 }, { x: 74, y: 62 }],
  3: [{ x: 18, y: 50 }, { x: 82, y: 50 }, { x: 50, y: 82 }],
  4: [{ x: 18, y: 48 }, { x: 82, y: 48 }, { x: 32, y: 83 }, { x: 68, y: 83 }],
};
const IN_ROW = 3;

/** The places of the helpers. With those of earlier tasks there can be many, which stand in rows. */
export function placesFor(count: number): Place[] {
  const around = AROUND[count];
  if (around) return around;
  const rows = Math.ceil(count / IN_ROW);
  return Array.from({ length: count }, (_, index) => {
    const row = Math.floor(index / IN_ROW);
    const here = Math.min(IN_ROW, count - row * IN_ROW);
    return {
      x: (100 / here) * ((index % IN_ROW) + 0.5),
      y: 42 + (row * 46) / Math.max(1, rows - 1),
    };
  });
}

/** A line that leaves one downwards and reaches the other from above. Beside each other they hang through. */
export function lineBetween(a: Place, b: Place) {
  const sag = Math.abs(a.y - b.y) < 1 ? 14 : 0;
  const middle = (a.y + b.y) / 2 + sag;
  return {
    path: `M${a.x} ${a.y}C${a.x} ${middle} ${b.x} ${middle} ${b.x} ${b.y}`,
    /** Its middle, where the number of messages stands. */
    middle: { x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 + sag * 0.75 },
  };
}
