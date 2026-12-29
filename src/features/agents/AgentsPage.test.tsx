import { emit } from "@tauri-apps/api/event";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, expect, test, vi } from "vitest";
import { startOn, account, agent, backend, limit, made, project, useBackend } from "../../test/backend";
import type { Agent, Approval } from "../../types";
import { useNavigation } from "../../store/navigation";
import { AgentsPage } from "./AgentsPage";
import { waited } from "./AgentStatus";
import { explain, suggestName } from "../tasks/NewTask";

// xterm.js needs a real browser. The app itself is what shows that it works.
vi.mock("../terminal/TerminalView", () => ({
  TerminalView: ({ readOnly, onPasteFiles }: { readOnly: boolean; onPasteFiles: (files: File[]) => void }) => (
    <button type="button" onClick={() => onPasteFiles([new File(["x"], "image.png")])}>
      {readOnly ? "ended terminal" : "live terminal"}
    </button>
  ),
}));

useBackend();
beforeEach(() => {
  startOn("agents");
  backend.accounts = [account("Work", { isDefault: true }), account("Personal"), account("Unassigned")];
  backend.projects = [project("Talk", { accountIds: ["Work", "Personal"] })];
});

const openAgent = (id: string) => useNavigation.getState().openAgent(id);

/** Without an id, the last project is meant, and at first none. */
const newTask = (projectId?: string) => act(() => useNavigation.getState().openNewTask(projectId));

async function choose(name: string, item: string) {
  await userEvent.click(await screen.findByRole("button", { name: `Actions for ${name}` }));
  await userEvent.click(await screen.findByRole("menuitem", { name: item }));
}

test("the first steps say what is still missing", async () => {
  backend.accounts = [account("Work", { isDefault: true })];
  backend.projects = [];
  backend.picked = "/code/talk";
  render(<AgentsPage />);
  await screen.findByText("Two steps to an agent");
  expect(screen.getByRole<HTMLButtonElement>("button", { name: "New task" }).disabled).toBe(true);
  await act(async () => {
    backend.accounts = [account("Work", { isDefault: true, authStatus: "signed_in" })];
    await emit("accounts:changed");
  });
  await screen.findByText("One step to an agent");
  await userEvent.click(screen.getByRole("button", { name: "New task" }));
  expect(document.activeElement).toBe(screen.getByLabelText("Task"));
  await screen.findByText(/Works in a new folder of its own/);

  // A project is not needed, but can be chosen for the task.
  await userEvent.click(screen.getByRole("button", { name: "Choose a folder" }));
  await screen.findByText(/added is there to choose/);
  expect(backend.calls).toEqual([["add_project", { path: "/code/talk" }]]);
  await userEvent.selectOptions(screen.getByLabelText("Project"), "added");
  await userEvent.click(await screen.findByRole("button", { name: "Choose its accounts" }));
  expect(useNavigation.getState()).toMatchObject({ page: "projects", projectId: "added" });
});

test("a task is given to a new agent, which is opened", async () => {
  backend.agents = [agent("Tests")];
  render(<AgentsPage />);
  await newTask("Talk");
  const form = await screen.findByRole("form", { name: "New task" });
  const accounts = within(form).getByLabelText("Account");
  expect(within(accounts).queryByText("Unassigned")).toBeNull();
  await userEvent.selectOptions(accounts, "Personal");
  await screen.findByText(/appear in the project folder/);
  await userEvent.type(within(form).getByLabelText("Task"), "Fix the login page,{Shift>}{Enter}{/Shift}please{Enter}");
  await screen.findByRole("heading", { name: "Fix the login" });
  const draft = { name: "Fix the login", projectId: "Talk", accountId: "Personal", executionMode: "shared", model: null, effort: null };
  expect(backend.calls).toEqual([
    ["create_agent", { draft }],
    ["assign_task", { id: "new", task: "Fix the login page,\nplease", files: [] }],
  ]);
});

