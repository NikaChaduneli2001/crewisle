import { ArrowUp, Check, LoaderCircle, Minus, Plus, Sparkles } from "lucide-react";
import { useEffect, useState, type ReactNode } from "react";
import { useAction } from "../../hooks/useAction";
import { useStored } from "../../hooks/useStored";
import { commitChanges, pushCommits, stageFiles, undoCommit, writeCommitMessage } from "../../services/backend";
import { useDraft } from "../../store/drafts";
import { useUnsaved } from "../../store/edits";
import { activeTab, diffOf, keyOf, openFile, showChanges, useLayout } from "../../store/editor";
import type { Agent, Change, Committed, Item, Since } from "../../types";
import { isWorking } from "../agents/AgentStatus";
import { NOTHING } from "../code/ChangesPane";
import { Counts } from "../code/Counts";
import { folderOf, nameOf } from "../code/tree";
import { useChanges } from "../code/useChanges";
import { FileBadge } from "./FileBadge";
import { Letter, LETTERS } from "./FileTree";
import { Heading, IconButton, Problem, useGrowing } from "./parts";
import { saveAll } from "./saving";
import type { FolderState } from "./useFolder";

interface Props {
  agentId: string;
  folder: FolderState;
  /** Those that work in this folder. */
  agents: Agent[];
}

const plural = (count: number, name: string) => `${count} ${name}${count === 1 ? "" : "s"}`;

const SCOPES: [Since, string][] = [["commit", "Not committed"], ["task", "This task"], ["branch", "Branch"]];

/** What changed: what can be committed, or all since the agent's task or its branch began. */
export function ChangesSide({ agentId, folder, agents }: Props) {
  const { since } = useLayout(agentId);
  const inWorktree = !!agents.find((agent) => agent.id === agentId)?.worktreePath;
  if (!folder.staging.isRepository) {
    return (
      <>
        <Heading title="Changes" />
        <p className="px-4 text-faint">This folder is not in Git, so its changes are not known.</p>
      </>
    );
  }
  return (
    <>
      <Heading title="Changes" />
      <div role="group" aria-label="Which changes" className="flex shrink-0 gap-1 px-3 pb-2">
        {SCOPES.filter(([scope]) => scope !== "branch" || inWorktree).map(([scope, label]) => (
          <button
            key={scope}
            type="button"
            aria-pressed={scope === since}
            onClick={() => showChanges(agentId, scope)}
            className="h-6 rounded-md px-2 text-[12px] whitespace-nowrap text-faint hover:text-ink aria-pressed:bg-white/10 aria-pressed:text-ink"
          >
            {label}
          </button>
        ))}
      </div>
      {since === "commit" ? (
        <Uncommitted agentId={agentId} folder={folder} agents={agents} />
      ) : (
        <AllSince key={since} agentId={agentId} since={since} look={folder.look} />
      )}
    </>
  );
}

/** All that changed since then, also what is committed already. */
function AllSince({ agentId, since, look }: { agentId: string; since: Since; look: unknown }) {
  const { known, error, lacksStart, reload } = useChanges(agentId, since);
  // What the person saves is no activity of an agent, but there is a new look at the folder.
  useEffect(() => void reload(), [look, reload]);
  if (!known) return <Problem>{error}</Problem>;
  const { title, hint } = NOTHING[known.leftOut ?? known.since];
  return (
    <>
      <Problem>{error}</Problem>
      {lacksStart && <Remark>It is not known how this folder was when the task began. This is what is not committed.</Remark>}
      <div className="min-h-0 flex-1 overflow-y-auto px-1.5 pb-3">
        {known.count === 0 ? (
          <div className="space-y-1 px-2.5">
            <p>{title}</p>
            <p className="text-faint">{hint}</p>
          </div>
        ) : (
          <section aria-label="Changed files">
            <p className="flex h-7 items-center gap-2 px-2.5 text-[12px] text-muted">
              {plural(known.count, "file")} <Counts added={known.added} removed={known.removed} />
            </p>
            {known.files.map((file) => (
              <Row key={file.path} agentId={agentId} item={file} since={known.since}>
                <Counts added={file.added} removed={file.removed} />
              </Row>
            ))}
            {known.count > known.files.length && <p className="px-2.5 py-1 text-faint">and {known.count - known.files.length} more</p>}
          </section>
        )}
      </div>
    </>
  );
}

