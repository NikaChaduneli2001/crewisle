import { useState } from "react";
import { Button, Choice, FIELD } from "../../components/Controls";

interface EntryFormProps {
  initial?: { title: string; content: string };
  /** The kinds to choose from, for a new note. */
  kinds?: Record<string, string>;
  busy: boolean;
  onSubmit: (note: { category: string; title: string; content: string }) => void;
  onCancel: () => void;
}

export function EntryForm({ initial, kinds, busy, onSubmit, onCancel }: EntryFormProps) {
  const [category, setCategory] = useState(Object.keys(kinds ?? {})[0] ?? "");
  const [title, setTitle] = useState(initial?.title ?? "");
  const [content, setContent] = useState(initial?.content ?? "");
  return (
    <form
      aria-label={initial ? `Edit ${initial.title}` : "New note"}
      className="space-y-2 px-1.5 py-3.5"
      onKeyDown={(event) => event.key === "Escape" && onCancel()}
      onSubmit={(event) => {
        event.preventDefault();
        onSubmit({ category, title, content });
      }}
    >
      {kinds && <Choice label="Kind" value={category} options={Object.entries(kinds)} onChange={setCategory} />}
      <input
        autoFocus
        aria-label="Title"
        placeholder="In a few words"
        maxLength={120}
        value={title}
        onChange={(event) => setTitle(event.target.value)}
        className={`${FIELD} w-full`}
      />
      <textarea
        aria-label="Note"
        placeholder="What agents should know"
        rows={Math.min(12, Math.max(3, content.split("\n").length + 1))}
        maxLength={4000}
        value={content}
        onChange={(event) => setContent(event.target.value)}
        className={`${FIELD} w-full resize-y`}
      />
      <div className="flex gap-2">
        <Button primary type="submit" disabled={busy || !title.trim() || !content.trim()}>
          Save
        </Button>
        <Button onClick={onCancel}>Cancel</Button>
      </div>
    </form>
  );
}
