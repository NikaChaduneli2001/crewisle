import { ChevronRight, CircleStop, Cpu, ExternalLink, Folder, Gauge, MemoryStick, MessagesSquare, type LucideIcon } from "lucide-react";
import type { ReactNode } from "react";
import { Button } from "../../components/Controls";
import { time } from "../../components/EventList";
import { useNavigation } from "../../store/navigation";
import type { Server } from "../../types";
import { Curve } from "./Curve";
import { OriginName } from "./Origin";
import { COLORS } from "./ServerList";
import { isLeft, originNote, percent, placeName, since, size } from "./servers";

const SHOWN = 30 * 60_000;

interface Props {
  server: Server;
  now: number;
  isStopping: boolean;
  onOpen: () => void;
  onStop: () => void;
}

/** One that listens: where it comes from and how much it uses. */
export function ServerDetail({ server, now, isStopping, onOpen, onStop }: Props) {
  const { openAgent, openProject } = useNavigation();
  const { origin, place, curve } = server;
  const left = isLeft(server);
  const agentId = origin.kind === "agent" ? origin.id : origin.kind === "terminal" ? origin.agentId : null;
  const from = now - SHOWN;
  const past = curve.filter((point) => point.at >= from);
  const peak = Math.max(0, ...past.map((point) => point.cpu));
  const most = Math.max(server.memory, ...past.map((point) => point.memory));
  const grown = past.length > 1 ? server.memory - past[0]!.memory : 0;
  const others = server.ports.slice(1);
  const commands = [server.command, server.program].filter((it) => it !== null && it !== "");

  return (
    <section
      aria-label={`${server.name} on port ${server.ports[0]}`}
      className="flex min-h-0 flex-col overflow-y-auto rounded-2xl bg-[#090c13] px-6 py-5 ring-1 ring-white/8 ring-inset"
    >
      <header className="flex items-center gap-4">
        <span className={`font-mono text-[26px] font-semibold ${left ? "text-waiting" : "text-accent"}`}>:{server.ports[0]}</span>
        <div className="min-w-0 flex-1">
          <h2 className="truncate font-round text-[19px]/6 font-semibold">{server.name}</h2>
          <p className="truncate text-faint select-text">
            {server.folder ?? placeName(place)}
            {server.startedAt && `, for ${since(server.startedAt, now)}`}
          </p>
        </div>
        {server.opens && (
          <Button onClick={onOpen} title={`http://localhost:${server.ports[0]}`}>
            <ExternalLink size={14} aria-hidden />
            Open
          </Button>
        )}
        {server.stop !== "never" && (
          <button
            type="button"
            disabled={isStopping}
            onClick={onStop}
            className="flex h-8 shrink-0 items-center gap-2 rounded-full bg-failed/15 px-[15px] font-medium text-failed hover:bg-failed/25 disabled:opacity-50"
          >
            <CircleStop size={14} aria-hidden />
            {isStopping ? "Stopping…" : server.stop === "quit" ? "Quit" : "Stop"}
          </button>
        )}
      </header>

      <h3 className="mt-6 mb-2.5 text-faint">Where it comes from</h3>
      <ol aria-label="Where it comes from" className="flex flex-wrap items-center gap-2 text-[12.5px]">
        {place.kind === "project" && (
          <Link onClick={() => openProject(place.id)}>
            <Folder size={14} className="shrink-0 text-faint" aria-hidden />
            {place.name}
          </Link>
        )}
        <Link tone={left ? "warm" : "cold"} onClick={agentId ? () => openAgent(agentId) : undefined}>
          <OriginName origin={origin} />
        </Link>
        {commands.map((command, index) => (
          <Link key={command}>
            <span className="truncate font-mono text-[12px] select-text">
              {command} {index === commands.length - 1 && <span className="text-faint">{server.pid}</span>}
            </span>
          </Link>
        ))}
      </ol>
      <p className={`mt-2.5 select-text ${left ? "text-waiting" : "text-muted"}`}>
        {originNote(server)}{" "}
        {agentId && (
          <button type="button" onClick={() => openAgent(agentId)} className="text-accent hover:underline">
            Go to the conversation
          </button>
        )}
      </p>

      <dl className="mt-6 grid grid-cols-4 gap-4">
        <Figure icon={Cpu} label="CPU" value={server.cpu === null ? "–" : percent(server.cpu)} note={past.length > 1 ? `at most ${percent(peak)}` : undefined} />
        <Figure icon={MemoryStick} label="Memory" value={size(server.memory)} note={Math.abs(grown) >= 1024 ** 2 ? `${grown > 0 ? "+" : "−"}${size(Math.abs(grown))}` : undefined} />
        {origin.kind !== "docker" && (
          <>
            <Figure icon={MessagesSquare} label="Connections" value={`${server.connections}`} note="open" />
            <Figure icon={Gauge} label="Processes" value={`${server.processes}`} />
          </>
        )}
      </dl>

      <div className="mt-6">
        <h3 className="mb-2 flex justify-between text-faint">
          <span>CPU</span>
          <span>Last 30 minutes</span>
        </h3>
        <Curve
          label="CPU in the last 30 minutes"
          points={past.map((point) => [point.at, point.cpu] as const)}
          from={from}
          to={now}
          top={Math.max(25, peak * 1.15)}
          height={120}
          color={left ? COLORS.left : COLORS.usual}
          lines
        />
        <h3 className="mt-6 mb-2 text-faint">Memory</h3>
        <Curve
          label="Memory in the last 30 minutes"
          points={past.map((point) => [point.at, point.memory] as const)}
          from={from}
          to={now}
          top={most * 1.35}
          height={84}
          color={COLORS.memory}
          lines
        />
        <p className="mt-2 flex justify-between text-[11.5px] text-faint tabular-nums">
          {[from, from + SHOWN / 2, now].map((at) => (
            <span key={at}>{time.format(at)}</span>
          ))}
        </p>
      </div>

      <p className="mt-5 text-faint select-text">
        {server.isOpen ? "Other devices in your network can reach it too." : origin.kind !== "docker" && "Only this Mac can reach it."}
        {others.length > 0 && ` It also listens on ${others.join(", ")}.`}
      </p>
    </section>
  );
}

/** One step on the way from what it belongs to down to the program. */
function Link({ tone, onClick, children }: { tone?: "cold" | "warm"; onClick?: () => void; children: ReactNode }) {
  const colors = tone === "warm" ? "bg-waiting/12 text-waiting" : tone === "cold" ? "bg-accent/12 text-accent" : "bg-white/6";
  const look = `flex h-9 max-w-full min-w-0 items-center gap-2 rounded-xl px-3 ${colors}`;
  return (
    <li className="group flex max-w-full min-w-0 items-center gap-2">
      <ChevronRight size={14} className="shrink-0 text-faint group-first:hidden" aria-hidden />
      {onClick ? (
        <button type="button" onClick={onClick} className={`${look} hover:brightness-125`}>
          {children}
        </button>
      ) : (
        <span className={look}>{children}</span>
      )}
    </li>
  );
}

function Figure({ icon: Icon, label, value, note }: { icon: LucideIcon; label: string; value: string; note?: string }) {
  return (
    <div>
      <dt className="flex items-center gap-1.5 text-faint">
        <Icon size={13} aria-hidden />
        {label}
      </dt>
      <dd className="mt-1 flex flex-wrap items-baseline gap-x-1.5 font-round text-[21px]/7 font-semibold whitespace-nowrap tabular-nums">
        {value}
        {note && <span className="font-sans text-[12px]/4 font-normal text-faint">{note}</span>}
      </dd>
    </div>
  );
}
