import { ArrowRight, Plus } from "lucide-react";
import { useLayoutEffect, useRef } from "react";
import type { Agent, Message } from "../../types";
import { Mark, nameOf, writerOf } from "./members";
import { MessageText } from "./MessageText";
import { isNewConversation, shown, threadsOf, type Show } from "./talk";

const clock = new Intl.DateTimeFormat(undefined, { hour: "2-digit", minute: "2-digit" });
const weekday = new Intl.DateTimeFormat(undefined, { weekday: "short", hour: "2-digit", minute: "2-digit" });
const DAY = 24 * 60 * 60 * 1000;
/** This close to the end, someone follows what is written. */
const FOLLOWS = 60;

export function Time({ at }: { at: string }) {
  const date = new Date(at);
  return (
    <time dateTime={at} className="shrink-0 text-faint tabular-nums">
      {(Date.now() - date.getTime() < DAY ? clock : weekday).format(date)}
    </time>
  );
}

const someone = (kind: Message["sender"] | Message["recipient"], id: string | null, name: string | null, team: Agent[]) => {
  if (kind === "person") return "You";
  if (kind === "crewisle") return "Crewisle";
  if (kind === "team") return "Everyone";
  const agent = team.find((it) => it.id === id);
  return agent ? nameOf(agent) : (name ?? "One that is gone");
};
export const senderOf = (message: Message, team: Agent[]) =>
  someone(message.sender, message.senderId, message.senderName, team);
export const recipientOf = (message: Message, team: Agent[]) =>
  someone(message.recipient, message.recipientId, message.recipientName, team);

/** Who wrote to whom, and when. */
export const Between = ({ message, team }: { message: Message; team: Agent[] }) => (
  <p className="flex min-w-0 items-center gap-1.5 leading-5">
    <span className="truncate font-semibold">{senderOf(message, team)}</span>
    <ArrowRight size={12} role="img" aria-label="to" className="shrink-0 text-faint" />
    <span className="truncate text-muted">{recipientOf(message, team)}</span>
    <Time at={message.createdAt} />
    {!message.isDelivered && message.kind !== "created" && <span className="truncate text-faint">Not read yet</span>}
  </p>
);

export function MessageRow({ message, team }: { message: Message; team: Agent[] }) {
  return (
    <article className="flex gap-3">
      <Mark who={writerOf(message, team)} />
      <div className="min-w-0 flex-1">
        <Between message={message} team={team} />
        <div className="text-[14px]/[21px]">
          <MessageText>{message.text}</MessageText>
        </div>
      </div>
    </article>
  );
}

const LINE =
  "flex items-center gap-3 text-faint before:h-px before:min-w-4 before:flex-1 before:bg-line after:h-px after:min-w-4 after:flex-1 after:bg-line";

/** That someone was brought in, and what in the task called for it. */
const BroughtIn = ({ message, team }: { message: Message; team: Agent[] }) => (
  <p className={LINE}>
    <span className="flex max-w-[80%] min-w-0 items-baseline gap-2">
      <Plus size={13} aria-hidden className="shrink-0 self-start translate-y-[3px]" />
      <span className="min-w-0 text-muted select-text">
        {senderOf(message, team)} brought in <b className="font-semibold text-ink">{recipientOf(message, team)}</b>: {message.text}
      </span>
      <Time at={message.createdAt} />
    </span>
  </p>
);

const BeganAnew = ({ message }: { message: Message }) => (
  <p className={LINE}>
    <span className="flex items-baseline gap-2">
      <b className="font-semibold text-ink">{message.text}</b>
      <Time at={message.createdAt} />
    </span>
  </p>
);

const NOTHING: Record<Show, string> = {
  all: "Nothing was written yet.",
  mine: "Nothing is for you yet.",
  decisions: "Nothing was asked yet.",
};

/** What the agents of a team and the person write each other. It stays at the end if someone reads there. */
export function Chat({ messages, team, show }: { messages: Message[]; team: Agent[]; show: Show }) {
  const list = useRef<HTMLDivElement>(null);
  const follows = useRef(true);
  const threads = threadsOf(shown(messages, show));
  const last = messages.at(-1)?.id;

  // Also when its place gets smaller, as for a question below it.
  useLayoutEffect(() => {
    const element = list.current;
    if (!element) return;
    const toEnd = () => {
      if (follows.current) element.scrollTop = element.scrollHeight;
    };
    toEnd();
    if (typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(toEnd);
    observer.observe(element);
    return () => observer.disconnect();
  }, [last, show]);

  return (
    <div
      ref={list}
      role="log"
      aria-label="What the team writes"
      // It has to be reachable to be scrolled with the keyboard.
      tabIndex={0}
      onScroll={({ currentTarget: it }) => (follows.current = it.scrollHeight - it.scrollTop - it.clientHeight < FOLLOWS)}
      className="min-h-0 flex-1 space-y-6 overflow-y-auto px-6 py-5 outline-none"
    >
      {threads.length === 0 && <p className="text-muted">{NOTHING[show]}</p>}
      {threads.map(({ first, replies }) =>
        first.kind === "created" ? (
          <BroughtIn key={first.id} message={first} team={team} />
        ) : isNewConversation(first) ? (
          <BeganAnew key={first.id} message={first} />
        ) : (
          <div key={first.id} className="space-y-3.5">
            <MessageRow message={first} team={team} />
            {replies.length > 0 && (
              <div className="ml-3.5 space-y-3.5 border-l-2 border-accent/30 pl-6">
                {replies.map((reply) => (
                  <MessageRow key={reply.id} message={reply} team={team} />
                ))}
              </div>
            )}
          </div>
        ),
      )}
    </div>
  );
}
