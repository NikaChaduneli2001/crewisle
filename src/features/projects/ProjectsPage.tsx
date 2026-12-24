import { open as chooseFolder } from "@tauri-apps/plugin-dialog";
import { ChevronRight } from "lucide-react";
import { Button, Rows } from "../../components/Controls";
import { Notice } from "../../components/Notice";
import { Empty, Page } from "../../components/Page";
import { useNavigation } from "../../store/navigation";
import { useAction } from "../../hooks/useAction";
import { useLive } from "../../hooks/useLive";
import { addProject, listAgents, listProjects } from "../../services/backend";
import { isWorking } from "../agents/AgentStatus";
import { FileDrop } from "../attachments/FileDrop";
import type { Agent } from "../../types";
import { GitSummary } from "./GitSummary";
import { ProjectDetail } from "./ProjectDetail";

export function ProjectsPage() {
  const { data: projects, error } = useLive(listProjects, "projects:changed");
  const agents = useLive(listAgents, "agents:changed").data ?? [];
  const { projectId, open, openProject } = useNavigation();
  const action = useAction();

  const add = (path: string) => action.run(async () => openProject((await addProject(path)).id));
  const choose = async () => {
    const path = await chooseFolder({ title: "Choose a project folder", directory: true, multiple: false });
    if (path) await add(path);
  };

  const opened = projects?.find((project) => project.id === projectId);
  if (opened) return <ProjectDetail key={opened.id} project={opened} onClose={() => open("projects")} />;

  return (
    <Page
      title="Projects"
      error={error}
      action={
        <Button primary disabled={action.busy} onClick={() => void choose()}>
          Add project
        </Button>
      }
    >
      <FileDrop hint="Drop a folder to add it as a project" onDrop={([path]) => path && void add(path)} />
      {action.error && <Notice>{action.error}</Notice>}
      {projects?.length === 0 && (
        <Empty title="No projects yet">
          Add a folder you work in, or drop it here. Adding it changes nothing in the folder, and removing it later
          leaves your files alone.
        </Empty>
      )}
      {projects && projects.length > 0 && (
        <Rows>
          {projects.map((project) => (
            <button
              key={project.id}
              type="button"
              onClick={() => openProject(project.id)}
              className="flex w-full items-center gap-6 px-1.5 py-4 text-left hover:bg-white/3"
            >
              <span className="min-w-0 flex-1">
                <span className="block truncate font-round text-[18px]/6 font-semibold">{project.name}</span>
                <span className="mt-0.5 block truncate text-faint">{project.path}</span>
              </span>
              <span className="shrink-0 text-right text-muted">
                <span className="block leading-6">
                  <GitSummary projectId={project.id} />
                </span>
                <Counts agents={agents.filter((agent) => agent.projectId === project.id)} />
              </span>
              <ChevronRight size={15} className="shrink-0 text-faint" aria-hidden />
            </button>
          ))}
        </Rows>
      )}
    </Page>
  );
}

/** How many of its agents wait for you, and how many are at work. */
function Counts({ agents }: { agents: Agent[] }) {
  const waiting = agents.filter((agent) => agent.status.startsWith("waiting")).length;
  const working = agents.filter((agent) => isWorking(agent.status)).length;
  return (
    <span className="mt-0.5 block space-x-3">
      {waiting > 0 && <span className="text-waiting">{waiting === 1 ? "1 needs you" : `${waiting} need you`}</span>}
      {working > 0 && <span className="text-running">{working} working</span>}
      {waiting + working === 0 && (
        <span className="text-faint">
          {agents.length === 0 ? "No agents" : agents.length === 1 ? "1 agent" : `${agents.length} agents`}
        </span>
      )}
    </span>
  );
}
