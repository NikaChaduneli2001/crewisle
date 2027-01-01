import { confirm } from "@tauri-apps/plugin-dialog";
import { useState } from "react";
import { Segments } from "../../components/Controls";
import { Notice } from "../../components/Notice";
import { Empty, Top } from "../../components/Page";
import { useAction } from "../../hooks/useAction";
import { openLink, stopServer } from "../../services/backend";
import type { Server } from "../../types";
import { ServerDetail } from "./ServerDetail";
import { ServerList } from "./ServerList";
import { isOurs, percent, question, size } from "./servers";
import { useServers } from "./useServers";

const SHOWN = {
  all: () => true,
  ours: isOurs,
  others: (server: Server) => !isOurs(server),
};
type Shown = keyof typeof SHOWN;

/** What runs on this Mac and can be reached at a port, whoever started it. */
export function LocalhostPage() {
  const { data, error, reload } = useServers();
  const { run, error: failure } = useAction();
  const [shown, setShown] = useState<Shown>("all");
  const [chosen, setChosen] = useState<string>();
  const [stopping, setStopping] = useState<ReadonlySet<string>>(new Set());

  const all = data ?? [];
  const servers = all.filter(SHOWN[shown]);
  const server = servers.find((it) => it.id === chosen) ?? servers[0];
  const now = Date.now();

  const stop = async (server: Server) => {
    const asked = question(server);
    if (asked && !(await confirm(asked.text, { title: asked.title, kind: "warning", okLabel: asked.okLabel }))) return;
    setStopping((before) => new Set(before).add(server.id));
    await run(() => stopServer(server.id));
    await reload();
    setStopping((before) => new Set([...before].filter((id) => id !== server.id)));
  };

  const option = (value: Shown, label: string) => ({
    value,
    label: (
      <>
        {label} <span className="font-normal text-faint">{all.filter(SHOWN[value]).length}</span>
      </>
    ),
  });

  return (
    <div className="flex h-full flex-col">
      <Top>
        <h1 data-tauri-drag-region className="truncate font-round text-[16px] font-semibold">
          Localhost
        </h1>
      </Top>
      <div className="flex min-h-0 flex-1 flex-col px-9 pt-2 pb-7">
        {(error ?? failure) && <Notice>{error ?? failure}</Notice>}
        <div className="mb-4 flex items-center justify-between gap-4">
          <Segments
            label="What to show"
            value={shown}
            onChange={setShown}
            options={[option("all", "Everything"), option("ours", "From Crewisle"), option("others", "From elsewhere")]}
          />
          {servers.length > 0 && (
            <p className="text-faint tabular-nums">
              {percent(servers.reduce((sum, it) => sum + (it.cpu ?? 0), 0))} CPU, {size(servers.reduce((sum, it) => sum + it.memory, 0))} in all
            </p>
          )}
        </div>
        {data && !server && (
          <Empty title="Nothing is running here">
            {shown === "ours"
              ? "What your agents start and keep running, such as the server of a website, is shown here."
              : "As soon as a program can be reached at a port of this Mac, it is shown here."}
          </Empty>
        )}
        {server && (
          <div className="grid min-h-0 flex-1 grid-cols-[minmax(360px,5fr)_minmax(0,9fr)] gap-4">
            <div className="overflow-y-auto rounded-2xl bg-[#090c13] p-2 ring-1 ring-white/8 ring-inset">
              <ServerList servers={servers} chosen={server.id} now={now} onChoose={setChosen} />
            </div>
            <ServerDetail
              key={server.id}
              server={server}
              now={now}
              isStopping={stopping.has(server.id)}
              onOpen={() => void run(() => openLink(`http://localhost:${server.ports[0]}`))}
              onStop={() => void stop(server)}
            />
          </div>
        )}
      </div>
    </div>
  );
}
