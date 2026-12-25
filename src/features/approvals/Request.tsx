import { useEffect, useState } from "react";
import { Button } from "../../components/Controls";
import { Eyes, Island } from "../../components/Island";
import { ProviderMark } from "../../components/ProviderMark";
import { useAction } from "../../hooks/useAction";
import { decideApproval } from "../../services/backend";
import { useNavigation } from "../../store/navigation";
import type { Agent, Approval } from "../../types";
import { useWaited } from "../agents/AgentStatus";

const SETTLE = 600;

/** Reject and Approve. They count only a moment after a request appeared, as it may come up right under a click. */
function useDecision(approval: Approval) {
  const { run, error, busy } = useAction();
  const [settled, setSettled] = useState(false);
  useEffect(() => {
    const timer = setTimeout(() => setSettled(true), SETTLE);
    return () => clearTimeout(timer);
  }, []);
  const decide = (approve: boolean) => void run(() => decideApproval(approval.id, approve));
  const buttons = (
    <div className="flex shrink-0 gap-2">
      <Button disabled={busy || !settled} onClick={() => decide(false)}>
        Reject
      </Button>
      <Button primary disabled={busy || !settled} onClick={() => decide(true)}>
        Approve
      </Button>
    </div>
  );
  const problem = error && (
    <p role="alert" className="mt-2 text-failed select-text">
      {error}
    </p>
  );
  return { buttons, problem };
}

/** A request of one agent, in the list of all of them. */
export function RequestRow({ approval, agent }: { approval: Approval; agent: Agent }) {
  const openAgent = useNavigation((navigation) => navigation.openAgent);
  const { buttons, problem } = useDecision(approval);
  const time = useWaited(approval.createdAt);
  return (
    <div role="group" aria-label={approval.title} className="flex items-start gap-4 px-1.5 py-4">
      <span className="grid h-7 w-8 shrink-0 place-items-center">
        <ProviderMark provider={agent.provider} size={20} />
      </span>
      <div className="min-w-0 flex-1">
        <p className="font-round text-[19px]/7 font-semibold break-words">{approval.title}</p>
        <button type="button" onClick={() => openAgent(agent.id)} className="text-waiting hover:text-ink">
          {agent.name} in {agent.projectName}
        </button>
        {time && <span className="ml-3 text-faint">Waits {time}</span>}
        {approval.reason && <span className="ml-3 text-muted">{approval.reason}</span>}
        {approval.detail && (
          <pre className="mt-1.5 max-h-32 overflow-auto font-mono text-[12.5px] break-words whitespace-pre-wrap text-muted select-text">
            {approval.detail}
          </pre>
        )}
        {problem}
      </div>
      {buttons}
    </div>
  );
}

/** What an agent asks, on the island of its own page. `more` others wait after it. */
export function RequestIsland({ approval, more }: { approval: Approval; more: number }) {
  const { buttons, problem } = useDecision(approval);
  return (
    <Island warm>
      <div role="group" aria-label={approval.title} className="py-5 pr-5 pl-7">
        <div className="flex items-center gap-6">
          <Eyes size={34} />
          <div className="min-w-0 flex-1">
            <p className="font-round text-[21px]/7 font-semibold break-words">{approval.title}</p>
            {approval.reason && <p className="mt-0.5 text-muted">{approval.reason}</p>}
          </div>
          {more > 0 && <p className="shrink-0 text-waiting">{more === 1 ? "1 more waits" : `${more} more wait`}</p>}
        </div>
        <div className="mt-4 flex items-end gap-2.5">
          <pre className="max-h-40 min-h-8 flex-1 overflow-auto rounded-2xl bg-white/6 px-4 py-[7px] font-mono text-[12.5px] break-words whitespace-pre-wrap text-waiting select-text empty:invisible">
            {approval.detail}
          </pre>
          {buttons}
        </div>
        {problem}
      </div>
    </Island>
  );
}
