import { ArrowUp } from "lucide-react";
import { useEffect, useLayoutEffect, useRef, useState, type ReactNode, type RefObject } from "react";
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
  children?: ReactNode;
  /** The same, but only while it is written, where one line has no room for all of it. */
  more?: ReactNode;
  /** Stands below the island while it is written. */
  below?: ReactNode;
  /** Each new one opens the island and puts the cursor in it. */
  summons?: object;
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

  // Only one line of the island is the text. Whatever else in it is used, the cursor stays in the
  // text, or what is written next would be lost.
  const write = () => field.current?.focus();
  const { summons } = props;
  useEffect(() => {
    if (!summons) return;
    setUsed(true);
    field.current?.focus();
  }, [summons, field]);
  const onMouseDown = (event: React.MouseEvent) => {
    const target = event.target as Element;
    if (target.closest("textarea, input, select, [role=alert]")) return;
    event.preventDefault();
    write();
    if (!target.closest("button")) setUsed(true);
  };
  const onKeyDown = ({ target, currentTarget, key, metaKey, ctrlKey }: React.KeyboardEvent) => {
    const isMenu = target instanceof HTMLSelectElement;
    // A menu that was closed keeps the focus, and a letter would choose something else in it.
    if ((isMenu ? key !== " " : target === currentTarget) && key.length === 1 && !metaKey && !ctrlKey) write();
    // The name of a model was written.
    if (target instanceof HTMLInputElement && (key === "Enter" || key === "Escape")) requestAnimationFrame(write);
  };

  return (
    <form
      aria-label={label}
      // Takes the focus when a message in it is selected.
      tabIndex={-1}
      className="outline-none"
      onSubmit={(event) => {
        event.preventDefault();
        if (canSend) onSend();
      }}
      onMouseDown={onMouseDown}
      onKeyDown={onKeyDown}
      onChange={(event) => {
        if (!((event.target as Element) instanceof HTMLSelectElement)) return;
        write();
        if (props.below) setUsed(true); // It says what comes of the choice.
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
      <Island slim={isSlim}>
        <div
          className={`flex flex-wrap items-center gap-x-[18px] ${isSlim ? "py-3 pr-3.5 pl-[26px]" : "gap-y-4 py-5 pr-5 pl-7"}`}
        >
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
            {!isSlim && props.more}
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
        </div>
      </Island>
      {!isSlim && props.below}
    </form>
  );
}
