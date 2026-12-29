import { act, render } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { ShellView } from "./ShellView";

const terminal = vi.hoisted(() => ({ type: (_keys: string) => {}, print: () => {} }));

vi.mock("./screen", () => ({
  connect: () => ({ attached: Promise.resolve(), close: () => {} }),
  showScreen: () => ({
    fit: { fit: () => {} },
    host: document.createElement("div"),
    view: {
      attachCustomKeyEventHandler: () => {},
      focus: () => {},
      onData: (listener: typeof terminal.type) => ((terminal.type = listener), { dispose: () => {} }),
      onWriteParsed: (listener: typeof terminal.print) => ((terminal.print = listener), { dispose: () => {} }),
    },
  }),
}));

beforeEach(() => void vi.useFakeTimers());
afterEach(() => void vi.useRealTimers());

test("a command that waits for the network, such as a push, is looked at again when it is through", async () => {
  const settled = vi.fn();
  render(<ShellView agentId="x" number={1} isActive onProblem={() => {}} onSettled={settled} />);
  await act(async () => {});
  expect(settled).toHaveBeenCalledTimes(1);
  const print = (pause: number) => {
    terminal.print();
    vi.advanceTimersByTime(pause);
  };

  terminal.type("git push");
  print(3000);
  expect(settled, "it is only being typed").toHaveBeenCalledTimes(1);
  terminal.type("\r");
  print(100);
  print(3000);
  expect(settled).toHaveBeenCalledTimes(2);
  terminal.type("\x1b[1;1R");
  print(100);
  print(3000);
  expect(settled, "its last lines came after a pause").toHaveBeenCalledTimes(3);
  terminal.type("l");
  print(3000);
  expect(settled).toHaveBeenCalledTimes(3);
});
