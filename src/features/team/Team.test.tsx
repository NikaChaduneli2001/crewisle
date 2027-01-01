import { emit } from "@tauri-apps/api/event";
import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, expect, test, vi } from "vitest";
import { activeTab, getLayout } from "../../store/editor";
import { useNavigation } from "../../store/navigation";
import { account, agent, backend, change, changes, message, project, startOn, useBackend } from "../../test/backend";
import { AgentsPage } from "../agents/AgentsPage";

// xterm.js needs a real browser.
vi.mock("../terminal/TerminalView", () => ({
  TerminalView: ({ agentId }: { agentId: string }) => <p>Terminal {agentId}</p>,
}));

useBackend();
beforeEach(() => {
  startOn("agents");
  vi.stubGlobal("matchMedia", undefined);
  backend.accounts = [account("Work", { isDefault: true })];
  backend.projects = [project("Shop", { accountIds: ["Work"] })];
  const startedAt = "2026-01-01T10:00:00.000Z";
  backend.agents = [
    agent("lead", { name: "Login limits", task: "Limit the login", status: "running", connected: true, startedAt, activity: "Edit: limit.ts" }),
    agent("tester", { name: "Tester", leadId: "lead", purpose: "Try it out", status: "running", connected: true, startedAt }),
    agent("devops", { name: "DevOps", leadId: "lead", purpose: "Set up the store", status: "completed", startedAt }),
  ];
  backend.team = {
    messages: [
      message(1, "You", "lead", "Limit the login"),
      message(2, "lead", "tester", "Someone has to try it out", { kind: "created" }),
      message(3, "lead", "tester", "Try five wrong passwords", { kind: "task", isOpen: true }),
      message(4, "tester", "devops", "Which port is it on?", { kind: "question" }),
      message(5, "devops", "tester", "8080", { kind: "answer", replyTo: 4 }),
    ],
    files: { "src/limit.ts": "lead", "test/limit.ts": "tester" },
  };
});

/** As large as the big layout needs. */
const onBigScreen = () =>
  vi.stubGlobal("matchMedia", () => ({ matches: true, addEventListener() {}, removeEventListener() {} }));

const openTeam = async () => {
  render(<AgentsPage />);
  await userEvent.click(await screen.findByText("Login limits"));
  return within(await screen.findByRole("log", { name: "What the team writes" }));
};

const asks = (id: number, from: string, text: string, options: string[]) =>
  message(id, from, "You", text, { kind: "question", isOpen: true, options });

test("a team is one entry in the list, which opens on what they write each other", async () => {
  render(<AgentsPage />);
  await screen.findByText("Login limits");
  expect(screen.queryByText("Tester")).toBeNull();
  await userEvent.click(screen.getByText("Login limits"));
  const chat = within(await screen.findByRole("log", { name: "What the team writes" }));
  await chat.findByText("Try five wrong passwords");
  expect(chat.getByText(/brought in/).textContent).toContain("Lead brought in Tester: Someone has to try it out");
  await userEvent.click(screen.getByRole("button", { name: "Only decisions" }));
  expect(chat.queryByText("Try five wrong passwords")).toBeNull();
  chat.getByText("8080");
});

test("a new conversation ends what the team is at, which is asked about first", async () => {
  backend.agents = backend.agents.map((it) => ({ ...it, canResume: true }));
  await openTeam();
  let asked = "";
  backend.overrides["plugin:dialog|message"] = ({ message }) => void (asked = message);
  await userEvent.click(screen.getByRole("button", { name: "New conversation" }));
  expect(asked).toContain("Login limits and Tester are not done yet");
  expect(backend.calls).toEqual([]);
});

test("a new conversation begins without the team and what it wrote", async () => {
  backend.agents = backend.agents.map((it) => ({ ...it, canResume: true, status: "completed", question: null }));
  await openTeam();
  backend.overrides.start_agent = () => {
    backend.agents = backend.agents.filter((it) => !it.leadId);
    backend.team = { messages: [], files: {} };
    return null;
  };
  await userEvent.click(screen.getByRole("button", { name: "New conversation" }));
  await act(() => emit("agents:changed"));
  await waitFor(() => expect(screen.queryByRole("log")).toBeNull());
  await screen.findByText("Terminal lead");
  expect(screen.queryByText("Tester")).toBeNull();
});

