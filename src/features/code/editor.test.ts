import { ChangeSet, Text } from "@codemirror/state";
import { expect, test } from "vitest";
import { difference, findMarks, indentOf, languageOf } from "./editor";

test("only what differs is replaced", () => {
  const cases = [["one two three", "one 2 three"], ["aaa", "aa"], ["", "new"], ["same", "same"], ["abab", "ab"]] as const;
  for (const [before, after] of cases) {
    const changes = ChangeSet.of(difference(before, after), before.length);
    expect(changes.apply(Text.of([before])).toString()).toBe(after);
  }
  // What is between two changes stays, and so does a cursor there.
  expect(difference("one two three", "1 two 3")).toEqual([
    { from: 0, to: 3, insert: "1" },
    { from: 8, to: 13, insert: "3" },
  ]);
});

test("changed lines are marked by what happened to them", () => {
  const lines = (...words: string[]) => `${words.join("\n")}\n`;
  const marks = findMarks(
    lines("first", "second", "third", "fourth", "fifth", "sixth", "seventh"),
    lines("first", "2nd", "third", "new", "newer", "fourth", "fifth", "seventh"),
  );
  expect(marks).toEqual([
    { kind: "modified", from: 2, to: 2 },
    { kind: "added", from: 4, to: 5 },
    { kind: "deleted", from: 8, to: 8 },
  ]);
  // Lines that are alike are not taken for each other.
  const load = (name: string) => `import { ${name} } from "./${name}";`;
  expect(
    findMarks(
      lines(load("config"), load("password"), load("session"), load("throttle"), load("users")),
      lines(load("configs"), load("limiter"), load("password"), load("session"), load("users")),
    ),
  ).toEqual([
    { kind: "modified", from: 1, to: 2 },
    { kind: "deleted", from: 5, to: 5 },
  ]);
  expect(findMarks("a\nb", "a")).toHaveLength(1);
  expect(findMarks("same", "same")).toEqual([]);
});

test("new lines are indented like the others", () => {
  expect(indentOf("a {\n    b {\n        c\n     * d\n")).toBe("    ");
  expect(indentOf("/**\n * a\n */\nb {\n  c {\n    d\n")).toBe("  ");
  expect(indentOf("a:\n\tb\n")).toBe("\t");
  expect(indentOf("a\nb\n")).toBe("  ");
});

test("a file of an unknown kind is shown without colors", async () => {
  expect(await languageOf("src/notes.unknown")).toEqual([]);
  expect(await languageOf("src/main.rs")).not.toEqual([]);
});
