import { Channel } from "@tauri-apps/api/core";
import { FitAddon } from "@xterm/addon-fit";
import { Unicode11Addon } from "@xterm/addon-unicode11";
import { WebglAddon } from "@xterm/addon-webgl";
import { Terminal } from "@xterm/xterm";
import "@xterm/xterm/css/xterm.css";
import { zoom } from "../../components/zoom";

const FONT_SIZE = 12.5;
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

interface Screen {
  view: Terminal;
  fit: FitAddon;
  host: HTMLDivElement;
  isFast: boolean;
}

/**
 * One terminal serves all agents in turn, and others all shells, as many as were ever side by side.
 * The graphics memory of each is large, and WebKit gives back what a closed one used only much later.
 */
const screens = { agent: [] as Screen[], shell: [] as Screen[] };

/** Puts a free terminal, emptied, into `element`, which has to be `unzoomed`. Taking its host out frees it. */
export function showScreen(kind: keyof typeof screens, element: HTMLElement): Screen {
  let screen = screens[kind].find(({ host }) => !host.isConnected);
  if (screen) {
    element.append(screen.host);
    screen.view.reset();
  } else {
    const host = document.createElement("div");
    host.className = "h-full";
    element.append(host);
    const view = new Terminal({
      allowProposedApi: true, // For the Unicode addon.
      cursorBlink: true,
      fontFamily: "Menlo, monospace",
      fontSize: FONT_SIZE * zoom(),
      scrollback: 10_000,
      theme: THEME,
    });
    const fit = new FitAddon();
    view.loadAddon(fit);
    view.loadAddon(new Unicode11Addon());
    view.unicode.activeVersion = "11";
    view.open(host);
    screen = { view, fit, host, isFast: false };
    screens[kind].push(screen);
  }
  if (!screen.isFast) drawWithGraphicsCard(screen);
  return screen;
}

function drawWithGraphicsCard(screen: Screen) {
  try {
    const webgl = new WebglAddon();
    webgl.onContextLoss(() => {
      webgl.dispose();
      screen.isFast = false; // Until it is shown the next time.
    });
    screen.view.loadAddon(webgl);
    screen.isFast = true;
  } catch {
    // Without WebGL xterm.js draws with plain elements, which is slower but complete.
  }
}

/** The process at the other end. */
export interface Line {
  attach: (output: Channel<ArrayBuffer>) => Promise<unknown>;
  detach: (view: number) => Promise<void>;
  write: (keys: string) => Promise<void>;
  resize: (cols: number, rows: number) => Promise<void>;
}

/**
 * Shows what a process prints, in a screen that lies in `element`, and sends it the keys. `fit`
 * makes the screen as large as its place.
 */
export function connect({ view }: Screen, element: HTMLElement, line: Line, fit: () => void) {
  let closed = false;

  // Commands run side by side in the backend, so each key waits for the one before it.
  let sending = Promise.resolve();
  const send = (keys: string) => {
    sending = sending.then(() => line.write(keys)).catch(() => undefined); // Ended meanwhile.
  };
  // Output of the process before may still be in line. It is cleared once it has been drawn, and
  // what the terminal answers to it is not for this one.
  let ours = false;
  view.write("\x1bc", () => (ours = !closed));
  const typing = view.onData((keys) => ours && send(keys));

  // What was printed so far is drawn again in the sizes it had, and then fitted to the window.
  // After that a mark means nothing, since it can only come from the process.
  let isRepeated = false;
  const sizes = view.parser.registerOscHandler(SIZE_MARK, (mark) => {
    if (!ours || isRepeated) return true;
    const [cols, rows] = mark.split(";").map((size) => Math.min(Number(size), MAX_SIZE));
    if (cols && rows) {
      view.resize(cols, rows);
    } else {
      isRepeated = true;
      setTimeout(refit);
    }
    return true;
  });
  const output = new Channel<ArrayBuffer>((bytes) => {
    if (!closed) view.write(new Uint8Array(bytes));
  });
  const refit = () => {
    if (closed || !isRepeated) return;
    view.options.fontSize = FONT_SIZE * zoom(); // The window can be on another screen by now.
    fit();
    void line.resize(view.cols, view.rows).catch(() => undefined);
  };
  const attached = line.attach(output);

  // Once, when the window has got its size. Each change makes the tool draw its prompt again,
  // and it does not find all of the one before.
  let timer = 0;
  const observer = new ResizeObserver(() => {
    clearTimeout(timer);
    timer = window.setTimeout(refit, 120);
  });
  observer.observe(element);

  return {
    attached,
    send,
    refit,
    close: () => {
      closed = true;
      observer.disconnect();
      clearTimeout(timer);
      void attached.catch(() => undefined).finally(() => line.detach(output.id));
      typing.dispose();
      sizes.dispose();
    },
  };
}