test("what an agent writes is shown without the signs of Markdown", async () => {
  const text = "## What `lock` does\n**Five** wrong ones\n```sh\n# all tests\nnpm test\n```\n#12 is fixed";
  backend.team = { ...backend.team, messages: [...backend.team.messages, message(6, "tester", "lead", text, { kind: "report" })] };
  const chat = await openTeam();
  const heading = (await chat.findByText("lock")).parentElement!;
  expect(heading.textContent).toBe("What lock does");
  expect(heading.parentElement!.textContent).toBe("What lock does\nFive wrong ones\n# all tests\nnpm test\n#12 is fixed");
});

test("a helper is opened with its team, and its terminal lies over the talk", async () => {
  render(<AgentsPage />);
  await screen.findByText("Login limits");
  act(() => useNavigation.getState().openAgent("tester"));
  await screen.findByRole("heading", { name: "Login limits" });
  await userEvent.click(within(await screen.findByRole("navigation", { name: "Team" })).getByRole("button", { name: /Tester/ }));
  await screen.findByText("Terminal tester");
  expect(screen.queryByRole("log")).toBeNull();
  await userEvent.click(within(screen.getByRole("region", { name: "Terminal of Tester" })).getByRole("button", { name: "Close" }));
  await screen.findByRole("log");
});

test("the map shows who talks with whom, and leads to what they wrote", async () => {
  await openTeam();
  await userEvent.click(screen.getByRole("button", { name: "Map" }));
  const map = within(await screen.findByRole("region", { name: "Map" }));
  map.getByRole("button", { name: "Lead and Tester: 1 message" });
  await userEvent.click(map.getByRole("button", { name: "Tester and DevOps: 2 messages" }));
  const pair = within(await screen.findByRole("region", { name: "Tester and DevOps" }));
  pair.getByText("Which port is it on?");
  expect(pair.queryByText("Try five wrong passwords")).toBeNull();
});

test("a question of the team is answered below the talk, with a choice or in own words", async () => {
  backend.team = { ...backend.team, messages: [...backend.team.messages, asks(6, "devops", "Which store?", ["Redis", "Postgres"])] };
  const chat = await openTeam();
  const waiting = within(await screen.findByRole("region", { name: "Waiting for you" }));
  waiting.getByText("Which store?");
  // It is there once, and moves into the talk when it is answered.
  expect(chat.queryByText("Which store?")).toBeNull();
  const choice = waiting.getByRole<HTMLButtonElement>("button", { name: "Postgres" });
  expect(choice.disabled, "it could be hit by a click meant for something else").toBe(true);
  await waitFor(() => expect(choice.disabled).toBe(false), { timeout: 2000 });
  await userEvent.click(choice);
  await userEvent.type(waiting.getByLabelText("Your answer"), "Both{Enter}");
  expect(backend.calls).toEqual([
    ["answer_question", { id: 6, answer: "Postgres" }],
    ["answer_question", { id: 6, answer: "Both" }],
  ]);
});

test("what can only be answered in a terminal leads there", async () => {
  backend.agents[1] = { ...backend.agents[1]!, status: "waiting_input", question: "Trust this folder?", waitingSince: "2026-01-01T10:00:00.000Z" };
  await openTeam();
  const waiting = within(await screen.findByRole("region", { name: "Waiting for you" }));
  waiting.getByText("Trust this folder?");
  await userEvent.click(waiting.getByRole("button", { name: "Answer in the terminal" }));
  await screen.findByText("Terminal tester");
});

