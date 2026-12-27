import type { Agent } from "../../types";
import { nameOf } from "./members";

/** All agents of a team that are running. */
export const EVERYONE = "everyone";

/** Whom a message can be for: the lead first, as it passes on what concerns the others. */
export const recipientsOf = (team: Agent[]): [string, string][] => [
  ...team.map((agent): [string, string] => [agent.id, nameOf(agent)]),
  [EVERYONE, "Everyone"],
];

/** Takes the name at the beginning of a message, as in "@Tester run it again", for whom it is for. */
export function addressed(text: string, recipients: [string, string][]) {
  if (!text.startsWith("@")) return undefined;
  const written = text.slice(1).toLowerCase();
  // The longest first, as one name can begin with another.
  const [found] = recipients
    .filter(([, name]) => written.startsWith(name.toLowerCase()) && /^[\s,:]/.test(written.slice(name.length)))
    .sort(([, a], [, b]) => b.length - a.length);
  return found && { to: found[0], text: text.slice(found[1].length + 2).trimStart() };
}
