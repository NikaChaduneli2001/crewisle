import { useState } from "react";
import { Button, FIELD } from "../../components/Controls";
import { Eyes, Island } from "../../components/Island";
import { useAction } from "../../hooks/useAction";
import { useSettled } from "../../hooks/useSettled";
import { answerQuestion } from "../../services/backend";
import type { Agent, Message } from "../../types";
import { Between } from "./Chat";
import { Mark, writerOf } from "./members";
import { MessageText } from "./MessageText";

/** The answers to choose from, and one of the person's own. They count only a moment after the question appeared. */
function Answers({ question }: { question: Message }) {
  const { run, error, busy } = useAction();
  const settled = useSettled();
  const [own, setOwn] = useState("");
  const answer = (text: string) => void run(() => answerQuestion(question.id, text));
  const { options } = question;
  return (
    <>
      <form
        className="mt-3 flex flex-wrap items-center gap-2"
        onSubmit={(event) => {
          event.preventDefault();
          if (own.trim() && !busy) answer(own.trim());
        }}
      >
        {/* An agent puts what it would do itself first. */}
        {options.map((option, index) => (
          <button
            key={option}
            type="button"
            disabled={busy || !settled}
            onClick={() => answer(option)}
            className={`min-h-8 max-w-full rounded-2xl px-[15px] py-1.5 text-left break-words disabled:opacity-50 ${
              index === 0 ? "bg-ink font-semibold text-canvas hover:bg-white" : "bg-white/9 font-medium hover:bg-white/14"
            }`}
          >
            {option}
          </button>
        ))}
        <input
          aria-label="Your answer"
          placeholder={options.length ? "Or answer in your own words" : "Your answer"}
          value={own}
          onChange={(event) => setOwn(event.target.value)}
          className={`${FIELD} h-8 min-w-52 flex-1 py-0`}
        />
        {own.trim() && (
          <Button type="submit" primary disabled={busy}>
            Answer
          </Button>
        )}
      </form>
      {error && (
        <p role="alert" className="mt-2 text-failed select-text">
          {error}
        </p>
      )}
    </>
  );
}

/** A question to the person, among what waits for them in a team. */
export function QuestionCard({ question, team }: { question: Message; team: Agent[] }) {
  return (
    <div role="group" aria-label="Question" className="flex gap-3 rounded-2xl bg-waiting/10 p-3.5">
      <Mark who={writerOf(question, team)} />
      <div className="min-w-0 flex-1">
        <Between message={question} team={team} />
        <div className="text-[14px]/[21px]">
          <MessageText>{question.text}</MessageText>
        </div>
        <Answers question={question} />
      </div>
    </div>
  );
}

/** The same on the island of an agent that works alone. `more` others wait after it. */
export function QuestionIsland({ question, more }: { question: Message; more: number }) {
  return (
    <Island warm>
      <div role="group" aria-label="Question" className="flex gap-6 py-5 pr-5 pl-7">
        <span className="pt-0.5">
          <Eyes size={34} />
        </span>
        <div className="min-w-0 flex-1">
          <div className="max-h-52 overflow-y-auto font-round text-[17px]/6 font-semibold">
            <MessageText>{question.text}</MessageText>
          </div>
          <Answers question={question} />
        </div>
        {more > 0 && <p className="shrink-0 text-waiting">{more === 1 ? "1 more waits" : `${more} more wait`}</p>}
      </div>
    </Island>
  );
}
