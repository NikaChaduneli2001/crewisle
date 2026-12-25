import { emit } from "@tauri-apps/api/event";
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, expect, test, vi } from "vitest";
import { account, agent, backend, drag, project, startOn, useBackend } from "../../test/backend";
import { useNavigation } from "../../store/navigation";
import { AgentsPage } from "../agents/AgentsPage";
import { fileSize } from "./Attachments";

// xterm.js needs a real browser. This one only pastes a picture when it is clicked.
vi.mock("../terminal/TerminalView", () => ({
  TerminalView: ({ onPasteFiles }: { onPasteFiles: (files: File[]) => void }) => (
    <button type="button" onClick={() => onPasteFiles([new File(["x"], "image.png")])}>
      Conversation in the terminal
    </button>
  ),
}));

useBackend();
beforeEach(() => {
  startOn("agents");
  backend.accounts = [account("Work", { isDefault: true })];
  backend.projects = [project("Talk", { accountIds: ["Work"] })];
});

const attached = () => within(screen.getByRole("list", { name: "Attached files" })).getAllByRole("listitem").map((it) => it.textContent);
const calls = (command: string) => backend.calls.filter(([name]) => name === command).map(([, args]) => args);
const paste = (target: HTMLElement, files: File[], text = "") =>
  fireEvent.paste(target, { clipboardData: { files, getData: () => text } });

async function openForm() {
  const view = render(<AgentsPage />);
  await act(() => useNavigation.getState().openNewTask());
  await userEvent.type(await screen.findByLabelText("Name"), "Backend");
  await screen.findByText(/appear in the project folder/);
  return view;
}

async function openAgent(extra: Parameters<typeof agent>[1]) {
  backend.agents = [agent("Tests", extra)];
  useNavigation.getState().openAgent("Tests");
  render(<AgentsPage />);
  await screen.findByRole("heading", { name: "Tests" });
}

test("a new agent gets the files that were chosen, dropped and pasted", async () => {
  await openForm();
  backend.picked = ["/desk/plan.pdf"];
  await userEvent.click(screen.getByRole("button", { name: "Attach files…" }));
  await screen.findByText("plan.pdf");

  await drag("enter", "/desk/shot.png");
  screen.getByText("Drop to attach to the task");
  await drag("drop", "/desk/shot.png", "/desk/no.txt");
  expect(screen.queryByText("Drop to attach to the task")).toBeNull();
  await screen.findByText("no.txt");

  paste(screen.getByLabelText("Task"), [new File(["x"], "image.png")]);
  await screen.findByText("image.png");
  expect(calls("attach_pasted")).toEqual([{ name: "image.png", data: "eA==" }]);
  await userEvent.click(screen.getByRole("button", { name: "Remove no.txt" }));
  expect(attached()).toEqual(["plan.pdf1 kB", "shot.png1 kB", "image.png1 kB"]);
  expect(calls("release_files")).toEqual([{ ids: ["no.txt"] }]);

  const start = screen.getByRole<HTMLButtonElement>("button", { name: "Start agent" });
  expect(start.disabled).toBe(true);
  screen.getByText(/Write what it should do/);
  await userEvent.type(screen.getByLabelText("Task"), "Look");
  await userEvent.click(start);
  await screen.findByRole("heading", { name: "Backend" });
  expect(calls("assign_task")).toEqual([{ id: "new", task: "Look", files: ["plan.pdf", "shot.png", "image.png"] }]);
  const sent = backend.calls.findIndex(([name]) => name === "assign_task");
  expect(backend.calls.slice(0, sent).filter(([name]) => name === "release_files")).toHaveLength(1);
});

test("text is pasted as text, also when a picture of it comes along", async () => {
  await openForm();
  const field = screen.getByLabelText("Task");
  expect(paste(field, [new File(["x"], "image.png")], "A cell of a table")).toBe(true);
  expect(paste(field, [], "Only text")).toBe(true);
  expect(paste(field, [new File(["x"], "a.pdf")], "/desk/a.pdf")).toBe(false);
  await screen.findByText("a.pdf");
  expect(calls("attach_pasted")).toHaveLength(1);
});

test("what is not sent is let go", async () => {
  await openForm();
  await drag("drop", "/desk/a.txt");
  await screen.findByText("a.txt");
  await userEvent.click(screen.getByRole("button", { name: "Agents" }));
  expect(calls("release_files")).toEqual([{ ids: ["a.txt"] }]);
});

test("a file that can't be taken is explained", async () => {
  await openForm();
  backend.overrides.attach_files = () => {
    throw { code: "invalid", message: "“work” is a folder. Attach the files in it instead." };
  };
  await drag("drop", "/desk/work");
  await screen.findByText(/is a folder/);
  expect(screen.queryByRole("list", { name: "Attached files" })).toBeNull();
});

test("what is pasted into the terminal of an agent goes to its prompt", async () => {
  await openAgent({ connected: true, startedAt: "2026-01-01T10:00:00.000Z", status: "running" });
  await userEvent.click(screen.getByRole("button", { name: "Conversation in the terminal" }));
  await waitFor(() => expect(calls("type_files")).toEqual([{ id: "Tests", files: ["image.png"] }]));

  backend.overrides.type_files = () => {
    throw { code: "invalid", message: "Answer Claude's question in the terminal first" };
  };
  await userEvent.click(screen.getByRole("button", { name: "Conversation in the terminal" }));
  await screen.findByText(/Answer Claude's question/);
  expect(calls("release_files")).toEqual([{ ids: ["image.png"] }]);
});

test("files dropped on an agent go with its next task, which stays until it was sent", async () => {
  await openAgent({ connected: true, startedAt: "2026-01-01T10:00:00.000Z", status: "running" });
  await drag("enter", "/desk/a.txt");
  screen.getByText("Drop to attach to the task");
  await drag("drop", "/desk/a.txt");
  const form = await screen.findByRole("form", { name: "New task" });
  await within(form).findByText("a.txt");
  backend.overrides.assign_task = () => {
    throw { code: "invalid", message: "Not signed in" };
  };
  await userEvent.type(within(form).getByLabelText("Task"), "Look{Enter}");
  await screen.findByText("Not signed in");
  expect(attached()).toEqual(["a.txt1 kB"]);

  delete backend.overrides.assign_task;
  await userEvent.click(within(form).getByRole("button", { name: "Send" }));
  await waitFor(() => expect(screen.queryByRole("list", { name: "Attached files" })).toBeNull());
  expect(within(form).getByLabelText<HTMLTextAreaElement>("Task").value).toBe("");
  expect(calls("assign_task").at(-1)).toEqual({ id: "Tests", task: "Look", files: ["a.txt"] });
});

test("an agent that waits for the connection says so", async () => {
  const activity = "No answer from Claude. Trying again in 10 seconds, 3 of 20";
  await openAgent({ connected: true, startedAt: "2026-01-01T10:00:00.000Z", status: "running", activity, retrying: true });
  screen.getByText(activity);
  backend.agents = [{ ...backend.agents[0]!, retrying: false }];
  await act(() => emit("agents:changed"));
  await waitFor(() => expect(screen.queryByText(activity)).toBeNull());
});

test("sizes are short", () => {
  expect([999, 1200, 999_600, 5_240_000].map(fileSize)).toEqual(["999 byte", "1 kB", "1 MB", "5.2 MB"]);
});
