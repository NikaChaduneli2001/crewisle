import { save } from "@tauri-apps/plugin-dialog";
import { Check, Copy, Download, ExternalLink, FolderSearch, Pencil } from "lucide-react";
import { useCallback, useEffect, useMemo, useState, type ReactNode } from "react";
import { Button } from "../../components/Controls";
import { useAction } from "../../hooks/useAction";
import { useKept, useLive } from "../../hooks/useLive";
import { exportMade, openLink, openMade, readMade } from "../../services/backend";
import type { MadeFile } from "../../types";
import { fileSize } from "../attachments/Attachments";
import { CodeView } from "../code/CodeView";
import { HeaderButton } from "../code/FilePane";
import { nameOf } from "../code/tree";
import { readTable } from "./csv";
import { endingOf, iconOf, kindOf } from "./kinds";
import { Markdown, Sheet } from "./Markdown";
import { beside, isWeb } from "./paths";

/** Longer texts are not read into the window, in bytes, and long ones are shown as they are. */
const [MAX_READ, MAX_ARRANGED] = [2_000_000, 300_000];
const MAX_ROWS = 500;
const COPIED = 1600;

interface Props {
  agentId: string;
  file: MadeFile;
  /** What stands at the left above it. */
  heading: ReactNode;
  /** Shows another file, which a link in this one leads to. */
  onChoose: (path: string) => void;
  /** Goes to where it can be changed. */
  onEdit?: () => void;
}

/** Without the letters that no text has. */
function decode(content: ArrayBuffer) {
  const isText = !new Uint8Array(content, 0, Math.min(content.byteLength, 8000)).includes(0);
  return isText ? new TextDecoder().decode(content) : undefined;
}

/** A file as it is meant to be seen. Give it the file as its key. */
export function Viewer({ agentId, file, heading, onChoose, onEdit }: Props) {
  const { path, size, changed, opens } = file;
  const kind = kindOf(path);
  const isRead = kind !== "picture" && kind !== "other" && size <= MAX_READ;
  // `changed` is not used, but asks for the file once more.
  const load = useCallback(
    async () => (isRead ? { text: decode(await readMade(agentId, path)) } : {}),
    [agentId, path, changed, isRead],
  );
  const { data, error } = useKept(`text ${agentId} ${path}`, load);
  const action = useAction();
  const text = data?.text;

  const exportFile = async () => {
    const to = await save({ title: `Save ${nameOf(path)}`, defaultPath: nameOf(path) });
    if (to) await action.run(() => exportMade(agentId, path, to));
  };
  const openFile = () => void action.run(() => openMade(agentId, path));
  const follow = useCallback(
    (to: string) => {
      if (isWeb(to)) return void action.run(() => openLink(to));
      const found = beside(path, to);
      if (found) onChoose(found);
    },
    [action.run, path, onChoose],
  );
  const picture = useCallback(
    (to: string, about: string) => {
      const found = beside(path, to);
      return found ? <Picture agentId={agentId} path={found} about={about} changed={changed} inline /> : about;
    },
    [agentId, path, changed],
  );

  let content: ReactNode = null;
  if (error) {
    content = <Remark>{error}</Remark>;
  } else if (kind === "picture") {
    content = (
      <div className="grid h-full place-items-center p-6">
        <Picture agentId={agentId} path={path} about={nameOf(path)} changed={changed} />
      </div>
    );
  } else if (data && text === undefined) {
    content = <Closed file={file} isLong={kind !== "other" && !isRead} busy={action.busy} onOpen={openFile} />;
  } else if (text !== undefined) {
    const isShort = text.length <= MAX_ARRANGED;
    if (kind === "markdown" && isShort) {
      content = (
        <Reading>
          <Markdown onOpen={follow} picture={picture}>
            {text}
          </Markdown>
        </Reading>
      );
    } else if (kind === "table") {
      content = <Table text={text} />;
    } else if (kind === "plain" && isShort) {
      content = (
        <Reading>
          <p className="break-words whitespace-pre-wrap">{text}</p>
        </Reading>
      );
    } else {
      content = <CodeView path={path} text={text} />;
    }
  }
  return (
    <section aria-label={path} className="@container flex min-w-0 flex-1 flex-col">
      <header className="flex h-12 shrink-0 items-center gap-2 border-b border-line pr-2.5 pl-2.5">
        <div className="flex min-w-0 flex-1 items-center gap-1">{heading}</div>
        <div className="flex shrink-0 items-center">
          {text !== undefined && <CopyButton onCopy={() => action.run(() => navigator.clipboard.writeText(text))} />}
          {onEdit && text !== undefined && (
            <HeaderButton icon={Pencil} text="hidden @3xl:inline" title="Change it here" onClick={onEdit}>
              Edit
            </HeaderButton>
          )}
          <HeaderButton
            icon={opens ? ExternalLink : FolderSearch}
            text="hidden @3xl:inline"
            title={opens ? "Open it in its own app" : "Show it in the Finder"}
            disabled={action.busy}
            onClick={openFile}
          >
            {opens ? "Open" : "Show in Finder"}
          </HeaderButton>
          <HeaderButton
            icon={Download}
            text="hidden @xl:inline"
            title="Save a copy somewhere else"
            disabled={action.busy}
            onClick={() => void exportFile()}
          >
            Save as…
          </HeaderButton>
        </div>
      </header>
      {action.error && (
        <p role="alert" className="shrink-0 border-b border-line bg-failed/12 px-4 py-2 text-failed select-text">
          {action.error}
        </p>
      )}
      <div className="min-h-0 flex-1">{content}</div>
    </section>
  );
}

