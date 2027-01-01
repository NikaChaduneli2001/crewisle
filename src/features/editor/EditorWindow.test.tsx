import { emit } from "@tauri-apps/api/event";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, expect, test, vi } from "vitest";
import { App } from "../../App";
import { useNavigation } from "../../store/navigation";
import { agent, backend, branch, change, item, useBackend } from "../../test/backend";
import type { Spot } from "../../store/editor";

type Edit = (text: string) => void;

// These draw with sizes, which only a real browser has.
vi.mock("../terminal/TerminalView", () => ({ TerminalView: () => <textarea aria-label="Conversation in the terminal" /> }));
vi.mock("../terminal/ShellView", () => ({ ShellView: () => <p>git push</p> }));
vi.mock("../code/DiffView", () => ({
  DiffView: ({ path, before, after }: { path: string; before: string; after: string }) => <p>{`${path}: ${before} → ${after}`}</p>,
}));
vi.mock("./CodeArea", () => ({
  CodeArea: (props: {
    path: string; text: string; before?: string; onEdit?: Edit; writers: { name: string; line: number }[]; spot?: Spot; takeSpot: () => void;
  }) => (
    <>
      <p>{`${props.path}: ${props.text}, ${props.before === undefined ? "unmarked" : "marked"}`}</p>
      {props.writers.map(({ name, line }) => <p key={name}>{`${name} at ${line}`}</p>)}
      {props.spot && <button type="button" onClick={props.takeSpot}>{`Goes to ${props.spot.line}`}</button>}
      {props.onEdit && <textarea aria-label="Code" value={props.text} onChange={(event) => props.onEdit!(event.target.value)} />}
    </>
  ),
}));

useBackend();
beforeEach(() => {
  backend.agents = [
    agent("Build", { connected: true, status: "running", startedAt: "2026-01-01T10:00:00.000Z" }),
    agent("Other", { connected: true, projectId: "Blog", projectName: "Blog" }),
  ];
  backend.files = { paths: ["README.md", "src/a.ts", "src/b.ts"], more: false };
  backend.staging = { ...backend.staging, unstaged: [item("src/a.ts"), item("src/new.ts", "added")] };
});

const button = (name: string | RegExp) => screen.findByRole("button", { name });
const press = async (name: string | RegExp) => userEvent.click(await button(name));
const asked = (command: string) => backend.calls.filter(([it]) => it === command).map(([, args]) => args);
const tabs = () => screen.queryAllByRole("tab").map((it) => it.textContent);
const tree = () => screen.findByRole("navigation", { name: "Files" });
const file = async (name: RegExp) => within(await tree()).getByRole("button", { name });

async function openEditor() {
  render(<App />);
  act(() => useNavigation.getState().openAgent("Build"));
  await screen.findByLabelText("Conversation in the terminal");
  await userEvent.keyboard("{Meta>}e{/Meta}");
  await userEvent.click(await file(/^src$/));
}

test("covers the window, and gives the page back as it was", async () => {
  await openEditor();
  const page = screen.getByLabelText("Conversation in the terminal");
  expect(page.closest("[inert]")).not.toBeNull();
  await userEvent.keyboard("{Meta>}e{/Meta}");
  expect(screen.queryByRole("main", { name: "Editor of Talk" })).toBeNull();
  expect(screen.getByLabelText("Conversation in the terminal")).toBe(page);
  expect(page.closest("[inert]")).toBeNull();
  await press("Editor");
  await screen.findByRole("main", { name: "Editor of Talk" });
  fireEvent.keyDown(document.body, { key: "Escape" });
  expect(screen.queryByRole("main", { name: "Editor of Talk" })).toBeNull();
});

test("another page or agent closes it", async () => {
  await openEditor();
  await userEvent.keyboard("{Meta>}2{/Meta}");
  expect(screen.queryByRole("main", { name: "Editor of Talk" })).toBeNull();
  await screen.findByRole("heading", { name: "Projects" });
});

