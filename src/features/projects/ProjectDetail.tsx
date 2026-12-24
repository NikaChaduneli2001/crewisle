import { confirm } from "@tauri-apps/plugin-dialog";
import { useCallback, useState } from "react";
import { Button, Check, Menu, NameField, Rows } from "../../components/Controls";
import { EventList } from "../../components/EventList";
import { Notice } from "../../components/Notice";
import { Back, Empty, Page, Section } from "../../components/Page";
import { ProviderMark } from "../../components/ProviderMark";
import { useAction } from "../../hooks/useAction";
import { useLive } from "../../hooks/useLive";
import {
  listAccounts,
  listActivity,
  listAgents,
  removeProject,
  renameProject,
  setProjectAccounts,
} from "../../services/backend";
import { useNavigation } from "../../store/navigation";
import type { Project } from "../../types";
import { LimitText } from "../accounts/Limits";
import { AgentList } from "../agents/AgentList";
import { GitSummary } from "./GitSummary";

export function ProjectDetail({ project, onClose }: { project: Project; onClose: () => void }) {
  const loadActivity = useCallback(() => listActivity(20, { projectId: project.id }), [project.id]);
  const activity = useLive(loadActivity, "activity:appended");
  const accounts = useLive(listAccounts, "accounts:changed");
  const agents = useLive(listAgents, "agents:changed");
  const here = agents.data?.filter((agent) => agent.projectId === project.id) ?? [];
  const openNewTask = useNavigation((navigation) => navigation.openNewTask);
  const [renaming, setRenaming] = useState(false);
  const { run, error, busy } = useAction();

  const remove = async () => {
    const confirmed = await confirm(
      "Your files stay where they are. Crewisle forgets this project's tasks and memory.",
      { title: `Remove ${project.name} from Crewisle?`, kind: "warning", okLabel: "Remove" },
    );
    if (confirmed && (await run(() => removeProject(project.id)))) onClose();
  };

  const toggle = (accountId: string, use: boolean) => {
    const others = project.accountIds.filter((id) => id !== accountId);
    void run(() => setProjectAccounts(project.id, use ? [...others, accountId] : others));
  };

  return (
    <Page
      title={project.name}
      back={<Back to="Projects" onClick={onClose} />}
      error={activity.error ?? accounts.error ?? agents.error}
      action={
        <>
          <Button primary title="⌘N" onClick={() => openNewTask(project.id)}>
            New task
          </Button>
          <Menu
            label={`Actions for ${project.name}`}
            items={[
              { label: "Rename", onSelect: () => setRenaming(true) },
              { label: "Remove from Crewisle…", destructive: true, onSelect: () => void remove() },
            ]}
          />
        </>
      }
    >
      {error && <Notice>{error}</Notice>}
      <div className="mb-6 px-1.5">
        {renaming ? (
          <NameField
            label="Project name"
            initial={project.name}
            onCancel={() => setRenaming(false)}
            onSubmit={(name) => {
              setRenaming(false);
              void run(() => renameProject(project.id, name));
            }}
          />
        ) : (
          <h1 className="truncate font-round text-[26px] font-semibold tracking-tight">{project.name}</h1>
        )}
        <p className="mt-1 flex gap-4 text-muted">
          <span className="truncate select-text">{project.path}</span>
          <span className="shrink-0 text-faint">
            <GitSummary projectId={project.id} />
          </span>
        </p>
      </div>
      {here.length > 0 ? (
        <AgentList agents={here} inProject />
      ) : (
        agents.data && <p className="px-1.5 text-muted">No agents work here yet.</p>
      )}

      <Section title="Accounts agents can use here">
        {accounts.data?.length === 0 && (
          <Empty title="No accounts yet">Add one under Accounts, then choose it here.</Empty>
        )}
        {accounts.data && accounts.data.length > 0 && (
          <Rows>
            {accounts.data.map((account) => (
              <label key={account.id} className="flex items-center gap-4 px-1.5 py-2.5">
                <span className="grid w-8 shrink-0 place-items-center">
                  <ProviderMark provider={account.provider} size={account.provider === "claude" ? 15 : 20} />
                </span>
                <span className="truncate font-medium">{account.name}</span>
                <span className="flex-1 truncate text-faint">
                  {account.authStatus === "signed_out" ? "Signed out" : <LimitText limits={account.limits} />}
                </span>
                <Check
                  label={account.name}
                  disabled={busy}
                  checked={project.accountIds.includes(account.id)}
                  onChange={(use) => toggle(account.id, use)}
                />
              </label>
            ))}
          </Rows>
        )}
      </Section>

      {activity.data && activity.data.length > 0 && (
        <Section title="Activity">
          <EventList events={activity.data} agents={here} inProject />
        </Section>
      )}
    </Page>
  );
}