function CopyButton({ onCopy }: { onCopy: () => Promise<boolean> }) {
  const [copied, setCopied] = useState(false);
  useEffect(() => {
    if (!copied) return;
    const timer = setTimeout(() => setCopied(false), COPIED);
    return () => clearTimeout(timer);
  }, [copied]);
  return (
    <HeaderButton
      icon={copied ? Check : Copy}
      text="hidden @xl:inline"
      title="Copy all of it"
      onClick={() => void onCopy().then(setCopied)}
    >
      {copied ? "Copied" : "Copy"}
    </HeaderButton>
  );
}

const Remark = ({ children }: { children: ReactNode }) => <p className="px-5 py-4 text-muted">{children}</p>;

/** A page of text, not wider than is easy to read. */
const Reading = ({ children }: { children: ReactNode }) => (
  <div className="h-full overflow-y-auto">
    <article className="mx-auto max-w-[760px] px-7 pt-7 pb-10 text-[14px]/6 break-words text-muted select-text">
      {children}
    </article>
  </div>
);

function Table({ text }: { text: string }) {
  const [head = [], ...rows] = useMemo(() => readTable(text), [text]);
  return (
    <div className="h-full overflow-auto px-7 pt-2 pb-8 text-muted select-text">
      <Sheet head={head} rows={rows.slice(0, MAX_ROWS)} />
      {rows.length > MAX_ROWS && (
        <p className="text-faint">
          These are the first {MAX_ROWS} of {rows.length.toLocaleString()} rows.
        </p>
      )}
    </div>
  );
}

interface PictureProps {
  agentId: string;
  path: string;
  about: string;
  /** When it was written last. */
  changed: number;
  /** It stands in a text. */
  inline?: boolean;
}

export function Picture({ agentId, path, about, changed, inline }: PictureProps) {
  // `changed` is not used, but asks for the picture once more.
  const load = useCallback(() => readMade(agentId, path), [agentId, path, changed]);
  const { data, error } = useLive(load);
  const [url, setUrl] = useState<string>();
  useEffect(() => {
    if (!data) return;
    // Only this kind has to be named, and in a picture nothing of it can run.
    const type = endingOf(path) === "svg" ? "image/svg+xml" : undefined;
    const url = URL.createObjectURL(new Blob([data], { type }));
    setUrl(url);
    return () => URL.revokeObjectURL(url);
  }, [data, path]);
  if (error) return <span className="text-faint">{inline ? about : error}</span>;
  return url ? (
    <img src={url} alt={about} className={inline ? "my-4 max-w-full rounded-xl" : "max-h-full max-w-full rounded-lg object-contain"} />
  ) : null;
}

/** What can't be shown here. */
function Closed({ file, isLong, busy, onOpen }: { file: MadeFile; isLong: boolean; busy: boolean; onOpen: () => void }) {
  const Icon = iconOf(file.path);
  return (
    <div className="grid h-full place-items-center p-6 text-center">
      <div>
        <Icon size={38} strokeWidth={1.3} aria-hidden className="mx-auto text-accent" />
        <p className="mt-4 font-round text-[17px] font-semibold break-words">{nameOf(file.path)}</p>
        <p className="mt-1 mb-5 text-muted">
          {fileSize(file.size)}
          {isLong && ". Too long to show here"}
        </p>
        <div className="flex justify-center">
          <Button disabled={busy} onClick={onOpen}>
            {file.opens ? "Open" : "Show in Finder"}
          </Button>
        </div>
      </div>
    </div>
  );
}
