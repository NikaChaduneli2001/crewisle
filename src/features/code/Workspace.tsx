import { CodeXml, SquareTerminal } from "lucide-react";
import { useCallback, useEffect, useRef, type ReactNode } from "react";
import { Button, Segments, TOGGLE } from "../../components/Controls";
import { useCommand } from "../../hooks/useCommand";
import { openFile } from "../../store/editor";
import { useUnsaved } from "../../store/edits";
import { useNavigation } from "../../store/navigation";
import { showShells, useShellShown } from "../../store/shells";
import type { Agent } from "../../types";
import { UnsavedDot } from "./Counts";
import { ShellPanel } from "./ShellPanel";

export type Tab = "conversation" | "files";

interface Props {
  agent: Agent;
  tab: Tab;
  onTab: (tab: Tab) => void;
  /** What a task without a project has made. The code of a project is in the editor. */
  own?: { count: number; content: ReactNode; onSettled: () => void };
  /** The file that was chosen among these. */
  chosen?: string;
  /** What the conversation is called, beside the files. */
  talk: ReactNode;
  /** What else there is to choose while it is shown, beside the views and at the other end. */
  choices?: ReactNode;
  extras?: ReactNode;
  /** Who waits for an answer that can only be given in the conversation, which it leads to. */
  waiting?: { name: string; text: string; answer: () => void };
  /** Stands at the left of the conversation, over the whole height. */
  rail?: ReactNode;
  /** The same at the right, with how wide it is. */
  aside?: { width: string; content: ReactNode };
  /** Stands below, whatever is shown. */
  footer: ReactNode;
  /** The conversation. It stays as it is while something else is shown, as do both sides of it. */
  children: ReactNode;
}

const FILLS = "min-h-0 min-w-0 flex-col";
const nothing = () => {};

/** An agent's conversation, or the files it has made in a folder of its own. */
export function Workspace({ agent, tab, onTab, own, chosen, waiting, rail, aside, ...props }: Props) {
  const isTalking = !own || tab === "conversation";
  const hasShell = useShellShown(agent.id);
  const hasUnsaved = useUnsaved(agent.id).length > 0;
  // The same files and terminals are in the editor, which then has the keyboard.
  const isCovered = useNavigation(({ editor }) => !!editor);
  const openEditor = useNavigation((navigation) => navigation.openEditor);
  const isShellShown = hasShell && !isTalking;
  const view = useRef<HTMLDivElement>(null);

  // Whatever is typed beside the files must not go to an agent that is out of sight.
  useEffect(() => {
    const focused = document.activeElement;
    if (!isTalking && focused instanceof HTMLElement && focused.closest("[inert]") && view.current?.contains(focused)) {
      focused.blur();
    }
  }, [isTalking]);

  // Below the conversation it would change the size of the agent's terminal, which then draws
  // its last lines once more. So it is only below the files, or in the editor.
  const toggleShell = useCallback(() => {
    showShells(agent.id, !isShellShown);
    if (!isTalking) return;
    if (own) onTab("files");
    else openEditor(agent.id);
  }, [agent.id, isShellShown, isTalking, onTab, openEditor, !own]);
  useCommand("j", isCovered ? nothing : toggleShell);

  const edit = useCallback(() => {
    if (!isTalking && chosen) openFile(agent.id, { path: chosen });
    openEditor(agent.id);
  }, [agent.id, isTalking, chosen, openEditor]);
  useCommand("e", isCovered ? nothing : edit);

  return (
    <>
      <div className="mb-3 flex shrink-0 items-center gap-2">
        {own && (
          <Segments
            label="View"
            value={tab}
            onChange={onTab}
            options={[
              { value: "conversation", label: props.talk },
              {
                value: "files",
                label: (
                  <>
                    Files
                    {own.count > 0 && <span className="text-faint tabular-nums">{own.count}</span>}
                    {hasUnsaved && <UnsavedDot />}
                  </>
                ),
              },
            ]}
          />
        )}
        {isTalking && props.choices}
        <span className="flex-1" />
        {isTalking && props.extras}
        <button
          type="button"
          aria-pressed={isShellShown}
          title="A terminal in this folder (⌘J)"
          onClick={toggleShell}
          className={TOGGLE}
        >
          <SquareTerminal size={14} aria-hidden />
          Terminal
        </button>
        <button type="button" title="The code and the changes over the whole window (⌘E)" onClick={edit} className={TOGGLE}>
          <CodeXml size={14} aria-hidden />
          Editor
          {!own && hasUnsaved && <UnsavedDot />}
        </button>
      </div>
      {!isTalking && waiting && (
        <div
          role="status"
          className="mb-3 flex shrink-0 items-center justify-between gap-6 rounded-2xl bg-waiting/10 py-2.5 pr-2.5 pl-4"
        >
          <p className="min-w-0">
            <span className="line-clamp-2 break-words text-waiting select-text">{waiting.text}</span>
            <span className="block text-muted">{waiting.name} waits for your answer in the conversation.</span>
          </p>
          <Button
            primary
            onClick={() => {
              onTab("conversation");
              waiting.answer();
            }}
          >
            Answer
          </Button>
        </div>
      )}
      <div
        ref={view}
        className="grid min-h-0 flex-1 grid-rows-[minmax(0,1fr)_auto] gap-x-3.5"
        style={{ gridTemplateColumns: `${rail ? "264px " : ""}minmax(0, 1fr)${aside ? ` ${aside.width}` : ""}` }}
      >
        {/* Out of sight and not gone, so that the agent's terminal keeps its size. */}
        {rail && (
          <div inert={!isTalking} className={`relative z-1 col-1 row-span-2 row-start-1 flex pb-6 ${FILLS} ${isTalking ? "" : "invisible"}`}>
            {rail}
          </div>
        )}
        <div inert={!isTalking} className={`${rail ? "col-2" : "col-1"} row-1 flex ${FILLS} ${isTalking ? "" : "invisible"}`}>
          {props.children}
        </div>
        {aside && (
          <div inert={!isTalking} className={`relative z-1 -col-2 row-span-2 row-start-1 flex pb-6 ${FILLS} ${isTalking ? "" : "invisible"}`}>
            {aside.content}
          </div>
        )}
        {!isTalking && !isCovered && (
          <div className={`col-span-full row-1 flex ${FILLS}`}>
            <div className="flex min-h-0 flex-1 overflow-hidden rounded-2xl bg-[#090c13] ring-1 ring-white/8 ring-inset">{own.content}</div>
            {isShellShown && <ShellPanel key={agent.id} agentId={agent.id} onSettled={own.onSettled} />}
          </div>
        )}
        <div className={`row-2 min-w-0 ${!isTalking ? "col-span-full" : rail ? "col-2" : "col-1"}`}>{props.footer}</div>
      </div>
    </>
  );
}
