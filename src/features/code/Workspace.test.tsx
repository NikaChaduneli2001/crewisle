import { emit } from "@tauri-apps/api/event";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, expect, test, vi } from "vitest";
import { useNavigation } from "../../store/navigation";
import { agent, backend, change, changes, useBackend } from "../../test/backend";
import { AgentsPage } from "../agents/AgentsPage";

// These draw with sizes, which only a real browser has.
vi.mock("../terminal/TerminalView", () => ({ TerminalView: () => <input aria-label="Conversation in the terminal" /> }));
vi.mock("../terminal/ShellView", () => ({
  ShellView: ({ onSettled }: { onSettled: () => void }) => (
    <button type="button" onClick={onSettled}>
      git push
    </button>
  ),
}));
vi.mock("./DiffView", () => ({
  DiffView: ({ path, split, before, after }: { path: string; split: boolean; before: string; after: string }) => (
    <p>{`${path}: ${before} → ${after}, ${split ? "split" : "unified"}`}</p>
  ),
}));
vi.mock("./CodeView", () => ({
  CodeView: ({ path, text, before }: { path: string; text: string; before?: string }) => (
    <p>{`${path}: ${text}, ${before === undefined ? "unmarked" : "marked"}`}</p>
  ),
}));

useBackend();
beforeEach(() => {
  backend.agents = [agent("Tests", { connected: true, startedAt: "2026-01-01T10:00:00.000Z" })];
  backend.changes = changes(change("logo.png", { kind: "added", added: null, removed: null }), change("src/a.ts"), change("src/b.ts"));
  backend.files = { paths: ["README.md", "logo.png", "src/a.ts", "src/b.ts", "src/c.ts"], more: false };
});

const button = (name: string | RegExp) => screen.findByRole("button", { name });
const press = async (name: string | RegExp) => userEvent.click(await button(name));
const isPressed = async (name: string | RegExp) => (await button(name)).getAttribute("aria-pressed") === "true";
const asked = (command: string) => backend.calls.filter(([it]) => it === command);

async function openAgent() {
  useNavigation.getState().openAgent("Tests");
  render(<AgentsPage />);
  await screen.findByLabelText("Conversation in the terminal");
}

test("the island tells what changed, and leads there", async () => {
  await openAgent();
  await press(/^3 files\s*Added\s*\+4\s*Removed\s*−2$/);
  await screen.findByText("src/a.ts: old → new, split");
  const files = screen.getByRole("navigation", { name: "Changed files" });
  await userEvent.click(within(files).getByRole("button", { name: /b\.ts/ }));
  await press("Unified");
  await screen.findByText("src/b.ts: old → new, unified");
  await press("Whole file");
  await screen.findByText("src/b.ts: new, marked");
  await press("Only changes");
  await screen.findByText("src/b.ts: old → new, unified");
});

test("the changes follow the agent's work", async () => {
  backend.changes = changes();
  await openAgent();
  expect(screen.queryByRole("button", { name: /^\d+ files/ })).toBeNull();
  await press("Changes");
  await screen.findByText("Nothing has changed since this task began");
  backend.changes = changes(change("new.ts", { kind: "added" }));
  await act(() => emit("activity:appended"));
  await screen.findByText("new.ts: old → new, split", {}, { timeout: 3000 });
});

test("what was there before the agent's first task is not called its own", async () => {
  backend.changes = { ...changes(change("mine.ts")), since: "commit" } as typeof backend.changes;
  await openAgent();
  await press(/^Changes/);
  const choice = await screen.findByLabelText<HTMLSelectElement>("Which changes");
  expect([...choice.options].map((option) => option.text)).toEqual(["Not committed"]);
  await press("Conversation");
  expect(screen.queryByRole("button", { name: /^1 file/ })).toBeNull();
});

test("a worktree can be compared with where its branch began", async () => {
  backend.agents = [agent("Tests", { connected: true, startedAt: "2026-01-01T10:00:00.000Z", worktreePath: "/w", branch: "b" })];
  const wanted: unknown[] = [];
  backend.overrides.list_changes = ({ since }) => {
    wanted.push(since);
    return { ...backend.changes, since };
  };
  await openAgent();
  await press(/^Changes/);
  await userEvent.selectOptions(await screen.findByLabelText("Which changes"), "Whole branch");
  await waitFor(() => expect(wanted.at(-1)).toBe("branch"));
});

test("without Git the code can still be read", async () => {
  backend.changes = { state: "not_repository" };
  backend.sides = { before: { kind: "text", text: "same" }, after: { kind: "text", text: "same" } };
  await openAgent();
  await press("Changes");
  await screen.findByText("This folder is no Git repository");
  await press("Code");
  await screen.findByText("Choose a file");
  await press("src");
  await press("c.ts");
  await screen.findByText("src/c.ts: same, marked");
});

test("a file is found by its name, and a deleted one still shows how it was", async () => {
  backend.changes = changes(change("src/gone.ts", { kind: "deleted" }));
  backend.sides = { before: { kind: "text", text: "was" }, after: { kind: "missing" } };
  await openAgent();
  await press("Code");
  await userEvent.type(await screen.findByLabelText("Find a file"), "GONE");
  await press(/^src\/gone\.ts/);
  await screen.findByText("src/gone.ts: was, unmarked");
  await screen.findByText(/This is how it was/);
});

test("what can't be shown says why", async () => {
  backend.sides = { before: { kind: "missing" }, after: { kind: "binary" } };
  await openAgent();
  await press(/^Changes/);
  await screen.findByText(/This file is not text/);
});

test("a terminal opens beside the code, and stays with its agent", async () => {
  await openAgent();
  screen.getByLabelText("Conversation in the terminal").focus();
  fireEvent.keyDown(window, { key: "j", metaKey: true });
  await screen.findByRole("region", { name: "Terminal" });
  expect(await isPressed(/^Changes/)).toBe(true);
  expect(document.activeElement).toBe(document.body);
  await screen.findByText("main, 2 changed, 1 to push");

  backend.git = { state: "repository", branch: "main", hasCommits: true, changedFiles: 0, ahead: 0, behind: 0 };
  await press("git push");
  await screen.findByText("main, no changes");
  await press("Conversation");
  expect(screen.queryByRole("region", { name: "Terminal" })).toBeNull();
  await press("Code");
  await screen.findByRole("region", { name: "Terminal" });

  await press(/^Hide the terminal/);
  expect(screen.queryByRole("region", { name: "Terminal" })).toBeNull();
  expect(asked("close_shell")).toEqual([]);
  await press("Terminal");
  await press("End this terminal");
  expect(asked("close_shell")).toEqual([["close_shell", { id: "Tests" }]]);
  await act(() => emit("shell:ended", "Other"));
  await screen.findByRole("region", { name: "Terminal" });
  await act(() => emit("shell:ended", "Tests"));
  await waitFor(() => expect(screen.queryByRole("region", { name: "Terminal" })).toBeNull());
});