test("a task needs no project, and any account can do it", async () => {
  backend.agents = [agent("Plan a trip", { projectName: null, ownFolder: "~/Crewisle/Plan a trip" })];
  render(<AgentsPage />);
  const task = await screen.findByLabelText("Task");
  await userEvent.type(task, "Plan a trip to Lisbon");
  await screen.findByText("Works in a new folder of its own, and asks before it changes anything outside it.");
  expect(screen.queryByLabelText("Works in")).toBeNull();
  await userEvent.selectOptions(screen.getByLabelText("Account"), "Unassigned");
  await userEvent.click(screen.getByRole("button", { name: "Plan a trip 2" }));
  await userEvent.clear(screen.getByLabelText("Agent name"));
  await userEvent.type(screen.getByLabelText("Agent name"), "Lisbon{Enter}");
  expect(backend.calls).toEqual([]);
  await userEvent.type(task, "{Enter}");
  await screen.findByRole("heading", { name: "Lisbon" });
  expect(backend.calls).toMatchObject([
    ["create_agent", { draft: { name: "Lisbon", projectId: null, accountId: "Unassigned", executionMode: "shared" } }],
    ["assign_task", { id: "new", task: "Plan a trip to Lisbon" }],
  ]);
  screen.getByText(/^No project/);
});

test("the project that was chosen last is there for the next task", async () => {
  const view = render(<AgentsPage />);
  await userEvent.selectOptions(await screen.findByLabelText("Project"), "Talk");
  view.unmount();
  render(<AgentsPage />);
  await screen.findByPlaceholderText("What should be done in Talk?");
  await act(async () => {
    backend.projects = [];
    await emit("projects:changed");
  });
  await screen.findByPlaceholderText("What should be done?");
});

test("what a task without a project has made is in the list, and opens from there", async () => {
  const own = { projectName: null, ownFolder: "~/Crewisle/Lisbon", status: "completed" } as const;
  backend.agents = [agent("Lisbon", own), agent("Rome", { ...own, status: "running" }), agent("Backend")];
  backend.made = made("Plan.md", "Costs.csv", "days/One.md", "make.py");
  backend.contents = { "Costs.csv": "Day,Cost\nOne,40" };
  render(<AgentsPage />);
  await userEvent.click(await screen.findByRole("button", { name: "Costs.csv" }));
  await screen.findByRole("columnheader", { name: "Cost" });
  await userEvent.click(screen.getByRole("button", { name: "Agents" }));

  // One at work has not finished them, and a project has its own page.
  expect(await screen.findAllByRole("button", { name: "1 more files" })).toHaveLength(1);
  await userEvent.selectOptions(screen.getByLabelText("Filter by project"), "No project");
  expect(screen.queryByText("Backend")).toBeNull();
  screen.getByText("Rome");
});

test("an agent is called what its task begins with, unless one there already is", () => {
  expect(suggestName("  add rate limits to the login", "claude", [])).toBe("Add rate limits");
  expect(suggestName("Fix the bug.", "claude", ["Fix the bug", "Fix the bug 2"])).toBe("Fix the bug 3");
  expect(suggestName("", "codex", [])).toBe("Codex");
});

test("a worktree can be chosen, and says what it leaves out", async () => {
  render(<AgentsPage />);
  await newTask("Talk");
  await screen.findByText(/appear in the project folder/);
  await userEvent.selectOptions(screen.getByLabelText("Works in"), "worktree");
  await screen.findByText(/2 changed files are not committed/);
});

test("another agent in the same folder is pointed out", async () => {
  backend.agents = [agent("Tests", { connected: true }), agent("Apart", { connected: true, executionMode: "worktree" })];
  render(<AgentsPage />);
  await newTask("Talk");
  await screen.findByText(/Tests is working in this folder too/);
});

test("without a commit only the project folder is offered", async () => {
  backend.git = { state: "repository", branch: "main", hasCommits: false, changedFiles: 1, ahead: 0, behind: 0 };
  render(<AgentsPage />);
  await newTask("Talk");
  await screen.findByText(/A worktree needs at least one commit/);
  expect(screen.queryByLabelText("Works in")).toBeNull();
});

test("nothing starts before it is known where the agent can work", async () => {
  let answer = (_: unknown) => {};
  backend.overrides.get_project_git = () => new Promise((resolve) => (answer = resolve));
  render(<AgentsPage />);
  await newTask("Talk");
  await userEvent.type(await screen.findByLabelText("Task"), "Fix{Enter}");
  expect(backend.calls).toEqual([]);
  await act(async () => answer(backend.git));
  await userEvent.click(screen.getByRole("button", { name: "Start agent" }));
  await screen.findByRole("heading", { name: "Fix" });
  expect(backend.calls[0]).toEqual(["create_agent", { draft: expect.objectContaining({ executionMode: "shared" }) }]);
});

