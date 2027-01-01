import type { ReactNode, RefObject } from "react";
import { Choice } from "../../components/Controls";
import { assignTask, setAgentEffort, setAgentModel, tellTeam } from "../../services/backend";
import { useDraft } from "../../store/drafts";
import type { Agent } from "../../types";
import { useAttachments } from "../attachments/useAttachments";
import { Composer } from "../tasks/Composer";
import { addressed, EVERYONE, recipientsOf } from "../team/recipients";
import { EffortChoice, ModelChoice } from "./ModelChoice";
import { useModels } from "./models";

interface Props {
  /** The agent itself, and those that it brought in. */
  team: [Agent, ...Agent[]];
  /** Which of them it is for, or everyone. */
  to: string;
  onTo: (id: string) => void;
  field: RefObject<HTMLTextAreaElement | null>;
  run: (action: () => Promise<unknown>) => Promise<boolean>;
  busy: boolean;
  /** What else is to see on it. */
  children?: ReactNode;
}

/** The island on which an agent gets its next task, or one of a team a message. */
export function TaskComposer({ team, to, onTo, field, run, busy, children }: Props) {
  const [lead] = team;
  const isTeam = team.length > 1;
  const [text, setText] = useDraft(lead.id);
  const attachments = useAttachments();
  const recipients = recipientsOf(team);
  // One can be removed while it is chosen.
  const [id, name] = (isTeam && recipients.find(([id]) => id === to)) || recipients[0]!;
  const agent = team.find((it) => it.id === id);
  const models = useModels((agent ?? lead).provider, (agent ?? lead).accountId);

  const write = (written: string) => {
    const found = isTeam ? addressed(written, recipients) : undefined;
    if (found) onTo(found.to);
    setText(found?.text ?? written);
  };
  const send = () =>
    attachments.send(async (files) => {
      const words = text.trim();
      if (!(await run(() => (id === EVERYONE ? tellTeam(lead.id, words, files) : assignTask(id, words, files))))) return;
      attachments.clear();
      setText("");
      onTo(lead.id); // The next message is not for the same one just because this one was.
    });

  const choices = agent && (
    <>
      <ModelChoice
        key={agent.id}
        label="Model"
        models={models}
        value={agent.model}
        disabled={busy}
        onChange={(model) => void run(() => setAgentModel(agent.id, model))}
      />
      <EffortChoice
        alone
        label="Effort"
        models={models}
        model={agent.model}
        value={agent.effort}
        disabled={busy}
        onChange={(effort) => void run(() => setAgentEffort(agent.id, effort))}
      />
    </>
  );
  return (
    <Composer
      slim
      autoFocus={!!text}
      field={field}
      label="New task"
      placeholder={
        isTeam
          ? `Write to ${agent ? name : "everyone"}, or @ someone else`
          : lead.ownFolder && lead.task
            ? "Ask for a change"
            : `Give ${lead.name} ${lead.task ? "its next" : "a"} task`
      }
      text={text}
      onText={write}
      attachments={attachments}
      action="Send"
      disabled={busy}
      onSend={() => void send()}
      more={isTeam && choices}
    >
      {children}
      {isTeam ? <Choice label="To" value={id} options={recipients} onChange={onTo} /> : choices}
    </Composer>
  );
}
