import type { PointerEvent } from "react";
import { zoom } from "./zoom";

/**
 * Follows the mouse from where it was pressed on a handle, until it is let go. It is measured on
 * the screen, and what moves with it within the page.
 */
export function drag({ currentTarget: handle, pointerId, clientX, clientY }: PointerEvent, moved: (right: number, down: number) => void) {
  const scale = zoom();
  handle.setPointerCapture(pointerId);
  const onMove = (event: Event) => {
    const { clientX: x, clientY: y } = event as globalThis.PointerEvent;
    moved((x - clientX) / scale, (y - clientY) / scale);
  };
  handle.addEventListener("pointermove", onMove);
  handle.addEventListener("lostpointercapture", () => handle.removeEventListener("pointermove", onMove), { once: true });
}
