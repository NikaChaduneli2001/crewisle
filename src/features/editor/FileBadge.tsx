import { endingOf, iconOf } from "../results/kinds";

const [BLUE, YELLOW, GREEN, RED, VIOLET, GREY] = ["#4b93e6", "#e7c35a", "#7fe3ac", "#f08f8f", "#a487f0", "#8fa6c9"];
const BADGES: Record<string, [string, string]> = {
  ts: ["TS", BLUE], tsx: ["TS", BLUE], mts: ["TS", BLUE], cts: ["TS", BLUE],
  js: ["JS", YELLOW], jsx: ["JS", YELLOW], mjs: ["JS", YELLOW], cjs: ["JS", YELLOW],
  json: ["{}", YELLOW], jsonc: ["{}", YELLOW],
  md: ["M", GREY], markdown: ["M", GREY], mdx: ["M", GREY],
  css: ["#", VIOLET], scss: ["#", VIOLET], less: ["#", VIOLET],
  html: ["<>", "#ff9d6e"], htm: ["<>", "#ff9d6e"], xml: ["<>", "#ff9d6e"], vue: ["V", GREEN], svelte: ["S", "#ff9d6e"],
  yml: ["Y", RED], yaml: ["Y", RED], toml: ["T", RED], ini: ["I", GREY], env: ["E", YELLOW],
  rs: ["RS", "#ff9d6e"], py: ["PY", BLUE], go: ["GO", "#74dcff"], swift: ["SW", "#ff9d6e"], rb: ["RB", RED], php: ["PH", VIOLET],
  java: ["JA", RED], kt: ["KT", VIOLET], c: ["C", BLUE], h: ["H", BLUE], cpp: ["C+", BLUE], cs: ["C#", GREEN], dart: ["DA", "#74dcff"],
  sh: ["$", GREEN], zsh: ["$", GREEN], bash: ["$", GREEN], sql: ["SQ", "#e7c35a"], lua: ["LU", BLUE],
};

/** What kind of file it is, in two letters or a small picture. */
export function FileBadge({ path }: { path: string }) {
  const [letters, color] = BADGES[endingOf(path)] ?? [];
  const Icon = iconOf(path);
  return (
    <span aria-hidden className="grid w-5 shrink-0 place-items-center font-mono text-[10px] font-bold" style={{ color: color ?? GREY }}>
      {letters ?? <Icon size={13} strokeWidth={1.8} />}
    </span>
  );
}
