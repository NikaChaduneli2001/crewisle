import { emit } from "@tauri-apps/api/event";
import { act, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, test } from "vitest";
import { Navigation } from "../../components/Navigation";
import { agent, backend, memory, project, useBackend } from "../../test/backend";
import { MemoryPage } from "./MemoryPage";

useBackend();

const inTalk = { projectId: "Talk", projectName: "Talk" };
const open = async (name: string) =>
  userEvent.click(await within(screen.getByRole("navigation", { name: "Whose memory" })).findByRole("button", { name: new RegExp(`^${name}`) }));

test("each scope shows only its own notes", async () => {
  backend.projects = [project("Talk"), project("Blog")];
  backend.agents = [agent("Backend")];
  backend.memory = [
    memory("Small functions", { said: "keep functions small", origin: "explicit" }),
    memory("Uses Stripe", { ...inTalk, layer: "project", category: "decision", learnedBy: "Backend" }),
    memory("Slow query", { ...inTalk, layer: "agent", agentId: "Backend", category: "discovery" }),
    memory("Fix the login", { ...inTalk, layer: "session", agentId: "Backend", category: "session" }),
  ];
  render(<MemoryPage />);
  const small = await screen.findByRole("article", { name: "Small functions" });
  expect(small.textContent).toContain("You said “keep functions small”");
  expect(screen.queryByText("Uses Stripe")).toBeNull();

  await open("Talk");
  expect((await screen.findByRole("article", { name: "Uses Stripe" })).textContent).toContain("Noted by Backend");
  expect(screen.getAllByRole("article")).toHaveLength(1);
  await open("Blog");
  await screen.findByText("Nothing remembered yet");
  await open("Backend");
  await screen.findByRole("article", { name: "Fix the login" });
  expect(screen.getAllByRole("article")).toHaveLength(2);
  await screen.findByText("What it is told when a conversation starts");
});

test("an agent without a project keeps what is known about its folder too", async () => {
  const own = { projectId: "own", projectName: null };
  backend.projects = [project("Talk")];
  backend.agents = [agent("Lisbon", { ...own, ownFolder: "~/Crewisle/Lisbon" })];
  backend.memory = [
    memory("Six years old", { ...own, layer: "project", category: "decision" }),
    memory("Closed on Monday", { ...own, layer: "agent", agentId: "Lisbon", category: "discovery" }),
  ];
  render(<MemoryPage />);
  await open("Lisbon");
  await screen.findByRole("article", { name: "Six years old" });
  expect(screen.getAllByRole("article")).toHaveLength(2);

  for (const kind of ["convention", "dead_end"]) {
    await userEvent.click(await screen.findByRole("button", { name: "Add a note" }));
    await userEvent.selectOptions(screen.getByLabelText("Kind"), kind);
    await userEvent.type(screen.getByLabelText("Title"), "Trams");
    await userEvent.type(screen.getByLabelText("Note"), "No trams");
    await userEvent.click(screen.getByRole("button", { name: "Save" }));
  }
  await userEvent.click(screen.getByRole("button", { name: "Actions for the memory" }));
  await userEvent.click(await screen.findByRole("menuitem", { name: "Forget Lisbon…" }));
  const note = { title: "Trams", content: "No trams", projectId: "own" };
  expect(backend.calls).toEqual([
    ["add_memory", { draft: { ...note, category: "convention" } }],
    ["add_memory", { draft: { ...note, category: "dead_end", agentId: "Lisbon" } }],
    ["forget_memory", { projectId: "own" }],
  ]);
});

test("a guess waits for an answer, and calls for one once it came up again", async () => {
  backend.memory = [memory("Short answers", { status: "suggested", confidence: 0.4 })];
  render(<><Navigation /><MemoryPage /></>);
  await screen.findByText("Is this right about you?");
  expect(screen.queryByLabelText("1 to confirm")).toBeNull();
  await act(async () => {
    backend.memory = [memory("Short answers", { status: "suggested", confidence: 0.64, seen: 2 })];
    await emit("memory:changed");
  });
  await screen.findByLabelText("1 to confirm");
  await userEvent.click(screen.getByRole("button", { name: "No" }));
  await userEvent.click(screen.getByRole("button", { name: "Yes, remember it" }));
  expect(backend.calls).toEqual([
    ["judge_memory", { id: "Short answers", verdict: "dismiss" }],
    ["judge_memory", { id: "Short answers", verdict: "confirm" }],
  ]);
});

test("notes are written, changed and forgotten", async () => {
  backend.projects = [project("Talk")];
  backend.memory = [memory("Tabs", { ...inTalk, layer: "project", category: "convention" })];
  render(<MemoryPage />);
  await open("Talk");
  await userEvent.click(screen.getByRole("button", { name: "Add a note" }));
  const form = within(screen.getByRole("form", { name: "New note" }));
  await userEvent.selectOptions(form.getByLabelText("Kind"), "Known issues");
  await userEvent.type(form.getByLabelText("Title"), "Slow start");
  await userEvent.type(form.getByLabelText("Note"), "Takes a minute");
  await userEvent.click(form.getByRole("button", { name: "Save" }));

  const choose = async (item: string) => {
    await userEvent.click(await screen.findByRole("button", { name: "Actions for Tabs" }));
    await userEvent.click(screen.getByRole("menuitem", { name: item }));
  };
  await choose("Edit");
  await userEvent.type(screen.getByLabelText("Note"), "!");
  await userEvent.click(screen.getByRole("button", { name: "Save" }));
  await choose("Forget…");
  backend.confirmed = false;
  await choose("Forget…");
  expect(backend.calls).toEqual([
    ["add_memory", { draft: { category: "known_issue", title: "Slow start", content: "Takes a minute", projectId: "Talk", agentId: undefined } }],
    ["edit_memory", { id: "Tabs", title: "Tabs", content: "About Tabs!" }],
    ["delete_memory", { id: "Tabs" }],
  ]);
});

test("searching looks everywhere and says where", async () => {
  backend.projects = [project("Talk")];
  backend.memory = [memory("Uses Stripe", { ...inTalk, layer: "project", category: "decision" })];
  render(<MemoryPage />);
  await userEvent.type(await screen.findByLabelText("Search the memory"), "Stripe");
  expect((await screen.findByRole("article", { name: "Uses Stripe" })).textContent).toContain("Talk, Noted by an agent");
  await userEvent.type(screen.getByLabelText("Search the memory"), "x");
  await screen.findByText("Nothing found");
});

test("forgetting a scope and exporting ask first", async () => {
  backend.projects = [project("Talk")];
  render(<MemoryPage />);
  await open("Talk");
  const choose = async (item: string) => {
    await userEvent.click(screen.getByRole("button", { name: "Actions for the memory" }));
    await userEvent.click(screen.getByRole("menuitem", { name: item }));
  };
  await choose("Forget Talk…");
  await choose("Export…");
  backend.picked = "/tmp/memory.md";
  await choose("Export…");
  expect(backend.calls).toEqual([["forget_memory", { projectId: "Talk" }], ["export_memory", { path: "/tmp/memory.md" }]]);
});
