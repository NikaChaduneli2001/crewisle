import { expect, test } from "vitest";
import { follow, merge } from "./merge";

const base = "a\nb\nc\nd\ne\n";

test("changes in different places are joined", () => {
  const cases = [
    ["A\nb\nc\nd\ne\n", "a\nb\nc\nd\nE\n", "A\nb\nc\nd\nE\n"],
    ["new\na\nb\nc\nd\ne\n", "a\nb\nd\ne\n", "new\na\nb\nd\ne\n"],
    ["b\nc\nd\ne\n", "a\nb\nc\nd\ne\nf", "b\nc\nd\ne\nf"],
    [base, "", ""],
  ] as const;
  for (const [mine, theirs, joined] of cases) {
    expect(merge(base, mine, theirs)).toBe(joined);
    expect(merge(base, theirs, mine)).toBe(joined);
  }
});

test("changes in the same lines are not", () => {
  for (const [mine, theirs] of [
    ["a\nB\nc\nd\ne\n", "a\n2\nc\nd\ne\n"],
    ["a\nB\nc\nd\ne\n", "a\nb\nC\nd\ne\n"],
    ["a\nb\n1\nc\nd\ne\n", "a\nb\n2\nc\nd\ne\n"],
    ["a\nB\nc\nd\ne\n", ""],
  ] as const) {
    expect(merge(base, mine, theirs)).toBeUndefined();
  }
});

test("an edit ends when the file says the same", () => {
  const edit = { text: "mine", base: "was", version: "1" };
  expect(follow(edit, { text: "was", version: "1" })).toBe(edit);
  expect(follow(edit, { text: "mine", version: "2" })).toBeUndefined();
  expect(follow(edit, { text: "theirs", version: "2" })).toBe(edit);
  expect(follow(edit, { text: "", version: null })).toBe(edit);

  const saved = { text: "mine", base: "mine", version: "2", former: ["1"] };
  expect(follow(saved, { text: "was", version: "1" })).toBe(saved);
  expect(follow(saved, { text: "theirs", version: "3" })).toBeUndefined();
  expect(follow(saved, { text: "", version: null })).toBeUndefined();
  // Once seen, going back to an earlier state is a change like any other.
  const more = follow({ ...saved, text: "more" }, { text: "mine", version: "2" })!;
  expect(more).toEqual({ text: "more", base: "mine", version: "2" });
  expect(follow(more, { text: "was", version: "1" })).toBe(more);
});