test("a file is changed and saved, once", async () => {
  await openEditor();
  await userEvent.click(await file(/a\.ts/));
  await screen.findByText("src/a.ts: new, marked");
  expect(tabs()).toEqual(["TSa.tsM"]);
  fireEvent.change(screen.getByLabelText("Code"), { target: { value: "mine" } });
  await screen.findByText("src/a.ts: mine, marked");
  await userEvent.keyboard("{Meta>}s{/Meta}");
  await waitFor(() => expect(asked("save_file")).toEqual([{ id: "Build", path: "src/a.ts", text: "mine", version: "1" }]));
  await waitFor(() => expect(screen.queryByRole("img", { name: "Not saved" })).toBeNull());
});

test("only the side with the keyboard is saved", async () => {
  await openEditor();
  await userEvent.dblClick(await file(/a\.ts/));
  await press(/Show beside/);
  await userEvent.click(await file(/b\.ts/));
  const beside = await screen.findByRole("region", { name: "Open files beside" });
  fireEvent.change(await within(beside).findByLabelText("Code"), { target: { value: "b" } });
  const first = screen.getByRole("region", { name: "Open files" });
  fireEvent.change(within(first).getByLabelText("Code"), { target: { value: "a" } });
  await userEvent.keyboard("{Meta>}s{/Meta}");
  await waitFor(() => expect(asked("save_file")).toHaveLength(1));
  expect(asked("save_file")[0]).toMatchObject({ path: "src/b.ts", text: "b" });
});

test("files are made, renamed with what is not saved, and go to the Trash", async () => {
  await openEditor();
  await press("New file");
  await userEvent.type(await screen.findByLabelText("Name of the file"), "src/c.ts{Enter}");
  await waitFor(() => expect(asked("make_file")).toEqual([{ id: "Build", path: "src/c.ts", isFolder: false }]));
  fireEvent.change(await screen.findByLabelText("Code"), { target: { value: "mine" } });

  fireEvent.contextMenu(await file(/c\.ts/));
  await userEvent.click(await screen.findByRole("menuitem", { name: "Rename" }));
  const name = await screen.findByLabelText("Name of the file");
  fireEvent.change(name, { target: { value: "d.ts" } });
  await userEvent.type(name, "{Enter}");
  await waitFor(() => expect(asked("rename_file")).toEqual([{ id: "Build", from: "src/c.ts", to: "src/d.ts" }]));
  await screen.findByText("src/d.ts: mine, marked");

  fireEvent.contextMenu(await file(/d\.ts/));
  await userEvent.click(await screen.findByRole("menuitem", { name: "Move to Trash" }));
  await waitFor(() => expect(asked("trash_file")).toEqual([{ id: "Build", path: "src/d.ts" }]));
  await waitFor(() => expect(tabs()).toEqual([]));
  expect(backend.unsaved).toBe(0);
});

test("goes to a file by a few letters of it, and to a line", async () => {
  await openEditor();
  await userEvent.keyboard("{Meta>}p{/Meta}");
  await userEvent.type(await screen.findByRole("combobox", { name: /^Find a file/ }), "b.ts:12");
  expect(within(screen.getByRole("listbox")).getAllByRole("option")[0]?.textContent).toBe("TSb.tssrc");
  await userEvent.keyboard("{Enter}");
  await screen.findByText("src/b.ts: new, marked");
  await press("Goes to 12");
  expect(screen.queryByRole("button", { name: /^Goes to/ })).toBeNull();
  await userEvent.keyboard("{Meta>}p{/Meta}");
  await userEvent.keyboard("{Escape}");
  expect(screen.queryByRole("dialog")).toBeNull();
  screen.getByRole("main", { name: "Editor of Talk" });
});