/** What is not committed. One press commits it, with a message that is written for it if there is none. */
function Uncommitted({ agentId, folder, agents }: Props) {
  const { staging, reload } = folder;
  const { staged, unstaged, ahead, behind, hasRemote, upstream, branch } = staging;
  const { run, error, busy } = useAction();
  const [message, setMessage] = useDraft(`commit ${agentId}`);
  const [push, setPush] = useStored("crewisle.commitPushes", ["no", "yes"]);
  /** What is being done, as some of it takes a while. */
  const [step, setStep] = useState<string>();
  const [done, setDone] = useState<Committed & { isPushed: boolean }>();
  const field = useGrowing(message);
  const unsaved = useUnsaved(agentId);
  const working = agents.filter((agent) => isWorking(agent.status));
  const count = new Set([...staged, ...unstaged].map((item) => item.path)).size;
  const isEmpty = count === 0;
  const isAuto = !message.trim();
  const andPush = push === "yes" && hasRemote;
  const canPush = hasRemote && branch !== null && (ahead > 0 || upstream === null);

  const act = (name: string, action: () => Promise<unknown>) =>
    run(async () => {
      setStep(name);
      try {
        await action();
        await reload();
      } catch (cause) {
        void reload();
        throw cause;
      } finally {
        setStep(undefined);
      }
    });
  const write = () => act("Writing the message", async () => setMessage(await writeCommitMessage(agentId)));
  const commit = () =>
    act("Committing", async () => {
      let text = message.trim();
      if (!text) {
        setStep("Writing the message");
        text = await writeCommitMessage(agentId);
        setMessage(text); // It is still there if the commit is refused.
      }
      setStep(andPush ? "Committing and pushing" : "Committing");
      const made = await commitChanges(agentId, text, andPush);
      setMessage("");
      setDone({ ...made, isPushed: andPush && made.notPushed === null });
    });
  const pushAll = () =>
    act("Pushing", async () => {
      await pushCommits(agentId);
      setDone((done) => done && { ...done, isPushed: true, notPushed: null });
    });
  const undo = (id: string) =>
    act("Undoing", async () => {
      setMessage(await undoCommit(agentId, id));
      setDone(undefined);
    });
  const save = () =>
    run(async () => {
      const left = await saveAll(agentId, unsaved);
      await reload();
      if (left.length > 0) throw new Error(`Someone else changed ${left.join(", ")} meanwhile. Open ${left.length === 1 ? "it" : "them"} to choose.`);
    });

  return (
    <>
      <form
        aria-label="Commit"
        className="shrink-0 space-y-2 px-3 pb-2.5"
        onSubmit={(event) => {
          event.preventDefault();
          if (!busy && !isEmpty) void commit();
        }}
      >
        <div className="relative">
          <textarea
            ref={field}
            aria-label="Message"
            value={message}
            placeholder={`What changed${branch ? ` on ${branch}` : ""}. Left empty, it is written for you`}
            onChange={(event) => setMessage(event.target.value)}
            onKeyDown={(event) => {
              if (event.key === "Enter" && event.metaKey) event.currentTarget.form?.requestSubmit();
            }}
            className="block max-h-48 min-h-[52px] w-full resize-none rounded-lg bg-white/7 py-1.5 pr-8 pl-2.5 select-text placeholder:text-faint"
          />
          <span className="absolute top-1 right-1">
            <IconButton icon={Sparkles} label="Write the message" disabled={busy || isEmpty} onClick={() => void write()} />
          </span>
        </div>
        {isEmpty && canPush && !step ? (
          <MainButton onClick={() => void pushAll()} disabled={busy}>
            <ArrowUp size={14} aria-hidden />
            {ahead > 0 ? `Push ${plural(ahead, "commit")}` : "Publish this branch"}
          </MainButton>
        ) : (
          <MainButton submit disabled={busy || isEmpty}>
            {step ? (
              <LoaderCircle size={14} aria-hidden className="animate-spin" />
            ) : isAuto ? (
              <Sparkles size={14} aria-hidden />
            ) : (
              <Check size={14} aria-hidden />
            )}
            {step ?? `${isAuto ? "Auto commit" : "Commit"}${andPush ? " and push" : ""}`}
          </MainButton>
        )}
        {hasRemote && (
          <label className="flex items-center gap-2 text-[12px] text-muted">
            <input type="checkbox" checked={push === "yes"} onChange={(event) => setPush(event.target.checked ? "yes" : "no")} className="accent-accent" />
            Push after each commit
          </label>
        )}
      </form>
      <Problem>{error ?? folder.error}</Problem>
      {done && (
        <div role="status" className="mx-3 mb-2 shrink-0 rounded-lg bg-added/10 px-2.5 py-2">
          <p className="break-words">
            <span className="text-added">{done.isPushed ? "Committed and pushed" : "Committed"}</span> {plural(done.files, "file")}: {done.subject}
          </p>
          {done.notPushed && <p className="mt-1 break-words text-waiting">It was not pushed. {done.notPushed}</p>}
          {!done.isPushed && (
            <p className="mt-1.5 flex gap-1.5">
              <SmallButton disabled={busy} onClick={() => void undo(done.id)}>
                Undo
              </SmallButton>
              {hasRemote && (
                <SmallButton disabled={busy} onClick={() => void pushAll()}>
                  Push
                </SmallButton>
              )}
            </p>
          )}
        </div>
      )}
      {!isEmpty && unsaved.length > 0 && (
        <Remark>
          <p className="flex-1">{unsaved.length === 1 ? "1 file is not saved and stays out." : `${unsaved.length} files are not saved and stay out.`}</p>
          <SmallButton disabled={busy} onClick={() => void save()}>
            Save all
          </SmallButton>
        </Remark>
      )}
      {!isEmpty && working.length > 0 && (
        <Remark>
          {working.length === 1 ? `${working[0]!.name} is` : `${working.length} agents are`} working in this folder. What is done so far goes into the commit.
        </Remark>
      )}
      {behind > 0 && <Remark>The remote has {plural(behind, "commit")} that {behind === 1 ? "is" : "are"} not here.</Remark>}
      <div className="min-h-0 flex-1 overflow-y-auto px-1.5 pb-3">
        {isEmpty && <p className="px-2.5 text-faint">Everything is committed.</p>}
        {staged.length > 0 && (
          <List title="Goes into the commit" agentId={agentId} items={staged} isStaged busy={busy} act={act} />
        )}
        {unstaged.length > 0 && (
          <List
            title={staged.length > 0 ? "Stays out" : "All of this goes into the commit"}
            agentId={agentId}
            items={unstaged}
            isStaged={false}
            busy={busy}
            act={act}
          />
        )}
      </div>
    </>
  );
}

