import { useEffect, useRef } from "react";
import { detachShell, openShell, resizeShell, writeShell } from "../../services/backend";
import { connect, showScreen } from "./screen";

/** How long nothing is printed until a command may be done. */
const QUIET = 500;

interface Props {
  agentId: string;
  number: number;
  /** Whether the keyboard is for this one, of those side by side. */
  isActive: boolean;
  onProblem: (cause: unknown) => void;
  /** Called when a command may have changed something. */
  onSettled: () => void;
}

/** A window onto one of the person's own shells in an agent's folder. Closing it leaves the shell running. */
export function ShellView({ agentId, number, isActive, onProblem, onSettled }: Props) {
  const container = useRef<HTMLDivElement>(null);
  const latest = useRef({ isActive, onProblem, onSettled });
  latest.current = { isActive, onProblem, onSettled };
  /** Known once it can be typed into. */
  const focus = useRef<() => void>(null);

  useEffect(() => {
    const element = container.current;
    if (!element) return;
    const screen = showScreen("shell", element);
    const { view, fit, host } = screen;
    let closed = false;
    const line = {
      attach: openShell.bind(null, agentId, number),
      detach: detachShell.bind(null, agentId, number),
      write: writeShell.bind(null, agentId, number),
      resize: resizeShell.bind(null, agentId, number),
    };
    const connection = connect(screen, element, line, () => fit.fit());
    view.attachCustomKeyEventHandler((event) => !event.metaKey); // Mac shortcuts belong to the app.
    connection.attached.then(
      () => {
        if (closed) return;
        focus.current = () => view.focus();
        if (latest.current.isActive) view.focus();
        latest.current.onSettled(); // Something may have ended while it was out of sight.
      },
      (cause) => !closed && latest.current.onProblem(cause),
    );

    // The shell does not say when a command ends. What it prints, and then stops printing, does.
    // Each pause counts, because a push waits for the network before it is through.
    let timer = 0;
    let isRunning = false;
    const settle = () => latest.current.onSettled();
    const sent = view.onData((keys) => {
      if (keys.includes("\r")) isRunning = true;
      // What is printed now only shows what is typed. The terminal's own answers begin with Escape.
      else if (!keys.startsWith("\x1b")) isRunning = false;
    });
    const printed = view.onWriteParsed(() => {
      clearTimeout(timer);
      if (isRunning) timer = window.setTimeout(settle, QUIET);
    });

    return () => {
      closed = true;
      focus.current = null;
      clearTimeout(timer);
      sent.dispose();
      printed.dispose();
      connection.close();
      host.remove();
    };
  }, [agentId, number]);

  useEffect(() => {
    if (isActive) focus.current?.();
  }, [isActive]);

  return <div ref={container} className="unzoomed h-full overflow-hidden" />;
}
