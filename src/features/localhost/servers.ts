import type { Origin, Place, Server } from "../../types";

const MINUTE = 60_000;
const HOUR = 60 * MINUTE;
const DAY = 24 * HOUR;

const many = (count: number, what: string) => `${count} ${what}${count === 1 ? "" : "s"}`;

/** For how long something has been running, no finer than it matters. */
export function since(startedAt: string, now: number) {
  const past = Math.max(0, now - new Date(startedAt).getTime());
  if (past < MINUTE) return "less than a minute";
  if (past < HOUR) return `${Math.floor(past / MINUTE)} min`;
  if (past >= DAY) return many(Math.floor(past / DAY), "day");
  const minutes = Math.floor((past % HOUR) / MINUTE);
  return `${Math.floor(past / HOUR)} h${past < 10 * HOUR && minutes ? ` ${minutes} min` : ""}`;
}

/** With a decimal only below 10, where it makes a difference. */
export const percent = (cpu: number) => `${cpu >= 10 ? Math.round(cpu) : Math.round(cpu * 10) / 10}%`;

export function size(bytes: number) {
  const megabytes = bytes / 1024 ** 2;
  return megabytes < 1000 ? `${Math.round(megabytes)} MB` : `${(megabytes / 1024).toFixed(1)} GB`;
}

/** Whether it was started by an agent or in a terminal of Crewisle. */
export const isOurs = ({ origin }: Server) => origin.kind === "agent" || origin.kind === "terminal" || origin.kind === "crewisle";

/** An agent has started it and is not running any more. */
export const isLeft = ({ origin }: Server) => origin.kind === "agent" && origin.isLeft;

const TOOLS = { claude: "Claude Code", codex: "Codex" };

export function originText(origin: Origin): string {
  switch (origin.kind) {
    case "agent":
      return origin.name;
    case "terminal":
      return "Your terminal";
    case "tool":
      return origin.app ? `${TOOLS[origin.provider]} in ${origin.app}` : TOOLS[origin.provider];
    case "app":
      return origin.isOver ? `${origin.name}, earlier` : origin.name;
    case "docker":
      return "Docker";
    case "service":
      return origin.name;
    case "itself":
      return "An app you have open";
    case "crewisle":
      return "Crewisle itself";
    case "system":
      return "macOS";
    case "unknown":
      return "What started it is gone";
  }
}

/** What the origin means, in a sentence. */
export function originNote({ origin, name, stop }: Server): string | undefined {
  switch (origin.kind) {
    case "agent": {
      if (stop === "never") return "This is the agent itself. You stop it on its page.";
      const then = origin.task ? `Started while it worked on “${origin.task}”.` : undefined;
      return origin.isLeft ? ["The agent is not running any more, but this still is.", then].filter(Boolean).join(" ") : then;
    }
    case "terminal":
      return "You started it in a terminal of Crewisle.";
    case "tool":
      return `${TOOLS[origin.provider]} started it, but not as an agent of Crewisle.`;
    case "app":
      return origin.isOver
        ? `It was started from ${origin.name}, and goes on although the window it was started in is closed.`
        : `It was started from ${origin.name}.`;
    case "docker":
      return `A container made from ${origin.image}.`;
    case "service":
      return "macOS keeps it running in the background, and starts it again when you log in.";
    case "itself":
      return "It listens so that its own parts, or other programs, can reach it.";
    case "crewisle":
      return "Agents report here what they do. Only this Mac can reach it.";
    case "system":
      return `${name} is a part of macOS.`;
    case "unknown":
      return "Nothing tells any more what started it.";
  }
}

export const placeName = (place: Place) =>
  "name" in place ? place.name : place.kind === "programs" ? "Apps and services" : "macOS";

const keyOf = (place: Place) => `${place.kind} ${placeName(place)} ${place.kind === "project" ? place.id : ""}`;

/** Those of the same place together, in the order in which they come. */
export function byPlace(servers: Server[]) {
  const groups = new Map<string, { key: string; place: Place; servers: Server[] }>();
  for (const server of servers) {
    const key = keyOf(server.place);
    const group = groups.get(key) ?? { key, place: server.place, servers: [] };
    group.servers.push(server);
    groups.set(key, group);
  }
  return [...groups.values()];
}

/** What to ask before it is ended, or nothing where nobody would be surprised. */
export function question(server: Server): { title: string; text: string; okLabel: string } | undefined {
  const { name, origin, ports } = server;
  const title = `Stop ${name} on port ${ports[0]}?`;
  switch (server.stop) {
    case "now":
    case "never":
      return undefined;
    case "quit":
      return {
        title: `Quit ${name}?`,
        text: "It is an app that you have open. If something in it is not saved, it can ask you first.",
        okLabel: "Quit",
      };
    case "data":
      return {
        title,
        text: "What is connected to it loses its connection. Its data stays, and it gets the time it needs to put it away.",
        okLabel: "Stop",
      };
    case "service":
      return { title, text: "macOS runs it in the background. It starts again when you next log in.", okLabel: "Stop" };
    case "container":
      return {
        title,
        text: `The container ${server.command} is stopped, not removed. You can start it again in Docker.`,
        okLabel: "Stop",
      };
    case "ask":
      return {
        title,
        text:
          origin.kind === "unknown"
            ? "It was not started in Crewisle, and nothing tells what it is for."
            : `It was not started in Crewisle. It comes from ${originText({ ...origin, isOver: false } as Origin)}.`,
        okLabel: "Stop",
      };
  }
}