test("an agent that can't start is in the list with the reason, and keeps its task", async () => {
  backend.overrides.assign_task = () => {
    throw { code: "invalid", message: "Sign in to Work first, under Accounts" };
  };
  render(<AgentsPage />);
  await newTask("Talk");
  await screen.findByText(/appear in the project folder/);
  await userEvent.type(screen.getByLabelText("Task"), "Fix the login{Enter}");
  expect((await screen.findByRole("alert")).textContent).toContain("Sign in to Work first");
  expect(screen.getByLabelText<HTMLTextAreaElement>("Task").value).toBe("");
  await userEvent.click(await screen.findByRole("button", { name: /Fix the login/ }));
  expect((await screen.findByLabelText<HTMLTextAreaElement>("Task")).value).toBe("Fix the login");
});

test("an agent can start without a task", async () => {
  render(<AgentsPage />);
  await newTask("Talk");
  await screen.findByText(/appear in the project folder/);
  await userEvent.click(screen.getByRole("button", { name: /start without a task/ }));
  await screen.findByRole("heading", { name: "Claude" });
  expect(backend.calls.map(([command]) => command)).toEqual(["create_agent", "start_agent"]);
});

test("agents are filtered by project, account and status together", async () => {
  backend.agents = [
    agent("One", { status: "running" }),
    agent("Two", { status: "running", accountId: "Personal", accountName: "Personal" }),
    agent("Three", { status: "failed" }),
  ];
  render(<AgentsPage />);
  await userEvent.selectOptions(await screen.findByLabelText("Filter by status"), "running");
  expect(screen.queryByText("Three")).toBeNull();
  await userEvent.selectOptions(screen.getByLabelText("Filter by account"), "Work");
  expect(screen.queryByText("Two")).toBeNull();
  screen.getByText("One");
});

test("a request is answered beside the terminal and leaves when it is settled", async () => {
  const request: Approval = {
    id: "r1", agentId: "One", tool: "Bash", title: "Run a command", detail: "rm -rf build", reason: "Clean up", createdAt: "",
  };
  backend.agents = [agent("One", { status: "waiting_approval", connected: true, startedAt: "1" })];
  backend.approvals = [request, { ...request, id: "r2", agentId: "Other", detail: "not this one" }];
  openAgent("One");
  render(<AgentsPage />);
  await screen.findByText("rm -rf build");
  expect(screen.queryByText("not this one")).toBeNull();
  // The task island makes way for it, and a click that was meant for something else does not count.
  expect(screen.queryByLabelText("Task")).toBeNull();
  await userEvent.click(screen.getByRole("button", { name: "Approve" }));
  expect(backend.calls).toEqual([]);
  await waitFor(() => expect(screen.getByRole<HTMLButtonElement>("button", { name: "Reject" }).disabled).toBe(false));
  await userEvent.click(screen.getByRole("button", { name: "Reject" }));
  expect(backend.calls).toEqual([["decide_approval", { id: "r1", approve: false }]]);
  backend.approvals = [];
  await act(() => emit("approvals:changed"));
  expect(screen.queryByText("rm -rf build")).toBeNull();
  screen.getByText("live terminal");
  screen.getByLabelText("Task");
});

test("a question comes first and says how long it waits, unlike an agent that is only ready", async () => {
  const since = new Date(Date.now() - 3.5 * 60_000).toISOString();
  const question = "Question: Which color?";
  backend.agents = [
    agent("Busy", { status: "running" }),
    agent("Ready", { status: "waiting_input", activity: "Ready for instructions" }),
    agent("Asks", { status: "waiting_input", activity: question, question, waitingSince: since }),
  ];
  render(<AgentsPage />);
  await screen.findByText("Has a question, 3 min");
  const rows = screen.getAllByRole("button", { name: /Work$/ }).map((row) => row.textContent);
  expect(rows.map((row) => /^(Asks|Ready|Busy)/.exec(row ?? "")?.[0])).toEqual(["Asks", "Ready", "Busy"]);
  expect(rows[0]).toContain(question);
  expect(rows[1]).toMatch(/Waiting for input/);
});

