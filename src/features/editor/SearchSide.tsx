import { confirm } from "@tauri-apps/plugin-dialog";
import { CaseSensitive, ChevronDown, ChevronRight, Regex, ReplaceAll, WholeWord } from "lucide-react";
import { useEffect, useRef, useState } from "react";
import { create } from "zustand";
import { useAction } from "../../hooks/useAction";
import { errorMessage, replaceCode, searchCode } from "../../services/backend";
import { useUnsaved } from "../../store/edits";
import { openFile, showSide } from "../../store/editor";
import type { Found, Query } from "../../types";
import { folderOf, nameOf } from "../code/tree";
import { FileBadge } from "./FileBadge";
import { Heading, IconButton, INPUT, Problem } from "./parts";

const WAIT = 220;

interface Search {
  query: Query;
  replacement: string;
  /** Another one each time the field is to be written in. */
  asked: number;
}
const NEW: Search = { query: { text: "", case: false, word: false, regex: false }, replacement: "", asked: 0 };

/** By the agent in whose folder it is. What was searched for is still there after another side was shown. */
const useSearches = create<Record<string, Search>>(() => ({}));
const change = (agentId: string, next: (search: Search) => Partial<Search>) =>
  useSearches.setState((all) => {
    const search = all[agentId] ?? NEW;
    return { [agentId]: { ...search, ...next(search) } };
  });

export const forgetSearches = () => useSearches.setState({}, true);

/** Shows the search, for a text if there is one. */
export function searchFor(agentId: string, text?: string) {
  showSide(agentId, "search");
  change(agentId, ({ query, asked }) => ({ asked: asked + 1, query: text ? { ...query, text, regex: false } : query }));
}

const plural = (count: number, name: string) => `${count} ${name}${count === 1 ? "" : "s"}`;

