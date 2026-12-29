import { Button } from "../../components/Controls";
import { Empty } from "../../components/Page";
import { useUnsaved } from "../../store/edits";
import type { Change } from "../../types";
import { Counts, KindLetter, UnsavedDot } from "./Counts";
import { FilePane } from "./FilePane";
import { folderOf, nameOf } from "./tree";
import type { ChangesState } from "./useChanges";

const NOTHING = {
  task: { title: "Nothing has changed since this task began", hint: "What the agent changes appears here while it works." },
  commit: { title: "Everything is committed", hint: "What changes from here on appears here." },
  pushed: { title: "Everything is pushed", hint: "What changes from here on appears here." },
  elsewhere: { title: "Nothing is left here since you changed the branch", hint: "What is pushed, or was done on another branch, does not count here." },
  branch: { title: "Nothing is on this branch yet", hint: "What the agent changes appears here while it works." },
};

interface Props {
  agentId: string;
  changes: ChangesState;
  layout: "split" | "unified";
  /** The file that was chosen, here or in the code. */
  chosen?: string;
  onChoose: (path: string) => void;
  onWholeFile: (path: string) => void;
}

/** The files an agent changed, and what changed in one of them. */
export function ChangesPane({ agentId, changes, layout, chosen, onChoose, onWholeFile }: Props) {
  const { known, isRepository, since, setSince } = changes;
  const unsaved = useUnsaved(agentId);
  if (!isRepository) {
    return (
      <div className="px-4">
        <Empty title="This folder is no Git repository">
          Changes are found with Git. The code itself is under Code.
        </Empty>
      </div>
    );
  }
  if (!known) return null;
  if (known.files.length === 0) {
    const { title, hint } = NOTHING[known.leftOut ?? since];
    return (
      <div className="px-4">
        <Empty title={title}>{hint}</Empty>
        {since !== "commit" && (
          <div className="px-1.5">
            <Button onClick={() => setSince("commit")}>Show what is not committed</Button>
          </div>
        )}
      </div>
    );
  }
  // Before anything is chosen, the first one that can be read.
  const { files } = known;
  const shown = files.find((it) => it.path === chosen) ?? files.find((it) => it.added !== null) ?? files[0]!;
  return (
    <>
      <ChangeList
        files={files}
        more={known.count - files.length}
        unsaved={unsaved}
        shown={shown.path}
        onChoose={onChoose}
      />
      <FilePane
        key={shown.path}
        agentId={agentId}
        since={since}
        path={shown.path}
        change={shown}
        look={changes.look}
        diff={layout}
        onSwitch={() => onWholeFile(shown.path)}
        onEdit={() => onChoose(shown.path)}
        onSaved={changes.reload}
      />
    </>
  );
}

interface ListProps {
  files: Change[];
  /** How many are not listed. */
  more: number;
  unsaved: string[];
  shown: string;
  onChoose: (path: string) => void;
}

function ChangeList({ files, more, unsaved, shown, onChoose }: ListProps) {
  const folders = new Map<string, Change[]>();
  for (const file of files) {
    const folder = folderOf(file.path);
    folders.set(folder, [...(folders.get(folder) ?? []), file]);
  }
  return (
    <nav aria-label="Changed files" className="w-56 shrink-0 overflow-y-auto border-r border-line p-2">
      {[...folders].map(([folder, inside]) => (
        <section key={folder} className="mb-3 last:mb-0">
          {folder && (
            <h3 className="truncate px-2.5 py-1.5 text-faint" title={folder}>
              {folder}
            </h3>
          )}
          {inside.map((file) => (
            <button
              key={file.path}
              type="button"
              aria-current={file.path === shown || undefined}
              title={file.path}
              onClick={() => onChoose(file.path)}
              className={`flex w-full items-center gap-2 rounded-lg px-2.5 py-[6px] text-left ${
                file.path === shown ? "bg-white/9" : "hover:bg-white/5"
              }`}
            >
              <KindLetter kind={file.kind} />
              <span className={`flex-1 truncate ${file.kind === "deleted" ? "text-muted line-through" : ""}`}>
                {nameOf(file.path)}
              </span>
              {unsaved.includes(file.path) && <UnsavedDot />}
              <Counts added={file.added} removed={file.removed} />
            </button>
          ))}
        </section>
      ))}
      {more > 0 && <p className="px-2.5 py-1.5 text-faint">and {more} more</p>}
    </nav>
  );
}
