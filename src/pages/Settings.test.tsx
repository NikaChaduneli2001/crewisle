import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import { expect, test } from "vitest";
import { account, backend, useBackend } from "../test/backend";
import { SettingsPage } from "./Settings";

useBackend();

const openPart = async (name: RegExp) => fireEvent.click(await screen.findByRole("button", { name }));

test("with Claude accounts only, nothing asks for Codex", async () => {
  backend.accounts = [account("Work")];
  render(<SettingsPage />);
  await screen.findByLabelText("Model of new agents");
  expect(screen.queryByLabelText(/Codex agents/)).toBeNull();
  await openPart(/^Tools/);
  await screen.findByText("Not installed. Only needed for its own accounts.");
});

test("agents of both kinds have defaults of their own", async () => {
  backend.accounts = [account("Work"), account("Personal", { provider: "codex" })];
  render(<SettingsPage />);
  await screen.findAllByRole("option", { name: "GPT-6.2 Sol" });
  fireEvent.change(screen.getByLabelText("Model of new Codex agents"), { target: { value: "gpt-5.5" } });
  await waitFor(() => expect(backend.settings.defaultCodexModel).toBe("gpt-5.5"));
  fireEvent.change(screen.getByLabelText("Effort of new Claude agents"), { target: { value: "max" } });
  await waitFor(() => expect(backend.settings.defaultEffort).toBe("max"));
  expect(backend.settings).toMatchObject({ defaultModel: null, defaultCodexEffort: null });
  // Now it is needed, so that it is missing is a problem.
  await openPart(/^Tools/);
  expect((await screen.findAllByText("Not found")).length).toBe(2);
});

test("the program of either tool can be chosen", async () => {
  backend.picked = "/opt/codex";
  render(<SettingsPage />);
  await openPart(/^Tools/);
  const choose = await screen.findAllByRole("button", { name: "Choose…" });
  fireEvent.click(choose[1]!);
  await waitFor(() => expect(backend.calls).toContainEqual(["update_settings", { patch: { codexPath: "/opt/codex" } }]));
  fireEvent.click(await screen.findByRole("button", { name: "Detect automatically" }));
  await waitFor(() => expect(backend.settings.codexPath).toBeNull());
});

test("that agents bring in others can be turned off", async () => {
  render(<SettingsPage />);
  fireEvent.click(await screen.findByLabelText("Agents bring in others"));
  await waitFor(() => expect(backend.settings.helpers).toBe(false));
  await waitFor(() => expect(screen.queryByLabelText("Model of those they bring in")).toBeNull());
  expect(screen.queryByLabelText("A task may use")).toBeNull();
});

test("what helpers may cost can be chosen", async () => {
  backend.accounts = [account("Work"), account("Personal", { provider: "codex" })];
  render(<SettingsPage />);
  const model = await screen.findByLabelText<HTMLSelectElement>("Model of Claude agents they bring in");
  expect(model.value).toBe("sonnet");
  fireEvent.change(model, { target: { value: "" } });
  await waitFor(() => expect(backend.settings.helperModel).toBeNull());
  expect(screen.getByLabelText<HTMLSelectElement>("Model of Codex agents they bring in").selectedOptions[0]!.text).toBe("Same as the lead");
  const demanding = screen.getByLabelText<HTMLSelectElement>("Model for design and security");
  expect(demanding.selectedOptions[0]!.text).toBe("Same as the lead");
  fireEvent.change(demanding, { target: { value: "opus" } });
  await waitFor(() => expect(backend.settings.demandingHelperModel).toBe("opus"));
  fireEvent.change(screen.getByLabelText("A task may use"), { target: { value: "30" } });
  await waitFor(() => expect(backend.settings.teamBudget).toBe(30));
  fireEvent.change(screen.getByLabelText("A task may use"), { target: { value: "" } });
  await waitFor(() => expect(backend.settings.teamBudget).toBeNull());
});
