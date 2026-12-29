import { useMemo } from "react";
import { Empty } from "../../components/Page";
import { useUnsaved } from "../../store/edits";
import { Tree, TREE } from "../code/CodePane";
import { FilePane } from "../code/FilePane";
import { folderOf, nameOf } from "../code/tree";
import { bestOf } from "./kinds";
import type { MadeState } from "./useMade";
import { Viewer } from "./Viewer";

interface Props {
  agentId: string;
  state: MadeState;
  chosen?: string;
  onChoose: (path: string) => void;
  /** The file that is being changed. The others are shown as they are meant to be read. */
  edited?: string;
  onEdit: (path?: string) => void;
}

/** All that an agent has made in its own folder. */
export function FilesPane({ agentId, state, chosen, onChoose, edited, onEdit }: Props) {
  const { made, error, reload } = state;
  const unsaved = useUnsaved(agentId);
  const paths = useMemo(() => [...new Set([...(made?.files.map(({ path }) => path) ?? []), ...unsaved])], [made, unsaved]);
  if (!made) return error ? <p className="px-5 py-4 text-failed">{error}</p> : <div className={TREE} />;

  const shown = chosen ?? bestOf(made.files)?.path;
  const file = made.files.find(({ path }) => path === shown);
  return (
    <>
      <Tree
        paths={paths}
        more={made.count > made.files.length}
        changed={NONE}
        unsaved={unsaved}
        shown={shown}
        onChoose={onChoose}
      />
      {shown === undefined ? (
        <div className="px-4">
          <Empty title="Nothing here yet">What the agent makes is shown here, and you can change it.</Empty>
        </div>
      ) : edited === shown || unsaved.includes(shown) ? (
        <FilePane
          key={shown}
          agentId={agentId}
          since="task"
          path={shown}
          look={made}
          onRead={file && (() => onEdit(undefined))}
          // Once it is saved, it is still the one that is being changed.
          onEdit={() => {
            onChoose(shown);
            onEdit(shown);
          }}
          onSaved={reload}
        />
      ) : file ? (
        <Viewer
          key={shown}
          agentId={agentId}
          file={file}
          heading={
            <p className="truncate px-1.5 select-text" title={shown}>
              {folderOf(shown) && <span className="text-faint">{folderOf(shown)}/</span>}
              {nameOf(shown)}
            </p>
          }
          onChoose={onChoose}
          onEdit={() => onEdit(shown)}
        />
      ) : (
        <p className="px-5 py-4 text-muted">{nameOf(shown)} is not in this folder.</p>
      )}
    </>
  );
}

const NONE = new Map();
