import { useEffect, useRef } from "react";
import { detachShell, openShell, resizeShell, writeShell } from "../../services/backend";
import { connect, showScreen } from "./screen";

/** How long nothing is printed until a command counts as done. */
const QUIET = 500;

interface Props {
  agentId: string;
  onProblem: (cause: unknown) => void;
  /** Called when a command may have changed something. */
  onSettled: () => void;
}

/** A window onto the person's own shell in an agent's folder. Closing it leaves the shell running. */
export function ShellView({ agentId, onProblem, onSettled }: Props) {
  const container = useRef<HTMLDivElement>(null);
  const latest = useRef({ onProblem, onSettled });
  latest.current = { onProblem, onSettled };

  useEffect(() => {
    const element = container.current;
    if (!element) return;
    const screen = showScreen("shell", element);
    const { view, fit, host } = screen;
    let closed = false;
    const line = {
      attach: openShell.bind(null, agentId),
      detach: detachShell.bind(null, agentId),
      write: writeShell.bind(null, agentId),
      resize: resizeShell.bind(null, agentId),
    };
    const connection = connect(screen, element, line, () => fit.fit());
    view.attachCustomKeyEventHandler((event) => !event.metaKey); // Mac shortcuts belong to the app.
    connection.attached.then(
      () => !closed && view.focus(),
      (cause) => !closed && latest.current.onProblem(cause),
    );

    // The shell does not say when a command ends. What it prints, and then stops printing, does.
    let timer = 0;
    let isWaiting = false;
    const settle = () => {
      isWaiting = false;
      latest.current.onSettled();
    };
    const sent = view.onData((keys) => (isWaiting ||= keys.includes("\r")));
    const printed = view.onWriteParsed(() => {
      clearTimeout(timer);
      if (isWaiting) timer = window.setTimeout(settle, QUIET);
    });

    return () => {
      closed = true;
      clearTimeout(timer);
      sent.dispose();
      printed.dispose();
      connection.close();
      host.remove();
    };
  }, [agentId]);

  return <div ref={container} className="h-full overflow-hidden" />;
}
