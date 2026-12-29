import type { SyntaxNode } from "@lezer/common";
import { GFM, parser } from "@lezer/markdown";
import { useMemo, type ReactNode } from "react";
import { isWeb } from "./paths";

const markdown = parser.configure(GFM);

export interface MarkdownProps {
  children: string;
  /** Opens what a link leads to, on the web or beside this file. */
  onOpen?: (to: string) => void;
  /** Shows a picture that is in a file beside this one. */
  picture?: (path: string, about: string) => ReactNode;
}

interface Reading extends MarkdownProps {
  /** Where the links lead that are written apart from their text, by their names. */
  links: Map<string, string>;
}

/** Signs that say how something is to be shown and are not shown themselves. */
const SIGNS =
  /^(HeaderMark|QuoteMark|ListMark|EmphasisMark|StrikethroughMark|CodeMark|LinkMark|LinkTitle|LinkLabel|LinkReference|TaskMarker|Comment|CommentBlock|ProcessingInstruction|ProcessingInstructionBlock)$/;
const HEADINGS = [
  "mt-9 mb-3 text-[24px]/8 font-semibold tracking-tight text-ink",
  "mt-8 mb-2 text-[17px]/7 font-semibold text-ink",
  "mt-6 mb-1.5 text-[15px]/6 font-semibold text-ink",
  "mt-5 mb-1 text-[14px]/6 font-semibold",
];

function childrenOf(node: SyntaxNode) {
  const all: SyntaxNode[] = [];
  for (let child = node.firstChild; child; child = child.nextSibling) all.push(child);
  return all;
}

const labelOf = (text: string) => text.replace(/^\[|\]$/g, "").trim().toLowerCase();
const inBrackets = (url: string) => url.replace(/^<|>$/g, "");

/** Lets the browser read signs such as `&amp;`. Nothing of it becomes a part of the page. */
const readEntity = (text: string) => new DOMParser().parseFromString(text, "text/html").documentElement.textContent;

/** A text file as it is meant to be read. It becomes elements of the page one by one, so nothing in the file can do anything else. */
export function Markdown(props: MarkdownProps) {
  const { children: text, onOpen, picture } = props;
  return useMemo(() => {
    const { topNode } = markdown.parse(text);
    const links = new Map<string, string>();
    for (const node of childrenOf(topNode).filter((it) => it.name === "LinkReference")) {
      const [label, url] = [node.getChild("LinkLabel"), node.getChild("URL")];
      if (label && url) links.set(labelOf(text.slice(label.from, label.to)), inBrackets(text.slice(url.from, url.to)));
    }
    return blocks(topNode, { children: text, onOpen, picture, links });
  }, [text, onOpen, picture]);
}

const blocks = (node: SyntaxNode, reading: Reading) =>
  childrenOf(node).map((child) => <Block key={child.from} node={child} reading={reading} />);

function Block({ node, reading }: { node: SyntaxNode; reading: Reading }): ReactNode {
  const { name } = node;
  const says = (it: SyntaxNode) => reading.children.slice(it.from, it.to);
  const heading = /^(?:ATX|Setext)Heading(\d)$/.exec(name);
  if (heading) {
    const level = Number(heading[1]);
    const Heading = `h${level}` as "h1";
    return <Heading className={`font-round first:mt-0 ${HEADINGS[Math.min(level, HEADINGS.length) - 1]}`}>{words(node, reading)}</Heading>;
  }
  switch (name) {
    case "Paragraph":
      return <p className="my-3 first:mt-0 last:mb-0">{words(node, reading)}</p>;
    case "Task": {
      const isDone = /x/i.test(says(node.getChild("TaskMarker")!));
      return (
        <p className="flex gap-2.5">
          <input type="checkbox" readOnly checked={isDone} tabIndex={-1} className="pointer-events-none mt-1 size-3.5 shrink-0 accent-accent" />
          <span className="min-w-0">{words(node, reading)}</span>
        </p>
      );
    }
    case "BulletList":
    case "OrderedList": {
      const List = name === "BulletList" ? "ul" : "ol";
      const items = node.getChildren("ListItem");
      const first = items[0]?.getChild("ListMark");
      return (
        <List
          start={name === "OrderedList" && first ? parseInt(says(first)) : undefined}
          className={`my-3 space-y-1.5 pl-6 marker:text-faint first:mt-0 last:mb-0 ${name === "BulletList" ? "list-disc" : "list-decimal"}`}
        >
          {items.map((item) => (
            <li key={item.from} className={item.getChild("Task") ? "-ml-5 list-none" : "[&>p]:my-0 [&>p+p]:mt-2"}>
              {blocks(item, reading)}
            </li>
          ))}
        </List>
      );
    }
    case "Blockquote":
      return <blockquote className="my-4 border-l-2 border-white/18 pl-4">{blocks(node, reading)}</blockquote>;
    case "FencedCode":
    case "CodeBlock":
      return (
        <pre className="my-4 overflow-x-auto rounded-xl bg-white/6 px-4 py-3 font-mono text-[12.5px]/5 text-ink">
          {node.getChildren("CodeText").map(says).join("")}
        </pre>
      );
    case "HorizontalRule":
      return <hr className="my-7 border-line" />;
    case "Table":
      return <Table node={node} reading={reading} />;
    case "HTMLBlock":
      return <p className="my-3 whitespace-pre-wrap">{says(node).replace(/<!--[\s\S]*?-->|<[^>]*>/g, "").trim()}</p>;
    default:
      return SIGNS.test(name) ? null : words(node, reading);
  }
}

