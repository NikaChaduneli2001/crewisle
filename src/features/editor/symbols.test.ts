import { expect, test } from "vitest";
import { findSymbols, symbolsAround } from "./symbols";

const names = (text: string, path: string) => findSymbols(text, path).map(({ name, kind, line }) => `${line} ${kind} ${name}`);

test("finds what files in many languages define", () => {
  const ts = "import x from 'y';\nexport interface Login {\n  name: string;\n}\nexport const LIMIT = 5;\nexport const go = async (a: number) => {\n  const inner = 1;\n};\nexport default class Shop {}\n";
  expect(names(ts, "a.ts")).toEqual(["2 interface Login", "5 value LIMIT", "6 function go", "9 class Shop"]);
  expect(names("pub(crate) async fn run(a: u8) {}\n\nimpl Display for Shop {\n    fn fmt(&self) {}\n}\n", "a.rs")).toEqual(
    expect.arrayContaining(["1 function run", "4 function fmt"]),
  );
  expect(names("class Shop:\n    def open(self):\n        pass\n", "a.py")).toEqual(["1 class Shop", "2 function open"]);
  expect(names("func (s *Shop) Open() {}\n", "a.go")).toEqual(["1 function Open"]);
});

test("a text has its headings, but not what is quoted in it", () => {
  expect(names("# Shop\n\n```sh\n# not one\n```\n\n## Start it ##\n", "README.md")).toEqual(["1 heading Shop", "7 heading Start it"]);
});

test("tells what a line is in", () => {
  const text = "class Shop {\n  open() {\n  }\n}\n\nfunction go() {\n  if (a) {\n    b();\n  }\n}\n\nconst last = 1;\n";
  const symbols = findSymbols(text, "a.ts");
  const at = (line: number) => symbolsAround(symbols, text.split("\n"), line).map(({ name }) => name);
  expect([at(3), at(8), at(5), at(12)]).toEqual([["Shop"], ["go"], [], ["last"]]);
  const long = "function go(\n  a: string,\n) {\n  return a;\n}\n";
  expect(symbolsAround(findSymbols(long, "a.ts"), long.split("\n"), 4).map(({ name }) => name)).toEqual(["go"]);
  const words = "# A\n\n## B\n\ntext\n\n## C\n\nmore\n";
  const headings = findSymbols(words, "a.md");
  expect(symbolsAround(headings, words.split("\n"), 9).map(({ name }) => name)).toEqual(["A", "C"]);
});
