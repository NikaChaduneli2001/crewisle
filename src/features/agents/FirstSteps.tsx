import { open as chooseFolder } from "@tauri-apps/plugin-dialog";
import { Check } from "lucide-react";
import type { ReactNode } from "react";
import { Button } from "../../components/Controls";
import { Notice } from "../../components/Notice";
import { useAction } from "../../hooks/useAction";
import { useLive } from "../../hooks/useLive";
import { addProject, listAccounts, listProjects } from "../../services/backend";
import { useNavigation } from "../../store/navigation";

const COUNTS = ["One step", "Two steps", "Three steps"];

/** What is still needed before there can be an agent, in its order. */
export function FirstSteps() {
  const accounts = useLive(listAccounts, "accounts:changed").data;
  const projects = useLive(listProjects, "projects:changed").data;
  const { open, openNewTask } = useNavigation();
  const { run, error, busy } = useAction();
  if (!accounts || !projects) return null;

  const signedIn = accounts.find((account) => account.authStatus === "signed_in");
  const add = async () => {
    const path = await chooseFolder({ title: "Choose a project folder", directory: true, multiple: false });
    if (path) await run(() => addProject(path));
  };
  const done = [!!signedIn, projects.length > 0];
  const next = done.indexOf(false); // -1 when both are done.
  const left = done.filter((it) => !it).length;

  return (
    <div className="mx-auto max-w-[660px] pt-8">
      <h2 className="px-1.5 font-round text-[30px] font-semibold tracking-tight">{COUNTS[left]} to an agent</h2>
      <p className="mt-2 mb-7 max-w-prose px-1.5 text-[14px] text-muted">
        An agent is a session of Claude Code or Codex with its own terminal, working in one project with one account.
        You can run several at once.
      </p>
      {error && <Notice>{error}</Notice>}
      <ol className="divide-y divide-line border-y border-line">
        <Step
          number={1}
          done={done[0]}
          title="Add an account"
          text={
            signedIn
              ? `${signedIn.name} is signed in`
              : accounts.length > 0
                ? `${accounts[0]!.name} is not signed in yet`
                : "Claude or ChatGPT. You sign in on their own page"
          }
        >
          {!done[0] && (
            <Button primary={next === 0} onClick={() => open("accounts")}>
              Open Accounts
            </Button>
          )}
        </Step>
        <Step
          number={2}
          done={done[1]}
          title="Choose a project folder"
          text={projects[0]?.name ?? "Nothing in it changes until an agent works there"}
        >
          {!done[1] && (
            <Button primary={next === 1} disabled={busy} onClick={() => void add()}>
              Choose a folder
            </Button>
          )}
        </Step>
        <Step number={3} title="Say what should be done" text="The agent starts at once, in its own terminal">
          <Button primary={next === -1} disabled={next !== -1} onClick={() => openNewTask()}>
            New task
          </Button>
        </Step>
      </ol>
    </div>
  );
}

interface StepProps {
  number: number;
  done?: boolean;
  title: string;
  text: string;
  children: ReactNode;
}

const Step = ({ number, done, title, text, children }: StepProps) => (
  <li className="flex min-h-18 items-center gap-4 px-1.5 py-3.5">
    <span
      aria-label={done ? "Done" : undefined}
      className={`grid size-7 shrink-0 place-items-center rounded-full font-round text-[14px] font-semibold ${
        done ? "bg-ink text-canvas" : "text-muted ring-[1.5px] ring-white/24 ring-inset"
      }`}
    >
      {done ? <Check size={14} strokeWidth={2.8} aria-hidden /> : number}
    </span>
    <div className="min-w-0 flex-1">
      <p className="font-round text-[16px] font-semibold">{title}</p>
      <p className="truncate text-muted">{text}</p>
    </div>
    {children}
  </li>
);