/** The cells of a row. One without text is only told by the lines beside it. */
function cellsOf(row: SyntaxNode) {
  const cells: (SyntaxNode | undefined)[] = [];
  let cell: SyntaxNode | undefined;
  childrenOf(row).forEach((child, index) => {
    if (child.name === "TableCell") cell = child;
    else if (index > 0) {
      cells.push(cell);
      cell = undefined;
    }
  });
  if (cell) cells.push(cell);
  return cells;
}

function Table({ node, reading }: { node: SyntaxNode; reading: Reading }) {
  const line = node.getChild("TableDelimiter");
  const sides = line ? reading.children.slice(line.from, line.to).replace(/^\s*\||\|\s*$/g, "").split("|") : [];
  const toTheRight = (index: number) => (/^\s*-+:\s*$/.test(sides[index] ?? "") ? "text-right tabular-nums" : "");
  const header = node.getChild("TableHeader");
  const content = (cell?: SyntaxNode) => cell && words(cell, reading);
  return (
    <Sheet
      head={header ? cellsOf(header).map(content) : []}
      rows={node.getChildren("TableRow").map((row) => cellsOf(row).map(content))}
      toneOf={toTheRight}
    />
  );
}

interface SheetProps {
  head: ReactNode[];
  rows: ReactNode[][];
  toneOf?: (column: number) => string;
}

/** Rows and columns, as wide as they need to be. */
export function Sheet({ head, rows, toneOf }: SheetProps) {
  const cell = (index: number) => `px-3 py-2.5 align-top first:pl-0 last:pr-0 ${toneOf?.(index) ?? ""}`;
  return (
    <div className="my-5 overflow-x-auto first:mt-0">
      <table className="min-w-full border-collapse text-left">
        <thead className="border-b border-white/20">
          <tr>
            {head.map((it, index) => (
              <th key={index} scope="col" className={`${cell(index)} font-semibold text-ink`}>
                {it}
              </th>
            ))}
          </tr>
        </thead>
        <tbody className="divide-y divide-line">
          {rows.map((row, index) => (
            <tr key={index}>
              {row.map((it, column) => (
                <td key={column} className={`${cell(column)} not-first:text-ink`}>
                  {it}
                </td>
              ))}
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

/** What is written in a node, up to `end`, with everything in it that looks different. */
function words(node: SyntaxNode, reading: Reading, end = node.to): ReactNode {
  const { children: text } = reading;
  const parts: ReactNode[] = [];
  let at = node.from;
  for (const child of childrenOf(node)) {
    if (child.from >= end) break;
    if (child.from > at) parts.push(text.slice(at, child.from));
    if (!SIGNS.test(child.name)) parts.push(<Piece key={child.from} node={child} reading={reading} />);
    at = child.to;
  }
  if (end > at) parts.push(text.slice(at, end));
  return parts;
}

function Piece({ node, reading }: { node: SyntaxNode; reading: Reading }): ReactNode {
  const says = (it: SyntaxNode) => reading.children.slice(it.from, it.to);
  const link = (to: string | undefined, shown: ReactNode) =>
    to && reading.onOpen && !to.startsWith("#") ? (
      <button
        type="button"
        title={to}
        onClick={() => reading.onOpen?.(to)}
        className="inline text-left break-words text-accent underline-offset-3 select-text hover:underline"
      >
        {shown}
      </button>
    ) : (
      shown
    );
  /** The address of a link, or where another line of the file says that it leads. */
  const target = () => {
    const url = node.getChild("URL");
    if (url) return inBrackets(says(url));
    const label = node.getChild("LinkLabel");
    const named = label && says(label) !== "[]" ? says(label) : says(node).replace(/\[\]$/, "");
    return reading.links.get(labelOf(named));
  };

  switch (node.name) {
    case "StrongEmphasis":
      return <strong className="font-semibold text-ink">{words(node, reading)}</strong>;
    case "Emphasis":
      return <em>{words(node, reading)}</em>;
    case "Strikethrough":
      return <s className="text-faint">{words(node, reading)}</s>;
    case "InlineCode":
      return (
        <code className="rounded-md bg-white/8 px-[5px] py-px font-mono text-[0.88em]">{says(node).replace(/^`+ ?| ?`+$/g, "")}</code>
      );
    case "Link": {
      const to = target();
      // Where it leads is written after the second of its brackets.
      return to === undefined ? says(node) : link(to, words(node, reading, node.getChildren("LinkMark")[1]?.from));
    }
    case "Autolink":
    case "URL": {
      const to = inBrackets(says(node));
      return link(isWeb(to) ? to : to.includes("@") ? `mailto:${to}` : `https://${to}`, to);
    }
    case "Image": {
      const to = target();
      const about = /^!\[([^\]]*)\]/.exec(says(node))?.[1] ?? "";
      // One from the web would tell its server that the file is being read.
      return to && !isWeb(to) && reading.picture ? reading.picture(to, about) : link(to, about || to);
    }
    case "HardBreak":
      return <br />;
    case "HTMLTag":
      return /^<br\b/i.test(says(node)) ? <br /> : null;
    case "Escape":
      return says(node).slice(1);
    case "Entity":
      return readEntity(says(node));
    default:
      return words(node, reading);
  }
}
