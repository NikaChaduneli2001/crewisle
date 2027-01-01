import { Gauge, MessagesSquare, PanelRight, PanelRightClose, Users, Waypoints } from "lucide-react";
import { useRef, useState, type ReactNode } from "react";
import { Button, Segments, TOGGLE } from "../../components/Controls";
import { Sky } from "../../components/Island";
import { Notice } from "../../components/Notice";
import { Back, Top } from "../../components/Page";
import { useAction } from "../../hooks/useAction";
import { useLive } from "../../hooks/useLive";
import { useStored } from "../../hooks/useStored";
import { useWide } from "../../hooks/useWide";
import { listAccounts, listApprovals, restartAgent } from "../../services/backend";
import { diffOf, openFile, showChanges } from "../../store/editor";
import { useNavigation } from "../../store/navigation";
import type { Agent, Change, Since } from "../../types";
import { NextLimit } from "../accounts/Limits";
import { RequestIsland } from "../approvals/Request";
import { ChangesPane } from "../code/ChangesPane";
import { Counts } from "../code/Counts";
import { LayoutChoice } from "../code/LayoutChoice";
import { SINCE, useChanges } from "../code/useChanges";
import { Workspace, type Tab } from "../code/Workspace";
import { FilesPane } from "../results/FilesPane";
import { MadePanel } from "../results/MadePanel";
import { useMade } from "../results/useMade";
import { ChangedFiles, MemberCard, PairCard } from "../team/Beside";
import { Chat } from "../team/Chat";
import { nameOf } from "../team/members";
import { QuestionIsland } from "../team/Question";
import { Rail } from "../team/Rail";
import { asksInTerminal, openQuestions, type Show } from "../team/talk";
import { TeamMap } from "../team/TeamMap";
import { useTeam } from "../team/useTeam";
import { Waiting } from "../team/Waiting";
import { AgentHeader } from "./AgentHeader";
import { Conversation, focusTerminal } from "./Conversation";
import { runsOn } from "./models";
import { NewConversation } from "./NewConversation";
import { TaskComposer } from "./TaskComposer";

interface Props {
  agent: Agent;
  /** Those that it brought in for its task. */
  helpers: Agent[];
  /** Which of them all was opened. */
  openedId: string;
  /** A file that it was opened for. */
  file?: string;
  /** Opens another one of them. */
  onOpen: (id: string) => void;
  onClose: () => void;
}

