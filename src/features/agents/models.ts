import { useCallback } from "react";
import { useLive } from "../../hooks/useLive";
import { listCodexModels } from "../../services/backend";
import type { Agent, CodexModel, Effort, Provider } from "../../types";

/** What an account can choose from. */
export interface Models {
  /** Under headings, each by the name its tool takes and the one for people. */
  groups: (readonly [string, (readonly [string, string])[]])[];
  /** What a full name looks like. */
  example: string;
  hint: (model: string | null) => string | undefined;
  /** The levels a model has, from the quickest on. */
  efforts: (model: string | null) => Effort[];
}

/** Names for the newest model of a kind. Claude Code itself knows which one that is. */
const NEWEST = [
  ["opus", "Newest Opus"],
  ["sonnet", "Newest Sonnet"],
  ["haiku", "Newest Haiku"],
  ["fable", "Newest Fable"],
] as const;

/** Every version that Claude offers, by the names `claude --model` takes. */
const VERSIONS = {
  Opus: ["5.6", "5.5", "5", "4.8", "4.7", "4.6"],
  Sonnet: ["5.6", "5.5", "5", "4.6"],
  Haiku: ["5.5", "4.5"],
  Fable: ["5.2", "5.1", "5"],
};

const KIND_HINTS = {
  opus: "For hard work. Uses up the limits faster than Sonnet.",
  sonnet: "For everyday work.",
  haiku: "Fast, for simple tasks. Uses the least of the limits.",
  fable: "The most capable, for the hardest work. Depending on the plan, Claude bills it to paid usage credits.",
};

export const EFFORTS: Record<Effort, string> = {
  low: "Low",
  medium: "Medium",
  high: "High",
  xhigh: "Extra high",
  max: "Max",
  ultra: "Ultra",
};
const LEVELS = Object.keys(EFFORTS) as Effort[];

export const EFFORT_HINTS: Record<Effort, string> = {
  low: "Quick, for small changes and first sketches.",
  medium: "For everyday work with a clear scope.",
  high: "For bugs and work where checking matters.",
  xhigh: "Thinks deeper, and uses up the limits faster.",
  max: "For the hardest problems. Uses the most of the limits, and can overthink simple ones.",
  ultra: "Like Max, and it also splits the work among helpers. Uses up the limits fastest.",
};

const CLAUDE: Models = {
  groups: [
    ["Always the newest", [...NEWEST]],
    ...Object.entries(VERSIONS).map(
      ([kind, versions]) =>
        [
          kind,
          versions.map(
            (version) => [`claude-${kind}-${version}`.toLowerCase().replace(".", "-"), `${kind} ${version}`] as const,
          ),
        ] as const,
    ),
  ],
  example: "claude-opus-5-6",
  hint: (model) => {
    const kind = model?.match(/opus|sonnet|haiku|fable/)?.[0] as keyof typeof KIND_HINTS | undefined;
    return kind && KIND_HINTS[kind];
  },
  // A level that is missing here is left to Claude Code, which goes down to one the model has.
  efforts: (model) => {
    const all = LEVELS.filter((effort) => effort !== "ultra");
    if (model?.startsWith("claude-haiku-4-5")) return [];
    return model && /^claude-(opus|sonnet)-4-6/.test(model) ? all.filter((effort) => effort !== "xhigh") : all;
  },
};

/** Codex says itself what an account can use. Until it has, or if it can't, a model can be named. */
function codexModels(models: CodexModel[]): Models {
  const find = (id: string | null) => (id ? models.find((model) => model.id === id) : models[0]);
  return {
    groups: models.length ? [["Codex", models.map(({ id, name }) => [id, name] as const)]] : [],
    example: "gpt-6.2-sol",
    hint: (id) => (id ? find(id)?.hint : undefined),
    efforts: (id) => find(id)?.efforts ?? LEVELS.filter((effort) => effort !== "ultra"),
  };
}

/** The models of an account, or without one those that any account of the provider has. */
export function useModels(provider: Provider, accountId?: string) {
  const load = useCallback(
    async () => (provider === "codex" ? codexModels(await listCodexModels(accountId)) : CLAUDE),
    [provider, accountId],
  );
  const { data } = useLive(load);
  if (provider === "claude") return CLAUDE;
  // Right after a change of provider the data is still that of the other one.
  return data && data !== CLAUDE ? data : codexModels([]);
}

/** What the next lower level is that a model has. Agents use that one instead. */
export const nextLower = (effort: Effort, levels: Effort[]) =>
  levels.filter((level) => LEVELS.indexOf(level) < LEVELS.indexOf(effort)).at(-1);

/** What its tool last said an agent runs on. */
export function runsOn({ modelInUse, effortInUse }: Agent) {
  if (!modelInUse || !effortInUse) return modelInUse;
  return `${modelInUse} at ${(EFFORTS[effortInUse as Effort] ?? effortInUse).toLowerCase()} effort`;
}
