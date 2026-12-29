import { nameOf } from "../code/tree";
import { bestOf, iconOf, kindOf } from "./kinds";
import type { MadeState } from "./useMade";
import { Viewer } from "./Viewer";

/** More would have no room to say what they are. */
const MAX_TABS = 3;

interface Props {
  agentId: string;
  state: MadeState;
  chosen?: string;
  onChoose: (path: string) => void;
  /** Shows all files. */
  onAll: () => void;
  /** Goes to where one can be changed. */
  onEdit: (path: string) => void;
}

/** What an agent has made, beside what it says. */
export function MadePanel({ agentId, state, chosen, onChoose, onAll, onEdit }: Props) {
  const files = state.made?.files ?? [];
  const shown = files.find(({ path }) => path === chosen) ?? bestOf(files);
  if (!shown) {
    return (
      <div className="grid flex-1 place-items-center p-6 text-center">
        {(state.made || state.error) && (
          <p className={state.error ? "text-failed" : "max-w-64 text-faint"}>
            {state.error ?? "What the agent makes is shown here as soon as it is there."}
          </p>
        )}
      </div>
    );
  }
  // What was needed to make the others comes after them.
  const [read, needed] = [files.filter((it) => kindOf(it.path) !== "code"), files.filter((it) => kindOf(it.path) === "code")];
  const tabs = [...new Set([shown, ...read, ...needed])]
    .slice(0, MAX_TABS)
    // They stay where they are when another one is written.
    .sort((a, b) => a.path.localeCompare(b.path));
  const more = (state.made?.count ?? 0) - tabs.length;
  return (
    <Viewer
      key={shown.path}
      agentId={agentId}
      file={shown}
      heading={
        <>
          {tabs.map(({ path }) => {
            const Icon = iconOf(path);
            return (
              <button
                key={path}
                type="button"
                title={path}
                aria-pressed={path === shown.path}
                onClick={() => onChoose(path)}
                className={`flex h-8 max-w-52 items-center gap-2 rounded-xl px-3 ${
                  path === shown.path ? "shrink-0 bg-white/9" : "min-w-0 text-muted hover:text-ink"
                }`}
              >
                <Icon size={14} strokeWidth={1.8} aria-hidden className={`shrink-0 ${path === shown.path ? "text-accent" : ""}`} />
                <span className="truncate">{nameOf(path)}</span>
              </button>
            );
          })}
          {more > 0 && (
            <button
              type="button"
              title="Show all files"
              onClick={() => onAll()}
              className="h-8 shrink-0 rounded-xl px-2 text-faint hover:text-ink"
            >
              +{more}
            </button>
          )}
        </>
      }
      onChoose={onChoose}
      onEdit={() => onEdit(shown.path)}
    />
  );
}
