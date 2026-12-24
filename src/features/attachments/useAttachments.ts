import { useCallback, useEffect, useRef, useState } from "react";
import { useAction } from "../../hooks/useAction";
import { attachFiles, attachPasted, releaseFiles } from "../../services/backend";
import type { Attachment } from "../../types";

const ids = (files: Attachment[]) => files.map((file) => file.id);

/** What the file is made of, as text that a command can carry. */
const encode = (file: File) =>
  new Promise<string>((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(String(reader.result).split(",")[1] ?? "");
    reader.onerror = () => reject(reader.error);
    reader.readAsDataURL(file);
  });

export async function holdPasted(files: File[]) {
  const held: Attachment[] = [];
  try {
    for (const file of files) held.push(await attachPasted(file.name, await encode(file)));
  } catch (cause) {
    void releaseFiles(ids(held));
    throw cause;
  }
  return held;
}

/**
 * Pictures and files in the clipboard. Office programs add a picture of the text that was
 * copied, and there the text is what is wanted.
 */
export function pastedFiles(clipboard: DataTransfer) {
  const files = [...clipboard.files];
  const text = clipboard.getData("text/plain").trim();
  const names = files.map((file) => file.name);
  const isText = text && !text.split(/[\n\r]+/).every((line) => names.some((name) => line.endsWith(name)));
  return isText ? [] : files;
}

/** The files that wait to be sent with a task. The backend holds copies and lets go of what is not sent. */
export function useAttachments() {
  const [files, setFiles] = useState<Attachment[]>([]);
  const { run, error, busy } = useAction();
  const now = useRef({ files, sending: false, gone: false });
  now.current.files = files;

  const release = (released: Attachment[]) => {
    if (released.length > 0) void releaseFiles(ids(released));
  };

  useEffect(() => {
    const state = now.current;
    state.gone = false;
    return () => {
      state.gone = true;
      if (!state.sending) release(state.files);
    };
  }, []);

  const hold = useCallback(
    (take: () => Promise<Attachment[]>) =>
      run(async () => {
        const held = await take();
        if (now.current.gone) release(held);
        else setFiles((before) => [...before, ...held]);
      }),
    [run],
  );

  const clear = () => {
    release(files);
    setFiles([]);
  };

  return {
    files,
    error,
    busy,
    add: (paths: string[]) => hold(() => attachFiles(paths)),
    paste: (pasted: File[]) => hold(() => holdPasted(pasted)),
    remove: (file: Attachment) => {
      release([file]);
      setFiles((before) => before.filter((it) => it !== file));
    },
    clear,
    /** The form may close while the files are on their way, and must not take them back then. */
    send: async (give: (ids: string[]) => Promise<unknown>) => {
      now.current.sending = true;
      try {
        await give(ids(files));
      } finally {
        now.current.sending = false;
        if (now.current.gone) release(files);
      }
    },
  };
}

export type AttachmentsState = ReturnType<typeof useAttachments>;
