import { AppWindow, Box, Cog, Ghost, Laptop, SquareTerminal, type LucideIcon } from "lucide-react";
import { ProviderMark } from "../../components/ProviderMark";
import type { Origin } from "../../types";
import { originText } from "./servers";

const ICONS: Partial<Record<Origin["kind"], LucideIcon>> = {
  terminal: SquareTerminal,
  app: AppWindow,
  itself: AppWindow,
  docker: Box,
  service: Cog,
  system: Laptop,
  unknown: Ghost,
};

/** Who started it, with its sign. */
export function OriginName({ origin }: { origin: Origin }) {
  const provider = origin.kind === "agent" || origin.kind === "tool" ? origin.provider : null;
  const Icon = ICONS[origin.kind];
  return (
    <>
      {provider && <ProviderMark provider={provider} size={provider === "claude" ? 10 : 13} />}
      {Icon && <Icon size={13} className="shrink-0 text-faint" aria-hidden />}
      <span className="truncate">{originText(origin)}</span>
    </>
  );
}
