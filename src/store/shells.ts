import { create } from "zustand";

/** Whose shell is on screen, by the agent. A hidden one goes on, and is shown again with its agent. */
const useShells = create<Record<string, boolean>>(() => ({}));

export const showShell = (agentId: string, isShown: boolean) => useShells.setState({ [agentId]: isShown });

export const hideShells = () => useShells.setState({}, true);

export const useShellShown = (agentId: string) => useShells((shells) => shells[agentId] ?? false);
