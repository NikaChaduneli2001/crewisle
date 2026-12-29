import { confirm } from "@tauri-apps/plugin-dialog";
import { MessageSquarePlus } from "lucide-react";
import { TOGGLE } from "../../components/Controls";
import { startAgent } from "../../services/backend";
import type { Agent } from "../../types";

interface Props {
  agent: Agent;
  /** Those that it brought in. */
  helpers: Agent[];
  run: (action: () => Promise<unknown>) => Promise<boolean>;
  busy: boolean;
}

/** Whether something would be cut off if the agent ended now. One that is ready or done waits for words only. */
const isAtWork = ({ connected, status, question }: Agent) =>
  connected && (!!question || status === "running" || status === "waiting_approval");

/** Has an agent forget what was said and begin again, with everything else as it is. */
export function NewConversation({ agent, helpers, run, busy }: Props) {
  const begin = async () => {
    const atWork = [agent, ...helpers].filter(isAtWork);
    if (atWork.length > 0) {
      const names = new Intl.ListFormat("en").format(atWork.map((it) => it.name));
      const confirmed = await confirm(
        `${names} ${atWork.length === 1 ? "is" : "are"} not done yet, and that ends here. What was ${agent.ownFolder ? "made" : "changed in the project"} stays.`,
        { title: "Start a new conversation?", kind: "warning", okLabel: "Start new" },
      );
      if (!confirmed) return;
    }
    await run(() => startAgent(agent.id, true));
  };
  return (
    <button
      type="button"
      aria-label="New conversation"
      title={
        agent.canResume
          ? `Begin again with nothing said yet${helpers.length > 0 ? ", and without a team" : ""}. /resume in the terminal goes back to this one.`
          : "Nothing was said in this one yet"
      }
      disabled={busy || !agent.canResume}
      onClick={() => void begin()}
      className={`${TOGGLE} disabled:pointer-events-none disabled:opacity-50`}
    >
      <MessageSquarePlus size={14} aria-hidden />
      {/* A team has more to choose from in the same row. */}
      <span className={helpers.length > 0 ? "hidden wide:inline" : ""}>New conversation</span>
    </button>
  );
}
