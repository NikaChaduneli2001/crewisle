import { useState, type ReactNode } from "react";

const PARTS = /(```[^\n]*\n[\s\S]*?```|^#{1,6} [^\n]+|`[^`\n]+`|\*\*[^*\n]+\*\*)/m;
const HEADING = /^#{1,6} +/;
/** What is longer is folded. A report or a part of a task can be a page. */
const MAX_LENGTH = 700;
const MAX_LINES = 10;

function part(text: string, index: number): ReactNode {
  if (text.startsWith("```")) {
    return (
      <code key={index} className="my-1.5 block overflow-x-auto rounded-xl bg-white/6 px-3 py-2 font-mono text-[12px]/[18px] whitespace-pre">
        {text.slice(text.indexOf("\n") + 1, -3).trimEnd()}
      </code>
    );
  }
  if (text.length > 2 && text.startsWith("`")) {
    return (
      <code key={index} className="rounded-md bg-white/8 px-[5px] py-px font-mono text-[0.88em]">
        {text.slice(1, -1)}
      </code>
    );
  }
  if (HEADING.test(text)) return <b key={index} className="font-semibold">{text.replace(HEADING, "").split(PARTS).map(part)}</b>;
  if (text.length > 4 && text.startsWith("**")) return <b key={index} className="font-semibold">{text.slice(2, -2)}</b>;
  return text;
}

/** What someone wrote, with the few signs of Markdown that agents use in a message. */
export function MessageText({ children }: { children: string }) {
  const [isOpen, setOpen] = useState(false);
  const isLong = children.length > MAX_LENGTH || children.split("\n").length > MAX_LINES;
  return (
    <>
      <div className={`break-words whitespace-pre-wrap select-text ${isLong && !isOpen ? "line-clamp-6" : ""}`}>
        {children.split(PARTS).map(part)}
      </div>
      {isLong && (
        <button type="button" onClick={() => setOpen(!isOpen)} className="mt-1 text-[13px] text-faint hover:text-ink">
          {isOpen ? "Show less" : "Show all of it"}
        </button>
      )}
    </>
  );
}
