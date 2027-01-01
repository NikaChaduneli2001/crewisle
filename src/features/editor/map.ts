import { syntaxTree } from "@codemirror/language";
import { EditorView, ViewPlugin, type ViewUpdate } from "@codemirror/view";
import { highlightTree } from "@lezer/highlight";
import { KINDS, colorOf } from "./look";
import { marksField, writersField } from "./signs";

/** In pixels: how high a line is, how wide a letter, and where the code begins. */
const [LINE, LETTER, LEFT] = [2.6, 0.95, 9];
/** An editor that is narrower than this shows no map. */
const NARROW = 480;
const MARKS = { added: "#7fe3ac", modified: "#74aaff", deleted: "#ff9aa4" };

/** Which lines there is room for. A long file moves along as it is scrolled, as the code does. */
export function window(lines: number, room: number, first: number, last: number) {
  const fitting = Math.max(1, Math.floor(room / LINE));
  const shown = last - first + 1;
  const share = lines <= shown ? 0 : (first - 1) / (lines - shown);
  const top = lines <= fitting ? 1 : 1 + Math.round((lines - fitting) * Math.min(1, share));
  return { top, bottom: Math.min(lines, top + fitting - 1) };
}

/** The whole file drawn small at the right, with what is in sight, what changed and who writes. */
export const codeMap = ViewPlugin.fromClass(
  class {
    readonly dom = document.createElement("div");
    readonly canvas = this.dom.appendChild(document.createElement("canvas"));
    readonly sight = this.dom.appendChild(document.createElement("div"));
    top = 1;
    due = 0;

    constructor(readonly view: EditorView) {
      this.dom.className = "cm-map";
      this.dom.setAttribute("aria-hidden", "true");
      view.dom.appendChild(this.dom);
      view.scrollDOM.addEventListener("scroll", this.ask, { passive: true });
      this.dom.addEventListener("pointerdown", this.press);
      this.ask();
    }

    update({ docChanged, geometryChanged, startState, state }: ViewUpdate) {
      const isOther =
        syntaxTree(startState) !== syntaxTree(state) ||
        startState.field(marksField) !== state.field(marksField) ||
        startState.field(writersField) !== state.field(writersField);
      if (docChanged || geometryChanged || isOther) this.ask();
    }

    /** Once for each picture on the screen, however much happens meanwhile. */
    ask = () => {
      this.due ||= requestAnimationFrame(() => {
        this.due = 0;
        this.draw();
      });
    };

    press = (event: PointerEvent) => {
      event.preventDefault();
      const go = ({ clientY }: PointerEvent) => {
        const { doc } = this.view.state;
        const line = this.top + Math.floor((clientY - this.dom.getBoundingClientRect().top) / (LINE * this.scale()));
        const at = doc.line(Math.min(doc.lines, Math.max(1, line))).from;
        this.view.dispatch({ effects: EditorView.scrollIntoView(at, { y: "center" }) });
      };
      go(event);
      this.dom.setPointerCapture(event.pointerId);
      this.dom.addEventListener("pointermove", go);
      this.dom.addEventListener("lostpointercapture", () => this.dom.removeEventListener("pointermove", go), { once: true });
    };

    /** The letters are larger on a big screen, and so is this. */
    scale = () => Number(getComputedStyle(this.dom).getPropertyValue("--zoom")) || 1;

    draw() {
      const { view, dom, canvas } = this;
      const { state, scrollDOM } = view;
      const { doc } = state;
      const scale = this.scale();
      view.dom.style.setProperty("--map", view.dom.clientWidth < NARROW * scale ? "0" : "1");
      dom.style.top = `${scrollDOM.offsetTop}px`;
      const [width, height] = [dom.clientWidth, dom.clientHeight];
      const context = canvas.getContext("2d");
      if (!context || width === 0 || height === 0) return;
      const sharp = devicePixelRatio || 1;
      if (canvas.width !== Math.round(width * sharp) || canvas.height !== Math.round(height * sharp)) {
        canvas.width = Math.round(width * sharp);
        canvas.height = Math.round(height * sharp);
      }
      const [line, letter, left] = [LINE * scale, LETTER * scale, LEFT * scale];
      const lineAt = (y: number) => doc.lineAt(view.lineBlockAtHeight(y).from).number;
      const [first, last] = [lineAt(scrollDOM.scrollTop), lineAt(scrollDOM.scrollTop + scrollDOM.clientHeight)];
      const { top, bottom } = window(doc.lines, height / scale, first, last);
      this.top = top;
      this.sight.style.top = `${(first - top) * line}px`;
      this.sight.style.height = `${(last - first + 1) * line}px`;

      context.setTransform(sharp, 0, 0, sharp, 0, 0);
      context.clearRect(0, 0, width, height);
      const [from, to] = [doc.line(top).from, doc.line(bottom).to];
      const paint = (start: number, end: number, color: string) => {
        context.fillStyle = color;
        for (let at = start; at < end; ) {
          const row = doc.lineAt(at);
          const stop = Math.min(end, row.to);
          const text = row.text.slice(at - row.from, stop - row.from);
          for (const { index, 0: word } of text.matchAll(/\S+/g)) {
            const x = left + (at - row.from + index) * letter;
            if (x < width) context.fillRect(x, (row.number - top) * line + 0.4, word.length * letter, line - 1);
          }
          at = row.to + 1;
        }
      };
      context.globalAlpha = 0.55;
      let done = from;
      highlightTree(
        syntaxTree(state),
        KINDS,
        (start, end, kinds) => {
          if (start > done) paint(done, start, colorOf(""));
          paint(start, end, colorOf(kinds));
          done = end;
        },
        from,
        to,
      );
      paint(done, to, colorOf(""));
      context.globalAlpha = 1;
      for (const mark of state.field(marksField)) {
        context.fillStyle = MARKS[mark.kind];
        context.fillRect(1, (mark.from - top) * line, 2.5 * scale, Math.max(line, (mark.to - mark.from + 1) * line));
      }
      for (const writer of state.field(writersField)) {
        context.fillStyle = writer.tone;
        context.fillRect(width - 5 * scale, (writer.line - top) * line - 4 * scale, 4 * scale, 9 * scale);
      }
    }

    destroy() {
      cancelAnimationFrame(this.due);
      this.view.scrollDOM.removeEventListener("scroll", this.ask);
      this.dom.remove();
    }
  },
);