test("the time of waiting is told from the first full minute on", () => {
  const at = (time: string) => Date.parse(`2026-01-01T${time}Z`);
  const since = "2026-01-01T10:00:00.000Z";
  expect(waited(since, at("10:00:59"))).toBeUndefined();
  expect(waited(since, at("10:01:00"))).toBe("1 min");
  expect(waited(since, at("11:05:30"))).toBe("1 h 5 min");
});

test("requests come before the agents, and one of several says how many follow", async () => {
  const request: Approval = {
    id: "r1", agentId: "One", tool: "Bash", title: "Delete a folder", detail: "rm -rf build", reason: null, createdAt: "",
  };
  backend.agents = [
    agent("Done", { status: "completed" }),
    agent("Busy", { status: "running", activity: "Command: npm test" }),
    agent("One", { status: "waiting_approval" }),
  ];
  backend.approvals = [request, { ...request, id: "r2", title: "Push by force" }];
  render(<AgentsPage />);
  const waiting = await screen.findByRole("region", { name: "Waiting for your approval" });
  expect(within(waiting).getAllByRole("group")).toHaveLength(2);
  const rows = screen.getAllByRole("button").map((button) => button.textContent!);
  expect(rows.findIndex((it) => it.startsWith("Busy"))).toBeLessThan(rows.findIndex((it) => it.startsWith("Done")));
  expect(rows.some((it) => it.startsWith("OneTalk"))).toBe(false);
  await userEvent.click(within(waiting).getAllByRole("button", { name: "One in Talk" })[0]!);
  await screen.findByText("1 more waits");
});

test("an ended agent keeps its output and offers to resume", async () => {
  backend.agents = [agent("One", { status: "stopped", startedAt: "1", canResume: true })];
  openAgent("One");
  render(<AgentsPage />);
  await screen.findByText("ended terminal");
  await userEvent.click(screen.getByRole("button", { name: "Resume" }));
  await userEvent.click(screen.getByRole("button", { name: "New conversation" }));
  expect(backend.calls).toEqual([
    ["start_agent", { id: "One", fresh: false }],
    ["start_agent", { id: "One", fresh: true }],
  ]);
});

test("a new conversation begins on the agent's page, and only work that it would cut off is asked about", async () => {
  const one = (extra: Partial<Agent>) => {
    backend.agents = [agent("One", { connected: true, startedAt: "1", canResume: true, status: "completed", ...extra })];
    return act(() => emit("agents:changed"));
  };
  const asked: string[] = [];
  backend.overrides["plugin:dialog|message"] = ({ message, buttons }) => {
    asked.push(message);
    return backend.confirmed ? buttons.OkCancelCustom[0] : "Cancel";
  };
  await one({});
  openAgent("One");
  render(<AgentsPage />);
  const button = () => screen.getByRole<HTMLButtonElement>("button", { name: "New conversation" });
  await screen.findByText("live terminal");
  await userEvent.type(screen.getByLabelText("Task"), "Next");
  await userEvent.click(button());
  expect([asked, backend.calls]).toEqual([[], [["start_agent", { id: "One", fresh: true }]]]);
  expect(screen.getByLabelText<HTMLTextAreaElement>("Task").value).toBe("Next");

  await one({ canResume: false, status: "waiting_input" });
  expect(button().disabled, "there is nothing in it to leave").toBe(true);

  await one({ status: "running" });
  backend.confirmed = false;
  await userEvent.click(button());
  expect(asked).toEqual([expect.stringContaining("One is not done yet")]);
  expect(backend.calls).toHaveLength(1);
  await one({ status: "waiting_input", question: "Question: Which color?" });
  backend.confirmed = true;
  await userEvent.click(button());
  expect([asked.length, backend.calls.length]).toEqual([2, 2]);
});

test("a worktree with unsaved work is kept unless the person agrees", async () => {
  backend.agents = [agent("One", { worktreePath: "/w/one", branch: "crewisle/one", executionMode: "worktree" })];
  backend.overrides.remove_agent = ({ keepFiles }) => {
    if (!keepFiles) throw { code: "tool", message: "contains modified or untracked files" };
    backend.agents = [];
    void emit("agents:changed");
  };
  openAgent("One");
  render(<AgentsPage />);
  await choose("One", "Remove…");
  await screen.findByText(/to an agent/);
  expect(backend.calls).toEqual([
    ["remove_agent", { id: "One", keepFiles: false }],
    ["remove_agent", { id: "One", keepFiles: true }],
  ]);
});

