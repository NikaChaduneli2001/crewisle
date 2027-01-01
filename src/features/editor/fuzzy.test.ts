import { expect, test } from "vitest";
import { best, score } from "./fuzzy";

const PATHS = ["src/auth/login.ts", "src/cart/plugin.ts", "docs/long-inlet.md", "src/checkout/Payment.tsx", "src/auth/logout.ts"];
const find = (wanted: string) => best(wanted, PATHS, (path) => path, 10);

test("finds letters in their order, the name before the folders", () => {
  expect(find("login")[0]).toBe("src/auth/login.ts");
  expect(find("pay")).toEqual(["src/checkout/Payment.tsx"]);
  expect(find("auth")).toEqual(["src/auth/login.ts", "src/auth/logout.ts"]);
  expect(find("a/logo")[0]).toBe("src/auth/logout.ts");
  expect(find("nothing here")).toEqual([]);
});

test("prefers the beginnings of words", () => {
  expect(best("fp", ["src/fallopian.ts", "src/FilePane.tsx"], (path) => path, 1)).toEqual(["src/FilePane.tsx"]);
  expect(score("", "a.ts")).toBe(0);
});
