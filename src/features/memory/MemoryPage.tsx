import { confirm, save } from "@tauri-apps/plugin-dialog";
import { useCallback, useState } from "react";
import { Button, FIELD, Menu, Rows } from "../../components/Controls";
import { Notice } from "../../components/Notice";
import { Empty, Page, Section, SideList } from "../../components/Page";
import { useAction } from "../../hooks/useAction";
import { useLive } from "../../hooks/useLive";
import {
  addMemory,
  exportMemory,
  forgetMemory,
  getSettings,
  judgeMemory,
  listAgents,
  listMemory,
  listMemorySessions,
  listProjects,
  previewMemory,
  searchMemory,
  showMemoryFiles,
} from "../../services/backend";
import type { Agent, MemoryEntry } from "../../types";
import { CATEGORIES } from "./categories";
import { EntryForm } from "./EntryForm";
import { EntryRow } from "./EntryRow";

type Layer = keyof typeof CATEGORIES;

/** Whose memory is shown: yours, a project's or an agent's. */
interface Scope {
  layer: Layer;
  name: string;
  projectId?: string;
  agent?: Agent;
  /** It has no project, so what would be known about that is the agent's too. */
  alone?: boolean;
}

const YOU: Scope = { layer: "global", name: "You" };
const key = (scope: Scope) => scope.agent?.id ?? scope.projectId ?? "you";

const belongs = (entry: MemoryEntry, scope: Scope) =>
  (scope.alone && entry.layer === "project" && entry.projectId === scope.projectId) ||
  (entry.layer === scope.layer &&
    (scope.layer !== "project" || entry.projectId === scope.projectId) &&
    (scope.layer !== "agent" || entry.agentId === scope.agent?.id));

const kindsOf = ({ layer, alone }: Scope): Record<string, string> =>
  alone ? { ...CATEGORIES.project, ...CATEGORIES.agent } : CATEGORIES[layer];

export function MemoryPage() {
  const memory = useLive(listMemory, "memory:changed");
  const projects = useLive(listProjects, "projects:changed");
  const agents = useLive(listAgents, "agents:changed");
  const settings = useLive(getSettings, "settings:changed");
  const { run, error, busy } = useAction();
  const [chosen, setChosen] = useState("you");
  const [text, setText] = useState("");

  const scopeOf = (agent: Agent): Scope => ({ layer: "agent", name: agent.name, projectId: agent.projectId, agent });
  const scopes: Scope[] = [
    YOU,
    ...(projects.data ?? []).flatMap((project): Scope[] => [
      { layer: "project", name: project.name, projectId: project.id },
      ...(agents.data ?? []).filter((agent) => agent.projectId === project.id).map(scopeOf),
    ]),
    ...(agents.data ?? [])
      .filter((agent) => agent.ownFolder && !agent.leadId)
      .flatMap((lead) => [
        { ...scopeOf(lead), alone: true },
        ...agents.data!.filter((agent) => agent.leadId === lead.id).map(scopeOf),
      ]),
  ];
  const scope = scopes.find((it) => key(it) === chosen) ?? YOU;

  const forget = async () => {
    const what = {
      global: "Everything agents know about you is deleted for good, along with the guesses you turned down.",
      project:
        "Everything remembered about this project is deleted for good, with the notes and sessions of its agents. The project's files are not touched.",
      agent: "Its notes and the record of its sessions are deleted for good.",
    }[scope.layer];
    const title = scope.layer === "global" ? "Forget everything about you?" : `Forget everything about ${scope.name}?`;
    if (await confirm(what, { title, kind: "warning", okLabel: "Forget" })) {
      await run(() =>
        forgetMemory(scope.agent && !scope.alone ? { agentId: scope.agent.id } : { projectId: scope.projectId }),
      );
    }
  };

  const exportAll = async () => {
    const path = await save({ title: "Export the memory", defaultPath: "Crewisle memory.md" });
    if (path) await run(() => exportMemory(path));
  };

  return (
    <Page
      title="Memory"
      error={memory.error ?? projects.error ?? agents.error}
      action={
        <>
          <input
            type="search"
            aria-label="Search the memory"
            placeholder="Search"
            value={text}
            onChange={(event) => setText(event.target.value)}
            className={`${FIELD} h-8 w-52 appearance-none rounded-full py-0`}
          />
          <Menu
            label="Actions for the memory"
            items={[
              { label: "Export…", onSelect: () => void exportAll() },
              { label: "Show the files", onSelect: () => void run(showMemoryFiles) },
              {
                label: scope.layer === "global" ? "Forget everything about you…" : `Forget ${scope.name}…`,
                destructive: true,
                onSelect: () => void forget(),
              },
            ]}
          />
        </>
      }
      aside={
        text.trim() ? undefined : (
          <SideList
            label="Whose memory"
            chosen={key(scope)}
            onChoose={setChosen}
            items={scopes.map((it) => {
              const count = memory.data?.filter((entry) => entry.status === "active" && belongs(entry, it)).length;
              return {
                id: key(it),
                name: it.name,
                inner: !!it.agent && !it.alone,
                note: !!count && <span className="text-faint tabular-nums">{count}</span>,
              };
            })}
          />
        )
      }
    >
      {error && <Notice>{error}</Notice>}
      {settings.data?.learn === false && (
        <p className="mb-5 text-muted">Agents do not add to the memory now. You can change this in Settings.</p>
      )}
      {text.trim() ? (
        <Results text={text.trim()} busy={busy} run={run} />
      ) : (
        memory.data && (
          <ScopeView
            key={key(scope)}
            scope={scope}
            entries={memory.data.filter((entry) => belongs(entry, scope))}
            busy={busy}
            run={run}
          />
        )
      )}
    </Page>
  );
}

