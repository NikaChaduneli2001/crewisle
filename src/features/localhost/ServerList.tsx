import { AppWindow, Folder, Laptop } from "lucide-react";
import type { Place, Server } from "../../types";
import { Curve } from "./Curve";
import { OriginName } from "./Origin";
import { byPlace, isLeft, percent, placeName, since, size } from "./servers";

/** How much of the past a row has room for. */
const SHOWN = 10 * 60_000;

export const COLORS = { usual: "#74dcff", left: "#ffc773", memory: "#b9b0ff" };

function PlaceIcon({ kind }: { kind: Place["kind"] }) {
  const Icon = kind === "programs" ? AppWindow : kind === "system" ? Laptop : Folder;
  return <Icon size={13} className="shrink-0" aria-hidden />;
}

interface Props {
  servers: Server[];
  chosen?: string;
  now: number;
  onChoose: (id: string) => void;
}

/** Everything that listens, under what it belongs to. */
export function ServerList({ servers, chosen, now, onChoose }: Props) {
  return byPlace(servers).map(({ key, place, servers }) => (
    <section key={key} aria-label={placeName(place)}>
      <h2 className="flex items-center gap-2 px-3 pt-3 pb-1.5 text-faint">
        <PlaceIcon kind={place.kind} />
        <span className="truncate">{placeName(place)}</span>
      </h2>
      {servers.map((server) => (
        <Row key={server.id} server={server} isChosen={server.id === chosen} now={now} onChoose={() => onChoose(server.id)} />
      ))}
    </section>
  ));
}

function Row({ server, isChosen, now, onChoose }: { server: Server; isChosen: boolean; now: number; onChoose: () => void }) {
  const left = isLeft(server);
  const cpu = server.curve.map((point) => [point.at, point.cpu] as const);
  return (
    <button
      type="button"
      aria-current={isChosen || undefined}
      onClick={onChoose}
      className={`mb-0.5 flex w-full items-center gap-3 rounded-xl px-3 py-2 text-left ${isChosen ? "bg-white/9" : "hover:bg-white/4"}`}
    >
      <span className={`w-[52px] shrink-0 font-mono text-[13.5px] font-semibold ${left ? "text-waiting" : "text-accent"}`}>
        :{server.ports[0]}
      </span>
      <span className="min-w-0 flex-1">
        <span className="flex items-baseline gap-1.5">
          <span className="shrink-0 font-semibold">{server.name}</span>
          <span className="truncate font-mono text-[11.5px] text-faint">{server.inner ?? (server.command === server.name ? "" : server.command)}</span>
        </span>
        <span className={`mt-0.5 flex items-center gap-1.5 text-[12px] ${left ? "text-waiting" : "text-muted"}`}>
          <OriginName origin={server.origin} />
          {left ? (
            <span className="shrink-0">left it running</span>
          ) : (
            server.startedAt && <span className="shrink-0 text-faint">{since(server.startedAt, now)}</span>
          )}
        </span>
      </span>
      <span className="w-[68px] shrink-0 max-[1100px]:hidden">
        <Curve
          label="CPU in the last 10 minutes"
          points={cpu}
          from={now - SHOWN}
          to={now}
          top={Math.max(25, ...cpu.map(([, value]) => value * 1.15))}
          height={26}
          color={left ? COLORS.left : COLORS.usual}
        />
      </span>
      <span className="w-[52px] shrink-0 text-right text-[12px]/4 tabular-nums">
        <span className={`block ${left ? "text-waiting" : ""}`}>{server.cpu === null ? "–" : percent(server.cpu)}</span>
        <span className="block text-faint">{size(server.memory)}</span>
      </span>
    </button>
  );
}