test("searches all files, and replaces only in those that are saved", async () => {
  const found = (path: string) => ({ path, matches: [{ line: 3, at: 2, length: 3, before: "a ", found: "old", after: " b" }] });
  backend.found = { files: [found("src/a.ts"), found("src/b.ts")], count: 2, more: false };
  await openEditor();
  await userEvent.click(await file(/b\.ts/));
  fireEvent.change(await screen.findByLabelText("Code"), { target: { value: "mine" } });
  await userEvent.keyboard("{Shift>}{Meta>}f{/Meta}{/Shift}");
  await userEvent.type(await screen.findByLabelText("Search in all files"), "old");
  await screen.findByText("2 in 2 files");
  await userEvent.click((await screen.findAllByRole("button", { name: "Line 3: a old b" }))[0]!);
  await button("Goes to 3");
  await userEvent.type(screen.getByLabelText("Replace with"), "new");
  await press("Replace all");
  await screen.findByText("Replaced 1 in 1 file.");
  const query = { text: "old", case: false, word: false, regex: false };
  expect(asked("replace_code")).toEqual([{ id: "Build", query, with: "new", paths: ["src/a.ts"] }]);
});

test("a branch is looked at without switching, and a file is taken over from it", async () => {
  backend.branches = { ...backend.branches, branches: [branch("main"), branch("release", { ahead: 2, behind: 40 })] };
  backend.branchFiles = { paths: ["old.ts"], more: false };
  backend.branchChanges = [change("src/a.ts")];
  await openEditor();
  await press("Branches, 2");
  await press(/^release.*2 commits ahead$/);
  const files = await screen.findByRole("region", { name: "Files of release" });
  await userEvent.click(await within(files).findByRole("button", { name: /old\.ts/ }));
  await screen.findByText("old.ts: old, unmarked");
  await screen.findByText(/3 days ago\. You only look: nothing is switched/);
  expect(screen.queryByLabelText("Code")).toBeNull();
  await press("Compare with main");
  await screen.findByText("old.ts: old → new");
  await press("Take this file over");
  await screen.findByText("old.ts: old, marked");
  expect(asked("save_file")).toEqual([]);
  expect(screen.getAllByRole("img", { name: "Not saved" }).length).toBeGreaterThan(0);
  expect(asked("switch_branch")).toEqual([]);

  await press("Different here 1");
  await userEvent.click(within(files).getByRole("button", { name: "src" }));
  await userEvent.click(within(files).getByRole("button", { name: /a\.ts/ }));
  await screen.findByText("src/a.ts: old → new");
});

test("switching asks when something is not saved, and tells why it is refused", async () => {
  backend.branches = { ...backend.branches, branches: [branch("main"), branch("release")] };
  backend.overrides.switch_branch = () => {
    throw "Build is working in this folder. Switch when that is done.";
  };
  await openEditor();
  await userEvent.click(await file(/a\.ts/));
  fireEvent.change(await screen.findByLabelText("Code"), { target: { value: "mine" } });
  await press("Branches, 2");
  await press(/^release/);
  backend.confirmed = false;
  await press("Switch to it");
  expect(asked("switch_branch")).toEqual([]);
  backend.confirmed = true;
  await press("Switch to it");
  await screen.findByText("Build is working in this folder. Switch when that is done.");
  expect(asked("switch_branch")).toEqual([{ id: "Build", name: "release", make: false }]);
});

test("one press writes the message and commits, and it can be undone", async () => {
  await openEditor();
  await press("Changes, 2");
  await screen.findByText(/^Build is working in this folder/);
  await press("Auto commit");
  await screen.findByText(/2 files: Say it in one line/);
  expect(asked("commit_changes")).toEqual([{ id: "Build", message: "Say it in one line", andPush: false }]);
  await button("Push 1 commit");
  await press("Undo");
  await waitFor(() => expect((screen.getByLabelText("Message") as HTMLTextAreaElement).value).toBe("Say it in one line"));
});

