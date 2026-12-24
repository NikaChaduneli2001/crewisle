import { Terminal } from "@xterm/xterm";
import { expect, test } from "vitest";
import { emptyPromptAt } from "./prompt";

const ROWS = 14;
const LINE = "─".repeat(40);
const GRAY = "\x1b[38;2;153;153;153m";
const FOOTER = `  ${GRAY}⏵⏵ auto mode on (shift+tab to cycle)\x1b[0m`;

/** Where the empty prompt begins on a screen that shows `lines`. */
async function promptIn(...lines: string[]) {
  const view = new Terminal({ allowProposedApi: true, cols: 60, rows: ROWS });
  await new Promise<void>((done) => view.write(lines.join("\r\n"), done));
  return emptyPromptAt(view.buffer.active, ROWS);
}

test("the empty prompt of Claude Code is found, with the free rows above it", async () => {
  expect(await promptIn("Done.", "", `${LINE} Backend ─`, "❯ ", LINE, FOOTER)).toBe(1);
  expect(await promptIn("Done.", "", LINE, "❯ \x1b[7m \x1b[0m", LINE, FOOTER, "")).toBe(1);
  const long = Array.from({ length: 40 }, (_, index) => `Line ${index}`);
  expect(await promptIn(...long, "", LINE, "❯ ", LINE, FOOTER, "")).toBe(ROWS - 6);
});

test("what is only suggested counts as empty, and what is written does not", async () => {
  const prompt = (text: string) => promptIn("Done.", LINE, `❯ ${text}`, LINE, FOOTER);
  expect(await prompt(`${GRAY}run the tests\x1b[0m`)).toBe(1);
  expect(await prompt("\x1b[2mrun the tests\x1b[0m")).toBe(1);
  expect(await prompt("run the tests")).toBeUndefined();
  expect(await prompt("\x1b[38;2;177;185;249m/compact\x1b[0m")).toBeUndefined();
  expect(await promptIn("Done.", LINE, "❯ one", "  two", LINE, FOOTER)).toBeUndefined();
});

test("questions, menus and anything unknown stay in sight", async () => {
  expect(await promptIn(LINE, " Do you want to proceed?", " ❯ 1. Yes", "   2. No", "", " esc to cancel", LINE)).toBeUndefined();
  expect(await promptIn("Done.", LINE, "❯ ", LINE, "  one", "  two", "  three", "  four")).toBeUndefined();
  expect(await promptIn("❯ Add a test", "", "Working…")).toBeUndefined();
  expect(await promptIn("$ ls", "a.txt")).toBeUndefined();
  expect(await promptIn()).toBeUndefined();
});

test("the empty prompt of Codex is found", async () => {
  const footer = "  \x1b[36mgpt-6.2-sol high\x1b[0m · ~/shop";
  expect(await promptIn("• Done.", "", "", "› \x1b[2mAsk Codex to do anything\x1b[0m", "", footer)).toBe(1);
  expect(await promptIn("• Done.", "", "› Add a test", "", footer)).toBeUndefined();
  expect(await promptIn("\x1b[2m› \x1b[0mAdd a test", "", "• Working")).toBeUndefined();
});
