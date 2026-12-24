import { getCurrentWebview } from "@tauri-apps/api/webview";
import { useEffect, useRef, useState } from "react";

/** Takes files dropped anywhere on the window, and says so while they are held over it. */
export function FileDrop({ hint, onDrop }: { hint: string; onDrop: (paths: string[]) => void }) {
  const [over, setOver] = useState(false);
  const drop = useRef(onDrop);
  drop.current = onDrop;

  useEffect(() => {
    const listening = getCurrentWebview().onDragDropEvent(({ payload }) => {
      // Text can be dragged over the window too, and has no files.
      if (payload.type === "enter") setOver(payload.paths.length > 0);
      if (payload.type === "leave" || payload.type === "drop") setOver(false);
      if (payload.type === "drop" && payload.paths.length > 0) drop.current(payload.paths);
    });
    return () => void listening.then((stop) => stop());
  }, []);

  if (!over) return null;
  return (
    <div className="pointer-events-none fixed inset-2 z-30 grid place-items-center rounded-xl border-2 border-dashed border-accent bg-canvas/80">
      <p className="text-[15px] font-medium">{hint}</p>
    </div>
  );
}
