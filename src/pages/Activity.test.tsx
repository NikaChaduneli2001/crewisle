import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { expect, test } from "vitest";
import { AccountsPage } from "../features/accounts/AccountsPage";
import { useNavigation } from "../store/navigation";
import { account, agent, backend, event, limit, startOn, useBackend } from "../test/backend";
import { ActivityPage } from "./Activity";
import { SettingsPage } from "./Settings";

useBackend();

test("the feed is asked for one topic of one agent", async () => {
  const asked: unknown[] = [];
  backend.agents = [agent("Backend"), agent("Tests")];
  backend.overrides.list_activity = (args) => {
    asked.push(args);
    return args.topic ? [] : [event(1, "2026-01-01T10:00:00.000Z")];
  };
  render(<ActivityPage />);
  await screen.findByText("Event 1");
  fireEvent.change(screen.getByLabelText("What to show"), { target: { value: "problems" } });
  fireEvent.change(await screen.findByLabelText("Filter by agent"), { target: { value: "Tests" } });
  await screen.findByText("Nothing matches these filters.");
  expect(asked.at(-1)).toMatchObject({ topic: "problems", agentId: "Tests" });
});

test("the approval history says what was answered and where", async () => {
  startOn("activity");
  const base = { agentId: "g", agentName: "Backend", projectName: "Talk", createdAt: "2026-01-01T10:00:00.000Z", decidedAt: "" };
  backend.decisions = [
    { ...base, id: "1", title: "Delete a folder", detail: "rm -rf src", status: "rejected", via: "island" },
    { ...base, id: "2", title: "Run a command", detail: "ls", status: "expired", via: null },
  ];
  render(<ActivityPage />);
  fireEvent.change(await screen.findByLabelText("What to show"), { target: { value: "decisions" } });
  const row = (await screen.findByText("Delete a folder")).closest("li")!;
  expect(row.textContent).toContain("Rejected on the island");
  expect(screen.getByText("Run a command").closest("li")!.textContent).toContain("Not answered");
  fireEvent.click(screen.getAllByRole("button", { name: "Backend in Talk" })[0]!);
  expect(useNavigation.getState()).toMatchObject({ page: "agents", agentId: "g" });
});

test("limits of a period that is over are not shown as used", async () => {
  backend.accounts = [
    account("Work", { authStatus: "signed_in", limits: [limit("five_hour", 97, "2020-01-01T10:00:00.000Z"), limit("seven_day", 41.4)] }),
    account("New", { authStatus: "signed_in" }),
  ];
  render(<AccountsPage />);
  await screen.findByText("Started again");
  screen.getByText("41% used");
  expect(screen.queryByText("97% used")).toBeNull();
  screen.getByText(/Its limits show here once/);
});

test("notifications can be turned off one by one, and say when macOS blocks them", async () => {
  backend.noticeAccess = "denied";
  render(<SettingsPage />);
  fireEvent.click(await screen.findByRole("button", { name: "Notifications" }));
  fireEvent.click(await screen.findByRole("button", { name: "Open System Settings" }));
  fireEvent.click(screen.getByLabelText("An agent is done"));
  await waitFor(() => expect(backend.settings.notifyDone).toBe(false));
  expect(backend.settings.notifyNeedsYou).toBe(true);
  expect(backend.calls[0]?.[0]).toBe("open_notice_settings");
});

test("the feed can be kept forever", async () => {
  render(<SettingsPage />);
  const kept = await screen.findByLabelText<HTMLSelectElement>("Keep the activity feed for");
  expect(kept.value).toBe("90");
  fireEvent.change(kept, { target: { value: "" } });
  await waitFor(() => expect(backend.settings.keepActivityDays).toBeNull());
});
