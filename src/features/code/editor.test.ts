import { expect, test } from "vitest";
import { difference, findMarks, languageOf } from "./editor";

test("only what differs is replaced", () => {
  const cases = [["one two three", "one 2 three"], ["aaa", "aa"], ["", "new"], ["same", "same"], ["abab", "ab"]] as const;
  for (const [before, after] of cases) {
    const { from, to, insert } = difference(before, after);
    expect(before.slice(0, from) + insert + before.slice(to)).toBe(after);
  }
  expect(difference("one two three", "one 2 three")).toEqual({ from: 4, to: 7, insert: "2" });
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
  expect(findMarks("a\nb", "a")).toHaveLength(1);
  expect(findMarks("same", "same")).toEqual([]);
});

test("a file of an unknown kind is shown without colors", async () => {
  expect(await languageOf("src/notes.unknown")).toEqual([]);
  expect(await languageOf("src/main.rs")).not.toEqual([]);
});
