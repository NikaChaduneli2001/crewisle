import { emit } from "@tauri-apps/api/event";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, expect, test, vi } from "vitest";
import { useNavigation } from "../../store/navigation";
import { agent, backend, change, changes, useBackend } from "../../test/backend";
import { AgentsPage } from "../agents/AgentsPage";

type Edit = (text: string) => void;

// These draw with sizes, which only a real browser has.
vi.mock("../terminal/TerminalView", () => ({ TerminalView: () => <textarea aria-label="Conversation in the terminal" /> }));
vi.mock("../terminal/ShellView", () => ({
  ShellView: ({ isActive, onSettled }: { isActive: boolean; onSettled: () => void }) => (
    <button type="button" data-active={isActive} onClick={onSettled}>
      git push
    </button>
  ),
}));
vi.mock("./DiffView", () => ({
  DiffView: ({ path, split, before, after, onEdit }: { path: string; split: boolean; before: string; after: string; onEdit?: Edit }) => (
    <>
      <p>{`${path}: ${before} → ${after}, ${split ? "split" : "unified"}`}</p>
      {onEdit && <textarea aria-label="Code" value={after} onChange={(event) => onEdit(event.target.value)} />}
    </>
  ),
}));
vi.mock("./CodeView", () => ({
  CodeView: ({ path, text, before, onEdit }: { path: string; text: string; before?: string; onEdit?: Edit }) => (
    <>
      <p>{`${path}: ${text}, ${before === undefined ? "unmarked" : "marked"}`}</p>
      {onEdit && <textarea aria-label="Code" value={text} onChange={(event) => onEdit(event.target.value)} />}
    </>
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

test("a question is seen beside the code too, and leads to where it is answered", async () => {
  await openAgent();
  const ask = async (question: string | null) => {
    const status = question ? "waiting_input" : "running";
    backend.agents = backend.agents.map((it) => ({ ...it, status, question }));
    await act(() => emit("agents:changed"));
  };
  await ask("Question: Which color?");
  expect(screen.queryByRole("status")).toBeNull();
  for (const tab of [/^Changes/, /^Code/]) {
    await press(tab);
    within(await screen.findByRole("status")).getByText("Question: Which color?");
  }
  await press("Answer");
  expect(await isPressed("Conversation")).toBe(true);
  await waitFor(() => expect(document.activeElement).toBe(screen.getByLabelText("Conversation in the terminal")));

  await press(/^Changes/);
  await screen.findByRole("status");
  await ask(null);
  await waitFor(() => expect(screen.queryByRole("status")).toBeNull());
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

test.each([
  ["pushed", "Everything is pushed"],
  ["elsewhere", "Nothing is left here since you changed the branch"],
])("what is %s goes from the changes", async (leftOut, title) => {
  backend.changes = changes(change("new.ts", { kind: "added" }));
  await openAgent();
  await press(/^Changes/);
  await screen.findByText("new.ts: old → new, split");
  backend.changes = { ...changes(), leftOut } as typeof backend.changes;
  await act(() => emit("activity:appended"));
  await screen.findByText(title, {}, { timeout: 3000 });
  expect(screen.getByRole("button", { name: /^Changes/ }).textContent?.trim()).toBe("Changes");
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
  backend.sides = { before: { kind: "text", text: "same" }, after: { kind: "text", text: "same" }, version: "1" };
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
  backend.sides = { before: { kind: "text", text: "was" }, after: { kind: "missing" }, version: null };
  await openAgent();
  await press("Code");
  await userEvent.type(await screen.findByLabelText("Find a file"), "GONE");
  await press(/^src\/gone\.ts/);
  await screen.findByText("src/gone.ts: was, unmarked");
  await screen.findByText(/This is how it was/);
});

test("what can't be shown says why", async () => {
  backend.sides = { before: { kind: "missing" }, after: { kind: "binary" }, version: null };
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
  expect(asked("close_shell")).toEqual([["close_shell", { id: "Tests", number: 1 }]]);
  await act(() => emit("shell:ended", { agentId: "Other", number: 1 }));
  await screen.findByRole("region", { name: "Terminal" });
  await act(() => emit("shell:ended", { agentId: "Tests", number: 1 }));
  await waitFor(() => expect(screen.queryByRole("region", { name: "Terminal" })).toBeNull());
});

const panes = () => screen.queryAllByRole("group", { name: /^Terminal \d/ }).map((pane) => pane.getAttribute("aria-label")!.slice(9));
const active = () =>
  screen.queryAllByRole("group", { name: /^Terminal \d/ }).find((pane) => pane.querySelector("[data-active=true]"))?.getAttribute("aria-label");
const tabs = () => [...screen.getByRole("group", { name: "Terminals" }).children].map((tab) => tab.textContent);
const end = (number: number) => act(() => emit("shell:ended", { agentId: "Tests", number }));

test("there can be more terminals, one after the other or side by side", async () => {
  backend.shells = [{ number: 1, program: "node" }];
  await openAgent();
  await press("Terminal");
  await screen.findByRole("group", { name: "Terminal 1" });
  expect(screen.queryByRole("group", { name: "Terminals" })).toBeNull();

  backend.shells = [...backend.shells, { number: 2, program: "zsh" }, { number: 3, program: "zsh" }];
  await press(/^New terminal/);
  expect(panes()).toEqual(["2"]);
  await press(/^Split the terminal/);
  expect(panes()).toEqual(["2", "3"]);
  expect(active()).toBe("Terminal 3");
  await waitFor(() => expect(tabs()).toEqual(["1node", "2zsh3zsh"]));

  await press("Terminal 1, node");
  expect(panes()).toEqual(["1"]);
  await press("Terminal 2, zsh");
  expect(panes()).toEqual(["2", "3"]);
  command("t");
  expect(panes()).toEqual(["4"]);
  await press("Terminal 3, zsh");
  for (let more = 0; more < 4; more++) command("\\");
  expect(panes()).toEqual(["2", "3", "5", "6"]);
  expect((await button("No more than 4 side by side")).hasAttribute("disabled")).toBe(true);

  await press("End terminal 6");
  expect(asked("close_shell")).toEqual([["close_shell", { id: "Tests", number: 6 }]]);
  await end(6);
  expect(panes()).toEqual(["2", "3", "5"]);
  expect(active()).toBe("Terminal 5");
  await end(2);
  expect(active()).toBe("Terminal 5");
  await end(5);
  await end(3);
  expect(panes()).toEqual(["4"]);
});

test("the space is shared as the person drags it, and the terminals are still there later", async () => {
  await openAgent();
  await press("Terminal");
  await screen.findByRole("group", { name: "Terminal 1" });
  await press(/^Split the terminal/);
  const width = (number: number) => Number(screen.getByRole("group", { name: `Terminal ${number}` }).style.flexGrow);
  expect([width(1), width(2)]).toEqual([1, 1]);
  for (const number of [1, 2]) {
    Object.defineProperty(screen.getByRole("group", { name: `Terminal ${number}` }), "offsetWidth", { value: 480 });
  }
  const between = screen.getByRole("separator", { name: "Between terminal 1 and 2" });
  fireEvent.keyDown(between, { key: "ArrowRight" });
  expect([width(1), width(2)]).toEqual([1.05, 0.95]);

  await press(/^Hide the terminal/);
  // One of them ended meanwhile, and there is one that this window knows nothing about.
  backend.shells = [{ number: 2, program: "zsh" }, { number: 7, program: "node" }];
  await press("Terminal");
  await screen.findByRole("group", { name: "Terminal 2" });
  expect(panes()).toEqual(["2"]);
  expect(tabs()).toEqual(["2zsh", "7node"]);
});

const code = () => screen.findByLabelText<HTMLTextAreaElement>("Code");
const write = async (text: string) => fireEvent.change(await code(), { target: { value: text } });
const says = async (text: string) => waitFor(async () => expect((await code()).value).toBe(text));
const command = (key: string, code = "") => fireEvent.keyDown(window, { key, code, metaKey: true });
const notSaved = () => screen.queryAllByLabelText("Not saved").length;

/** Someone else, such as the agent, writes the file. */
const writeElsewhere = async (text: string | null, version: string | null) => {
  backend.sides = { ...backend.sides, after: text === null ? { kind: "missing" } : { kind: "text", text }, version };
  await act(() => emit("activity:appended"));
};

async function openCode(text: string) {
  backend.sides = { before: { kind: "text", text: "old" }, after: { kind: "text", text }, version: "1" };
  await openAgent();
  await press(/^Code/);
  await press(/^a\.ts/);
  await says(text);
}

test("code is changed and saved, and stays when something else is shown meanwhile", async () => {
  await openCode("new");
  expect(screen.queryByRole("button", { name: "Save" })).toBeNull();
  await write("mine");
  await button("Save");
  await press(/^b\.ts/);
  await press(/^Changes/);
  await press(/a\.ts/);
  await screen.findByText("src/a.ts: old → mine, split");
  await write("mine too");
  expect(asked("save_file")).toEqual([]);

  // On a Georgian keyboard.
  command("ს", "KeyS");
  await waitFor(() => expect(notSaved()).toBe(0));
  expect(asked("save_file")).toEqual([["save_file", { id: "Tests", path: "src/a.ts", text: "mine too", version: "1" }]]);
  await says("mine too");
  command("s");
  expect(asked("save_file")).toHaveLength(1);
});

test("saving again does not wait for a new look at the file", async () => {
  await openCode("new");
  const stale = backend.sides;
  let version = 1;
  backend.overrides.read_file = () => stale;
  backend.overrides.save_file = (asked) => (asked.version === `${version}` ? `${++version}` : null);
  for (const text of ["first", "second", "third"]) {
    await write(text);
    command("s");
    await waitFor(() => expect(notSaved()).toBe(0));
    await says(text);
  }
  expect(version).toBe(4);
  expect(screen.queryByRole("alert")).toBeNull();
});

test("what an agent changes elsewhere in the file is taken over", async () => {
  await openCode("a\nb\nc\nd");
  await write("mine\nb\nc\nd");
  await writeElsewhere("a\nb\nc\ntheirs", "2");
  await says("mine\nb\nc\ntheirs");
  expect(screen.queryByRole("alert")).toBeNull();
  await press("Save");
  await waitFor(() => expect(notSaved()).toBe(0));
  expect(asked("save_file")).toEqual([["save_file", { id: "Tests", path: "src/a.ts", text: "mine\nb\nc\ntheirs", version: "2" }]]);
});

test("the same lines are left to the person", async () => {
  await openCode("a\nb");
  await write("mine\nb");
  await writeElsewhere("theirs\nb", "2");
  await screen.findByText("Someone else changed the same lines meanwhile.");
  await says("mine\nb");
  command("s");
  expect(asked("save_file")).toEqual([]);
  await press("Compare");
  await screen.findByText(/^src\/a\.ts: theirs b → mine b, split$/);
  await press("Save mine");
  await waitFor(() => expect(screen.queryByRole("alert")).toBeNull());
  expect(asked("save_file")).toEqual([["save_file", { id: "Tests", path: "src/a.ts", text: "mine\nb", version: "2" }]]);

  await write("more");
  await writeElsewhere("theirs again", "9");
  await press("Discard mine");
  await says("theirs again");
  expect(notSaved()).toBe(0);
});

test("a file that was deleted meanwhile can be saved again", async () => {
  await openCode("a");
  await write("mine");
  await writeElsewhere(null, null);
  await screen.findByText("This file was deleted while you were changing it.");
  await press("Save mine");
  await waitFor(() => expect(notSaved()).toBe(0));
  expect(asked("save_file")).toEqual([["save_file", { id: "Tests", path: "src/a.ts", text: "mine", version: null }]]);
});

test("a change between the last look and saving is not written over", async () => {
  await openCode("a\nb\nc");
  await write("mine\nb\nc");
  backend.sides = { ...backend.sides, after: { kind: "text", text: "a\nb\ntheirs" }, version: "2" };
  await press("Save");
  await screen.findByText(/yours was not saved/);
  await says("mine\nb\ntheirs");
  await press("Save");
  await waitFor(() => expect(notSaved()).toBe(0));
  expect(backend.sides.after).toEqual({ kind: "text", text: "mine\nb\ntheirs" });
});

const never = () => new Promise<never>(() => undefined);
const click = async (name: string | RegExp) => fireEvent.click(await button(name));

test("going back shows at once what was there, while it is read again", async () => {
  await openAgent();
  await press(/^Changes/);
  await press(/a\.ts/);
  await press("Code");
  await screen.findByText("src/a.ts: new, marked");
  await button(/^c\.ts/);

  Object.assign(backend.overrides, { list_changes: never, list_files: never, read_file: never });
  await click(/^Changes/);
  screen.getByText("src/a.ts: old → new, split");
  await click("Code");
  screen.getByText("src/a.ts: new, marked");
  screen.getByRole("button", { name: /^c\.ts/ });
});

test("a file does not wait for the list of all files", async () => {
  backend.overrides.list_files = never;
  await openAgent();
  await press("Code");
  await screen.findByText("logo.png: new, marked");
  expect(screen.queryByRole("navigation", { name: "Files" })).toBeNull();
});

test("an edit is not joined with how the file was before it", async () => {
  backend.overrides.list_changes = ({ since }) => ({ ...backend.changes, since });
  await openCode("one");
  await press(/^Changes/);
  await says("one");
  const since = (value: string) => fireEvent.change(screen.getByLabelText("Which changes"), { target: { value } });
  since("commit");
  await waitFor(() => expect(screen.getByLabelText<HTMLSelectElement>("Which changes").value).toBe("commit"));
  await writeElsewhere("two", "2");
  await waitFor(async () => expect((await code()).value).toBe("two"), { timeout: 3000 });
  await write("two and mine");

  let answer = () => {};
  const { sides } = backend;
  backend.overrides.read_file = () => new Promise((resolve) => (answer = () => resolve(sides)));
  since("task");
  await waitFor(() => expect(screen.getByLabelText<HTMLSelectElement>("Which changes").value).toBe("task"));
  await click("Conversation");
  await click(/^Changes/);
  expect(screen.queryByRole("alert")).toBeNull();
  expect(screen.queryByLabelText("Code")).toBeNull();
  await act(async () => answer());
  await says("two and mine");
  expect(screen.queryByRole("alert")).toBeNull();
});

test("what is not saved is only dropped when the person says so", async () => {
  await openCode("new");
  await write("mine");
  backend.confirmed = false;
  await press("Discard");
  await says("mine");
  backend.confirmed = true;
  await press("Discard");
  await says("new");
  expect(notSaved()).toBe(0);
});

test("a file that can't be saved as it is can only be read", async () => {
  backend.sides = { ...backend.sides, version: null };
  await openAgent();
  await press(/^Changes/);
  await screen.findByText("Read only");
  expect(screen.queryByLabelText("Code")).toBeNull();
});
