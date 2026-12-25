import { Change, diff } from "@codemirror/merge";

/** Texts that have little in common are compared less exactly, and take no time either. */
const LINES = { scanLimit: 10_000, timeout: 100 };
const CHARACTERS = { scanLimit: 500, timeout: 100 };
/** Each line is written as one character, without those that only count in pairs. */
const [PAIRS_FROM, PAIRS] = [0xd800, 0x800];
const MAX_LINES = 0x10000 - PAIRS;

const linesOf = (text: string) => text.match(/[^\n]*\n|[^\n]+$/g) ?? [];

/** Where each line starts, and where the last one ends. */
function startsOf(lines: string[]) {
  const starts = [0];
  for (const line of lines) starts.push(starts.at(-1)! + line.length);
  return starts;
}

/** Compares whole lines, as Git does, and characters only within the lines that changed. */
export function compare(a: string, b: string): readonly Change[] {
  const codes = new Map<string, number>();
  const encode = (lines: string[]) =>
    lines
      .map((line) => {
        const code = codes.get(line) ?? codes.size;
        codes.set(line, code);
        return String.fromCharCode(code < PAIRS_FROM ? code : code + PAIRS);
      })
      .join("");
  const [linesA, linesB] = [linesOf(a), linesOf(b)];
  const [textA, textB] = [encode(linesA), encode(linesB)];
  if (codes.size > MAX_LINES) return diff(a, b, CHARACTERS);

  const [startsA, startsB] = [startsOf(linesA), startsOf(linesB)];
  return diff(textA, textB, LINES).flatMap((lines) => {
    const [fromA, toA] = [startsA[lines.fromA]!, startsA[lines.toA]!];
    const [fromB, toB] = [startsB[lines.fromB]!, startsB[lines.toB]!];
    if (fromA === toA || fromB === toB) return new Change(fromA, toA, fromB, toB);
    return diff(a.slice(fromA, toA), b.slice(fromB, toB), CHARACTERS).map(
      (it) => new Change(fromA + it.fromA, fromA + it.toA, fromB + it.fromB, fromB + it.toB),
    );
  });
}

/** Has the editor compare in this way too. */
export const BY_LINES = { override: compare };
