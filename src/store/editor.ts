import { create } from "zustand";
import type { Change, Since } from "../types";

/** A state of the code that is only looked at: a branch, or a commit. */
export interface Revision {
  /** What Git knows it by. */
  id: string;
  label: string;
  kind: "branch" | "commit";
  /** Of its latest commit, in seconds since 1970. */
  time: number;
}

export interface OpenFile {
  path: string;
  /** Without one it is the file as it is in the folder. */
  of?: Revision;
  /** Only what changed is shown: since the last commit, or since `of`. */
  isDiff?: boolean;
  /** What is compared with something older than the last commit, and what it was called then. */
  since?: { scope: Exclude<Since, "commit">; oldPath: string | null };
}

export interface Tab extends OpenFile {
  key: string;
  /** The next file that is only looked at takes its place. */
  isPreview: boolean;
}

export interface Group {
  tabs: Tab[];
  active?: string;
}

/** A place in a file to go to, counted from 1, and how much of it to choose. */
export interface Spot {
  path: string;
  line: number;
  at?: number;
  length?: number;
}

export type Side = "files" | "search" | "branches" | "changes";

interface Layout {
  /** One or two, side by side. */
  groups: Group[];
  /** The one that files open in. */
  at: number;
  side: Side | null;
  hasAgents: boolean;
  /** Which changes are listed. */
  since: Since;
  /** The branch whose files are listed. */
  branch?: Revision;
  /** Taken by the editor that shows the file. */
  spot?: Spot;
}

const NEW: Layout = { groups: [{ tabs: [] }], at: 0, side: "files", hasAgents: false, since: "commit" };

/** By the agent in whose folder the editor is open. They last while the app is open. */
const useStore = create<Record<string, Layout>>(() => ({}));

const change = (agentId: string, next: (layout: Layout) => Partial<Layout>) =>
  useStore.setState((all) => {
    const layout = all[agentId] ?? NEW;
    return { [agentId]: { ...layout, ...next(layout) } };
  });

export const useLayout = (agentId: string) => useStore((all) => all[agentId] ?? NEW);
export const getLayout = (agentId: string) => useStore.getState()[agentId] ?? NEW;
export const clearLayouts = () => useStore.setState({}, true);

export const keyOf = ({ path, of, isDiff, since }: OpenFile) => [of?.id ?? "", isDiff ? (since?.scope ?? "diff") : "", path].join("\0");

/** What changed in a file since then. */
export const diffOf = ({ path, oldPath }: Pick<Change, "path" | "oldPath">, scope: Since): OpenFile => ({
  path, isDiff: true, since: scope === "commit" ? undefined : { scope, oldPath },
});

const activeIn = (group?: Group) => group?.tabs.find((tab) => tab.key === group.active);
export const activeTab = (layout: Layout) => activeIn(layout.groups[layout.at]);

const withGroup = (groups: Group[], at: number, next: (group: Group) => Group) =>
  groups.map((group, index) => (index === at ? next(group) : group));

interface How {
  /** It stays when the next file is opened. */
  keep?: boolean;
  /** In the other group, which is made if there is none. */
  beside?: boolean;
  spot?: Omit<Spot, "path">;
}

export const openFile = (agentId: string, file: OpenFile, { keep = false, beside = false, spot }: How = {}) =>
  change(agentId, ({ groups, at }) => {
    const all = beside && groups.length === 1 ? [...groups, { tabs: [] }] : groups;
    const place = beside ? 1 - at : at;
    const key = keyOf(file);
    const opened = withGroup(all, place, ({ tabs, active }) => {
      const known = tabs.find((tab) => tab.key === key);
      if (known) {
        return { tabs: keep ? tabs.map((tab) => (tab === known ? { ...tab, isPreview: false } : tab)) : tabs, active: key };
      }
      const tab: Tab = { ...file, key, isPreview: !keep };
      const former = tabs.findIndex((it) => it.isPreview);
      if (former >= 0) return { tabs: tabs.with(former, tab), active: key };
      const next = tabs.findIndex((it) => it.key === active) + 1;
      return { tabs: tabs.toSpliced(next, 0, tab), active: key };
    });
    return { groups: opened, at: place, spot: spot && { ...spot, path: file.path } };
  });

/** A group without tabs goes, unless it is the only one. */
const tidy = (groups: Group[], at: number) => {
  const left = groups.filter((group) => group.tabs.length > 0);
  if (left.length === 0) return { groups: [{ tabs: [] }], at: 0 };
  return { groups: left, at: Math.min(left.length < groups.length ? 0 : at, left.length - 1) };
};

const without = ({ tabs, active }: Group, gone: (tab: Tab) => boolean): Group => {
  const left = tabs.filter((tab) => !gone(tab));
  if (left.some((tab) => tab.key === active)) return { tabs: left, active };
  const place = tabs.findIndex((tab) => tab.key === active);
  const near = tabs.slice(place).find((tab) => left.includes(tab)) ?? left.at(-1);
  return { tabs: left, active: near?.key };
};

export const closeTab = (agentId: string, index: number, key: string) =>
  change(agentId, ({ groups, at }) => tidy(withGroup(groups, index, (group) => without(group, (tab) => tab.key === key)), at));

export const chooseTab = (agentId: string, index: number, key: string) =>
  change(agentId, ({ groups }) => ({ groups: withGroup(groups, index, (group) => ({ ...group, active: key })), at: index }));

/** It is worked on, so it stays. */
export const keepTab = (agentId: string, key: string) =>
  change(agentId, ({ groups }) => {
    if (!groups.some((group) => group.tabs.some((tab) => tab.key === key && tab.isPreview))) return {};
    const keep = (tab: Tab) => (tab.key === key ? { ...tab, isPreview: false } : tab);
    return { groups: groups.map((group) => ({ ...group, tabs: group.tabs.map(keep) })) };
  });

export const chooseGroup = (agentId: string, at: number) =>
  change(agentId, (layout) => (layout.at === at ? {} : { at }));

const isIn = (path: string, folder: string) => path === folder || path.startsWith(`${folder}/`);

/** Follows a file or folder that was renamed. */
export const moveTabs = (agentId: string, from: string, to: string) =>
  change(agentId, ({ groups }) => {
    const move = (tab: Tab) => {
      if (tab.of || !isIn(tab.path, from)) return tab;
      const path = to + tab.path.slice(from.length);
      return { ...tab, path, key: keyOf({ ...tab, path }) };
    };
    return {
      groups: groups.map(({ tabs, active }) => {
        const index = tabs.findIndex((tab) => tab.key === active);
        const moved = tabs.map(move);
        return { tabs: moved, active: moved[index]?.key };
      }),
    };
  });

/** Closes what is shown of a file or folder that is gone. Former states of it stay. */
export const dropTabs = (agentId: string, path: string) =>
  change(agentId, ({ groups, at }) => tidy(groups.map((group) => without(group, (tab) => !tab.of && isIn(tab.path, path))), at));

export const showSide = (agentId: string, side: Side | null) => change(agentId, () => ({ side }));
export const showChanges = (agentId: string, since: Since) => change(agentId, () => ({ side: "changes", since }));
export const showAgents = (agentId: string, hasAgents: boolean) => change(agentId, () => ({ hasAgents }));
export const chooseBranch = (agentId: string, branch?: Revision) => change(agentId, () => ({ branch, side: "branches" }));

/** Returns where to go in a file, once. */
export function takeSpot(agentId: string, path: string) {
  const { spot } = getLayout(agentId);
  if (spot?.path !== path) return undefined;
  change(agentId, () => ({ spot: undefined }));
  return spot;
}