const MainButton = ({ submit, children, ...props }: { submit?: boolean; disabled: boolean; onClick?: () => void; children: ReactNode }) => (
  <button
    type={submit ? "submit" : "button"}
    {...props}
    className="flex h-8 w-full items-center justify-center gap-2 rounded-lg bg-deep font-semibold text-white hover:brightness-110 disabled:opacity-50"
  >
    {children}
  </button>
);

const SmallButton = (props: { disabled: boolean; onClick: () => void; children: string }) => (
  <button type="button" {...props} className="h-6 shrink-0 rounded-md bg-white/10 px-2 text-[12px] font-medium hover:bg-white/16 disabled:opacity-50" />
);

const Remark = ({ children }: { children: ReactNode }) => (
  <div className="mx-3 mb-2 flex shrink-0 items-center gap-2 rounded-lg bg-waiting/10 px-2.5 py-1.5 text-[12px] text-waiting">{children}</div>
);

interface ListProps {
  title: string;
  agentId: string;
  items: Item[];
  isStaged: boolean;
  busy: boolean;
  act: (name: string, action: () => Promise<unknown>) => Promise<boolean>;
}

function List({ title, agentId, items, isStaged, busy, act }: ListProps) {
  const Icon = isStaged ? Minus : Plus;
  const move = (paths: string[]) => void act(isStaged ? "Leaving out" : "Putting in", () => stageFiles(agentId, paths, !isStaged));
  // Both names of a renamed one, or half of it would stay.
  const both = ({ path, oldPath }: Item) => (oldPath ? [path, oldPath] : [path]);
  return (
    <section aria-label={title} className="mb-2">
      <h3 className="flex h-7 items-center gap-1.5 pr-1 pl-2.5 text-[12px] font-medium text-muted">
        <span className="min-w-0 flex-1 truncate">{title}</span>
        <IconButton icon={Icon} label={isStaged ? "Leave all out" : "Put all in"} disabled={busy} onClick={() => move(items.flatMap(both))} />
        <span className="rounded-full bg-white/9 px-1.5 text-[11px] tabular-nums">{items.length}</span>
      </h3>
      {items.map((item) => (
        <Row key={item.path} agentId={agentId} item={item} since="commit">
          <span className="opacity-0 group-hover:opacity-100 focus-within:opacity-100">
            <IconButton icon={Icon} label={`${isStaged ? "Leave out" : "Put in"} ${item.path}`} disabled={busy} onClick={() => move(both(item))} />
          </span>
        </Row>
      ))}
    </section>
  );
}

/** One of them, which opens what changed in it. */
function Row({ agentId, item, since, children }: { agentId: string; item: Item | Change; since: Since; children: ReactNode }) {
  const tab = activeTab(useLayout(agentId));
  const { path, oldPath, kind } = item;
  const file = diffOf(item, since);
  return (
    <div className={`group flex h-6 items-center gap-1 rounded-md pr-1 ${tab?.key === keyOf(file) ? "bg-white/10" : "hover:bg-white/5"}`}>
      <button
        type="button"
        title={oldPath ? `${oldPath} → ${path}` : path}
        onClick={() => openFile(agentId, file)}
        onDoubleClick={() => openFile(agentId, file, { keep: true })}
        className="flex h-full min-w-0 flex-1 items-center gap-1.5 pl-2 text-left"
      >
        <FileBadge path={path} />
        <span className={`truncate ${LETTERS[kind].tone} ${kind === "deleted" ? "line-through" : ""}`}>{nameOf(path)}</span>
        <span className="min-w-0 flex-1 truncate text-[12px] text-faint">{folderOf(path)}</span>
      </button>
      {children}
      <Letter kind={kind} />
    </div>
  );
}
