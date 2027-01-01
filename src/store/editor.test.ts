import { beforeEach, expect, test } from "vitest";
import {
  activeTab, chooseBranch, chooseTab, clearLayouts, closeTab, dropTabs, getLayout, keepTab, keyOf, moveTabs, openFile, takeSpot, type Revision,
} from "./editor";

const A = "agent";
const release: Revision = { id: "release", label: "release", kind: "branch", time: 1 };
/** The open files of each group, with a star at the one shown and a question mark at one that is only looked at. */
const shown = () =>
  getLayout(A).groups.map(({ tabs, active }) =>
    tabs.map((tab) => `${tab.path}${tab.of ? `@${tab.of.label}` : ""}${tab.isPreview ? "?" : ""}${tab.key === active ? "*" : ""}`),
  );
const open = (path: string, how = {}) => openFile(A, { path }, how);

beforeEach(clearLayouts);

test("one that is only looked at gives its place to the next", () => {
  open("a");
  open("b");
  expect(shown()).toEqual([["b?*"]]);
  open("b", { keep: true });
  open("c");
  open("d");
  expect(shown()).toEqual([["b", "d?*"]]);
  keepTab(A, keyOf({ path: "d" }));
  open("b");
  open("e");
  expect(shown()).toEqual([["b", "e?*", "d"]]);
});

test("the same file on another branch is another one", () => {
  open("a", { keep: true });
  openFile(A, { path: "a", of: release }, { keep: true });
  openFile(A, { path: "a", isDiff: true }, { keep: true });
  expect(shown()).toEqual([["a", "a@release", "a*"]]);
  expect(activeTab(getLayout(A))?.isDiff).toBe(true);
});

test("the nearest one is shown after one was closed, and an empty group goes", () => {
  for (const path of ["a", "b", "c"]) open(path, { keep: true });
  chooseTab(A, 0, keyOf({ path: "b" }));
  closeTab(A, 0, keyOf({ path: "b" }));
  expect(shown()).toEqual([["a", "c*"]]);
  closeTab(A, 0, keyOf({ path: "c" }));
  expect(shown()).toEqual([["a*"]]);

  open("a", { keep: true, beside: true });
  expect(shown()).toEqual([["a*"], ["a*"]]);
  expect(getLayout(A).at).toBe(1);
  closeTab(A, 1, keyOf({ path: "a" }));
  expect([shown(), getLayout(A).at]).toEqual([[["a*"]], 0]);
  closeTab(A, 0, keyOf({ path: "a" }));
  expect(shown()).toEqual([[]]);
});

test("files that were renamed or deleted are followed, but not on a branch", () => {
  open("src/a", { keep: true });
  openFile(A, { path: "src/a", of: release }, { keep: true });
  open("srcs/b", { keep: true });
  moveTabs(A, "src", "lib");
  expect(shown()).toEqual([["lib/a", "src/a@release", "srcs/b*"]]);
  chooseTab(A, 0, keyOf({ path: "lib/a" }));
  dropTabs(A, "lib");
  expect(shown()).toEqual([["src/a@release*", "srcs/b"]]);
});

test("a place to go to is taken once, by the file it is in", () => {
  open("a", { spot: { line: 7 } });
  expect(takeSpot(A, "b")).toBeUndefined();
  expect(takeSpot(A, "a")).toEqual({ path: "a", line: 7 });
  expect(takeSpot(A, "a")).toBeUndefined();
});

test("a branch that is chosen shows the branches", () => {
  chooseBranch(A, release);
  expect([getLayout(A).side, getLayout(A).branch]).toEqual(["branches", release]);
  chooseBranch(A);
  expect(getLayout(A).branch).toBeUndefined();
});
