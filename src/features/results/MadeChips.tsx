import { useCallback } from "react";
import { useLive } from "../../hooks/useLive";
import { listMade } from "../../services/backend";
import { nameOf } from "../code/tree";
import { iconOf } from "./kinds";

const MAX_SHOWN = 3;

interface Props {
  agentId: string;
  /** When it changes, there may be other files. */
  status: string;
  onOpen: (path?: string) => void;
}

/** The latest that an agent has made, in the list of all of them. */
export function MadeChips({ agentId, status, onOpen }: Props) {
  // `status` is not used, but asks for a new look.
  const load = useCallback(() => listMade(agentId, MAX_SHOWN), [agentId, status]);
  const { data } = useLive(load);
  if (!data?.files.length) return null;
  const more = data.count - data.files.length;
  const look = "flex h-7 min-w-0 items-center gap-2 rounded-[10px] bg-white/6 px-2.5 text-ink/90 hover:bg-white/12";
  return (
    <div className="-mt-1.5 flex gap-2 pr-1.5 pb-3.5 pl-[54px]">
      {data.files.map(({ path }) => {
        const Icon = iconOf(path);
        return (
          <button key={path} type="button" title={path} onClick={() => onOpen(path)} className={`${look} max-w-56`}>
            <Icon size={13} strokeWidth={1.9} aria-hidden className="shrink-0 text-accent" />
            <span className="truncate">{nameOf(path)}</span>
          </button>
        );
      })}
      {more > 0 && (
        <button type="button" aria-label={`${more} more files`} onClick={() => onOpen()} className={`${look} shrink-0 text-muted`}>
          +{more}
        </button>
      )}
    </div>
  );
}
