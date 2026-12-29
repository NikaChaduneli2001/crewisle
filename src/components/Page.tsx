import { ChevronLeft } from "lucide-react";
import type { ReactNode } from "react";
import { Sky } from "./Island";
import { Notice } from "./Notice";

interface TopProps {
  /** What the page is, or the way back from it. */
  children: ReactNode;
  action?: ReactNode;
}

/** The top of the window: beside its own buttons on the left, before the pages on the right. */
export const Top = ({ children, action }: TopProps) => (
  <header data-tauri-drag-region className="flex h-13 shrink-0 items-center gap-6 pr-60 pl-23">
    <div data-tauri-drag-region className="flex min-w-0 flex-1 items-center">
      {children}
    </div>
    {action && <div className="flex shrink-0 items-center gap-1.5">{action}</div>}
  </header>
);

interface PageProps {
  title: string;
  /** Leads back to the page that this one belongs to, in place of the title. */
  back?: ReactNode;
  action?: ReactNode;
  error?: string;
  /** Stays at the left while the rest is scrolled. */
  aside?: ReactNode;
  /** Stays below the rest, as wide as it. */
  footer?: ReactNode;
  children: ReactNode;
}

export function Page({ title, back, action, error, aside, footer, children }: PageProps) {
  const content = (
    <>
      {error && <Notice>{error}</Notice>}
      {children}
    </>
  );
  return (
    <div className="relative flex h-full flex-col">
      {footer && <Sky />}
      <Top action={action}>
        {back ?? (
          <h1 data-tauri-drag-region className="truncate font-round text-[16px] font-semibold">
            {title}
          </h1>
        )}
      </Top>
      <div
        className={`relative min-h-0 flex-1 overflow-y-auto ${
          footer ? "[mask-image:linear-gradient(to_bottom,black_calc(100%-28px),transparent)]" : ""
        }`}
      >
        {aside ? (
          <div className="mx-auto grid max-w-[980px] grid-cols-[186px_minmax(0,1fr)] gap-10 px-10 pt-5 pb-14 wide:max-w-[1160px]">
            <div className="sticky top-5 self-start">{aside}</div>
            <div>{content}</div>
          </div>
        ) : (
          <div className="mx-auto max-w-[860px] px-10 pt-5 pb-14 wide:max-w-[1080px]">{content}</div>
        )}
      </div>
      {footer && (
        <div className="relative mx-auto w-full max-w-[860px] shrink-0 px-10 pt-3 wide:max-w-[1080px]">{footer}</div>
      )}
    </div>
  );
}

export function Back({ to, onClick }: { to: string; onClick: () => void }) {
  return (
    <button
      type="button"
      onClick={onClick}
      className="-ml-1.5 flex items-center gap-1 rounded-lg py-1 pr-2 font-round text-[16px] font-semibold text-muted hover:text-ink"
    >
      <ChevronLeft size={16} strokeWidth={2.2} className="text-faint" aria-hidden />
      {to}
    </button>
  );
}

export function Section({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section className="mt-9 first:mt-0">
      <h2 className="mb-2.5 px-1.5 font-round text-[15px] font-semibold">{title}</h2>
      {children}
    </section>
  );
}

export function Empty({ title, children }: { title: string; children: ReactNode }) {
  return (
    <div className="px-1.5 py-4">
      <p className="font-round text-[18px] font-semibold">{title}</p>
      <p className="mt-1.5 max-w-prose text-[14px] text-muted">{children}</p>
    </div>
  );
}

interface SideItem {
  id: string;
  name: string;
  /** Belongs to the one above it. */
  inner?: boolean;
  note?: ReactNode;
}

/** A list at the left that chooses what is shown beside it. */
export function SideList({
  label,
  items,
  chosen,
  onChoose,
}: {
  label: string;
  items: SideItem[];
  chosen: string;
  onChoose: (id: string) => void;
}) {
  return (
    <nav aria-label={label} className="space-y-0.5">
      {items.map(({ id, name, inner, note }) => (
        <button
          key={id}
          type="button"
          aria-current={id === chosen || undefined}
          onClick={() => onChoose(id)}
          className={`flex w-full items-center gap-2 rounded-xl py-[7px] pr-3 text-left ${inner ? "pl-7" : "pl-3"} ${
            id === chosen ? "bg-white/8 text-ink" : "text-muted hover:bg-white/4 hover:text-ink"
          }`}
        >
          <span className="flex-1 truncate">{name}</span>
          {note}
        </button>
      ))}
    </nav>
  );
}
