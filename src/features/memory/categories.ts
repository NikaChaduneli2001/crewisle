import type { MemoryEntry } from "../../types";

/** The kinds of notes, in the order they are shown. Mirrors `src-tauri/src/memory/store.rs`. */
export const CATEGORIES = {
  global: { coding: "Coding", communication: "Communication", workflow: "Ways of working" },
  project: {
    architecture: "Architecture",
    decision: "Decisions",
    convention: "Conventions",
    known_issue: "Known issues",
    progress: "Current progress",
  },
  agent: { discovery: "Discoveries", dead_end: "Dead ends", unfinished: "Unfinished work" },
} satisfies Partial<Record<MemoryEntry["layer"], Record<string, string>>>;
