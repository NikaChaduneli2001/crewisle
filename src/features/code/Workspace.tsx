import { Columns2, Rows2, SquareTerminal } from "lucide-react";
import { useCallback, useEffect, useRef, useState, type ReactNode } from "react";
import { Button, Choice, Segments } from "../../components/Controls";
import { Notice } from "../../components/Notice";
import { useCommand } from "../../hooks/useCommand";
import { useUnsaved } from "../../store/edits";
import { showShell, useShellShown } from "../../store/shells";
import type { Agent, Since } from "../../types";
import { ChangesPane } from "./ChangesPane";
import { CodePane } from "./CodePane";
import { Counts, UnsavedDot } from "./Counts";
import { ShellPanel } from "./ShellPanel";
import type { ChangesState } from "./useChanges";

export type Tab = "conversation" | "changes" | "code";
type Layout = "split" | "unified";

const LAYOUT = "crewisle.diffLayout";
const SINCE: Record<Since, string> = { task: "Since this task", commit: "Not committed", branch: "Whole branch" };

interface Props {
  agent: Agent;
  tab: Tab;
  onTab: (tab: Tab) => void;
  changes: ChangesState;
  /** The conversation, which stays as it is while something else is shown. */
  children: ReactNode;
}

/** An agent's conversation, what it changed, and its code, of which one is shown. */
export function Workspace({ agent, tab, onTab, changes, children }: Props) {
  const [chosen, setChosen] = useState<string>();
  const [layout, setLayout] = useState<Layout>(() => (localStorage.getItem(LAYOUT) === "unified" ? "unified" : "split"));
  const hasShell = useShellShown(agent.id);
  const hasUnsaved = useUnsaved(agent.id).length > 0;
  const isTalking = tab === "conversation";
  const isShellShown = hasShell && !isTalking;
  const { known, since, lacksStart } = changes;
  const conversation = useRef<HTMLDivElement>(null);

  // Whatever is typed beside the code must not go to an agent that is out of sight.
  useEffect(() => {
    const focused = document.activeElement;
    if (!isTalking && focused instanceof HTMLElement && conversation.current?.contains(focused)) focused.blur();
  }, [isTalking]);

  // Below the conversation it would change the size of the agent's terminal, which then draws
  // its last lines once more. So it is only beside the code.
  const toggleShell = useCallback(() => {
    showShell(agent.id, !isShellShown);
    if (isTalking) onTab("changes");
  }, [agent.id, isShellShown, isTalking, onTab]);
  const hideShell = useCallback(() => showShell(agent.id, false), [agent.id]);

  useCommand("j", toggleShell);

  const answer = () => {
    onTab("conversation");
    // It takes the focus once it is in sight.
    setTimeout(() => conversation.current?.querySelector<HTMLElement>("textarea")?.focus());
  };

  const open = (tab: Tab) => (path: string) => {
    setChosen(path);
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
            { value: "conversation", label: "Conversation" },
            {
              value: "changes",
              label: (
                <>
                  Changes {known && <Counts added={known.added} removed={known.removed} />}
                </>
              ),
            },
            { value: "code", label: <>Code {hasUnsaved && <UnsavedDot />}</> },
          ]}
        />
        <span className="flex-1" />
        {tab === "changes" && known && (
          <>
            <Choice
              label="Which changes"
              value={since}
              options={scopes.map((scope) => [scope, SINCE[scope]] as const)}
              onChange={changes.setSince}
            />
            <Segments
              label="Layout"
              value={layout}
              onChange={(next) => {
                setLayout(next);
                localStorage.setItem(LAYOUT, next);
              }}
              options={[
                { value: "split", label: <><Columns2 size={14} aria-hidden /> Split</> },
                { value: "unified", label: <><Rows2 size={14} aria-hidden /> Unified</> },
              ]}
            />
          </>
        )}
        <button
          type="button"
          aria-pressed={isShellShown}
          title="A terminal in this folder (⌘J)"
          onClick={toggleShell}
          className={`flex h-8 items-center gap-2 rounded-full px-3.5 font-medium ${
            isShellShown ? "bg-white/14" : "bg-white/6 text-muted hover:text-ink"
          }`}
        >
          <SquareTerminal size={14} aria-hidden />
          Terminal
        </button>
      </div>
      {!isTalking && agent.question && (
        <div
          role="status"
          className="mb-3 flex shrink-0 items-center justify-between gap-6 rounded-2xl bg-waiting/10 py-2.5 pr-2.5 pl-4"
        >
          <p className="min-w-0">
            <span className="line-clamp-2 break-words text-waiting select-text">{agent.question}</span>
            <span className="block text-muted">{agent.name} waits for your answer in the conversation.</span>
          </p>
          <Button primary onClick={answer}>
            Answer
          </Button>
        </div>
      )}
      <div className="relative min-h-0 flex-1">
        {/* Out of sight and not gone, so that the agent's terminal keeps its size. */}
        <div
          ref={conversation}
          inert={!isTalking}
          className={`absolute inset-0 flex flex-col ${isTalking ? "" : "invisible"}`}
        >
          {children}
        </div>
        {!isTalking && (
          <div className="absolute inset-0 flex flex-col">
            {changes.error && <Notice>{changes.error}</Notice>}
            <div className="flex min-h-0 flex-1 overflow-hidden rounded-2xl bg-[#090c13] ring-1 ring-white/8 ring-inset">
              {tab === "changes" ? (
                <ChangesPane
                  agentId={agent.id}
                  changes={changes}
                  layout={layout}
                  chosen={chosen}
                  onChoose={setChosen}
                  onWholeFile={open("code")}
                />
              ) : (
                <CodePane
                  agentId={agent.id}
                  changes={changes}
                  chosen={chosen}
                  onChoose={setChosen}
                  onOnlyChanges={open("changes")}
                />
              )}
            </div>
            {isShellShown && <ShellPanel agentId={agent.id} onHide={hideShell} onSettled={changes.reload} />}
          </div>
        )}
      </div>
    </>
  );
}