/** Finds a text in all files of the folder, and puts another one in its place. `look` is another one when files changed. */
export function SearchSide({ agentId, look, onChanged }: { agentId: string; look: unknown; onChanged: () => void }) {
  const { query, replacement, asked } = useSearches((all) => all[agentId] ?? NEW);
  const [found, setFound] = useState<Found>();
  const [problem, setProblem] = useState<string>();
  const [done, setDone] = useState<string>();
  const [closed, setClosed] = useState<string[]>([]);
  const [again, setAgain] = useState(0);
  const unsaved = useUnsaved(agentId);
  const { run, error, busy } = useAction();
  const field = useRef<HTMLInputElement>(null);

  useEffect(() => {
    field.current?.focus();
    field.current?.select();
  }, [asked]);

  useEffect(() => {
    if (!query.text) {
      setFound(undefined);
      setProblem(undefined);
      return;
    }
    let isOver = false;
    const timer = setTimeout(async () => {
      try {
        const next = await searchCode(agentId, query);
        if (isOver) return;
        setFound(next);
        setProblem(undefined);
      } catch (cause) {
        if (!isOver) setProblem(errorMessage(cause));
      }
    }, WAIT);
    return () => {
      isOver = true;
      clearTimeout(timer);
    };
  }, [agentId, query, look, again]);

  const ask = (next: Partial<Query>) => {
    setDone(undefined);
    change(agentId, ({ query }) => ({ query: { ...query, ...next } }));
  };
  const files = found?.files ?? [];
  const ready = files.filter((file) => !unsaved.includes(file.path)).map((file) => file.path);
  const replace = async () => {
    const left = files.length - ready.length;
    const isSure = await confirm(
      [
        `“${query.text}” becomes ${replacement ? `“${replacement}”` : "nothing"} in ${plural(ready.length, "file")}.`,
        left > 0 && `${plural(left, "file")} with changes that are not saved ${left === 1 ? "stays" : "stay"} as ${left === 1 ? "it is" : "they are"}.`,
      ]
        .filter(Boolean)
        .join(" "),
      { title: "Replace all?", kind: "warning", okLabel: "Replace" },
    );
    if (!isSure) return;
    await run(async () => {
      const { files, count, skipped } = await replaceCode(agentId, query, replacement, ready);
      const others = skipped.length > 0 ? ` Left as they are: ${skipped.join(", ")}.` : "";
      setDone(`Replaced ${count} in ${plural(files, "file")}.${others}`);
      setAgain((again) => again + 1);
      onChanged();
    });
  };
  return (
    <>
      <Heading title="Search" />
      <div className="shrink-0 space-y-1.5 px-3 pb-2.5">
        <div className="relative">
          <input
            ref={field}
            aria-label="Search in all files"
            placeholder="Search in all files"
            value={query.text}
            spellCheck={false}
            onChange={(event) => ask({ text: event.target.value })}
            className={`${INPUT} pr-[84px]`}
          />
          <span className="absolute inset-y-0 right-1 flex items-center">
            <IconButton icon={CaseSensitive} label="Match case" pressed={query.case} onClick={() => ask({ case: !query.case })} />
            <IconButton icon={WholeWord} label="Whole words" pressed={query.word} onClick={() => ask({ word: !query.word })} />
            <IconButton icon={Regex} label="Regular expression" pressed={query.regex} onClick={() => ask({ regex: !query.regex })} />
          </span>
        </div>
        <div className="relative">
          <input
            aria-label="Replace with"
            placeholder="Replace with"
            value={replacement}
            spellCheck={false}
            onChange={(event) => change(agentId, () => ({ replacement: event.target.value }))}
            className={`${INPUT} pr-9`}
          />
          <span className="absolute inset-y-0 right-1 flex items-center">
            <IconButton icon={ReplaceAll} label="Replace all" disabled={busy || ready.length === 0} onClick={() => void replace()} />
          </span>
        </div>
      </div>
      <Problem>{error ?? problem}</Problem>
      <p role="status" className="shrink-0 px-4 pb-1.5 text-[12px] text-faint empty:hidden">
        {done ??
          (found &&
            query.text &&
            (found.count === 0
              ? "Nothing was found."
              : `${found.more ? "More than " : ""}${found.count} in ${plural(files.length, "file")}`))}
      </p>
      {query.text && (
        <div role="region" aria-label="What was found" className="min-h-0 flex-1 overflow-y-auto px-1.5 pb-3">
          {files.map(({ path, matches }) => {
            const isOpen = !closed.includes(path);
            const Chevron = isOpen ? ChevronDown : ChevronRight;
            return (
              <div key={path}>
                <button
                  type="button"
                  aria-expanded={isOpen}
                  title={path}
                  onClick={() => setClosed(isOpen ? [...closed, path] : closed.filter((it) => it !== path))}
                  className="flex h-6 w-full items-center gap-1.5 rounded-md px-1.5 text-left hover:bg-white/5"
                >
                  <Chevron size={13} aria-hidden className="shrink-0 text-faint" />
                  <FileBadge path={path} />
                  <span className="shrink-0">{nameOf(path)}</span>
                  <span className="min-w-0 flex-1 truncate text-[12px] text-faint">{folderOf(path)}</span>
                  <span className="rounded-full bg-white/9 px-1.5 text-[11px] text-muted tabular-nums">{matches.length}</span>
                </button>
                {isOpen &&
                  matches.map(({ line, at, length, before, found, after }) => (
                    <button
                      key={`${line} ${at}`}
                      type="button"
                      aria-label={`Line ${line}: ${before}${found}${after}`}
                      onClick={() => openFile(agentId, { path }, { spot: { line, at, length } })}
                      className="flex h-[22px] w-full items-center rounded-md pr-2 pl-8 text-left font-mono text-[11.5px] text-muted hover:bg-white/5"
                    >
                      <span className="truncate">
                        {before.trimStart()}
                        <mark className="rounded-[3px] bg-waiting/25 text-ink">{found}</mark>
                        {after}
                      </span>
                    </button>
                  ))}
              </div>
            );
          })}
        </div>
      )}
    </>
  );
}
