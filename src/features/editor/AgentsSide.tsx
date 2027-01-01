import { ArrowUp, Check, GitBranch, MessageSquare, TextCursorInput, X } from "lucide-react";
import { useState } from "react";
import { Eyes } from "../../components/Island";
import { useAction } from "../../hooks/useAction";
import { useLive } from "../../hooks/useLive";
import { assignTask, listApprovals } from "../../services/backend";
import { useDraft } from "../../store/drafts";
import { openFile, showAgents } from "../../store/editor";
import { useNavigation } from "../../store/navigation";
import type { Agent, Approval } from "../../types";
import { isWorking, StatusText } from "../agents/AgentStatus";
import { useDecision } from "../approvals/Request";
import { Heading, IconButton, Problem, useGrowing } from "./parts";
import { Ring, stepsDone, toneOf } from "./Ring";
import { isSameFolder } from "./useFolder";

interface Props {
  /** The one in whose folder the editor is open. */
  owner: Agent;
  agents: Agent[];
}

/** How far each agent of the project is, with its plan step by step. */
export function AgentsSide({ owner, agents }: Props) {
  const approvals = useLive(listApprovals, "approvals:changed").data ?? [];
  const [chosenId, setChosen] = useState<string>();
  /** Those with their plan in sight. */
  const [opened, setOpened] = useState([owner.id]);
  const chosen = agents.find((agent) => agent.id === chosenId) ?? agents.find((agent) => agent.id === owner.id) ?? owner;
  return (
    <aside aria-label="Agents" className="flex w-[316px] shrink-0 flex-col border-l border-line bg-[#07090f]">
      <Heading title="Agents">
        <IconButton icon={X} label="Hide the agents" onClick={() => showAgents(owner.id, false)} />
      </Heading>
      <div className="min-h-0 flex-1 space-y-2 overflow-y-auto px-2.5 pb-2.5">
        {agents.map((agent) => {
          const isOpen = opened.includes(agent.id);
          return (
            <Card
              key={agent.id}
              agent={agent}
              approval={approvals.find((approval) => approval.agentId === agent.id)}
              isChosen={agent === chosen}
              isOpen={isOpen}
              ownerId={owner.id}
              isHere={isSameFolder(agent, owner)}
              onChoose={() => {
                // Once more on the same one puts its plan away.
                if (agent === chosen || !isOpen) setOpened(isOpen ? opened.filter((id) => id !== agent.id) : [...opened, agent.id]);
                setChosen(agent.id);
              }}
            />
          );
        })}
      </div>
      <Write key={chosen.id} agent={chosen} />
    </aside>
  );
}

interface CardProps {
  agent: Agent;
  approval?: Approval;
  /** What is written below goes to it. */
  isChosen: boolean;
  isOpen: boolean;
  ownerId: string;
  /** It works in the folder that the editor shows. */
  isHere: boolean;
  onChoose: () => void;
}

