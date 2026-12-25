import { expect, test } from "vitest";
import { foldersAbove, toTree, type Folder } from "./tree";

const short = (folder: Folder): unknown[] => [...folder.folders.map((it) => [it.name, it.path, ...short(it)]), ...folder.files];

test("files are listed under their folders, and lone folders share a line", () => {
  const tree = toTree(["README.md", "src/main/java/App.java", "src/main/java/util/Text.java", "web/b10.ts", "web/b9.ts", "Build.md"]);
  expect(short(tree)).toEqual([
    ["src/main/java", "src/main/java", ["util", "src/main/java/util", "src/main/java/util/Text.java"], "src/main/java/App.java"],
    ["web", "web", "web/b9.ts", "web/b10.ts"],
    "Build.md",
    "README.md",
  ]);
  expect(foldersAbove("src/main/java/App.java")).toEqual(["src", "src/main", "src/main/java"]);
  expect(foldersAbove("README.md")).toEqual([]);
});
