import { expect, test } from "vitest";
import { agent, message } from "../../test/backend";
import { lineBetween, placesFor } from "./places";
import { addressed, recipientsOf } from "./recipients";
import { asksInTerminal, openQuestions, pairsOf, shown, threadsOf } from "./talk";

const ids = (messages: { id: number }[]) => messages.map((it) => it.id);

test("an answer stands below its question, and new work begins something new", () => {
  const threads = threadsOf([
    message(1, "You", "Lead", "Limit the login"),
    message(2, "Lead", "Tester", "Someone has to test it", { kind: "created" }),
    message(3, "Lead", "Tester", "Test it", { kind: "task" }),
    message(4, "Tester", "Lead", "Which limit?", { kind: "question" }),
    message(5, "Tester", "You", "May I sign up a test account?", { kind: "question", isOpen: true }),
    message(6, "Lead", "Tester", "Five", { kind: "answer", replyTo: 4 }),
    message(7, "You", "Tester", "Yes", { kind: "answer", replyTo: 5 }),
    message(8, "Tester", "Lead", "All pass", { kind: "report", replyTo: 3 }),
    message(30, "Lead", "Tester", "Once more, please"),
  ]);
  expect(threads.map(({ first, replies }) => [first.id, ids(replies)])).toEqual([
    [1, []],
    [2, []],
    [3, [4, 6]],
    [5, [7]],
    [8, []],
    [30, []],
  ]);
});

test("a new conversation of the lead stands between what was written before and after it", () => {
  const talk = [
    message(1, "Lead", "Tester", "Test it", { kind: "task" }),
    message(2, "Tester", "Lead", "All pass", { kind: "report", replyTo: 1 }),
    message(3, "Crewisle", "", "New conversation", { sender: "crewisle", senderId: null, recipient: "team", recipientId: null }),
    message(4, "Lead", "Tester", "The other one too"),
  ];
  expect(threadsOf(talk).map(({ first }) => first.id)).toEqual([1, 2, 3, 4]);
  expect(ids(shown(talk, "decisions"))).toEqual([3]);
});

test("the talk can be cut down to what is for the person, or to what was decided", () => {
  const talk = [
    message(1, "Lead", "Tester", "Needed for the tests", { kind: "created" }),
    message(2, "Lead", "Tester", "Test it", { kind: "task" }),
    message(3, "Tester", "You", "Which limit?", { kind: "question", isOpen: true }),
    message(4, "You", "Lead", "Hurry", { recipient: "team", recipientId: null }),
    message(5, "Tester", "Lead", "Which port?", { kind: "question", isOpen: true }),
  ];
  expect(ids(shown(talk, "all"))).toEqual([1, 2, 3, 4, 5]);
  expect(ids(shown(talk, "mine"))).toEqual([3, 4]);
  expect(ids(shown(talk, "decisions"))).toEqual([1, 3, 5]);
  expect(ids(openQuestions(talk))).toEqual([3]);
});

test("a question in a terminal is told apart from one that can be answered here", () => {
  const asked = message(1, "Tester", "You", "Which limit do you want?\nFive or ten", { kind: "question", isOpen: true });
  const held = { ...asked, id: 2, sender: "crewisle", senderId: null, text: "They get nowhere. Go on?" } as const;
  const tester = (question: string | null) => agent("Tester", { leadId: "Lead", question });
  expect(asksInTerminal(tester("Which limit do you…"), [asked])).toBe(false);
  expect(asksInTerminal(tester("Trust this folder?"), [asked])).toBe(true);
  expect(asksInTerminal(tester(null), [])).toBe(false);
  // What Crewisle asks about a team waits with the lead.
  expect(asksInTerminal(agent("Lead", { question: "They get nowhere. Go on?" }), [held])).toBe(false);
  expect(asksInTerminal(tester("They get nowhere. Go on?"), [held])).toBe(true);
});

test("who writes with whom is counted once for both directions", () => {
  const pairs = pairsOf([
    message(1, "Lead", "Tester", "Needed", { kind: "created" }),
    message(2, "Lead", "Tester", "Test it"),
    message(3, "Tester", "Lead", "Done"),
    message(4, "Tester", "DevOps", "Which port?"),
    message(5, "You", "Tester", "Hurry"),
  ]);
  expect(pairs.map((pair) => [pair.ids, ids(pair.messages)])).toEqual([
    [["Lead", "Tester"], [2, 3]],
    [["Tester", "DevOps"], [4]],
  ]);
});

test("nobody on the map covers another one, however many there are", () => {
  for (let count = 1; count <= 20; count++) {
    const { places, rows } = placesFor(count);
    expect(places).toHaveLength(count + 1);
    // Each is as wide as 30 percent and 98 pixels high.
    const height = (98 / (rows ? rows * 136 : 354)) * 100;
    const covered = places.some((a, i) => places.some((b, j) => i < j && Math.abs(a.x - b.x) < 30 && Math.abs(a.y - b.y) < height));
    expect(covered, `${count}`).toBe(false);
    if (!rows) continue;
    // Nor does the number of messages between any two.
    for (const [i, a] of places.entries()) {
      for (const b of places.slice(i + 1)) {
        const { middle } = lineBetween(a, b, rows);
        const hidden = places.some((it) => Math.abs(it.x - middle.x) < 15 && Math.abs(it.y - middle.y) < height / 2 + 1);
        expect(hidden, `${count}: ${JSON.stringify([a, b, middle])}`).toBe(false);
      }
    }
  }
  expect(lineBetween({ x: 50, y: 15 }, { x: 20, y: 55 }).middle).toEqual({ x: 35, y: 35 });
});

test("a name at the beginning says whom a message is for", () => {
  const recipients = recipientsOf([
    agent("1", { name: "Login limits" }),
    agent("2", { name: "Test", leadId: "1" }),
    agent("3", { name: "Test data", leadId: "1" }),
  ]);
  expect(recipients).toEqual([["1", "Lead"], ["2", "Test"], ["3", "Test data"], ["everyone", "Everyone"]]);
  expect(addressed("@test run it again", recipients)).toEqual({ to: "2", text: "run it again" });
  expect(addressed("@Test data, add one", recipients)).toEqual({ to: "3", text: "add one" });
  expect(addressed("@everyone: stop", recipients)).toEqual({ to: "everyone", text: "stop" });
  // Still being written, unknown, or not at the beginning.
  for (const text of ["@Test", "@Testing it", "@Nobody hi", "Ask @Test now"]) expect(addressed(text, recipients)).toBeUndefined();
});
