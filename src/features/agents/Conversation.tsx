import { useState } from "react";
import { Empty } from "../../components/Page";
import { PROVIDERS } from "../../components/ProviderMark";
import { releaseFiles, typeFiles } from "../../services/backend";
import type { Agent } from "../../types";
import { holdPasted } from "../attachments/useAttachments";
import { TerminalView } from "../terminal/TerminalView";

interface Props {
  agent: Agent;
  run: (action: () => Promise<unknown>) => Promise<boolean>;
  takesFocus?: boolean;
  /** Called when the tool waits for a task, which is written elsewhere. */
  onWaiting: () => void;
}

/** Gives the keyboard to the terminal that is shown, once it is in sight. */
export const focusTerminal = () =>
  setTimeout(() => document.querySelector<HTMLElement>("[data-terminal] textarea")?.focus());

/** An agent's terminal, or why there is none. Give it the agent's id as its key. */
export function Conversation({ agent, run, takesFocus = false, onWaiting }: Props) {
  const [noTerminal, setNoTerminal] = useState<string | null>();
  const session = agent.startedAt;

  /** Puts files into the terminal's prompt, for the person to write on. */
  const type = (pasted: File[]) =>
    run(async () => {
      const files = (await holdPasted(pasted)).map((file) => file.id);
      try {
        await typeFiles(agent.id, files);
      } catch (cause) {
        void releaseFiles(files);
        throw cause;
      }
    });

  if (!session || noTerminal === session) {
    return (
      <div className="min-h-0 flex-1">
        <Empty title={session ? "This agent is not running" : "This agent has not started yet"}>
          {agent.canResume
            ? "Resume opens its last conversation and waits for you. Nothing is run again by itself."
            : `Start opens ${PROVIDERS[agent.provider].tool} in its terminal.`}
        </Empty>
      </div>
    );
  }
  return (
    <div data-terminal className="flex min-h-0 flex-1 flex-col">
      {!agent.connected && <p className="mb-2 text-muted">This session has ended. What it printed is still below.</p>}
      <TerminalView
        key={session}
        agentId={agent.id}
        readOnly={!agent.connected}
        takesFocus={takesFocus}
        onMissing={() => setNoTerminal(session)}
        onPasteFiles={(files) => void type(files)}
        onWaiting={onWaiting}
      />
    </div>
  );
}
