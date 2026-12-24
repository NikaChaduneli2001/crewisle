import { emit } from "@tauri-apps/api/event";
import { act, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { expect, test } from "vitest";
import { account, backend, useBackend } from "../../test/backend";
import { AccountsPage } from "./AccountsPage";

useBackend();

async function choose(name: string, item: string) {
  await userEvent.click(await screen.findByRole("button", { name: `Actions for ${name}` }));
  await userEvent.click(await screen.findByRole("menuitem", { name: item }));
}

test("a new account goes straight to its sign-in", async () => {
  render(<AccountsPage />);
  await screen.findByText("No accounts yet");
  await userEvent.click(screen.getByRole("button", { name: "Add account" }));
  await userEvent.type(screen.getByLabelText("Account name"), " Work {Enter}");
  await screen.findByText("Work");
  expect(backend.calls).toEqual([["add_account", { name: "Work", provider: "claude" }], ["sign_in_account", { id: "Work" }]]);
});

test("a ChatGPT account is added for Codex", async () => {
  render(<AccountsPage />);
  await userEvent.click(await screen.findByRole("button", { name: "Add account" }));
  await userEvent.click(screen.getByRole("radio", { name: "ChatGPT" }));
  await userEvent.type(screen.getByLabelText("Account name"), "Personal");
  await userEvent.click(screen.getByRole("button", { name: "Continue in the browser" }));
  await screen.findByRole("img", { name: "Codex" });
  expect(backend.calls[0]).toEqual(["add_account", { name: "Personal", provider: "codex" }]);
});

test("escape adds nothing", async () => {
  render(<AccountsPage />);
  await userEvent.click(await screen.findByRole("button", { name: "Add account" }));
  await userEvent.type(screen.getByLabelText("Account name"), "Work{Escape}");
  expect(screen.queryByLabelText("Account name")).toBeNull();
  expect(backend.calls).toEqual([]);
});

test("a sign-in shows its progress, its failure and its result", async () => {
  const show = (extra: Parameters<typeof account>[1]) =>
    act(async () => {
      backend.accounts = [account("Work", extra)];
      await emit("accounts:changed");
    });
  render(<AccountsPage />);
  await show({ signIn: { state: "in_progress" } });
  await screen.findByText(/Finish signing in in your browser/);
  await userEvent.click(screen.getByRole("button", { name: "Cancel" }));
  expect(backend.calls).toEqual([["cancel_sign_in", { id: "Work" }]]);

  await show({ signIn: { state: "failed", problem: "Access denied" } });
  expect((await screen.findByRole("alert")).textContent).toContain("Access denied");
  await screen.findByRole("button", { name: "Sign in" });

  await show({ authStatus: "signed_in", email: "me@example.com", plan: "max" });
  await screen.findByText("Max");
  expect(screen.queryByRole("button", { name: "Sign in" })).toBeNull();
});

test("one login used twice is pointed out", async () => {
  const signedIn = { authStatus: "signed_in", email: "me@example.com" } as const;
  const chatGpt = account("ChatGPT", { ...signedIn, provider: "codex" });
  backend.accounts = [account("Work", signedIn), account("Personal", signedIn), account("Client"), chatGpt];
  render(<AccountsPage />);
  await screen.findByText("Same Claude login as Work");
  await screen.findByText("Same Claude login as Personal");
  expect(screen.queryByText(/Same ChatGPT login/)).toBeNull();
});

test("removing needs a confirmation, and a refusal is explained", async () => {
  backend.accounts = [account("Work")];
  backend.confirmed = false;
  render(<AccountsPage />);
  await choose("Work", "Remove…");
  expect(backend.calls).toEqual([]);

  backend.confirmed = true;
  backend.overrides.remove_account = () => {
    throw { code: "invalid", message: "Work still has agents. Remove them first." };
  };
  await choose("Work", "Remove…");
  expect((await screen.findByRole("alert")).textContent).toContain("still has agents");
  expect(backend.calls).toEqual([["remove_account", { id: "Work" }]]);
});

test("the default account can be changed, and only from another account", async () => {
  backend.accounts = [account("Work", { isDefault: true }), account("Personal")];
  render(<AccountsPage />);
  await choose("Personal", "Make default");
  expect(backend.calls).toEqual([["set_default_account", { id: "Personal" }]]);
  await userEvent.click(screen.getByRole("button", { name: "Actions for Work" }));
  expect(screen.queryByRole("menuitem", { name: "Make default" })).toBeNull();
  await userEvent.keyboard("{Escape}");
  expect(screen.queryByRole("menu")).toBeNull();
});
