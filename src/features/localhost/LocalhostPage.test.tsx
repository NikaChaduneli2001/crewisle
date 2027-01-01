import { render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, expect, test } from "vitest";
import { App } from "../../App";
import { useNavigation } from "../../store/navigation";
import { agent, backend, project, server, startOn, useBackend } from "../../test/backend";
import type { Origin } from "../../types";
import { byPlace, percent, question, since, size } from "./servers";

useBackend();
beforeEach(() => startOn("localhost"));

const byAgent = (extra: Partial<Extract<Origin, { kind: "agent" }>> = {}): Origin => ({
  kind: "agent",
  id: "Checkout",
  name: "Checkout",
  provider: "claude",
  task: "Redesign the checkout",
  isLeft: false,
  ...extra,
});

const open = async (name: RegExp) => userEvent.click(await screen.findByRole("button", { name }));
const detail = (name: string) => screen.findByRole("region", { name });

test("shows what an agent started and what came from elsewhere, each under its place", async () => {
  backend.servers = [
    server(3000, "Vite", { origin: byAgent(), stop: "now", program: "vite", connections: 3, processes: 4 }),
    server(1313, "Hugo", { place: { kind: "folder", name: "~/blog" }, command: "hugo server" }),
    server(64428, "rapportd", { place: { kind: "system" }, origin: { kind: "system" }, stop: "never", opens: false }),
  ];
  render(<App />);
  const web = await detail("Vite on port 3000");
  within(web).getByText("Started while it worked on “Redesign the checkout”.");
  within(web).getByText("npm run dev");
  within(web).getByText("Only this Mac can reach it.");
  for (const place of ["Shop", "~/blog", "macOS"]) screen.getByRole("region", { name: place });

  await open(/Hugo/);
  within(await detail("Hugo on port 1313")).getByText("It was started from VS Code.");
  await open(/rapportd/);
  const system = await detail("rapportd on port 64428");
  expect(within(system).queryByRole("button", { name: /Stop|Open/ })).toBeNull();
});

test("what Crewisle did not start can be looked at alone", async () => {
  backend.servers = [server(3000, "Vite", { origin: byAgent(), stop: "now" }), server(1313, "Hugo")];
  render(<App />);
  await open(/^From elsewhere 1/);
  await detail("Hugo on port 1313");
  expect(screen.queryByText("Vite")).toBeNull();
  await open(/^From Crewisle 1/);
  await detail("Vite on port 3000");
  expect(screen.queryByText("Hugo")).toBeNull();
});

test("one of an agent is stopped at once, and then it is gone", async () => {
  backend.servers = [server(3000, "Vite", { origin: byAgent(), stop: "now" }), server(1313, "Hugo")];
  backend.confirmed = false; // Nobody is asked.
  backend.overrides.stop_server = () => void (backend.servers = backend.servers.slice(1));
  render(<App />);
  await userEvent.click(within(await detail("Vite on port 3000")).getByRole("button", { name: "Stop" }));
  await detail("Hugo on port 1313");
  expect(screen.queryByText("Vite")).toBeNull();
  expect(backend.calls).toEqual([["stop_server", { id: "3000:1" }]]);
});

test("one from elsewhere is stopped only after a question, and what goes wrong is said", async () => {
  backend.servers = [server(5432, "PostgreSQL", { stop: "data", opens: false })];
  backend.confirmed = false;
  render(<App />);
  const stop = async () => userEvent.click(within(await detail("PostgreSQL on port 5432")).getByRole("button", { name: "Stop" }));
  await stop();
  expect(backend.calls).toEqual([]);
  backend.confirmed = true;
  backend.overrides.stop_server = () => {
    throw { code: "tool", message: "PostgreSQL is still at it" };
  };
  await stop();
  expect((await screen.findByRole("alert")).textContent).toContain("still at it");
  await waitFor(() => screen.getByRole("button", { name: "Stop" }));
});

test("leads to the page in the browser, to the project and to the agent", async () => {
  backend.agents = [agent("Checkout")];
  backend.projects = [project("Shop")];
  backend.servers = [server(3000, "Vite", { origin: byAgent({ isLeft: true }), stop: "now" })];
  render(<App />);
  const web = await detail("Vite on port 3000");
  within(web).getByText(/The agent is not running any more, but this still is/);
  await userEvent.click(within(web).getByRole("button", { name: "Open" }));
  expect(backend.calls).toEqual([["open_link", { url: "http://localhost:3000" }]]);
  await userEvent.click(within(web).getByRole("button", { name: "Go to the conversation" }));
  expect(useNavigation.getState()).toMatchObject({ page: "agents", agentId: "Checkout" });
  startOn("localhost");
  await userEvent.click(within(await detail("Vite on port 3000")).getByRole("button", { name: "Shop" }));
  expect(useNavigation.getState()).toMatchObject({ page: "projects", projectId: "Shop" });
});

test("says so when nothing is running", async () => {
  render(<App />);
  await screen.findByText("Nothing is running here");
});

test("is asked about by what ending it means", () => {
  expect(question(server(1, "Vite", { stop: "now" }))).toBeUndefined();
  expect(question(server(1, "Hugo"))?.text).toContain("It comes from VS Code.");
  expect(question(server(1, "Lens", { stop: "quit" }))).toMatchObject({ title: "Quit Lens?", okLabel: "Quit" });
  expect(question(server(1, "Redis", { stop: "service" }))?.text).toContain("when you next log in");
  const container = server(5432, "PostgreSQL", { stop: "container", command: "shop-db", origin: { kind: "docker", image: "postgres" } });
  expect(question(container)?.text).toContain("shop-db is stopped, not removed");
  expect(question(server(1, "node", { origin: { kind: "unknown" } }))?.text).toContain("nothing tells what it is for");
});

test("numbers and times are as fine as they matter", () => {
  const ago = (minutes: number) => since(new Date(0).toISOString(), minutes * 60_000);
  expect([0, 5, 134, 11 * 60 + 5, 24 * 60, 72 * 60].map(ago)).toEqual(["less than a minute", "5 min", "2 h 14 min", "11 h", "1 day", "3 days"]);
  expect([0, 0.42, 3, 12.3, 140].map(percent)).toEqual(["0%", "0.4%", "3%", "12%", "140%"]);
  expect([96, 1229].map((megabytes) => size(megabytes * 1024 ** 2))).toEqual(["96 MB", "1.2 GB"]);
  const folders = [server(1, "a"), server(2, "b", { place: { kind: "programs" } }), server(3, "c")];
  expect(byPlace(folders).map((group) => group.servers.length)).toEqual([2, 1]);
});