test("one that waits for a word of the person gets it with two clicks, or is stopped", async () => {
  backend.agents[1] = { ...backend.agents[1]!, status: "waiting_input", activity: "Interrupted", question: null, connected: true };
  await openTeam();
  const waiting = within(await screen.findByRole("group", { name: "Tester waits" }));
  waiting.getByText("Interrupted");
  await userEvent.click(waiting.getByRole("button", { name: "Write to it" }));
  const field = screen.getByLabelText<HTMLTextAreaElement>("Task");
  expect(document.activeElement).toBe(field);
  await userEvent.type(field, "Go on{Enter}");
  await waitFor(() => expect(field.value).toBe(""));
  await userEvent.click(waiting.getByRole("button", { name: "Stop it" }));
  expect(backend.calls).toEqual([
    ["assign_task", { id: "tester", task: "Go on", files: [] }],
    ["stop_agent", { id: "tester" }],
  ]);
});

test("a message is for the lead, unless a name or everyone is chosen", async () => {
  await openTeam();
  const field = () => screen.getByLabelText<HTMLTextAreaElement>("Task");
  await userEvent.type(field(), "Hurry{Enter}");
  await waitFor(() => expect(field().value).toBe(""));
  await userEvent.type(field(), "@Tester once more{Enter}");
  await waitFor(() => expect(field().value).toBe(""));
  await userEvent.selectOptions(screen.getByLabelText("To"), "Everyone");
  await userEvent.type(field(), "Use tabs{Enter}");
  await waitFor(() => expect(backend.calls).toHaveLength(3));
  expect(backend.calls).toEqual([
    ["assign_task", { id: "lead", task: "Hurry", files: [] }],
    ["assign_task", { id: "tester", task: "once more", files: [] }],
    ["tell_team", { id: "lead", words: "Use tabs", files: [] }],
  ]);
  await waitFor(() => expect(screen.getByLabelText<HTMLSelectElement>("To").selectedOptions[0]!.text).toBe("Lead"));
});

test("on a big screen a terminal and the changes stay beside the talk", async () => {
  onBigScreen();
  backend.changes = changes(change("src/limit.ts"), change("test/limit.ts"));
  const chat = await openTeam();
  chat.getByText("8080");
  await screen.findByText("Terminal lead");
  const files = within(screen.getByRole("region", { name: "Changes" }));
  expect((await files.findByTitle("test/limit.ts")).textContent).toContain("Tester");
  await userEvent.click(within(screen.getByRole("navigation", { name: "Team" })).getByRole("button", { name: /DevOps/ }));
  await screen.findByRole("region", { name: "Terminal of DevOps" });
  chat.getByText("8080");
  await userEvent.click(files.getByTitle("test/limit.ts"));
  expect(useNavigation.getState().editor, "that is where the whole team works").toBe("lead");
  const layout = getLayout("lead");
  expect([layout.side, layout.since, activeTab(layout)?.path, activeTab(layout)?.isDiff]).toEqual(["changes", "task", "test/limit.ts", true]);
});

test("an agent alone has its changes beside it on a big screen, until they are hidden", async () => {
  onBigScreen();
  backend.agents = [backend.agents[0]!];
  backend.team = { messages: [], files: {} };
  backend.changes = changes(change("src/limit.ts"));
  render(<AgentsPage />);
  await userEvent.click(await screen.findByText("Login limits"));
  const beside = await screen.findByRole("region", { name: "Changes beside" });
  await userEvent.click(within(beside).getByRole("button", { name: "Hide" }));
  expect(screen.queryByRole("region", { name: "Changes beside" })).toBeNull();
  await userEvent.click(screen.getByRole("button", { name: "Changes beside" }));
  await screen.findByRole("region", { name: "Changes beside" });
});

test("an agent alone asks on its island", async () => {
  backend.agents = [backend.agents[0]!];
  backend.team = { messages: [asks(1, "lead", "Which limit?", ["Five", "Ten"])], files: {} };
  render(<AgentsPage />);
  await userEvent.click(await screen.findByText("Login limits"));
  const island = within(await screen.findByRole("group", { name: "Question" }));
  await waitFor(() => expect(island.getByRole<HTMLButtonElement>("button", { name: "Five" }).disabled).toBe(false), { timeout: 2000 });
  await userEvent.click(island.getByRole("button", { name: "Five" }));
  expect(backend.calls).toEqual([["answer_question", { id: 1, answer: "Five" }]]);
  await act(async () => {
    backend.team = { messages: [], files: {} };
    await emit("team:changed");
  });
  await screen.findByLabelText("New task");
});
