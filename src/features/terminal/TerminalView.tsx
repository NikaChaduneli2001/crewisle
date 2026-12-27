import type { Terminal } from "@xterm/xterm";
import { useEffect, useRef } from "react";
import { attachTerminal, detachTerminal, resizeTerminal, writeTerminal } from "../../services/backend";
import { pastedFiles } from "../attachments/useAttachments";
import { BELOW, foldPrompt } from "./prompt";
import { connect, showScreen } from "./screen";

interface Props {
  agentId: string;
  readOnly: boolean;
  /** Called when the agent has no terminal, as after Crewisle was restarted. */
  onMissing: () => void;
  onPasteFiles: (files: File[]) => void;
  /** Whether the keyboard is for the terminal as soon as it is shown. */
  takesFocus: boolean;
  /** Called once when the tool waits for a task and has the focus, which belongs on the island. */
  onWaiting: () => void;
}

/** A window onto an agent's terminal. Closing it leaves the agent running. */
export function TerminalView({ agentId, readOnly, takesFocus, onMissing, onPasteFiles, onWaiting }: Props) {
  const container = useRef<HTMLDivElement>(null);
  const terminal = useRef<Terminal>(null);
  const missing = useRef(onMissing);
  missing.current = onMissing;
  const waiting = useRef(onWaiting);
  waiting.current = onWaiting;
  const isLive = useRef(!readOnly);
  const refit = useRef<() => void>(null);

  useEffect(() => {
    const element = container.current;
    if (!element) return;
    const screen = showScreen("agent", element);
    const { view, fit, host } = screen;
    terminal.current = view;
    let closed = false;

    const line = {
      attach: attachTerminal.bind(null, agentId),
      detach: detachTerminal.bind(null, agentId),
      write: writeTerminal.bind(null, agentId),
      resize: resizeTerminal.bind(null, agentId),
    };
    const connection = connect(screen, element, line, () => {
      const row = (host.querySelector<HTMLElement>(".xterm-screen")?.offsetHeight ?? 0) / view.rows;
      host.style.height = isLive.current ? `calc(100% + ${BELOW * row}px)` : "100%";
      fit.fit();
      fold.place();
    });
    const fold = foldPrompt(view, host, () => isLive.current, () => waiting.current());
    view.attachCustomKeyEventHandler((event) => {
      if (event.metaKey) return false; // Mac shortcuts belong to the app.
      if (event.key === "Enter" && event.shiftKey) {
        if (event.type === "keydown") connection.send("\x1b\r"); // A new line in the prompt of both tools.
        return false;
      }
      return true;
    });
    void connection.attached.then((found) => {
      if (closed) return;
      if (!found) return missing.current();
      // An agent can be started again while its next task is written, which must not end up in here.
      if (takesFocus && !document.activeElement?.matches("input, textarea, [contenteditable=true]")) view.focus();
    });
    refit.current = connection.refit;

    return () => {
      closed = true;
      connection.close();
      fold.dispose();
      refit.current = null;
      terminal.current = null;
      host.remove();
    };
  }, [agentId]);

  useEffect(() => {
    if (isLive.current === readOnly) {
      isLive.current = !readOnly;
      refit.current?.();
    }
    if (terminal.current) {
      terminal.current.options.disableStdin = readOnly;
      terminal.current.options.cursorBlink = !readOnly;
    }
  }, [readOnly]);

  return (
    <div
      className="min-h-0 flex-1"
      // Before xterm.js, which only knows text.
      onPasteCapture={(event) => {
        const files = readOnly ? [] : pastedFiles(event.clipboardData);
        if (files.length === 0) return;
        event.preventDefault();
        event.stopPropagation();
        onPasteFiles(files);
      }}
    >
      <div ref={container} className="unzoomed h-full overflow-hidden" />
    </div>
  );
}
