import type { IBuffer, IBufferLine, Terminal } from "@xterm/xterm";

/** How many rows of the terminal lie below the edge of its place on the page. */
export const BELOW = 6;
/** An instruction passes through the prompt on its way, which is not worth showing. */
const SETTLE = 600;
/** What the tools show below their prompt when there is nothing special. */
const MAX_FOOTER = 3;

const BORDER = /^─{8,}/;

/** What is only suggested in a prompt is dim or gray. What someone wrote is neither. */
function isSuggestion(line: IBufferLine, from: number) {
  for (let x = from; x < line.length; x++) {
    const cell = line.getCell(x);
    if (!cell?.getChars().trim() || cell.isDim() || cell.isInverse()) continue;
    const color = cell.getFgColor();
    const [red, green, blue] = [color >> 16, (color >> 8) & 255, color & 255];
    if (!cell.isFgRGB() || Math.max(red, green, blue) - Math.min(red, green, blue) > 12 || red > 190) return false;
  }
  return true;
}

/**
 * The row of the screen on which the empty prompt of Claude Code or Codex begins, with
 * everything after it. Undefined if something is written in it, or if the tool shows anything
 * else there, such as a question.
 */
export function emptyPromptAt(buffer: IBuffer, rows: number): number | undefined {
  const line = (row: number) => (row < 0 ? undefined : buffer.getLine(buffer.baseY + row));
  const text = (row: number) => line(row)?.translateToString(true).trimEnd() ?? "";
  const isEmpty = (row: number, sign: string) => text(row).startsWith(sign) && isSuggestion(line(row)!, sign.length);

  let last = rows - 1;
  while (last >= 0 && !text(last)) last--;
  let start: number | undefined;
  for (let row = last, footer = 0; row >= 0 && footer <= MAX_FOOTER && start === undefined; row--) {
    if (BORDER.test(text(row))) {
      // Claude Code draws a line above and one below.
      if (!isEmpty(row - 1, "❯") || !BORDER.test(text(row - 2))) return undefined;
      start = row - 2;
    } else if (isEmpty(row, "›")) {
      start = row;
    } else if (text(row)) {
      footer++;
    }
  }
  while (start && !text(start - 1)) start--;
  return start;
}

interface Fold {
  /** The size, or whether the agent runs, has changed. */
  place: () => void;
  dispose: () => void;
}

/**
 * Keeps the tool's own empty prompt out of sight, because tasks are written on the island. The
 * terminal is a little higher than its place, and the prompt lies below the edge. When it is
 * needed, the terminal moves up.
 */
export function foldPrompt(view: Terminal, host: HTMLElement, isLive: () => boolean, onFold: () => void): Fold {
  let isFolded = false;
  let isWanted = false; // Someone uses the keyboard in the terminal.
  let isNew = true;
  let at = 0; // Where the prompt was last seen, which holds until it is surely gone.
  let timer = 0;

  const isFocused = () => host.contains(document.activeElement);
  const draw = () => {
    const { active } = view.buffer;
    const row = (host.querySelector<HTMLElement>(".xterm-screen")?.offsetHeight ?? 0) / view.rows;
    let [clip, move] = [0, 0];
    if (isFolded) {
      clip = Math.max(0, view.rows - (active.baseY + at - active.viewportY));
    } else if (isLive()) {
      let last = view.rows - 1;
      while (last > 0 && !active.getLine(active.baseY + last)?.translateToString(true)) last--;
      const room = Math.floor((host.parentElement?.clientHeight ?? 0) / (row || 1));
      // The first rows of all can still be reached.
      move = Math.max(0, Math.min(BELOW, last + 1 - room, active.type === "normal" && active.baseY ? active.viewportY : BELOW));
    }
    host.style.clipPath = clip ? `inset(0 0 ${clip * row}px 0)` : "";
    host.style.transform = move ? `translateY(${-move * row}px)` : "";
  };
  const place = () => {
    const { active } = view.buffer;
    const start = isLive() && active.type === "normal" ? emptyPromptAt(active, view.rows) : undefined;
    const folds = start !== undefined && !isWanted;
    at = start ?? at;
    if (folds === isFolded || folds || isFocused()) {
      clearTimeout(timer);
      timer = 0;
      isFolded = folds;
    } else if (!timer) {
      timer = window.setTimeout(() => {
        timer = 0;
        isFolded = false;
        place();
      }, SETTLE);
    }
    draw();
    if (isFolded && isNew) {
      isNew = false;
      if (isFocused()) onFold();
    }
  };

  const drawn = view.onRender(place);
  const typed = view.onKey(({ domEvent }) => {
    if (domEvent.key === "Escape" || isWanted) return; // Esc interrupts, for which nothing has to be seen.
    isWanted = true;
    place();
  });
  const leave = () => {
    isWanted = false;
    requestAnimationFrame(place);
  };
  host.addEventListener("focusout", leave);
  return {
    place,
    dispose: () => {
      clearTimeout(timer);
      drawn.dispose();
      typed.dispose();
      host.removeEventListener("focusout", leave);
      host.style.clipPath = host.style.transform = "";
    },
  };
}
