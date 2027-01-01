import { Button } from "../../components/Controls";
import { stopAgent } from "../../services/backend";
import type { Agent, Approval, Message } from "../../types";
import { StatusText } from "../agents/AgentStatus";
import { RequestRow } from "../approvals/Request";
import { Mark, nameOf } from "./members";
import { QuestionCard } from "./Question";

interface Props {
  team: Agent[];
  approvals: Approval[];
  questions: Message[];
  /** Those that ask something in their terminal, where alone it can be answered. */
  atTerminal: Agent[];
  onOpen: (id: string) => void;
  /** Begins a message to one of them. */
  onWrite: (id: string) => void;
  run: (action: () => Promise<unknown>) => Promise<boolean>;
}

/** All that waits for the person in a team. It stays in sight, whatever is written meanwhile. */
export function Waiting({ team, approvals, questions, atTerminal, onOpen, onWrite, run }: Props) {
  // Someone else may wait for these, and they go on only with a word from the person. The lead has
  // the field below for that.
  const idle = team.filter((it) => it.leadId && it.connected && it.status === "waiting_input" && !it.question);
  if (approvals.length + questions.length + atTerminal.length + idle.length === 0) return null;
  return (
    <section aria-label="Waiting for you" className="max-h-[55%] shrink-0 space-y-2 overflow-y-auto border-t border-line p-3">
      {approvals.map((approval) => {
        const agent = team.find((it) => it.id === approval.agentId);
        return (
          agent && (
            <div key={approval.id} className="rounded-2xl bg-waiting/10 px-2">
              <RequestRow approval={approval} agent={agent} />
            </div>
          )
        );
      })}
      {atTerminal.map((agent) => (
        <div key={agent.id} role="group" aria-label="Question" className="flex items-center gap-3 rounded-2xl bg-waiting/10 p-3.5">
          <Mark who={agent} />
          <div className="min-w-0 flex-1">
            <p className="flex gap-2">
              <b className="truncate font-semibold">{nameOf(agent)}</b>
              <span className="shrink-0 text-waiting">
                <StatusText agent={agent} />
              </span>
            </p>
            <p className="line-clamp-3 text-[14px]/[21px] break-words select-text">{agent.question}</p>
          </div>
          <Button primary onClick={() => onOpen(agent.id)}>
            Answer in the terminal
          </Button>
        </div>
      ))}
      {idle.map((agent) => (
        <div key={agent.id} role="group" aria-label={`${nameOf(agent)} waits`} className="flex items-center gap-3 rounded-2xl bg-waiting/10 p-3.5">
          <Mark who={agent} />
          <div className="min-w-0 flex-1">
            <p className="flex gap-2">
              <b className="truncate font-semibold">{nameOf(agent)}</b>
              <span className="truncate text-waiting">{agent.activity ?? <StatusText agent={agent} />}</span>
            </p>
            <p className="text-muted">It goes on when you write to it.</p>
          </div>
          <Button onClick={() => void run(() => stopAgent(agent.id))}>Stop it</Button>
          <Button primary onClick={() => onWrite(agent.id)}>
            Write to it
          </Button>
        </div>
      ))}
      {questions.map((question) => (
        <QuestionCard key={question.id} question={question} team={team} />
      ))}
    </section>
  );
}
