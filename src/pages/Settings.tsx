import { open as chooseFile } from "@tauri-apps/plugin-dialog";
import { useState, type ReactNode } from "react";
import { Button, Check, Choice, Row, Rows } from "../components/Controls";
import { Notice } from "../components/Notice";
import { Page, SideList } from "../components/Page";
import { useLive } from "../hooks/useLive";
import { useAction } from "../hooks/useAction";
import { PROVIDERS } from "../components/ProviderMark";
import { EffortChoice, ModelChoice } from "../features/agents/ModelChoice";
import { EFFORT_HINTS, useModels } from "../features/agents/models";
import {
  getEnvironment,
  getNoticeAccess,
  getSettings,
  listAccounts,
  openNoticeSettings,
  updateSettings,
} from "../services/backend";
import type { NoticeAccess, Provider, Settings, Tool } from "../types";

const LEARNED = [
  ["learnAboutYou", "What you prefer", "Kept at once only if you said it in so many words. Anything else waits for you under Memory."],
  ["learnAboutProjects", "What they find out about a project", "Architecture, decisions and known issues. Never shown to agents of another project."],
  ["learnFromWork", "What each agent did", "Its instructions, how they ended and which files changed."],
] as const;

const NOTICES = [
  ["notifyNeedsYou", "An agent needs you", "It asks for approval or has a question. While the island is there, the island shows it instead. After 5 minutes without an answer you are reminded once, with a sound."],
  ["notifyDone", "An agent is done", undefined],
  ["notifyFailed", "An agent has stopped with an error", undefined],
] as const;

const NOTICE_ACCESS: Partial<Record<NoticeAccess, string>> = {
  denied: "macOS does not let Crewisle show notifications.",
  not_asked: "macOS asks for your permission when you start an agent.",
  unavailable: "Notifications need the built app, Crewisle.app. The version that runs from the terminal can't show any.",
};

/** Which settings are about whose agents and tool. */
const KEYS = {
  claude: { model: "defaultModel", effort: "defaultEffort", helper: "helperModel", path: "claudePath", program: "claude" },
  codex: { model: "defaultCodexModel", effort: "defaultCodexEffort", helper: "helperCodexModel", path: "codexPath", program: "codex" },
} as const;

const PARTS = ["General", "Notifications", "Memory", "Tools", "About"] as const;
type Part = (typeof PARTS)[number];

const BUDGETS: [string, string][] = [["10", "10% of a limit"], ["15", "15% of a limit"], ["30", "30% of a limit"], ["", "Any amount"]];
const KEPT: [string, string][] = [["30", "30 days"], ["90", "90 days"], ["365", "A year"], ["", "Forever"]];

