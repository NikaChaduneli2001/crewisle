import { ArrowUp } from "lucide-react";
import { useLayoutEffect, useRef, useState, type ReactNode, type RefObject } from "react";
import { Eyes, Island } from "../../components/Island";
import { AttachButton, AttachedFiles } from "../attachments/Attachments";
import { FileDrop } from "../attachments/FileDrop";
import { pastedFiles, type AttachmentsState } from "../attachments/useAttachments";

interface ComposerProps {
  /** What it is for people who can't see it. */
  label: string;
  placeholder: string;
  text: string;
  onText: (text: string) => void;
  attachments: AttachmentsState;
  /** What sending does. */
  action: string;
  disabled?: boolean;
  onSend: () => void;
  /** One line until something is written, for where it lies over a terminal. */
  slim?: boolean;
  autoFocus?: boolean;
  field?: RefObject<HTMLTextAreaElement | null>;
  /** What else is chosen for the task. */
  children: ReactNode;
}

/** The island a task is written on. */
export function Composer(props: ComposerProps) {
  const { label, placeholder, text, onText, attachments, action, disabled, onSend, slim, autoFocus, children } = props;
  const [isUsed, setUsed] = useState(false);
  const own = useRef<HTMLTextAreaElement>(null);
  const field = props.field ?? own;
  const isSlim = slim && !isUsed && !text && attachments.files.length === 0;
  const lacksTask = attachments.files.length > 0 && !text.trim();
  const canSend = !disabled && !attachments.busy && !!text.trim();

  // As high as what is written, up to a point.
  useLayoutEffect(() => {
    const element = field.current;
    if (!element) return;
    element.style.height = "0";
    element.style.height = `${element.scrollHeight}px`;
  }, [text, isSlim]);

  return (
    <Island slim={isSlim}>
      <form
        aria-label={label}
        // Takes the focus when a button in it is clicked, which WebKit does not give to buttons.
        tabIndex={-1}
        className={`flex flex-wrap items-center gap-x-[18px] outline-none ${isSlim ? "py-3 pr-3.5 pl-[26px]" : "gap-y-4 py-5 pr-5 pl-7"}`}
        onSubmit={(event) => {
          event.preventDefault();
          if (canSend) onSend();
        }}
        onBlur={({ currentTarget }) => {
          // The window can lose the focus too, and gives it back to the same place.
          requestAnimationFrame(() => setUsed((used) => used && currentTarget.contains(document.activeElement)));
        }}
        onPaste={(event) => {
          const files = pastedFiles(event.clipboardData);
          if (files.length === 0) return;
          event.preventDefault();
          void attachments.paste(files);
        }}
      >
        <FileDrop hint="Drop to attach to the task" onDrop={(paths) => void attachments.add(paths)} />
        <AttachedFiles state={attachments} />
        <div className={`flex min-w-0 items-start gap-5 ${isSlim ? "flex-1" : "basis-full"}`}>
          <Eyes size={isSlim ? 24 : 28} looking={!!text} />
          <textarea
            ref={field}
            autoFocus={autoFocus}
            rows={1}
            aria-label="Task"
            placeholder={placeholder}
            value={text}
            // The focus alone does not make it grow: it gets it when an agent is opened.
            onPointerDown={() => setUsed(true)}
            onFocus={(event) => event.target.setSelectionRange(text.length, text.length)}
            onChange={(event) => onText(event.target.value)}
            onKeyDown={(event) => {
              // Return also ends a word that an input method is still putting together.
              if (event.key !== "Enter" || event.shiftKey || event.nativeEvent.isComposing) return;
              event.preventDefault();
              if (canSend) onSend();
            }}
            className={`max-h-[34vh] min-h-7 flex-1 resize-none self-center bg-transparent font-round font-medium caret-accent outline-none select-text placeholder:text-muted ${
              isSlim ? "h-7 overflow-hidden text-[17px]/7 whitespace-nowrap" : "text-[19px]/7"
            }`}
          />
        </div>
        {lacksTask && (
          <p className="basis-full pl-[54px] text-waiting">Write what it should do with what you attached.</p>
        )}
        <div className={`flex min-w-0 items-center gap-2 ${isSlim ? "" : "flex-1"}`}>
          {children}
          <AttachButton state={attachments} />
        </div>
        <button
          type="submit"
          aria-label={action}
          title={`${action} (Return). Shift-Return starts a new line`}
          disabled={!canSend}
          className={`grid shrink-0 place-items-center rounded-full bg-ink text-canvas transition-colors hover:bg-white disabled:bg-white/17 disabled:text-muted ${
            isSlim ? "-ml-2 size-9" : "size-10"
          }`}
        >
          <ArrowUp size={19} strokeWidth={2.4} aria-hidden />
        </button>
      </form>
    </Island>
  );
}