interface Acting {
  busy: boolean;
  run: (action: () => Promise<unknown>) => Promise<boolean>;
}

function Results({ text, ...acting }: { text: string } & Acting) {
  const results = useLive(
    useCallback(() => searchMemory(text), [text]),
    "memory:changed",
  );
  if (!results.data) return results.error ? <Notice>{results.error}</Notice> : null;
  if (results.data.length === 0) return <Empty title="Nothing found">No note or session contains “{text}”.</Empty>;
  return (
    <Rows>
      {results.data.map((entry) => (
        <EntryRow key={entry.id} entry={entry} scoped {...acting} />
      ))}
    </Rows>
  );
}

const EMPTY: Record<Layer, string> = {
  global:
    "When you tell an agent how you like things done, it is kept here for all of them, whichever account they use.",
  project: "Agents note decisions, conventions and known issues here. Only agents of this project are told about them.",
  agent: "What this agent finds out for itself goes here, along with a record of its sessions.",
};

function ScopeView({ scope, entries, ...acting }: { scope: Scope; entries: MemoryEntry[] } & Acting) {
  const { run, busy } = acting;
  const [adding, setAdding] = useState(false);
  const kinds = kindsOf(scope);
  const guesses = entries.filter((entry) => entry.status === "suggested");
  const active = entries.filter((entry) => entry.status === "active");
  const old = entries.filter((entry) => entry.status === "superseded");

  return (
    <div className="min-w-0">
      <div className="mb-4 flex min-h-8 items-center justify-between gap-4">
        <h2 className="truncate px-1.5 font-round text-[24px] font-semibold tracking-tight">{scope.name}</h2>
        {!adding && <Button onClick={() => setAdding(true)}>Add a note</Button>}
      </div>
      {adding && (
        <div className="mb-6">
          <Rows>
            <EntryForm
              kinds={kinds}
              busy={busy}
              onCancel={() => setAdding(false)}
              onSubmit={async (note) => {
                const isAboutPlace = scope.alone && note.category in CATEGORIES.project;
                const place = { projectId: scope.projectId, agentId: isAboutPlace ? undefined : scope.agent?.id };
                if (await run(() => addMemory({ ...note, ...place }))) setAdding(false);
              }}
            />
          </Rows>
        </div>
      )}

      {guesses.length > 0 && (
        <Section title="Is this right about you?">
          <Rows>
            {guesses.map((entry) => (
              <EntryRow key={entry.id} entry={entry} {...acting}>
                <Button primary disabled={busy} onClick={() => run(() => judgeMemory(entry.id, "confirm"))}>
                  Yes, remember it
                </Button>
                <Button disabled={busy} onClick={() => run(() => judgeMemory(entry.id, "dismiss"))}>
                  No
                </Button>
              </EntryRow>
            ))}
          </Rows>
        </Section>
      )}
      {Object.entries(kinds).map(([category, heading]) => {
        const here = active.filter((entry) => entry.category === category);
        return (
          here.length > 0 && (
            <Section key={category} title={heading}>
              <Rows>
                {here.map((entry) => (
                  <EntryRow key={entry.id} entry={entry} {...acting} />
                ))}
              </Rows>
            </Section>
          )
        );
      })}
      {active.length + guesses.length === 0 && !adding && (
        <Empty title="Nothing remembered yet">{EMPTY[scope.layer]}</Empty>
      )}
      {scope.agent && <AgentRecord agent={scope.agent} {...acting} />}
      {old.length > 0 && (
        <details className="mt-9">
          <summary className="mb-2.5 px-1.5 font-round text-[15px] font-semibold text-muted">
            No longer true ({old.length})
          </summary>
          <Rows>
            {old.map((entry) => (
              <EntryRow key={entry.id} entry={entry} {...acting}>
                <Button disabled={busy} onClick={() => run(() => judgeMemory(entry.id, "restore"))}>
                  It is still true
                </Button>
              </EntryRow>
            ))}
          </Rows>
        </details>
      )}
    </div>
  );
}

function AgentRecord({ agent, ...acting }: { agent: Agent } & Acting) {
  const { id, projectId } = agent;
  const sessions = useLive(
    useCallback(() => listMemorySessions(id), [id]),
    "memory:changed",
  );
  const told = useLive(
    useCallback(() => previewMemory(projectId, id), [projectId, id]),
    "memory:changed",
  );
  const problem = sessions.error ?? told.error;
  return (
    <>
      {problem && <Notice>{problem}</Notice>}
      {sessions.data && sessions.data.length > 0 && (
        <Section title="Sessions">
          <Rows>
            {sessions.data.map((entry) => (
              <EntryRow key={entry.id} entry={entry} {...acting} />
            ))}
          </Rows>
        </Section>
      )}
      {told.data && (
        <details className="mt-9">
          <summary className="mb-2.5 px-1.5 font-round text-[15px] font-semibold text-muted">
            What it is told when a conversation starts
          </summary>
          <pre className="rounded-2xl bg-white/5 px-4 py-3 font-sans break-words whitespace-pre-wrap text-muted select-text">
            {told.data}
          </pre>
        </details>
      )}
    </>
  );
}
