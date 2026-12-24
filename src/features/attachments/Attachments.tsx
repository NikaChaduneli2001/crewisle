import { open } from "@tauri-apps/plugin-dialog";
import { FileText, Paperclip, X } from "lucide-react";
import type { AttachmentsState } from "./useAttachments";

const UNITS = ["byte", "kilobyte", "megabyte"] as const;

export function fileSize(bytes: number) {
  const step = bytes < 1000 ? 0 : bytes < 999_500 ? 1 : 2;
  const format = { style: "unit", unit: UNITS[step], maximumFractionDigits: step === 2 ? 1 : 0 } as const;
  return new Intl.NumberFormat(undefined, format).format(bytes / 1000 ** step);
}

/** What goes with a task. */
export function AttachedFiles({ state }: { state: AttachmentsState }) {
  if (!state.error && state.files.length === 0) return null;
  return (
    <div className="basis-full pl-12">
      {state.error && (
        <p role="alert" className="mb-2 text-failed select-text">
          {state.error}
        </p>
      )}
      {state.files.length > 0 && (
        <>
          <ul aria-label="Attached files" className="flex max-h-40 flex-wrap gap-3 overflow-y-auto pt-1.5">
            {state.files.map((file) => (
              <li key={file.id} className="relative flex h-15 items-center gap-2.5 rounded-xl bg-white/7 pr-4 text-[13px]">
                {file.preview ? (
                  <img src={file.preview} alt="" className="h-full w-17 rounded-l-xl object-cover" />
                ) : (
                  <span className="pl-3.5 text-accent">
                    <FileText size={18} strokeWidth={1.7} aria-hidden />
                  </span>
                )}
                <span className="max-w-44 min-w-0">
                  <span className="block truncate font-medium" title={file.name}>
                    {file.name}
                  </span>
                  <span className="block text-faint">{fileSize(file.size)}</span>
                </span>
                <button
                  type="button"
                  aria-label={`Remove ${file.name}`}
                  onClick={() => state.remove(file)}
                  className="absolute -top-1.5 -right-1.5 grid size-5 place-items-center rounded-full bg-[#2b3347] ring-2 ring-void hover:bg-[#3b4560]"
                >
                  <X size={11} strokeWidth={2.6} aria-hidden />
                </button>
              </li>
            ))}
          </ul>
          <p className="mt-2 text-faint">The copies are deleted when the session ends.</p>
        </>
      )}
    </div>
  );
}

export function AttachButton({ state }: { state: AttachmentsState }) {
  const choose = async () => {
    const paths = await open({ multiple: true, title: "Attach files" });
    if (paths) await state.add(paths);
  };
  return (
    <button
      type="button"
      aria-label="Attach files…"
      title="Attach files. You can also drop or paste them"
      disabled={state.busy}
      onClick={() => void choose()}
      className="grid h-[30px] w-10 shrink-0 place-items-center rounded-full bg-white/7 hover:bg-white/12 disabled:opacity-50"
    >
      <Paperclip size={15} aria-hidden />
    </button>
  );
}
