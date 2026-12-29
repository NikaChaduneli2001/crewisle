import { SquareTerminal } from "lucide-react";
import { useCallback, useEffect, useRef, useState, type ReactNode } from "react";
import { Button, Choice, Segments, TOGGLE } from "../../components/Controls";
import { Notice } from "../../components/Notice";
import { useCommand } from "../../hooks/useCommand";
import { useUnsaved } from "../../store/edits";
import { showShells, useShellShown } from "../../store/shells";
import type { Agent, Since } from "../../types";
import { ChangesPane } from "./ChangesPane";
import { CodePane } from "./CodePane";
import { Counts, UnsavedDot } from "./Counts";
import { LayoutChoice, type Layout } from "./LayoutChoice";
import { ShellPanel } from "./ShellPanel";
import type { ChangesState } from "./useChanges";

export type Tab = "conversation" | "changes" | "code";

const LAYOUT = "crewisle.diffLayout";
export const SINCE: Record<Since, string> = { task: "Since this task", commit: "Not committed", branch: "Whole branch" };

interface Props {
  agent: Agent;
  tab: Tab;
  onTab: (tab: Tab) => void;
  changes: ChangesState;
  /** What a task without a project has made, in place of changes and code. */
  own?: { count: number; content: ReactNode };
  /** The file that was chosen, wherever that was. */
  chosen?: string;
  onChoose: (path: string) => void;
  /** What the conversation is called. */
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

/** An agent's conversation, what it changed, and its code, of which one is shown. */
export function Workspace(props: Props) {
  const { agent, tab, onTab, changes, own, chosen, onChoose, waiting, rail, aside, children } = props;
  const [layout, setLayout] = useState<Layout>(() => (localStorage.getItem(LAYOUT) === "unified" ? "unified" : "split"));
  const hasShell = useShellShown(agent.id);
  const hasUnsaved = useUnsaved(agent.id).length > 0;
  const isTalking = tab === "conversation";
  const isShellShown = hasShell && !isTalking;
  const { known, since, lacksStart } = changes;
  const view = useRef<HTMLDivElement>(null);

  // Whatever is typed beside the code must not go to an agent that is out of sight.
  useEffect(() => {
    const focused = document.activeElement;
    if (!isTalking && focused instanceof HTMLElement && focused.closest("[inert]") && view.current?.contains(focused)) {
      focused.blur();
    }
  }, [isTalking]);

  // Below the conversation it would change the size of the agent's terminal, which then draws
  // its last lines once more. So it is only beside the code.
  const toggleShell = useCallback(() => {
    showShells(agent.id, !isShellShown);
    if (isTalking) onTab(own ? "code" : "changes");
  }, [agent.id, isShellShown, isTalking, onTab, !own]);

  useCommand("j", toggleShell);

  const open = (tab: Tab) => (path: string) => {
    onChoose(path);
    onTab(tab);
  };
  const scopes = (["task", "commit", ...(agent.worktreePath ? ["branch"] : [])] as Since[]).filter(
    (scope) => scope !== "task" || !lacksStart,
  );
  return (
    <>
      <div className="mb-3 flex shrink-0 items-center gap-2">
        <Segments
          label="View"
          value={tab}
          onChange={onTab}
          options={[
            { value: "conversation", label: props.talk },
            ...(own
              ? []
              : [
                  {
                    value: "changes" as const,
                    label: <>Changes {known && <Counts added={known.added} removed={known.removed} />}</>,
                  },
                ]),
            {
              value: "code",
              label: (
                <>
                  {own ? "Files" : "Code"}
                  {!!own?.count && <span className="text-faint tabular-nums">{own.count}</span>}
                  {hasUnsaved && <UnsavedDot />}
                </>
              ),
            },
          ]}
        />
        {isTalking && props.choices}
        <span className="flex-1" />
        {isTalking && props.extras}
        {tab === "changes" && known && (
          <>
            <Choice
              label="Which changes"
              value={since}
              options={scopes.map((scope) => [scope, SINCE[scope]] as const)}
              onChange={changes.setSince}
            />
            <LayoutChoice
              value={layout}
              onChange={(next) => {
                setLayout(next);
                localStorage.setItem(LAYOUT, next);
              }}
            />
          </>
        )}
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
          {children}
        </div>
        {aside && (
          <div inert={!isTalking} className={`relative z-1 -col-2 row-span-2 row-start-1 flex pb-6 ${FILLS} ${isTalking ? "" : "invisible"}`}>
            {aside.content}
          </div>
        )}
        {!isTalking && (
          <div className={`col-span-full row-1 flex ${FILLS}`}>
            {changes.error && <Notice>{changes.error}</Notice>}
            <div className="flex min-h-0 flex-1 overflow-hidden rounded-2xl bg-[#090c13] ring-1 ring-white/8 ring-inset">
              {own ? (
                own.content
              ) : tab === "changes" ? (
                <ChangesPane
                  agentId={agent.id}
                  changes={changes}
                  layout={layout}
                  chosen={chosen}
                  onChoose={onChoose}
                  onWholeFile={open("code")}
                />
              ) : (
                <CodePane
                  agentId={agent.id}
                  changes={changes}
                  chosen={chosen}
                  onChoose={onChoose}
                  onOnlyChanges={open("changes")}
                />
              )}
            </div>
            {isShellShown && <ShellPanel key={agent.id} agentId={agent.id} onSettled={changes.reload} />}
          </div>
        )}
        <div className={`row-2 min-w-0 ${!isTalking ? "col-span-full" : rail ? "col-2" : "col-1"}`}>{props.footer}</div>
      </div>
    </>
  );
}
