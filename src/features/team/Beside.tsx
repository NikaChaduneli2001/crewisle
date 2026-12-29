import { confirm } from "@tauri-apps/plugin-dialog";
import { ArrowLeftRight, ChevronRight, X } from "lucide-react";
import type { ReactNode } from "react";
import { Menu, type MenuItem } from "../../components/Controls";
import { PROVIDERS, ProviderMark } from "../../components/ProviderMark";
import { removeAgent, restartAgent, startAgent, stopAgent } from "../../services/backend";
import type { Agent, Change, Message } from "../../types";
import { STATUS_TONES, StatusText } from "../agents/AgentStatus";
import { runsOn } from "../agents/models";
import { Counts, KindLetter } from "../code/Counts";
import { MessageRow } from "./Chat";
import { Mark, nameOf } from "./members";
import { pairOf } from "./talk";

interface CardProps {
  label: string;
  heading: ReactNode;
  /** Leads back to what it lies over, where there is no room beside that. */
  onClose?: () => void;
  className?: string;
  children: ReactNode;
}

const Card = ({ label, heading, onClose, className = "", children }: CardProps) => (
  <section
    aria-label={label}
    className={`flex min-h-0 flex-col overflow-hidden rounded-2xl ring-1 ring-white/8 ring-inset ${className}`}
  >
    <header className="flex h-12 shrink-0 items-center gap-2.5 border-b border-line pr-2.5 pl-3.5">
      {heading}
      {onClose && (
        <button
          type="button"
          aria-label="Close"
          title="Close"
          onClick={onClose}
          className="grid size-8 shrink-0 place-items-center rounded-full text-faint hover:bg-white/8 hover:text-ink"
        >
          <X size={16} aria-hidden />
        </button>
      )}
    </header>
    {children}
  </section>
);

interface MemberProps {
  agent: Agent;
  run: (action: () => Promise<unknown>) => Promise<boolean>;
  onClose?: () => void;
  /** Called when it is no longer in the team. */
  onGone: () => void;
  /** Its terminal. */
  children: ReactNode;
}

/** One of the team by itself: its terminal, and what can be done with it. */
export function MemberCard({ agent, run, onClose, onGone, children }: MemberProps) {
  const { id, name, connected, canResume, leadId } = agent;
  const remove = async () => {
    const confirmed = await confirm("Its history goes too. What it changed in the project stays.", {
      title: `Remove ${name} from the team?`,
      kind: "warning",
      okLabel: "Remove",
    });
    if (confirmed && (await run(() => removeAgent(id, true)))) onGone();
  };
  const items: MenuItem[] = [
    ...(connected
      ? [
          { label: "Stop", onSelect: () => void run(() => stopAgent(id)) },
          { label: "Restart", onSelect: () => void run(() => restartAgent(id)) },
        ]
      : [{ label: canResume ? "Resume" : "Start", onSelect: () => void run(() => startAgent(id)) }]),
    { label: "Remove from the team…", destructive: true, onSelect: () => void remove() },
  ];
  return (
    <Card
      label={`Terminal of ${nameOf(agent)}`}
      className="flex-1 bg-canvas"
      onClose={onClose}
      heading={
        <>
          <Mark who={agent} size={26} />
          <h2 className="truncate font-semibold">{nameOf(agent)}</h2>
          <p className="min-w-0 flex-1 truncate text-faint" title={agent.purpose ?? undefined}>
            {runsOn(agent) ?? PROVIDERS[agent.provider].tool}
          </p>
          <span className={`max-w-[50%] shrink-0 truncate ${STATUS_TONES[agent.status]}`}>
            <StatusText agent={agent} />
          </span>
          {leadId && <Menu label={`Actions for ${name}`} items={items} />}
        </>
      }
    >
      <div className="flex min-h-0 flex-1 flex-col py-2.5 pr-1.5 pl-3.5">{children}</div>
    </Card>
  );
}

interface PairProps {
  pair: [string, string];
  team: Agent[];
  messages: Message[];
  onClose?: () => void;
}

/** What two of them have written each other. */
export function PairCard({ pair, team, messages, onClose }: PairProps) {
  const [a, b] = pair.map((id) => team.find((agent) => agent.id === id));
  if (!a || !b) return null;
  const between = messages.filter((message) => message.kind !== "created" && pairOf(message) === [...pair].sort().join(" "));
  return (
    <Card
      label={`${nameOf(a)} and ${nameOf(b)}`}
      className="flex-1 bg-[#090c13]"
      onClose={onClose}
      heading={
        <>
          <Mark who={a} size={26} />
          <h2 className="truncate font-semibold">{nameOf(a)}</h2>
          <ArrowLeftRight size={13} role="img" aria-label="and" className="shrink-0 text-faint" />
          <Mark who={b} size={26} />
          <h2 className="truncate font-semibold">{nameOf(b)}</h2>
          <p className="flex-1 pr-1.5 text-right text-faint">
            {between.length === 1 ? "1 message" : `${between.length} messages`}
          </p>
        </>
      }
    >
      <div tabIndex={0} className="min-h-0 flex-1 space-y-5 overflow-y-auto px-5 py-4 outline-none">
        {between.map((message) => (
          <MessageRow key={message.id} message={message} team={team} />
        ))}
      </div>
    </Card>
  );
}

interface FilesProps {
  title: "Changes" | "Files";
  team: Agent[];
  changed: Change[];
  /** How many there are, of which not all may be listed. */
  count: number;
  files: Record<string, string>;
  onOpen: (path?: string) => void;
}

/** Which files the team has changed, and who was the last one at each. */
export const ChangedFiles = ({ title, team, changed, count, files, onOpen }: FilesProps) => (
  <Card
    label={title}
    className="h-[30%] min-h-40 bg-[#090c13]"
    heading={
      <>
        <h2 className="font-semibold">{title}</h2>
        <p className="flex-1 text-faint">{count === 1 ? "1 file" : `${count} files`}</p>
        {count > 0 && (
          <button
            type="button"
            onClick={() => onOpen()}
            className="flex items-center gap-1 rounded-full px-2 py-1 text-muted hover:bg-white/8 hover:text-ink"
          >
            Open <ChevronRight size={13} aria-hidden />
          </button>
        )}
      </>
    }
  >
    <div className="min-h-0 flex-1 overflow-y-auto p-1.5">
      {count === 0 && <p className="px-2 py-1.5 text-muted">What the team {title === "Files" ? "makes" : "changes"} appears here.</p>}
      {changed.map((change) => {
        const by = team.find((agent) => agent.id === files[change.path]);
        return (
          <button
            key={change.path}
            type="button"
            title={change.path}
            onClick={() => onOpen(change.path)}
            className="flex h-[30px] w-full items-center gap-2.5 rounded-lg px-2 text-left hover:bg-white/5"
          >
            <KindLetter kind={change.kind} />
            <span className="min-w-0 flex-1 truncate font-mono text-[12px]">{change.path}</span>
            {by && (
              <span className="flex w-24 shrink-0 items-center gap-1.5 text-faint">
                <ProviderMark provider={by.provider} size={by.provider === "claude" ? 9 : 13} />
                <span className="truncate">{nameOf(by)}</span>
              </span>
            )}
            <span className="flex w-20 shrink-0 justify-end">
              <Counts added={change.added} removed={change.removed} />
            </span>
          </button>
        );
      })}
    </div>
  </Card>
);
