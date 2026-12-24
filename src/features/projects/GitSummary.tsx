import { useCallback, useEffect } from "react";
import { useLive } from "../../hooks/useLive";
import { getProjectGit } from "../../services/backend";
import type { GitStatus } from "../../types";

/** Git changes happen outside Crewisle, so they are read again when its window is focused. */
export function GitSummary({ projectId }: { projectId: string }) {
  const load = useCallback(() => getProjectGit(projectId), [projectId]);
  const { data, error, reload } = useLive(load);

  useEffect(() => {
    const onFocus = () => void reload();
    window.addEventListener("focus", onFocus);
    return () => window.removeEventListener("focus", onFocus);
  }, [reload]);

  if (error) return <span className="text-failed">{error}</span>;
  if (!data) return <span className="text-faint">Checking Git…</span>;
  const { text, tone } = describe(data);
  return <span className={tone}>{text}</span>;
}

export function describe(git: GitStatus): { text: string; tone?: string } {
  switch (git.state) {
    case "missing_folder":
      return { text: "Folder not found", tone: "text-failed" };
    case "unavailable":
      return { text: git.problem, tone: "text-failed" };
    case "not_repository":
      return { text: "Not a Git repository" };
    case "repository": {
      const parts = [git.branch ?? "No branch checked out"];
      if (!git.hasCommits) parts.push("no commits yet");
      parts.push(git.changedFiles === 0 ? "no changes" : `${git.changedFiles} changed`);
      if (git.ahead > 0) parts.push(`${git.ahead} to push`);
      if (git.behind > 0) parts.push(`${git.behind} to pull`);
      return { text: parts.join(", ") };
    }
  }
}
