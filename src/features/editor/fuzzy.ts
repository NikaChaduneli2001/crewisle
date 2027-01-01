/** How well the letters of `wanted` are found in a path, in their order. Undefined if they are not. */
export function score(wanted: string, path: string): number | undefined {
  const [letters, text] = [wanted.toLowerCase().replaceAll(" ", ""), path.toLowerCase()];
  if (!letters) return 0;
  const name = text.lastIndexOf("/") + 1;
  // In the name alone it counts for more than all over the path.
  const inName = scoreFrom(letters, text, path, name);
  return inName === undefined ? scoreFrom(letters, text, path, 0) : inName + 100;
}

function scoreFrom(letters: string, text: string, path: string, start: number) {
  const whole = text.indexOf(letters, start);
  let sum = whole === start ? 60 : whole > 0 ? 30 : 0;
  let last = -2;
  let at = start;
  for (const letter of letters) {
    at = text.indexOf(letter, at);
    if (at < 0) return undefined;
    if (at === last + 1) sum += 5;
    if (at === start || /[/._\- ]/.test(text[at - 1] ?? "") || /[a-z0-9][A-Z]/.test(path.slice(at - 1, at + 1))) sum += 8;
    last = at++;
  }
  return sum - (path.length - start) / 20;
}

/** The best ones first. Those that fit as well stay in their order. */
export function best<T>(wanted: string, all: T[], textOf: (it: T) => string, count: number): T[] {
  return all
    .flatMap((it) => {
      const points = score(wanted, textOf(it));
      return points === undefined ? [] : [{ it, points }];
    })
    .sort((a, b) => b.points - a.points)
    .slice(0, count)
    .map(({ it }) => it);
}
