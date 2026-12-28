import type { Agent, Message } from "../../types";

/** What of the talk is shown. */
export type Show = "all" | "mine" | "decisions";

/** A message with what was said to it right after. */
export interface Thread {
  first: Message;
  replies: Message[];
}

/** After that long two agents talk about something else. */
const BREAK = 10 * 60_000;
/** Only what is this close to the end is still added to. Above it nobody would see it. */
const NEAR = 3;

const party = (kind: string, id: string | null) => id ?? kind;

/** Whom a message is between, whoever wrote it. */
export const pairOf = (message: Message) =>
  [party(message.sender, message.senderId), party(message.recipient, message.recipientId)].sort().join(" ");

const isBetweenAgents = ({ sender, recipient }: Message) => sender === "agent" && recipient === "agent";
const isMine = ({ sender, recipient }: Message) => sender === "person" || recipient !== "agent";
/** Who was brought in and why, and what was asked and answered. */
const isDecision = ({ kind }: Message) => kind === "created" || kind === "question" || kind === "answer";
/** Whether the lead began again there, and knows nothing of what is above. */
export const isNewConversation = ({ sender, recipient }: Message) => sender === "crewisle" && recipient === "team";

export function shown(messages: Message[], show: Show) {
  if (show === "all") return messages;
  const isShown = show === "mine" ? isMine : isDecision;
  return messages.filter((message) => isShown(message) || isNewConversation(message));
}

/** Puts the messages in the order they are read in: what belongs together is together. */
export function threadsOf(messages: Message[]): Thread[] {
  const threads: Thread[] = [];
  const homes = new Map<number, Thread>();
  let begin = 0; // Nothing goes on across the beginning of a new conversation.
  for (const message of messages) {
    const asked = message.replyTo === null ? undefined : homes.get(message.replyTo);
    const isStart = message.kind === "created" || message.kind === "task" || message.kind === "report";
    let home: Thread | undefined;
    if (message.sender === "person" && message.kind === "answer") {
      home = asked;
    } else if (!isStart && isBetweenAgents(message)) {
      home = threads.slice(Math.max(begin, threads.length - NEAR)).findLast(({ first, replies }) => {
        const last = replies.at(-1) ?? first;
        return (
          first.kind !== "created" &&
          pairOf(first) === pairOf(message) &&
          Date.parse(message.createdAt) - Date.parse(last.createdAt) < BREAK
        );
      });
    }
    if (home) {
      home.replies.push(message);
    } else {
      home = { first: message, replies: [] };
      threads.push(home);
      if (isNewConversation(message)) begin = threads.length;
    }
    homes.set(message.id, home);
  }
  return threads;
}

/** What waits for the person's answer. */
export const openQuestions = (messages: Message[]) =>
  messages.filter((message) => message.isOpen && message.kind === "question" && message.recipient === "person");

const firstLine = (text: string) => text.split("\n").map((line) => line.trim()).find(Boolean) ?? "";

/** Whether an agent asks something in its terminal, where alone it can be answered. */
export function asksInTerminal(agent: Agent, questions: Message[]) {
  const text = agent.question?.replace(/…$/, "");
  if (!text) return false;
  return !questions.some(
    ({ sender, senderId, text: asked }) =>
      (senderId === agent.id || (sender === "crewisle" && !agent.leadId)) && firstLine(asked).startsWith(text),
  );
}

export interface Pair {
  ids: [string, string];
  messages: Message[];
}

/** Who has written to whom, and what. That one brought in the other is no message. */
export function pairsOf(messages: Message[]): Pair[] {
  const pairs = new Map<string, Pair>();
  for (const message of messages) {
    const { senderId, recipientId, kind } = message;
    if (!senderId || !recipientId || kind === "created") continue;
    const key = pairOf(message);
    const pair = pairs.get(key) ?? { ids: [senderId, recipientId], messages: [] };
    pair.messages.push(message);
    pairs.set(key, pair);
  }
  return [...pairs.values()];
}
