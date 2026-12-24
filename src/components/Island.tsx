import { useEffect, useRef, type ReactNode } from "react";

interface EyesProps {
  /** How high they are, in pixels. */
  size: number;
  /** They look at what is written beside them. */
  looking?: boolean;
}

/** The eyes of the logo. They blink now and then, as on the island at the top of the screen. */
export function Eyes({ size, looking }: EyesProps) {
  const eyes = useRef<HTMLSpanElement>(null);

  useEffect(() => {
    if (window.matchMedia?.("(prefers-reduced-motion: reduce)").matches) return;
    let timer = 0;
    const blinkLater = () => {
      timer = window.setTimeout(
        () => {
          if (!document.hidden) {
            const lids = [{ transform: "scaleY(1)" }, { transform: "scaleY(0.08)" }, { transform: "scaleY(1)" }];
            eyes.current
              ?.querySelectorAll("i")
              .forEach((eye) => eye.animate?.(lids, { duration: 180, easing: "ease-in-out" }));
          }
          blinkLater();
        },
        2800 + Math.random() * 4200,
      );
    };
    blinkLater();
    return () => clearTimeout(timer);
  }, []);

  const eye = {
    width: size * 0.58,
    height: size,
    boxShadow: `0 0 ${size * 0.6}px rgb(255 248 238 / 0.3)`,
  };
  return (
    <span
      ref={eyes}
      aria-hidden
      className="flex shrink-0 transition-transform duration-300"
      style={{ gap: size * 0.44, transform: looking ? `translateX(${size * 0.12}px)` : undefined }}
    >
      <i className="rounded-[50%] bg-ink" style={eye} />
      <i className="rounded-[50%] bg-ink" style={eye} />
    </span>
  );
}

interface IslandProps {
  /** Something waits for an answer. */
  warm?: boolean;
  /** One line high, with round ends. */
  slim?: boolean;
  children: ReactNode;
}

export const Island = ({ warm, slim, children }: IslandProps) => (
  <div
    className={`island isolate ${warm ? "is-warm" : ""}`}
    style={{ "--round": slim ? "33px" : "38px" } as React.CSSProperties}
  >
    <div>{children}</div>
  </div>
);

/** The light around an island, over whatever is behind it. */
export const Sky = ({ warm }: { warm?: boolean }) => (
  <div aria-hidden className={`sky pointer-events-none absolute inset-x-0 bottom-0 h-72 ${warm ? "is-warm" : ""}`} />
);