/** An agent at work, or with others the whole team. */
export function AgentView({ agent, helpers, openedId, file, onOpen, onClose }: Props) {
  const { run, error, busy } = useAction();
  const isWide = useWide();
  const [filesBeside, setFilesBeside] = useStored("crewisle.filesBeside", ["shown", "hidden"]);
  // Where there is no room for it beside the conversation, it comes first.
  const [tab, setTab] = useState<Tab>(file && !(isWide && filesBeside === "shown") ? "files" : "conversation");
  const [chosen, setChosen] = useState(file);
  const isCovered = useNavigation(({ editor }) => !!editor);
  const openEditor = useNavigation((navigation) => navigation.openEditor);
  const [edited, setEdited] = useState<string>();
  const changes = useChanges(agent.id, "task");
  // What was there before the first task is not the agent's doing.
  const done = changes.lacksStart ? undefined : changes.known;
  const hasOwnFolder = agent.ownFolder !== null;
  const madeState = useMade(hasOwnFolder ? agent.id : undefined);
  const made = hasOwnFolder ? madeState.made : undefined;
  // Each file is open in one place at a time.
  const isBesideTalk = (!hasOwnFolder || tab === "conversation") && !isCovered;

  const team: [Agent, ...Agent[]] = [agent, ...helpers];
  const isTeam = helpers.length > 0;
  const opened = team.find((it) => it.id === openedId) ?? agent;
  const { messages, files, error: teamError } = useTeam(agent.id);
  const questions = openQuestions(messages);
  const approvals = (useLive(listApprovals, "approvals:changed").data ?? []).filter((it) =>
    team.some((member) => member.id === it.agentId),
  );
  const atTerminal = team.filter((it) => asksInTerminal(it, questions));

  const [view, setView] = useStored("crewisle.teamView", ["chat", "map"]);
  const [show, setShow] = useState<Show>("all");
  const [pair, setPair] = useState<[string, string]>();
  // Without room beside the talk, a terminal lies over it.
  const [isOver, setOver] = useState(false);
  const [beside, setBeside] = useStored("crewisle.changesBeside", ["shown", "hidden"]);
  const [isBeside, setIsBeside] = hasOwnFolder ? [filesBeside, setFilesBeside] : [beside, setBeside];
  const [layout, setLayout] = useStored("crewisle.besideLayout", ["unified", "split"]);

  const accounts = useLive(listAccounts, "accounts:changed").data;
  const limitsOf = (id: string) => accounts?.find((account) => account.id === id)?.limits ?? [];

  const field = useRef<HTMLTextAreaElement>(null);
  const [to, setTo] = useState(agent.id);
  const select = (id: string) => {
    setPair(undefined);
    setOver(true);
    onOpen(id);
  };

  const conversation = (of: Agent) => (
    <Conversation key={of.id} agent={of} run={run} takesFocus={!isTeam} onWaiting={() => field.current?.focus()} />
  );
  const openMade = (path?: string) => {
    if (path) setChosen(path);
    setTab("files");
  };
  /** Shows in the editor what changed, and of one file what that is. */
  const openChanges = (path?: string, since: Since = changes.since) => {
    const change = changes.known?.files.find((it) => it.path === path);
    showChanges(agent.id, since);
    if (change) openFile(agent.id, diffOf(change, since));
    openEditor(agent.id);
  };

  const member = (onClose?: () => void) =>
    pair ? (
      <PairCard pair={pair} team={team} messages={messages} onClose={onClose} />
    ) : (
      <MemberCard agent={opened} run={run} onClose={onClose} onGone={() => onOpen(agent.id)}>
        {conversation(opened)}
      </MemberCard>
    );

  let main: ReactNode = conversation(agent);
  let aside: { width: string; content: ReactNode } | undefined;
  if (isTeam) {
    const changedFiles = made
      ? made.files.map(({ path }): Change => ({ path, oldPath: null, kind: "added", added: null, removed: null }))
      : (changes.known?.files ?? []);
    aside = isWide
      ? {
          width: "clamp(440px, 34%, 680px)",
          content: (
            <div className="flex min-h-0 flex-1 flex-col gap-3.5">
              {member()}
              <ChangedFiles
                title={hasOwnFolder ? "Files" : "Changes"}
                team={team}
                changed={changedFiles}
                count={(made ?? changes.known)?.count ?? 0}
                files={files}
                onOpen={hasOwnFolder ? openMade : openChanges}
              />
            </div>
          ),
        }
      : undefined;
    main =
      isOver && !isWide ? (
        member(() => setOver(false))
      ) : (
        <section
          aria-label={view === "chat" ? "Chat" : "Map"}
          className="flex min-h-0 flex-1 flex-col overflow-hidden rounded-2xl bg-[#090c13] ring-1 ring-white/8 ring-inset"
        >
          {view === "chat" ? (
            <Chat messages={messages.filter((it) => !questions.includes(it))} team={team} show={show} />
          ) : (
            <TeamMap
              team={team}
              messages={messages}
              changed={changedFiles}
              files={files}
              selected={pair || !isWide ? undefined : opened.id}
              onSelect={select}
              pair={pair}
              onPair={(next) => {
                setPair(next);
                setOver(true);
              }}
            />
          )}
          <Waiting
            team={team}
            approvals={approvals}
            questions={questions}
            atTerminal={atTerminal}
            onOpen={select}
            onWrite={(id) => {
              setTo(id);
              field.current?.focus();
            }}
            run={run}
          />
        </section>
      );
  } else if (hasOwnFolder && isWide && filesBeside === "shown") {
    aside = {
      width: "minmax(0, 1fr)",
      content: (
        <section
          aria-label="Files beside"
          className="flex min-h-0 flex-1 overflow-hidden rounded-2xl bg-[#090c13] ring-1 ring-white/8 ring-inset"
        >
          {isBesideTalk && (
            <MadePanel
              agentId={agent.id}
              state={madeState}
              chosen={chosen}
              onChoose={setChosen}
              onAll={openMade}
              onEdit={(path) => {
                setEdited(path);
                openMade(path);
              }}
            />
          )}
        </section>
      ),
    };
  } else if (!hasOwnFolder && isWide && beside === "shown" && changes.isRepository) {
    aside = {
      width: "minmax(0, 1fr)",
      content: (
        <section
          aria-label="Changes beside"
          className="flex min-h-0 flex-1 flex-col overflow-hidden rounded-2xl bg-[#090c13] ring-1 ring-white/8 ring-inset"
        >
          <header className="flex h-12 shrink-0 items-center gap-2.5 border-b border-line pr-2.5 pl-4">
            <h2 className="font-semibold">Changes</h2>
            <p className="flex-1 text-faint">{SINCE[changes.since]}</p>
            <LayoutChoice value={layout} onChange={setLayout} />
            <button
              type="button"
              onClick={() => setBeside("hidden")}
              className="flex h-8 items-center gap-1.5 rounded-full px-2.5 text-muted hover:bg-white/8 hover:text-ink"
            >
              <PanelRightClose size={14} aria-hidden /> Hide
            </button>
          </header>
          <div className="flex min-h-0 flex-1">
            {/* Shown once at a time, so that each file is open in one editor. */}
            {isBesideTalk && (
              <ChangesPane
                agentId={agent.id}
                changes={changes}
                layout={layout}
                chosen={chosen}
                onChoose={setChosen}
                onWholeFile={(path) => {
                  openFile(agent.id, { path });
                  openEditor(agent.id);
                }}
                onUncommitted={() => openChanges(undefined, "commit")}
              />
            )}
          </div>
        </section>
      ),
    };
  }

  // What can be answered below stays in sight anyway.
  const [asking] = isTeam
    ? [
        ...atTerminal.map((it) => ({ id: it.id, name: nameOf(it), text: it.question ?? "" })),
        ...questions.map((it) => ({ id: undefined, name: it.senderName ?? "Crewisle", text: it.text })),
        ...approvals.map((it) => ({ id: undefined, name: nameOf(team.find(({ id }) => id === it.agentId)!), text: it.title })),
      ]
    : atTerminal.map((it) => ({ id: it.id, name: it.name, text: it.question ?? "" }));
  const waiting = asking && {
    ...asking,
    answer: () => {
      if (isTeam && asking.id) select(asking.id);
      else if (isTeam) setOver(false);
      if (asking.id) focusTerminal();
    },
  };

  const request = isTeam ? undefined : approvals[0];
  const question = isTeam ? undefined : questions[0];
  const changed = team.find((it) => it.choiceWaits);
  return (
    <div className="relative flex h-full flex-col">
      <Top>
        <Back to="Agents" onClick={onClose} />
      </Top>
      <div className="mx-auto flex min-h-0 w-full max-w-[1240px] flex-1 flex-col px-8 pt-2 wide:max-w-[2400px] wide:px-9">
        <AgentHeader
          agent={agent}
          helpers={helpers}
          limits={limitsOf(agent.accountId)}
          run={run}
          busy={busy}
          onClose={onClose}
        />
        {(error ?? teamError) && <Notice>{error ?? teamError}</Notice>}
        {changed && (
          <div className="mb-4 flex items-center justify-between gap-6 rounded-2xl bg-white/6 px-4 py-2.5">
            <p>
              {runsOn(changed)
                ? `${isTeam ? nameOf(changed) : "It"} runs on ${runsOn(changed)} now.`
                : `${isTeam ? nameOf(changed) : "It"} is already running.`}{" "}
              What you chose counts from its next start.
              <span className="block text-muted">
                Restarting continues the same conversation.
                {changed.status === "running" && " It is working now, and restarting would interrupt that."}
              </span>
            </p>
            <Button disabled={busy} onClick={() => run(() => restartAgent(changed.id))}>
              Restart now
            </Button>
          </div>
        )}
        {agent.retrying && (
          <p className="mb-4 rounded-2xl bg-waiting/10 px-4 py-2.5">
            {agent.activity}
            <span className="block text-muted">
              It goes on in the same conversation. Type in the terminal to take over instead.
            </span>
          </p>
        )}
        <Workspace
          agent={agent}
          tab={tab}
          onTab={setTab}
          own={
            hasOwnFolder
              ? {
                  count: made?.count ?? 0,
                  onSettled: madeState.reload,
                  content: (
                    <FilesPane
                      agentId={agent.id}
                      state={madeState}
                      chosen={chosen}
                      onChoose={setChosen}
                      edited={edited}
                      onEdit={setEdited}
                    />
                  ),
                }
              : undefined
          }
          chosen={chosen}
          waiting={waiting}
          talk={isTeam ? <><Users size={14} aria-hidden /> Team</> : "Conversation"}
          choices={
            isTeam && (
              <Segments
                label="Show the team as"
                value={view}
                onChange={(next) => {
                  setView(next);
                  setPair(undefined);
                  setOver(false);
                }}
                options={[
                  { value: "chat", label: <><MessagesSquare size={14} aria-hidden /> Chat</> },
                  { value: "map", label: <><Waypoints size={14} aria-hidden /> Map</> },
                ]}
              />
            )
          }
          extras={
            <>
              {isTeam && (
                <p
                  title={`${team.filter((it) => it.connected).length} of them are running`}
                  className="flex h-8 items-center gap-2 rounded-full bg-white/6 px-3.5 font-medium text-muted"
                >
                  <Gauge size={14} aria-hidden />
                  <span>
                    {team.length} agents
                    <NextLimit accounts={[...new Set(team.map((it) => it.accountId))].map(limitsOf)} />
                  </span>
                </p>
              )}
              <NewConversation agent={agent} helpers={helpers} run={run} busy={busy} />
              {!isTeam && isWide && (hasOwnFolder || changes.isRepository) && (
                <button
                  type="button"
                  aria-pressed={isBeside === "shown"}
                  onClick={() => setIsBeside(isBeside === "shown" ? "hidden" : "shown")}
                  className={TOGGLE}
                >
                  <PanelRight size={14} aria-hidden /> {hasOwnFolder ? "Files" : "Changes"} beside
                </button>
              )}
            </>
          }
          rail={
            isTeam && view === "chat" ? (
              <Rail
                team={team}
                selected={isWide || isOver ? opened.id : undefined}
                onSelect={select}
                show={show}
                onShow={(next) => {
                  setShow(next);
                  setOver(false);
                }}
              />
            ) : undefined
          }
          aside={aside}
          footer={
            <>
              <Sky warm={team.some((it) => it.waitingSince)} />
              {/* The island has room of its own for one line, and grows over the terminal while a task is
                  written, so that the terminal does not change its size each time. A request does get the
                  room it needs. */}
              <div className={`relative mx-auto w-full max-w-[920px] pt-5 pb-7 ${aside ? "px-4" : ""} ${request || question ? "" : "h-28"}`}>
                {request ? (
                  <RequestIsland key={request.id} approval={request} more={approvals.length - 1} />
                ) : question ? (
                  <QuestionIsland key={question.id} question={question} more={questions.length - 1} />
                ) : (
                  <div className={`absolute bottom-7 ${aside ? "inset-x-4" : "inset-x-0"}`}>
                    <TaskComposer team={team} to={to} onTo={setTo} field={field} run={run} busy={busy}>
                      {!isTeam && !aside && !!made?.count && tab === "conversation" && (
                        <button
                          type="button"
                          title="Show what it made"
                          onClick={() => setTab("files")}
                          className="flex h-[30px] shrink-0 items-center rounded-full bg-white/7 px-3 whitespace-nowrap hover:bg-white/12"
                        >
                          {made.count === 1 ? "1 file" : `${made.count} files`}
                        </button>
                      )}
                      {!isTeam && !aside && !hasOwnFolder && !!done?.count && (
                        <button
                          type="button"
                          title="Show what changed"
                          onClick={() => openChanges()}
                          className="flex h-[30px] shrink-0 items-center gap-2 rounded-full bg-white/7 px-3 whitespace-nowrap hover:bg-white/12"
                        >
                          {done.count === 1 ? "1 file" : `${done.count} files`}
                          <Counts added={done.added} removed={done.removed} />
                        </button>
                      )}
                    </TaskComposer>
                  </div>
                )}
              </div>
            </>
          }
        >
          {main}
        </Workspace>
      </div>
    </div>
  );
}