export function SettingsPage() {
  const settings = useLive(getSettings, "settings:changed");
  const access = useLive(getNoticeAccess, "settings:changed").data;
  const environment = useLive(getEnvironment, "settings:changed");
  const [part, setPart] = useState<Part>("General");
  const action = useAction();
  const save = (patch: Partial<Settings>) => action.run(() => updateSettings(patch));

  const accounts = useLive(listAccounts, "accounts:changed").data ?? [];
  const isUsed = (provider: Provider) => accounts.some((account) => account.provider === provider);
  const used: Provider[] = isUsed("codex") ? (isUsed("claude") ? ["claude", "codex"] : ["codex"]) : ["claude"];

  const chooseTool = async (provider: Provider) => {
    const { program, path } = KEYS[provider];
    const chosen = await chooseFile({ title: `Choose the ${program} executable`, multiple: false, directory: false });
    if (chosen) await save({ [path]: chosen });
  };

  const current = settings.data;
  const system = environment.data;
  const isMissing = !!system && (!!system.git.problem || used.some((provider) => system[provider].problem));

  const general = current && (
    <>
      <Row label="When Crewisle opens">
        <Choice
          label="When Crewisle opens"
          value={current.startPage}
          options={[["agents", "Show the agents"], ["last_opened", "Show the last page"]]}
          onChange={(startPage) => save({ startPage })}
        />
      </Row>
      <Row
        label="Island at the top of the screen"
        hint="Shows your agents and their requests over every app, and celebrates when one is done until you point at it. With several displays it is on the one with the notch, or else on the main one."
      >
        <Choice
          label="Island at the top of the screen"
          value={current.island}
          options={[["always", "Always"], ["minimized", "When Crewisle is minimized"], ["never", "Never"]]}
          onChange={(island) => save({ island })}
        />
      </Row>
      <Row
        label="When an agent wants to act"
        hint="Destructive means deleting folders, discarding uncommitted work, force pushing and the like. What is built again, such as node_modules, does not count. Applies when an agent starts."
      >
        <Choice
          label="When an agent wants to act"
          value={current.permissions}
          options={[
            ["destructive", "Ask only if it is destructive"],
            ["ask", "Ask every time"],
            ["account", "Follow the account's own setting"],
          ]}
          onChange={(permissions) => save({ permissions })}
        />
      </Row>
      <Row
        label="Agents bring in others"
        hint="Whom a task needs follows from what you ask for: a designer for how pages look, a reviewer, a security audit, someone to test or to look after a pipeline. Never for a small change unless you ask for it, and at most 15 for one task. Each uses up your limits about as much as a task of its own."
      >
        <Check label="Agents bring in others" checked={current.helpers} onChange={(helpers) => save({ helpers })} />
      </Row>
      {current.helpers && (
        <>
          {used.map((provider) => (
            <HelperModel
              key={provider}
              provider={provider}
              label={used.length > 1 ? `Model of ${PROVIDERS[provider].name} agents they bring in` : "Model of those they bring in"}
              settings={current}
              save={save}
            />
          ))}
          {used.includes("claude") && <DemandingHelperModel settings={current} save={save} />}
          <Row
            label="A task may use"
            hint="Of an account's current limit, counted from what you last said. After that you are asked before anyone else is brought in. Other agents on the same account count along."
          >
            <Choice
              label="A task may use"
              value={String(current.teamBudget ?? "")}
              options={BUDGETS}
              onChange={(percent) => save({ teamBudget: percent ? Number(percent) : null })}
            />
          </Row>
        </>
      )}
      {used.map((provider) => (
        <NewAgents
          key={provider}
          provider={provider}
          called={used.length > 1 ? `new ${PROVIDERS[provider].name} agents` : "new agents"}
          settings={current}
          save={save}
        />
      ))}
      <Row
        label="Agents work in"
        hint="The default for new agents. In the project folder you see changes at once. Worktrees keep agents that run side by side apart."
      >
        <Choice
          label="Agents work in"
          value={current.defaultExecutionMode}
          options={[["shared", "The project folder"], ["worktree", "A separate worktree"]]}
          onChange={(defaultExecutionMode) => save({ defaultExecutionMode })}
        />
      </Row>
      <Row label="Keep the activity feed for" hint="Approval history and memory stay in any case.">
        <Choice
          label="Keep the activity feed for"
          value={String(current.keepActivityDays ?? "")}
          options={KEPT}
          onChange={(days) => save({ keepActivityDays: days ? Number(days) : null })}
        />
      </Row>
    </>
  );
  const notifications =
    current &&
    NOTICES.map(([key, label, hint]) => (
      <Row key={key} label={label} hint={hint}>
        <Check label={label} checked={current[key]} onChange={(on) => save({ [key]: on })} />
      </Row>
    ));
  const memory = current && (
    <>
      <Row
        label="Agents add to the memory"
        hint="They note what will help later, for all your accounts. When this is off they can still read what is remembered."
      >
        <Check label="Agents add to the memory" checked={current.learn} onChange={(learn) => save({ learn })} />
      </Row>
      {LEARNED.map(([key, label, hint]) => (
        <Row key={key} label={label} hint={hint}>
          <Check
            label={label}
            disabled={!current.learn}
            checked={current.learn && current[key]}
            onChange={(on) => save({ [key]: on })}
          />
        </Row>
      ))}
    </>
  );
  const tools = (
    <>
      {(["claude", "codex"] as const).map((provider) => (
        <Row
          key={provider}
          label={PROVIDERS[provider].tool}
          hint={<ToolState tool={system?.[provider]} isNeeded={used.includes(provider)} />}
        >
          {current?.[KEYS[provider].path] && (
            <Button onClick={() => save({ [KEYS[provider].path]: null })}>Detect automatically</Button>
          )}
          <Button onClick={() => chooseTool(provider)}>Choose…</Button>
        </Row>
      ))}
      <Row label="Git" hint={<ToolState tool={system?.git} isNeeded />} />
    </>
  );
  const about = system && (
    <>
      <Row label="Version">
        <span className="text-muted">{system.appVersion}</span>
      </Row>
      <Row label="Data folder">
        <span className="truncate text-muted select-text">{system.dataDir}</span>
      </Row>
    </>
  );
  const rows: Record<Part, ReactNode> = {
    General: general,
    Notifications: notifications,
    Memory: memory,
    Tools: tools,
    About: about,
  };

  return (
    <Page
      title="Settings"
      error={settings.error ?? environment.error}
      aside={
        <SideList
          label="Settings"
          chosen={part}
          onChoose={(id) => setPart(id as Part)}
          items={PARTS.map((id) => ({
            id,
            name: id,
            note: id === "Tools" && isMissing && (
              <span role="img" aria-label="Something is missing" className="size-[7px] rounded-full bg-waiting" />
            ),
          }))}
        />
      }
    >
      {action.error && <Notice>Not saved. {action.error}</Notice>}
      <h2 className="mb-4 px-1.5 font-round text-[24px] font-semibold tracking-tight">{part}</h2>
      {part === "Notifications" && access && NOTICE_ACCESS[access] && (
        <div className="mb-4 flex items-center justify-between gap-6 px-1.5 text-muted">
          <p>{NOTICE_ACCESS[access]}</p>
          {access === "denied" && <Button onClick={() => action.run(openNoticeSettings)}>Open System Settings</Button>}
        </div>
      )}
      {rows[part] && <Rows>{rows[part]}</Rows>}
    </Page>
  );
}