test("the working folder is explained in full sentences", () => {
  const git = { state: "repository", branch: "main", hasCommits: true, changedFiles: 1, ahead: 0, behind: 0 } as const;
  expect(explain("worktree", git)).toContain("Your 1 changed file is not committed");
  expect(explain("worktree", { ...git, changedFiles: 0 })).not.toContain("not committed");
  expect(explain("shared", { state: "not_repository" })).toContain("needs a Git repository");
});

test("a model is chosen for a new agent, and by its full name too", async () => {
  backend.accounts = [account("Work", { limits: [limit("five_hour", 91), limit("seven_day", 12)] })];
  backend.projects = [project("Talk", { accountIds: ["Work"] })];
  backend.settings.defaultModel = "sonnet";
  render(<AgentsPage />);
  await newTask();
  fireEvent.change(await screen.findByLabelText("Task"), { target: { value: "Fix it" } });
  expect(screen.getByLabelText<HTMLSelectElement>("Model").value).toBe("sonnet");
  screen.getByText(/5 hours 91%/);

  fireEvent.change(screen.getByLabelText("Model"), { target: { value: "other…" } });
  const name = screen.getByLabelText("Full name of the model");
  fireEvent.change(name, { target: { value: "claude-opus-9" } });
  fireEvent.keyDown(name, { key: "Enter" });
  await waitFor(() => expect(screen.getByRole<HTMLButtonElement>("button", { name: "Start agent" }).disabled).toBe(false));
  fireEvent.click(screen.getByRole("button", { name: "Start agent" }));
  await waitFor(() => expect(backend.calls[0]).toMatchObject(["create_agent", { draft: { model: "claude-opus-9" } }]));
});

test("an exact version and an effort are chosen for a new agent", async () => {
  backend.accounts = [account("Work")];
  backend.projects = [project("Talk", { accountIds: ["Work"] })];
  backend.settings.defaultEffort = "high";
  render(<AgentsPage />);
  await newTask();
  fireEvent.change(await screen.findByLabelText("Task"), { target: { value: "Fix it" } });
  const model = screen.getByLabelText<HTMLSelectElement>("Model");
  const effort = () => screen.getByLabelText<HTMLSelectElement>("Effort");
  const levels = () => [...effort().options].map((option) => option.text);
  expect(effort().value).toBe("high");
  expect([...within(model).getByRole<HTMLOptGroupElement>("group", { name: "Opus" }).children].map((it) => it.textContent)).toEqual(
    ["Opus 5.6", "Opus 5.5", "Opus 5", "Opus 4.8", "Opus 4.7", "Opus 4.6"],
  );

  fireEvent.change(effort(), { target: { value: "xhigh" } });
  fireEvent.change(model, { target: { value: "claude-opus-4-6" } });
  expect(levels()).toEqual(["Default effort", "Low", "Medium", "High", "Max", "Extra high, runs as High"]);
  fireEvent.change(model, { target: { value: "claude-haiku-4-5" } });
  expect([effort().disabled, levels()]).toEqual([true, ["Has no effort levels"]]);
  fireEvent.change(model, { target: { value: "claude-opus-5-5" } });
  expect(levels()).toEqual(["Default effort", "Low", "Medium", "High", "Extra high", "Max"]);
  await waitFor(() => expect(screen.getByRole<HTMLButtonElement>("button", { name: "Start agent" }).disabled).toBe(false));
  fireEvent.click(screen.getByRole("button", { name: "Start agent" }));
  const draft = { model: "claude-opus-5-5", effort: "xhigh" };
  await waitFor(() => expect(backend.calls[0]).toMatchObject(["create_agent", { draft }]));
});

