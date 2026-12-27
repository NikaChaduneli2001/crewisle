import { create } from "zustand";

/** How many stand side by side at most. Each needs graphics memory of its own while it is on screen. */
export const MOST_BESIDE = 4;

/** The shells in an agent's folder, by their numbers. */
interface Shells {
  isShown: boolean;
  /** One of these is on screen, with its shells side by side. */
  tabs: number[][];
  /** The shell with the keyboard. Its tab is the one on screen. */
  active: number;
  /** How wide each is beside the others. All are the same until one is dragged. */
  widths: Record<number, number>;
}

const NONE: Shells = { isShown: false, tabs: [], active: 1, widths: {} };

/** By the agent. Hidden ones go on, and are shown again as they were. */
const useStore = create<Record<string, Shells>>(() => ({}));

const change = (agentId: string, next: (shells: Shells) => Partial<Shells>) =>
  useStore.setState((all) => {
    const shells = all[agentId] ?? NONE;
    return { [agentId]: { ...shells, ...next(shells) } };
  });

export const useShells = (agentId: string) => useStore((all) => all[agentId] ?? NONE);

export const useShellShown = (agentId: string) => useStore((all) => all[agentId]?.isShown ?? false);

export const showShells = (agentId: string, isShown: boolean) => change(agentId, () => ({ isShown }));

export const forgetShells = (agentId: string) => useStore.setState(({ [agentId]: _, ...others }) => others, true);

export const hideShells = () => useStore.setState({}, true);

const withoutWidths = (widths: Shells["widths"], tab: number[]) =>
  Object.fromEntries(Object.entries(widths).filter(([number]) => !tab.includes(Number(number))));

/** Adds a shell, in a tab of its own or beside the active one. */
export const addShell = (agentId: string, isBeside: boolean) =>
  change(agentId, ({ tabs, active, widths }) => {
    const taken = tabs.flat();
    let number = 1;
    while (taken.includes(number)) number++;
    if (!isBeside) return { tabs: [...tabs, [number]], active: number };
    const tab = tabs.find((it) => it.includes(active)) ?? [];
    if (tab.length >= MOST_BESIDE) return {};
    const wider = tab.toSpliced(tab.indexOf(active) + 1, 0, number);
    return { tabs: tabs.map((it) => (it === tab ? wider : it)), active: number, widths: withoutWidths(widths, tab) };
  });

export const chooseShell = (agentId: string, active: number) => change(agentId, () => ({ active }));

export const widenShells = (agentId: string, widths: Shells["widths"]) =>
  change(agentId, (shells) => ({ widths: { ...shells.widths, ...widths } }));

/** Takes an ended shell away. The one next to it gets the keyboard, and after the last one nothing is shown. */
export const dropShell = (agentId: string, number: number) =>
  change(agentId, ({ isShown, tabs, active, widths }) => {
    const index = tabs.findIndex((tab) => tab.includes(number));
    if (index < 0) return {};
    const tab = tabs[index]!;
    const others = tab.filter((it) => it !== number);
    const left = others.length > 0 ? tabs.with(index, others) : tabs.toSpliced(index, 1);
    const near = others.length > 0 ? others : (left[index] ?? left.at(-1) ?? []);
    const next = near[Math.min(tab.indexOf(number), near.length - 1)] ?? NONE.active;
    return {
      isShown: isShown && left.length > 0,
      tabs: left,
      active: active === number ? next : active,
      widths: withoutWidths(widths, tab),
    };
  });

/**
 * Takes over which shells there really are, as some may have ended while nobody looked, or the
 * window was loaded anew. If there is none, the first one is due.
 */
export const findShells = (agentId: string, running: number[]) =>
  change(agentId, ({ tabs, active }) => {
    const known = tabs.map((tab) => tab.filter((it) => running.includes(it))).filter((tab) => tab.length > 0);
    const found = running.filter((it) => !known.flat().includes(it)).map((it) => [it]);
    const all = [...known, ...found];
    if (all.length === 0) return { tabs: [[1]], active: 1, widths: {} };
    return { tabs: all, active: running.includes(active) ? active : all[0]![0]! };
  });
