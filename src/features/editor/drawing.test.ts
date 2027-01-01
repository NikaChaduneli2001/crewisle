import { javascript } from "@codemirror/lang-javascript";
import { ensureSyntaxTree } from "@codemirror/language";
import { EditorState } from "@codemirror/state";
import { expect, test } from "vitest";
import { bracketsIn } from "./brackets";
import { lineAfter } from "./CodeArea";
import { window } from "./map";

test("brackets that belong together are as deep as each other", () => {
  const doc = 'call({ a: [1, 2] }, "(not one");\n';
  const state = EditorState.create({ doc, extensions: [javascript()] });
  ensureSyntaxTree(state, doc.length, 1000);
  const found = bracketsIn(state, 0, doc.length).map(({ at, depth }) => `${doc[at]}${depth}`);
  expect(found.join(" ")).toBe("(0 {1 [2 ]2 }1 )0");
});

test("the map shows all of a short file, and moves along with a long one", () => {
  expect(window(30, 260, 1, 20)).toEqual({ top: 1, bottom: 30 });
  expect(window(1000, 260, 1, 40)).toEqual({ top: 1, bottom: 100 });
  expect(window(1000, 260, 961, 1000)).toEqual({ top: 901, bottom: 1000 });
});

test("the line of an agent is found in a text that is not saved", () => {
  const saved = "one\ntwo\nthree\nfour\n";
  expect(lineAfter(saved, "zero\none\ntwo\nthree\nfour\n", 3)).toBe(4);
  expect(lineAfter(saved, "two\nthree\nfour\n", 3)).toBe(2);
  expect(lineAfter(saved, "one\ntwo\nthree\nmore\n", 2)).toBe(2);
  expect(lineAfter(saved, saved, 99)).toBe(5);
});
