import { emit } from "@tauri-apps/api/event";
import { act, fireEvent, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, expect, test } from "vitest";
import { App } from "./App";
import { groupByDay } from "./components/EventList";
import { pageForShortcut, useNavigation } from "./store/navigation";
import { account, agent, backend, event, project, startOn, useBackend } from "./test/backend";

useBackend();
beforeEach(() => startOn("agents"));

test("opens on the agents, and a page follows what the backend reports", async () => {
  render(<App />);
  await screen.findByRole("heading", { name: "Agents", level: 1 });
  await userEvent.click(screen.getByRole("button", { name: "Activity" }));
  await screen.findByText("Event 1");
  backend.events = [event(2, "2026-01-01T11:00:00.000Z"), ...backend.events];
  await act(() => emit("activity:appended", 2));
  await screen.findByText("Event 2");
});

test("reopens the last page when the setting asks for it", async () => {
  backend.settings.startPage = "last_opened";
  localStorage.setItem("crewisle.lastPage", "memory");
  render(<App />);
  await screen.findByRole("heading", { name: "Memory" });
});

test("every page opens from the top of the window and by shortcut", async () => {
  render(<App />);
  for (const name of ["Projects", "Accounts", "Memory", "Activity", "Settings", "Agents"]) {
    await userEvent.click(await screen.findByRole("button", { name }));
    await screen.findByRole("heading", { name, level: 1 });
  }
  fireEvent.keyDown(window, { key: ",", metaKey: true });
  await screen.findByRole("heading", { name: "Settings" });
});

test("a page that is gone falls back to the agents", async () => {
  backend.settings.startPage = "last_opened";
  localStorage.setItem("crewisle.lastPage", "dashboard");
  render(<App />);
  await screen.findByRole("heading", { name: "Agents", level: 1 });
});

test("a new task is begun with a shortcut, in the project that is open", async () => {
  backend.accounts = [account("Work")];
  backend.projects = [project("Blog", { accountIds: ["Work"] }), project("Talk", { accountIds: ["Work"] })];
  render(<App />);
  await act(() => useNavigation.getState().openProject("Talk"));
  await screen.findByRole("heading", { name: "Talk" });
  fireEvent.keyDown(window, { key: "n", metaKey: true });
  const task = await screen.findByPlaceholderText("What should be done in Talk?");
  await userEvent.type(task, "Fix");
  fireEvent.keyDown(window, { key: "n", metaKey: true });
  expect(screen.getByLabelText<HTMLTextAreaElement>("Task").value).toBe("Fix");
  await userEvent.click(screen.getByRole("button", { name: "Talk" }));
  await screen.findByRole("heading", { name: "Talk" });
});

test("a saved setting shows its new value, and tool problems are visible", async () => {
  startOn("settings");
  render(<App />);
  await screen.findByRole("img", { name: "Something is missing" });
  await userEvent.click(screen.getByRole("button", { name: /^Tools/ }));
  await screen.findByText("2.1.0 (Claude Code)");
  await screen.findByText("Not found");
  await userEvent.click(screen.getByRole("button", { name: "General" }));
  await userEvent.selectOptions(await screen.findByLabelText("Agents work in"), "worktree");
  await screen.findByDisplayValue("A separate worktree");
  expect(backend.calls).toEqual([["update_settings", { patch: { defaultExecutionMode: "worktree" } }]]);
});

test("a rejected setting is reported and the old value stays", async () => {
  backend.overrides.update_settings = () => {
    throw { code: "database", message: "Database error: disk is full" };
  };
  startOn("settings");
  render(<App />);
  await userEvent.selectOptions(await screen.findByLabelText("Agents work in"), "worktree");
  expect((await screen.findByRole("alert")).textContent).toContain("disk is full");
  await screen.findByDisplayValue("The project folder");
});

test("shortcuts need Cmd alone and a page that exists", () => {
  const press = (key: string, extra = {}) =>
    pageForShortcut({ key, metaKey: true, altKey: false, ctrlKey: false, shiftKey: false, ...extra });
  expect(press("1")).toBe("agents");
  expect(press("6")).toBe("settings");
  expect(press("7")).toBeUndefined();
  expect(press("n")).toBe("new task");
  expect(press("1", { shiftKey: true })).toBeUndefined();
  expect(press("1", { metaKey: false })).toBeUndefined();
});

test("events are grouped by day in the order given", () => {
  const groups = groupByDay([
    event(3, "2026-01-05T12:00:00.000Z"),
    event(2, "2026-01-05T11:00:00.000Z"),
    event(1, "2026-01-02T12:00:00.000Z"),
  ]);
  expect(groups.map((group) => group.items.map(({ id }) => id))).toEqual([[3, 2], [1]]);
});

test("a dot on the agents tells of requests and of questions", async () => {
  const createdAt = "2026-01-01T10:00:00.000Z";
  backend.agents = [agent("Backend"), agent("Tests", { status: "waiting_input", activity: "Ready for instructions" })];
  startOn("projects");
  render(<App />);
  await screen.findByRole("heading", { name: "Projects", level: 1 });
  const dot = (name: string) => within(screen.getByRole("button", { name: "Agents" })).findByRole("img", { name });
  expect(within(screen.getByRole("button", { name: "Agents" })).queryByRole("img")).toBeNull();
  backend.agents = backend.agents.map((it) => ({ ...it, question: "Which color?", waitingSince: createdAt }));
  await act(() => emit("agents:changed"));
  await dot("2 questions");
  backend.agents = [agent("Backend"), agent("Tests", { question: "Which color?" })];
  backend.approvals = [{ id: "r", agentId: "Backend", tool: "Bash", title: "Run a command", detail: "ls", reason: null, createdAt }];
  await act(async () => {
    await emit("agents:changed");
    await emit("approvals:changed");
  });
  await dot("1 waiting for approval, 1 question");
});

test("an agent picked in the island opens in the window", async () => {
  backend.agents = [agent("Backend"), agent("Tests")];
  render(<App />);
  await screen.findByRole("heading", { name: "Agents" });
  await act(() => emit("agents:open", "Tests"));
  await screen.findByRole("heading", { name: "Tests" });
});
