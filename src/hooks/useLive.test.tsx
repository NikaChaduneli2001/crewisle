import { emit } from "@tauri-apps/api/event";
import { act, render, screen } from "@testing-library/react";
import { expect, test, vi } from "vitest";
import { Fallback } from "../components/Fallback";
import { useBackend } from "../test/backend";
import { useKept, useLive } from "./useLive";

useBackend();

test("a burst of events is shown while it goes on, with one more load at its end", async () => {
  const answers: ((text: string) => void)[] = [];
  const load = () => new Promise<string>((resolve) => answers.push(resolve));
  const View = () => <p>{useLive(load, "agents:changed").data ?? "nothing"}</p>;
  render(<View />);
  await act(() => Promise.resolve());
  for (let n = 0; n < 20; n++) await act(() => emit("agents:changed"));
  expect(answers).toHaveLength(1);

  await act(async () => answers[0]!("first"));
  screen.getByText("first");
  expect(answers).toHaveLength(2);
  await act(async () => answers[1]!("last"));
  screen.getByText("last");
  expect(answers).toHaveLength(2);
});

test("what was there the last time is shown until it is loaded again", async () => {
  const answers: ((text: string) => void)[] = [];
  const load = () => new Promise<string>((resolve) => answers.push(resolve));
  const View = ({ name }: { name: string }) => {
    const { data, isFormer } = useKept(name, load);
    return <p>{`${data ?? "nothing"}${isFormer ? ", for now" : ""}`}</p>;
  };
  const first = render(<View name="a" />);
  screen.getByText("nothing, for now");
  await act(async () => answers[0]!("one"));
  screen.getByText("one");
  first.unmount();

  const other = render(<View name="b" />);
  screen.getByText("nothing, for now");
  other.unmount();
  render(<View name="a" />);
  screen.getByText("one, for now");
  await act(async () => answers[2]!("two"));
  screen.getByText("two");
});

test("a page that can't be drawn says so, and can be tried again", () => {
  const logged = vi.spyOn(console, "error").mockImplementation(() => undefined);
  let broken = true;
  const View = () => {
    if (broken) throw new Error("No such thing");
    return <p>Fine</p>;
  };
  render(
    <Fallback>
      <View />
    </Fallback>,
  );
  expect(screen.getByRole("alert").textContent).toContain("No such thing");
  broken = false;
  act(() => screen.getByRole("button", { name: "Try again" }).click());
  screen.getByText("Fine");
  logged.mockRestore();
});