function Card({ agent, approval, isChosen, isOpen, ownerId, isHere, onChoose }: CardProps) {
  const openAgent = useNavigation((navigation) => navigation.openAgent);
  const { name, task, steps, activity, writing, question, status, waitingSince, branch } = agent;
  const tone = toneOf(agent);
  const isAtWork = isWorking(status);
  const current = steps.find((step) => step.state === "doing");
  return (
    <section
      aria-label={name}
      className={`rounded-xl ring-1 ring-inset ${waitingSince ? "bg-waiting/9" : isChosen ? "bg-white/[.055]" : "bg-white/[.03]"}`}
      style={{ "--tw-ring-color": isChosen ? `color-mix(in srgb, ${tone} 32%, transparent)` : "transparent" } as React.CSSProperties}
    >
      <button type="button" aria-expanded={isOpen} onClick={onChoose} className="flex w-full items-center gap-2.5 p-3 text-left">
        <Ring agent={agent} />
        <span className="min-w-0 flex-1">
          <b className="block truncate font-semibold">{name}</b>
          <span className={`block truncate text-[12px] ${waitingSince ? "text-waiting" : "text-faint"}`}>
            {waitingSince || !task ? <StatusText agent={agent} /> : ((!isOpen && isAtWork && current?.text) || task)}
          </span>
        </span>
        {steps.length > 0 && (
          <span className="shrink-0 text-[12px] text-faint tabular-nums">
            {stepsDone(agent)} of {steps.length}
          </span>
        )}
      </button>
      {(isOpen || waitingSince) && (
        <div className="space-y-2.5 px-3 pb-3">
          {isOpen && steps.length > 0 && (
            <ol aria-label={`Plan of ${name}`} className="space-y-[7px]">
              {steps.map(({ text, state }, index) => (
                <li
                  key={index}
                  aria-current={state === "doing" ? "step" : undefined}
                  className={`flex items-start gap-2 leading-[17px] ${state === "doing" ? "font-medium" : state === "done" ? "text-muted" : "text-faint"}`}
                >
                  <span
                    role="img"
                    aria-label={{ done: "Done", doing: "Now", waiting: "Later" }[state]}
                    className="mt-[1.5px] grid size-[14px] shrink-0 place-items-center rounded-full"
                    style={
                      state === "done"
                        ? { background: `${tone}2e`, color: tone }
                        : { boxShadow: state === "doing" ? `inset 0 0 0 2px ${tone}` : "inset 0 0 0 1.5px #ffffff2b" }
                    }
                  >
                    {state === "done" && <Check size={10} strokeWidth={3} aria-hidden />}
                    {state === "doing" && <i className="size-[5px] rounded-full" style={{ background: tone }} />}
                  </span>
                  <span className="min-w-0 break-words">{text}</span>
                </li>
              ))}
            </ol>
          )}
          {approval ? (
            <Request approval={approval} />
          ) : question ? (
            <p className="break-words text-waiting select-text">{question}</p>
          ) : (
            activity &&
            isAtWork && (
              <p title={activity} className="truncate rounded-lg bg-black/40 px-2.5 py-1.5 font-mono text-[11.5px]" style={{ color: tone }}>
                {activity}
              </p>
            )
          )}
          {isOpen && !isHere && branch && (
            <p className="flex items-center gap-1.5 text-[12px] text-faint">
              <GitBranch size={12} aria-hidden className="shrink-0" />
              <span className="truncate">Works on {branch}, not in this folder</span>
            </p>
          )}
          <div className="flex flex-wrap gap-1.5">
            {isHere && writing && (
              <CardButton
                icon={TextCursorInput}
                onClick={() => openFile(ownerId, { path: writing.path }, { spot: { line: writing.line } })}
              >
                {writing.now ? "Where it writes" : "Where it wrote"}
              </CardButton>
            )}
            <CardButton icon={MessageSquare} onClick={() => openAgent(agent.id)}>
              {question ? "Answer" : "Conversation"}
            </CardButton>
          </div>
        </div>
      )}
    </section>
  );
}

const CardButton = ({ icon: Icon, onClick, children }: { icon: typeof Check; onClick: () => void; children: string }) => (
  <button
    type="button"
    onClick={onClick}
    className="flex h-6 items-center gap-1.5 rounded-md bg-white/7 px-2 text-[12px] text-muted hover:bg-white/12 hover:text-ink"
  >
    <Icon size={12} aria-hidden /> {children}
  </button>
);

function Request({ approval }: { approval: Approval }) {
  const { buttons, problem } = useDecision(approval);
  return (
    <div role="group" aria-label={approval.title}>
      <p className="break-words text-waiting">{approval.title}</p>
      {approval.detail && (
        <pre className="my-2 max-h-28 overflow-auto rounded-lg bg-black/40 px-2.5 py-1.5 font-mono text-[11.5px] break-words whitespace-pre-wrap text-muted select-text">
          {approval.detail}
        </pre>
      )}
      <div className="mt-2">{buttons}</div>
      {problem}
    </div>
  );
}

/** The same unsent text as on the agent's own page. */
function Write({ agent }: { agent: Agent }) {
  const [text, setText] = useDraft(agent.id);
  const { run, error, busy } = useAction();
  const field = useGrowing(text);
  const send = () => {
    const words = text.trim();
    if (!words || busy) return;
    void run(async () => {
      await assignTask(agent.id, words);
      setText("");
    });
  };
  return (
    <div className="shrink-0 pb-2.5">
      <Problem>{error}</Problem>
      <div className="mx-2.5 flex items-end gap-2.5 rounded-[20px] bg-black py-1.5 pr-1.5 pl-4 ring-1 ring-white/14 ring-inset focus-within:ring-white/28">
        <span className="pb-[7px]">
          <Eyes size={13} looking={!!text} />
        </span>
        <textarea
          ref={field}
          aria-label={`Write to ${agent.name}`}
          placeholder={`Write to ${agent.name}`}
          rows={1}
          value={text}
          onChange={(event) => setText(event.target.value)}
          onKeyDown={(event) => {
            if (event.key !== "Enter" || event.shiftKey || event.nativeEvent.isComposing) return;
            event.preventDefault();
            send();
          }}
          className="max-h-40 min-w-0 flex-1 resize-none bg-transparent py-1 outline-none select-text placeholder:text-faint"
        />
        <button
          type="button"
          aria-label="Send"
          disabled={!text.trim() || busy}
          onClick={send}
          className="grid size-7 shrink-0 place-items-center rounded-full bg-ink text-canvas disabled:bg-white/17 disabled:text-muted"
        >
          <ArrowUp size={15} aria-hidden />
        </button>
      </div>
    </div>
  );
}
