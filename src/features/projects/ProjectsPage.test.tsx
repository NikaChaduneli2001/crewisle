import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, test } from "vitest";
import { account, backend, project, useBackend } from "../../test/backend";
import { describe as describeGit } from "./GitSummary";
import { ProjectsPage } from "./ProjectsPage";

useBackend();

test("adding a folder opens the new project", async () => {
  backend.picked = "/code/talk";
  render(<ProjectsPage />);
  await screen.findByText("No projects yet");
  await userEvent.click(screen.getByRole("button", { name: "Add project" }));
  await screen.findByText("/code/talk");
  await screen.findByText("main, 2 changed, 1 to push");
  expect(backend.calls).toEqual([["add_project", { path: "/code/talk" }]]);
});

test("closing the folder picker does nothing", async () => {
  render(<ProjectsPage />);
  await userEvent.click(await screen.findByRole("button", { name: "Add project" }));
  expect(backend.calls).toEqual([]);
});

test("accounts are assigned and unassigned", async () => {
  backend.accounts = [account("Work"), account("Personal")];
  backend.projects = [project("Talk", { accountIds: ["Work"] })];
  render(<ProjectsPage />);
  await userEvent.click(await screen.findByRole("button", { name: /Talk/ }));
  await userEvent.click(await screen.findByRole("checkbox", { name: /Personal/ }));
  await userEvent.click(await screen.findByRole("checkbox", { name: /Work/ }));
  expect(backend.calls).toEqual([
    ["set_project_accounts", { id: "Talk", accountIds: ["Work", "Personal"] }],
    ["set_project_accounts", { id: "Talk", accountIds: [] }],
  ]);
});

test("a project is renamed in place and removed only after a confirmation", async () => {
  backend.projects = [project("Talk")];
  render(<ProjectsPage />);
  const choose = async (item: string) => {
    await userEvent.click(await screen.findByRole("button", { name: "Actions for Talk" }));
    await userEvent.click(await screen.findByRole("menuitem", { name: item }));
  };
  await userEvent.click(await screen.findByRole("button", { name: /Talk/ }));
  await choose("Rename");
  await userEvent.keyboard("Podcast{Enter}"); // The old name is selected, so typing replaces it.
  backend.confirmed = false;
  await choose("Remove from Crewisle…");
  expect(backend.calls).toEqual([["rename_project", { id: "Talk", name: "Podcast" }]]);

  backend.confirmed = true;
  await choose("Remove from Crewisle…");
  await screen.findByRole("heading", { name: "Projects" });
  expect(backend.calls.at(-1)).toEqual(["remove_project", { id: "Talk" }]);
});

test("git states read as plain words", () => {
  const repository = { state: "repository", branch: "dev", hasCommits: true, changedFiles: 0, ahead: 0, behind: 3 } as const;
  expect(describeGit(repository).text).toBe("dev, no changes, 3 to pull");
  expect(describeGit({ ...repository, branch: null, behind: 0 }).text).toBe("No branch checked out, no changes");
  expect(describeGit({ state: "missing_folder" }).text).toBe("Folder not found");
});
