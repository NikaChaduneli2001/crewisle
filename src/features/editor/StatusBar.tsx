import { LanguageDescription, getIndentUnit, indentUnit } from "@codemirror/language";
import { languages } from "@codemirror/language-data";
import { GitBranch } from "lucide-react";
import { showSide, type Tab } from "../../store/editor";
import { nameOf } from "../code/tree";
import { useActive } from "./sessions";
import type { FolderState } from "./useFolder";

interface Props {
  agentId: string;
  folder: FolderState;
  tab?: Tab;
  onLine: () => void;
}

const languageName = (path: string) => LanguageDescription.matchFilename(languages, nameOf(path))?.name ?? "Plain text";

/** The branch at the left, and at the right the place in the file. */
export function StatusBar({ agentId, folder, tab, onLine }: Props) {
  const { branch, ahead, behind, upstream, isRepository } = folder.staging;
  const active = useActive((state) => state.active);
  const count = folder.changed.size;
  const shown = active && tab?.path === active.path ? active : undefined;
  const unit = shown && (shown.view.state.facet(indentUnit)[0] === "\t" ? "Tabs" : `${getIndentUnit(shown.view.state)} spaces`);
  return (
    <footer className="flex h-6 shrink-0 items-center gap-4 border-t border-line bg-[#07090f] px-3 text-[11.5px] whitespace-nowrap text-muted">
      {isRepository && folder.files && (
        <>
          <button type="button" onClick={() => showSide(agentId, "branches")} className="flex min-w-0 items-center gap-1.5 hover:text-ink">
            <GitBranch size={12} aria-hidden className="shrink-0" />
            <span className="truncate">{branch ?? "No branch"}</span>
          </button>
          {upstream && (
            <span title={`${ahead} to push, ${behind} to pull, as far as is known here`} className="tabular-nums">
              ↑{ahead} ↓{behind}
            </span>
          )}
          <button type="button" onClick={() => showSide(agentId, "changes")} className="text-faint hover:text-ink">
            {count === 0 ? "Nothing changed" : count === 1 ? "1 file changed" : `${count} files changed`}
          </button>
        </>
      )}
      {tab?.of && <span className="truncate text-renamed">Looking at {tab.of.label}</span>}
      <span className="flex-1" />
      {shown && (
        <>
          {!shown.canEdit && <span>Read only</span>}
          <button type="button" title="Go to a line (⌃G)" onClick={onLine} className="tabular-nums hover:text-ink">
            Line {shown.line}, column {shown.column}
            {shown.chosen > 0 && ` (${shown.chosen} chosen)`}
          </button>
          <span>{unit}</span>
        </>
      )}
      {tab && <span>{languageName(tab.path)}</span>}
    </footer>
  );
}
