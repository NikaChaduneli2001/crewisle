import { act, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { emit } from "@tauri-apps/api/event";
import { beforeEach, expect, test, vi } from "vitest";
import { account, agent, backend, made, startOn, useBackend } from "../../test/backend";
import { useNavigation } from "../../store/navigation";
import { AgentsPage } from "../agents/AgentsPage";
import { readTable } from "./csv";
import { bestOf, kindOf } from "./kinds";
import { Markdown } from "./Markdown";
import { beside } from "./paths";

// xterm.js needs a real browser.
vi.mock("../terminal/TerminalView", () => ({ TerminalView: () => <p>terminal</p> }));

useBackend();
beforeEach(() => {
  vi.unstubAllGlobals();
  startOn("agents");
  backend.accounts = [account("Work", { isDefault: true })];
  backend.agents = [
    agent("Lisbon", { projectId: "own", projectName: null, ownFolder: "~/Crewisle/Lisbon", status: "completed", task: "Plan", startedAt: "1" }),
  ];
});

const wide = () => vi.stubGlobal("matchMedia", () => ({ matches: true, addEventListener() {}, removeEventListener() {} }));
const calls = (command: string) => backend.calls.filter(([name]) => name === command).map(([, args]) => args);

async function openLisbon(file?: string) {
  useNavigation.getState().openAgent("Lisbon", file);
  render(<AgentsPage />);
  await screen.findByRole("heading", { name: "Lisbon" });
}

test("a text is shown as it is meant to be read", () => {
  const onOpen = vi.fn();
  const text = `# Four days
Take **tram 28** and *walk*, ~~no car~~. Costs \`40 €\` &amp; more\\!

1. One
   - inner
2. Two

- [x] Tickets
- [ ] Hotel

| Day | Cost | |
| --- | ---: | - |
| One | 40 | |
| Two |  | rain<br>all day |

> Closed on Monday

\`\`\`sh
npm test
\`\`\`

See [the map](days/map.md), [the site][site], <https://example.com/a> and [nothing].
<script>alert(1)</script> <b onclick="x()">bold</b>

[site]: https://example.com/site`;
  const { container } = render(<Markdown onOpen={onOpen}>{text}</Markdown>);
  screen.getByRole("heading", { level: 1, name: "Four days" });
  expect(container.querySelector("p")!.textContent).toBe("Take tram 28 and walk, no car. Costs 40 € & more!");
  expect([...container.querySelectorAll("strong, em, s, code")].map((it) => it.textContent)).toEqual([
    "tram 28", "walk", "no car", "40 €",
  ]);
  expect(container.querySelector("ol > li > ul > li")!.textContent).toBe("inner");
  expect(screen.getAllByRole<HTMLInputElement>("checkbox").map((it) => it.checked)).toEqual([true, false]);
  const cells = [...container.querySelectorAll("tbody tr")].map((row) => [...row.children].map((it) => it.textContent));
  expect(cells).toEqual([["One", "40", ""], ["Two", "", "rainall day"]]);
  expect(container.querySelector("blockquote")!.textContent).toBe("Closed on Monday");
  expect(container.querySelector("pre")!.textContent).toBe("npm test");
  expect(container.querySelector("script, b")).toBeNull();

  for (const name of ["the map", "the site", "https://example.com/a"]) screen.getByRole("button", { name }).click();
  expect(onOpen.mock.calls.flat()).toEqual(["days/map.md", "https://example.com/site", "https://example.com/a"]);
  expect(container.textContent).toContain("and [nothing].");
});

test("a picture from the web is only a link, so that nobody is told that the file is read", () => {
  const picture = vi.fn((path: string, about: string) => <i>{`${about} in ${path}`}</i>);
  const { container } = render(
    <Markdown onOpen={() => {}} picture={picture}>{"![Costs](chart.png) ![Seen](https://example.com/a.png)"}</Markdown>,
  );
  screen.getByText("Costs in chart.png");
  screen.getByRole("button", { name: "Seen" });
  expect(container.querySelector("img")).toBeNull();
});

test("a table is read with quotes, empty cells and whatever separates its columns", () => {
  expect(readTable('\uFEFFName,Note\r\n"Tram, 28","says ""hi""\nthere"\r\nBus,\r\n')).toEqual([
    ["Name", "Note"],
    ["Tram, 28", 'says "hi"\nthere'],
    ["Bus", ""],
  ]);
  expect(readTable("Name;Cost\nTram;1,50")).toEqual([["Name", "Cost"], ["Tram", "1,50"]]);
  expect(readTable("")).toEqual([]);
});

test("a link leads to a file of the same folder, and to nothing outside of it", () => {
  expect(beside("days/One.md", "../Costs%20all.csv#top")).toBe("Costs all.csv");
  expect(beside("Plan.md", "./days/One.md")).toBe("days/One.md");
  for (const to of ["../secret", "/etc/hosts", "file:///etc/hosts", "javascript:alert(1)", "#top"]) {
    expect(beside("Plan.md", to), to).toBeUndefined();
  }
});

test("what is meant to be read comes before what it was made with", () => {
  expect(bestOf([{ path: "make.py" }, { path: "Costs.XLSX" }, { path: "Plan.md" }])).toEqual({ path: "Costs.XLSX" });
  expect(bestOf([{ path: "make.py" }])).toEqual({ path: "make.py" });
  expect(["a.MD", "a.tsv", "a.svg", "a.txt", "Makefile", "a.docx"].map(kindOf)).toEqual([
    "markdown", "table", "picture", "plain", "code", "other",
  ]);
});

test("the latest file is beside the conversation, and another one can be chosen there", async () => {
  wide();
  const writeText = vi.fn(async () => {});
  vi.stubGlobal("navigator", Object.assign(Object.create(navigator), { clipboard: { writeText } }));
  backend.made = made();
  await openLisbon();
  const panel = await screen.findByRole("region", { name: "Files beside" });
  await within(panel).findByText(/What the agent makes is shown here/);
  await act(async () => {
    backend.made = made("make.py", "Plan.md", "Costs.xlsx", "days/One.md");
    backend.contents = { "Plan.md": "# Four days\n\n[Costs](Costs.xlsx) and [more](https://example.com)" };
    await emit("activity:appended");
  });
  await within(panel).findByRole("heading", { name: "Four days" }, { timeout: 2500 });
  expect(within(panel).getAllByRole("button", { pressed: false }).map((it) => it.textContent)).toEqual(["Costs.xlsx", "One.md"]);

  await userEvent.click(within(panel).getByRole("button", { name: "Copy" }));
  await within(panel).findByRole("button", { name: "Copied" });
  expect(writeText).toHaveBeenCalledWith(backend.contents["Plan.md"]);
  backend.picked = "/desk/Plan.md";
  await userEvent.click(within(panel).getByRole("button", { name: "Save as…" }));
  await waitFor(() => expect(calls("export_made")).toEqual([{ id: "Lisbon", path: "Plan.md", to: "/desk/Plan.md" }]));
  await userEvent.click(within(panel).getByRole("button", { name: "more" }));
  expect(calls("open_link")).toEqual([{ url: "https://example.com" }]);

  // It has its own app, and nothing here that could show it.
  await userEvent.click(within(panel).getByRole("button", { name: "Costs" }));
  const other = await within(panel).findByRole("region", { name: "Costs.xlsx" });
  await within(other).findByText("1 kB");
  expect(within(other).queryByRole("button", { name: "Copy" })).toBeNull();
  await userEvent.click(within(other).getAllByRole("button", { name: "Open" }).at(-1)!);
  expect(calls("open_made")).toEqual([{ id: "Lisbon", path: "Costs.xlsx" }]);

  await userEvent.click(within(panel).getByRole("button", { name: "+1" }));
  await within(await screen.findByRole("navigation", { name: "Files" })).findByRole("button", { name: "make.py" });
  await userEvent.click(screen.getByRole("button", { name: "Conversation" }));
  await userEvent.click(screen.getByRole("button", { name: "Files beside" }));
  expect(screen.queryByRole("region", { name: "Files beside" })).toBeNull();
  await screen.findByRole("button", { name: "4 files" });
});

test("a file can be changed among all of them, and is read again afterwards", async () => {
  backend.made = made("Plan.md", "days/One.md");
  backend.contents = { "Plan.md": "# Four days" };
  await openLisbon("Plan.md");
  await screen.findByRole("heading", { name: "Four days" });
  expect(screen.queryByRole("button", { name: /^Changes/ })).toBeNull();
  await within(screen.getByRole("navigation", { name: "Files" })).findByRole("button", { name: "days" });
  await userEvent.click(screen.getByRole("button", { name: "Edit" }));
  await screen.findByRole("button", { name: "Read" });
  expect(screen.queryByRole("heading", { name: "Four days" })).toBeNull();
  await userEvent.click(screen.getByRole("button", { name: "Read" }));
  await screen.findByRole("heading", { name: "Four days" });
});

test("the folder of a task can become a project", async () => {
  backend.made = made("Plan.md");
  await openLisbon();
  await screen.findByRole("button", { name: "1 file" });
  screen.getByText(/^No project/);
  await userEvent.click(screen.getByRole("button", { name: "~/Crewisle/Lisbon" }));
  await userEvent.click(screen.getByRole("button", { name: "Make it a project" }));
  expect(backend.calls).toEqual([["show_made", { id: "Lisbon" }], ["make_project", { id: "own" }]]);
  await act(async () => {
    backend.agents = [agent("Lisbon", { projectId: "own", projectName: "Lisbon" })];
    await emit("agents:changed");
  });
  await waitFor(() => expect(screen.queryByRole("button", { name: "Make it a project" })).toBeNull());
  expect(screen.queryByRole("button", { name: /^Files/ }), "its files are code now, which is in the editor").toBeNull();
  expect(screen.queryByRole("button", { name: "1 file" })).toBeNull();
});