test("only what was put in is committed, with the person's own words, and pushed if wished", async () => {
  await openEditor();
  await press("Changes, 2");
  await press("Put in src/a.ts");
  await screen.findByRole("region", { name: "Goes into the commit" });
  await userEvent.click(screen.getByLabelText("Push after each commit"));
  await userEvent.type(screen.getByLabelText("Message"), "Mine");
  await press("Commit and push");
  await screen.findByText("Committed and pushed");
  expect(asked("write_commit_message")).toEqual([]);
  expect(asked("commit_changes")).toEqual([{ id: "Build", message: "Mine", andPush: true }]);
  expect(screen.queryByRole("button", { name: "Undo" })).toBeNull();
});

test("a message stays when the commit is refused, and files that are not saved are told of", async () => {
  backend.overrides.commit_changes = () => {
    throw "The check before it failed";
  };
  await openEditor();
  await userEvent.click(await file(/a\.ts/));
  fireEvent.change(await screen.findByLabelText("Code"), { target: { value: "mine" } });
  await press("Changes, 2");
  await screen.findByText("1 file is not saved and stays out.");
  await press("Save all");
  await waitFor(() => expect(asked("save_file")).toHaveLength(1));
  await waitFor(() => expect(screen.queryByText("1 file is not saved and stays out.")).toBeNull());
  await press("Auto commit");
  await screen.findByText("The check before it failed");
  expect((screen.getByLabelText("Message") as HTMLTextAreaElement).value).toBe("Say it in one line");
});

test("the agents of the project show how far they are, and where they write", async () => {
  backend.agents[0] = {
    ...backend.agents[0]!,
    steps: [{ text: "Read it", state: "done" }, { text: "Change it", state: "doing" }],
    writing: { path: "src/b.ts", line: 9, now: true },
    activity: "Edit: src/b.ts",
  };
  await openEditor();
  await press("1 agent");
  const panel = screen.getByRole("complementary", { name: "Agents" });
  within(panel).getByText("1 of 2");
  expect(within(panel).getByText("Change it").closest("li")?.getAttribute("aria-current")).toBe("step");
  await userEvent.click(within(panel).getByRole("button", { name: "Where it writes" }));
  await screen.findByText("Build at 9");
  await button("Goes to 9");
  await button("Build is writing here");

  await userEvent.type(within(panel).getByLabelText("Write to Build"), "And test it{Enter}");
  await waitFor(() => expect(asked("assign_task")).toMatchObject([{ id: "Build", task: "And test it" }]));

  backend.agents[0] = { ...backend.agents[0]!, status: "waiting_approval", waitingSince: new Date().toISOString() };
  backend.approvals = [{ id: "r", agentId: "Build", tool: "Bash", title: "Run a command", detail: "rm a", reason: null, createdAt: new Date().toISOString() }];
  await act(async () => {
    await emit("agents:changed");
    await emit("approvals:changed");
  });
  const request = await within(panel).findByRole("group", { name: "Run a command" });
  const approve = within(request).getByRole("button", { name: "Approve" });
  await waitFor(() => expect((approve as HTMLButtonElement).disabled).toBe(false));
  await userEvent.click(approve);
  await waitFor(() => expect(asked("decide_approval")).toMatchObject([{ id: "r", approve: true }]));
});

test("former versions of a file are listed and looked at", async () => {
  backend.history = [{ id: "abcdef1234", author: "Ana", time: Date.now() / 1000 - 86_400, subject: "Begin", path: "src/was.ts" }];
  await openEditor();
  await userEvent.click(await file(/a\.ts/));
  await press("Former versions of this file");
  await press(/^Begin\s*Ana, 1 day ago$/);
  await screen.findByText("src/was.ts: old, unmarked");
  expect(tabs()).toEqual(["TSwas.tsabcdef1"]);
});

test("the terminal is here too, and goes on below the page", async () => {
  await openEditor();
  await userEvent.click(within(screen.getByRole("navigation", { name: "Sides" })).getByRole("button", { name: "Terminal" }));
  await screen.findByText("git push");
  expect(screen.getAllByRole("region", { name: "Terminal" })).toHaveLength(1);
});
