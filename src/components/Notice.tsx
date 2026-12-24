import type { ReactNode } from "react";

export function Notice({ children }: { children: ReactNode }) {
  return (
    <p role="alert" className="mb-5 rounded-2xl bg-failed/12 px-4 py-2.5 text-failed select-text">
      {children}
    </p>
  );
}