test("a Codex agent gets the models of its own account", async () => {
  backend.accounts = [account("Work", { isDefault: true }), account("Personal", { provider: "codex" })];
  backend.settings = { ...backend.settings, defaultModel: "sonnet", defaultCodexModel: "gpt-5.5", defaultCodexEffort: "ultra" };
  render(<AgentsPage />);
  await newTask();
  fireEvent.change(await screen.findByLabelText("Task"), { target: { value: "Fix it" } });
  const accounts = screen.getByLabelText<HTMLSelectElement>("Account");
  expect([...accounts.options].map((option) => option.text)).toEqual(["Work (Claude)", "Personal (Codex)"]);
  const model = () => screen.getByLabelText<HTMLSelectElement>("Model");
  const levels = () => [...screen.getByLabelText<HTMLSelectElement>("Effort").options].map((option) => option.text);
  expect(model().value).toBe("sonnet");

  fireEvent.change(accounts, { target: { value: "Personal" } });
  await screen.findByRole("option", { name: "GPT-6.2 Sol" });
  expect(model().value).toBe("gpt-5.5");
  expect(levels()).toEqual(["Default effort", "Low", "Medium", "High", "Ultra, runs as High"]);
  fireEvent.change(model(), { target: { value: "gpt-6.2-sol" } });
  expect(levels()).toEqual(["Default effort", "Low", "High", "Max", "Ultra"]);
  await waitFor(() => expect(screen.getByRole<HTMLButtonElement>("button", { name: "Start agent" }).disabled).toBe(false));
  fireEvent.click(screen.getByRole("button", { name: "Start agent" }));
  const draft = { accountId: "Personal", model: "gpt-6.2-sol", effort: "ultra" };
  await waitFor(() => expect(backend.calls[0]).toMatchObject(["create_agent", { draft }]));
});

test("a Codex agent can be set up when its models are not known", async () => {
  backend.overrides.list_codex_models = () => {
    throw { code: "tool", message: "Codex was not found" };
  };
  backend.agents = [agent("Backend", { provider: "codex", model: "gpt-5.5" })];
  openAgent("Backend");
  render(<AgentsPage />);
  const model = await screen.findByLabelText<HTMLSelectElement>("Model");
  expect([...model.options].map((option) => option.text)).toEqual(["Default model", "gpt-5.5", "Another model…"]);
  await screen.findByText("Start opens Codex in its terminal.");
});

test("the cursor stays in the task, whatever else on its island is used", async () => {
  backend.agents = [agent("Tests", { connected: true, startedAt: "2026-01-01T10:00:00.000Z", status: "running" })];
  openAgent("Tests");
  render(<AgentsPage />);
  const form = await screen.findByRole("form", { name: "New task" });
  const task = within(form).getByLabelText<HTMLTextAreaElement>("Task");
  await userEvent.click(form);
  await userEvent.keyboard("a");
  await userEvent.click(within(form).getByRole("button", { name: "Attach files…" }));
  await userEvent.keyboard("b");
  await userEvent.selectOptions(within(form).getByLabelText("Model"), "haiku");
  await waitFor(() => expect(document.activeElement).toBe(task));
  await userEvent.keyboard("c");
  expect(task.value).toBe("abc");

  await waitFor(() => expect(within(form).getByLabelText<HTMLSelectElement>("Model").disabled).toBe(false));
  within(form).getByLabelText("Model").focus(); // As when its menu was closed without a choice.
  await userEvent.keyboard("s");
  expect(task.value).toBe("abcs");

  await userEvent.selectOptions(within(form).getByLabelText("Model"), "Another model…");
  const name = within(form).getByLabelText("Full name of the model");
  expect(document.activeElement).toBe(name);
  await userEvent.type(name, "claude-opus-5{Enter}");
  await waitFor(() => expect(document.activeElement).toBe(task));
  expect(backend.calls.filter(([command]) => command === "assign_task")).toEqual([]);
});

test("a running agent keeps its model and effort until it is restarted", async () => {
  const inUse = { modelInUse: "Sonnet 5.6", effortInUse: "medium" };
  backend.agents = [agent("Backend", { connected: true, choiceWaits: true, model: "opus", ...inUse, status: "completed" })];
  useNavigation.setState({ page: "agents", agentId: "Backend" });
  render(<AgentsPage />);
  await screen.findByText(/It runs on Sonnet 5.6 at medium effort now/);
  fireEvent.change(screen.getByLabelText("Effort"), { target: { value: "max" } });
  await waitFor(() => expect(backend.calls).toContainEqual(["set_agent_effort", { id: "Backend", effort: "max" }]));
  fireEvent.change(screen.getByLabelText("Model"), { target: { value: "" } });
  await waitFor(() => expect(backend.calls).toContainEqual(["set_agent_model", { id: "Backend", model: null }]));
  fireEvent.click(screen.getByRole("button", { name: "Restart now" }));
  await waitFor(() => expect(backend.calls).toContainEqual(["restart_agent", { id: "Backend" }]));
});