interface HelperModelProps {
  provider: Provider;
  label: string;
  settings: Settings;
  save: (patch: Partial<Settings>) => void;
}

function HelperModel({ provider, label, settings, save }: HelperModelProps) {
  const models = useModels(provider);
  const key = KEYS[provider].helper;
  const model = settings[key];
  return (
    <Row label={label} hint={models.hint(model) ?? "The lead stays on its own model, and puts together what they did."}>
      <ModelChoice label={label} models={models} value={model} none="Same as the lead" onChange={(chosen) => save({ [key]: chosen })} />
    </Row>
  );
}

/** Only for Claude: with a cheaper model for the others, this is the part where it shows most. */
function DemandingHelperModel({ settings, save }: Pick<HelperModelProps, "settings" | "save">) {
  const models = useModels("claude");
  const model = settings.demandingHelperModel;
  return (
    <Row label="Model for design and security" hint={models.hint(model) ?? "What the lead runs on, since this work depends on the model more than most does."}>
      <ModelChoice
        label="Model for design and security"
        models={models}
        value={model}
        none="Same as the lead"
        onChange={(demandingHelperModel) => save({ demandingHelperModel })}
      />
    </Row>
  );
}

interface NewAgentsProps {
  provider: Provider;
  called: string;
  settings: Settings;
  save: (patch: Partial<Settings>) => void;
}

/** What the agents of one provider start with. */
function NewAgents({ provider, called, settings, save }: NewAgentsProps) {
  const models = useModels(provider);
  const keys = KEYS[provider];
  const [model, effort] = [settings[keys.model], settings[keys.effort]];
  return (
    <>
      <Row label={`Model of ${called}`} hint={models.hint(model)}>
        <ModelChoice
          label={`Model of ${called}`}
          models={models}
          value={model}
          onChange={(chosen) => save({ [keys.model]: chosen })}
        />
      </Row>
      <Row
        label={`Effort of ${called}`}
        hint={effort ? EFFORT_HINTS[effort] : "How hard they think. More uses up the limits faster."}
      >
        <EffortChoice
          label={`Effort of ${called}`}
          models={models}
          model={model}
          value={effort}
          onChange={(chosen) => save({ [keys.effort]: chosen })}
        />
      </Row>
    </>
  );
}

function ToolState({ tool, isNeeded }: { tool?: Tool; isNeeded: boolean }) {
  if (!tool) return "Checking…";
  // Someone may well use only one of the two.
  if (!tool.path && !isNeeded) return "Not installed. Only needed for its own accounts.";
  return (
    <>
      {tool.problem ? <span className="text-failed">{tool.problem}</span> : <span className="text-muted">{tool.version}</span>}
      {tool.path && <span className="block truncate select-text">{tool.path}</span>}
    </>
  );
}
