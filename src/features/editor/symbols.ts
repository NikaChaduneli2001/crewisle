/** Something in a file that has a name to go to. */
export interface Symbol {
  name: string;
  kind: "function" | "class" | "interface" | "type" | "value" | "heading";
  /** Counted from 1. */
  line: number;
  indent: number;
}

const BEFORE = String.raw`^(\s*)(?:(?:export|default|declare|abstract|public|private|protected|internal|open|final|static|override|async|unsafe|pub(?:\([^)]*\))?|extern(?:\s+"[^"]*")?|inline|suspend|data|sealed|const|@\w+)\s+)*`;
const NAME = String.raw`([\p{L}_$][\p{L}\p{N}_$]*)`;

const of = (words: string, rest = "") => new RegExp(`${BEFORE}(?:${words})\\s+${NAME}${rest}`, "u");

const RULES: [Symbol["kind"], RegExp][] = [
  ["function", of(String.raw`function\s*\*?|func(?:\s+\([^)]*\))?|fn|def|fun|sub`)],
  ["class", of("class|struct|actor|module|mod|object|impl(?:<[^>]*>)?(?:\\s+[\\w:<>, ]+\\s+for)?")],
  ["interface", of("interface|protocol|trait")],
  ["type", of("type|enum(?:\\s+class)?|typealias|union")],
  // A name for a function that is written in place.
  ["function", new RegExp(`${BEFORE}(?:const|let|var)\\s+${NAME}\\s*(?::[^=]+)?=\\s*(?:async\\s*)?(?:function\\b|\\([^)]*\\)\\s*(?::[^=]+)?=>|[\\w$]+\\s*=>)`, "u")],
  ["value", new RegExp(`^()(?:export\\s+)?(?:pub(?:\\([^)]*\\))?\\s+)?(?:const|static|let|var)\\s+(?:mut\\s+)?${NAME}`, "u")],
];

/**
 * What a file defines, by how its lines begin. That is the same in many languages, so it works
 * without knowing each of them.
 */
export function findSymbols(text: string, path: string): Symbol[] {
  const isText = /\.(md|markdown|mdx)$/i.test(path);
  const found: Symbol[] = [];
  let isQuoted = false;
  text.split("\n").forEach((line, index) => {
    if (isText) {
      if (line.startsWith("```")) isQuoted = !isQuoted;
      const [, signs, name] = (!isQuoted && /^(#{1,6})\s+(.+?)\s*#*$/.exec(line)) || [];
      if (signs && name) found.push({ name, kind: "heading", line: index + 1, indent: (signs.length - 1) * 2 });
      return;
    }
    if (line.length > 400) return;
    for (const [kind, rule] of RULES) {
      const [, space, name] = rule.exec(line) ?? [];
      if (name === undefined) continue;
      found.push({ name, kind, line: index + 1, indent: indentOf(`${space}.`) });
      return;
    }
  });
  return found;
}

const CLOSES = /^\s*[)\]}]/;
const OPENS = /[([{:]\s*$/;

/** Those that a line is in, the outermost first. */
export function symbolsAround(symbols: Symbol[], lines: string[], line: number): Symbol[] {
  const byLine = new Map(symbols.map((symbol) => [symbol.line, symbol]));
  const around: Symbol[] = [];
  let indent = Infinity;
  for (let at = Math.min(line, lines.length); at >= 1 && indent > 0; at--) {
    const text = lines[at - 1]!;
    const symbol = byLine.get(at);
    if (symbol?.kind === "heading" ? symbol.indent < indent : symbol && indentOf(text) < indent) around.unshift(symbol!);
    if (symbols[0]?.kind === "heading") {
      if (symbol) indent = Math.min(indent, symbol.indent);
    } else if (/\S/.test(text) && indentOf(text) < indent) {
      // What a bracket closes was opened at the same depth. Lines after it are not in that, unless
      // the same line opens something again.
      const isInside = CLOSES.test(text) && (at === line || OPENS.test(text));
      indent = indentOf(text) + (isInside ? 1 : 0);
    }
  }
  return around;
}

const indentOf = (text: string) => text.replaceAll("\t", "    ").search(/\S|$/);
