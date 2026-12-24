import { confirm } from "@tauri-apps/plugin-dialog";
import { useState, type ReactNode } from "react";
import { Menu } from "../../components/Controls";
import { deleteMemory, editMemory } from "../../services/backend";
import type { MemoryEntry } from "../../types";
import { EntryForm } from "./EntryForm";

const date = new Intl.DateTimeFormat(undefined, { dateStyle: "medium" });
const when = (time: string) => date.format(new Date(time));

function source(entry: MemoryEntry) {
  if (entry.layer === "session") return "";
  if (entry.origin === "manual") return "Written by you";
  if (entry.said) return `You said “${entry.said}”`;
  if (entry.status === "suggested") return `Came up in ${entry.seen === 1 ? "one session" : `${entry.seen} sessions`}`;
  if (entry.layer === "global") return "Confirmed by you";
  return `Noted by ${entry.learnedBy ?? "an agent"}`;
}

function dates({ createdAt, updatedAt }: MemoryEntry) {
  const [created, updated] = [when(createdAt), when(updatedAt)];
  return created === updated ? created : `${created}, changed ${updated}`;
}

interface EntryRowProps {
  entry: MemoryEntry;
  /** Says where it belongs, in lists that mix scopes. */
  scoped?: boolean;
  busy: boolean;
  run: (action: () => Promise<unknown>) => Promise<boolean>;
  children?: ReactNode;
}

export function EntryRow({ entry, scoped, busy, run, children }: EntryRowProps) {
  const [editing, setEditing] = useState(false);

  const remove = async () => {
    const confirmed = await confirm("It is deleted for good, also from the memory files.", {
      title: `Forget “${entry.title}”?`,
      kind: "warning",
      okLabel: "Forget",
    });
    if (confirmed) await run(() => deleteMemory(entry.id));
  };

  if (editing) {
    return (
      <EntryForm
        initial={entry}
        busy={busy}
        onCancel={() => setEditing(false)}
        onSubmit={async ({ title, content }) => {
          if (await run(() => editMemory(entry.id, title, content))) setEditing(false);
        }}
      />
    );
  }
  const place = scoped && [entry.agentName, entry.projectName].filter(Boolean).join(" in ");
  return (
    <article aria-label={entry.title} className="px-1.5 py-3.5">
      <div className="flex items-start gap-3">
        <div className="min-w-0 flex-1 select-text">
          <h3 className="text-[14px] font-semibold break-words">{entry.title}</h3>
          <p className="mt-0.5 break-words whitespace-pre-wrap text-muted">{entry.content}</p>
          <p className="mt-1.5 text-faint">
            {[place || (scoped && "You"), source(entry), dates(entry)].filter(Boolean).join(", ")}
          </p>
        </div>
        <Menu
          label={`Actions for ${entry.title}`}
          items={[
            { label: "Edit", onSelect: () => setEditing(true) },
            { label: "Forget…", destructive: true, onSelect: () => void remove() },
          ]}
        />
      </div>
      {children && <div className="mt-2.5 flex gap-2">{children}</div>}
    </article>
  );
}
