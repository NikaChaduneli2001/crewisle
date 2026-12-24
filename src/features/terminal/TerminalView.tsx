import { Channel } from "@tauri-apps/api/core";
import { FitAddon } from "@xterm/addon-fit";
import { Unicode11Addon } from "@xterm/addon-unicode11";
import { WebglAddon } from "@xterm/addon-webgl";
import { Terminal } from "@xterm/xterm";
import "@xterm/xterm/css/xterm.css";
import { useEffect, useRef } from "react";
import { attachTerminal, detachTerminal, resizeTerminal, writeTerminal } from "../../services/backend";
import { pastedFiles } from "../attachments/useAttachments";
import { BELOW, foldPrompt } from "./prompt";

const THEME = {
  background: "#05070c",
  foreground: "#fff8ee",
  cursor: "#fff8ee",
  cursorAccent: "#05070c",
  selectionBackground: "#3b82ff66",
};

/** Marks, in what the backend repeats, for which size the text after it was printed. See `terminal/mod.rs`. */
const SIZE_MARK = 7717;
const MAX_SIZE = 1000;

/**
 * One terminal serves all agents in turn. Its graphics memory is large, and WebKit gives back
 * what a closed one used only much later.
 */
interface Shared {
  view: Terminal;
  fit: FitAddon;
  host: HTMLDivElement;
  isFast: boolean;
}
let shared: Shared | undefined;

/** Puts the terminal, emptied, into `element`. */
function showTerminal(element: HTMLElement) {
  if (shared) {
    element.append(shared.host);
    shared.view.reset();
  } else {
    const host = document.createElement("div");
    host.className = "h-full";
    element.append(host);
    const view = new Terminal({
      allowProposedApi: true, // For the Unicode addon.
      cursorBlink: true,
      fontFamily: "Menlo, monospace",
      fontSize: 12.5,
      scrollback: 10_000,
      theme: THEME,
    });
    const fit = new FitAddon();
    view.loadAddon(fit);
    view.loadAddon(new Unicode11Addon());
    view.unicode.activeVersion = "11";
    view.open(host);
    shared = { view, fit, host, isFast: false };
  }
  if (!shared.isFast) drawWithGraphicsCard(shared);
  return shared;
}

function drawWithGraphicsCard(terminal: Shared) {
  try {
    const webgl = new WebglAddon();
    webgl.onContextLoss(() => {
      webgl.dispose();
      terminal.isFast = false; // Until an agent is opened the next time.
    });
    terminal.view.loadAddon(webgl);
    terminal.isFast = true;
  } catch {
    // Without WebGL xterm.js draws with plain elements, which is slower but complete.
  }
}

interface Props {
  agentId: string;
  readOnly: boolean;
  /** Called when the agent has no terminal, as after Crewisle was restarted. */
  onMissing: () => void;
  onPasteFiles: (files: File[]) => void;
  /** Called once when the tool waits for a task and has the focus, which belongs on the island. */
  onWaiting: () => void;
}

/** A window onto an agent's terminal. Closing it leaves the agent running. */
export function TerminalView({ agentId, readOnly, onMissing, onPasteFiles, onWaiting }: Props) {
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
    const { view, fit, host } = showTerminal(element);
    terminal.current = view;
    let closed = false;

    // Commands run side by side in the backend, so each key waits for the one before it.
    let sending = Promise.resolve();
    const send = (keys: string) => {
      sending = sending.then(() => writeTerminal(agentId, keys)).catch(() => undefined); // Ended meanwhile.
    };
    // Output of the agent before may still be in line. It is cleared once it has been drawn, and
    // what the terminal answers to it is not for this agent.
    let ours = false;
    view.write("\x1bc", () => (ours = !closed));
    const typing = view.onData((keys) => ours && send(keys));
    view.attachCustomKeyEventHandler((event) => {
      if (event.metaKey) return false; // Mac shortcuts belong to the app.
      if (event.key === "Enter" && event.shiftKey) {
        if (event.type === "keydown") send("\x1b\r"); // A new line in the prompt of both tools.
        return false;
      }
      return true;
    });

    // What was printed so far is drawn again in the sizes it had, and then fitted to the window.
    // After that a mark means nothing, since it can only come from the agent.
    let isRepeated = false;
    const sizes = view.parser.registerOscHandler(SIZE_MARK, (mark) => {
      if (!ours || isRepeated) return true;
      const [cols, rows] = mark.split(";").map((size) => Math.min(Number(size), MAX_SIZE));
      if (cols && rows) {
        view.resize(cols, rows);
      } else {
        isRepeated = true;
        setTimeout(resize);
      }
      return true;
    });
    const output = new Channel<ArrayBuffer>((bytes) => {
      if (!closed) view.write(new Uint8Array(bytes));
    });
    const fold = foldPrompt(view, host, () => isLive.current, () => waiting.current());
    const resize = () => {
      if (closed || !isRepeated) return;
      const row = (host.querySelector<HTMLElement>(".xterm-screen")?.offsetHeight ?? 0) / view.rows;
      host.style.height = isLive.current ? `calc(100% + ${BELOW * row}px)` : "100%";
      fit.fit();
      fold.place();
      void resizeTerminal(agentId, view.cols, view.rows).catch(() => undefined);
    };
    const attached = attachTerminal(agentId, output).then((found) => {
      if (closed) return;
      if (!found) return missing.current();
      view.focus();
    });

    refit.current = resize;
    // Once, when the window has got its size. Each change makes the tool draw its prompt again,
    // and it does not find all of the one before.
    let timer = 0;
    const observer = new ResizeObserver(() => {
      clearTimeout(timer);
      timer = window.setTimeout(resize, 120);
    });
    observer.observe(element);

    return () => {
      closed = true;
      observer.disconnect();
      clearTimeout(timer);
      void attached.finally(() => detachTerminal(agentId, output.id));
      typing.dispose();
      sizes.dispose();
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
      <div ref={container} className="h-full overflow-hidden" />
    </div>
  );
}
