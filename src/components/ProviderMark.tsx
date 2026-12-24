import { useId } from "react";
import type { Provider } from "../types";

/** What each calls itself, its tool, and the account one signs in with. */
export const PROVIDERS: Record<Provider, { name: string; tool: string; login: string }> = {
  claude: { name: "Claude", tool: "Claude Code", login: "Claude" },
  codex: { name: "Codex", tool: "Codex", login: "ChatGPT" },
};

/** The same characters as on the island. They are drawn in `macos-overlay/Figures.swift` too. */
export function ProviderMark({ provider, size = 14 }: { provider: Provider; size?: number }) {
  const gradient = useId();
  const frame = { height: size, role: "img", "aria-label": PROVIDERS[provider].name, className: "shrink-0" };
  if (provider === "claude") {
    return (
      <svg {...frame} viewBox="0 -1 16 12">
        <path
          fill="#df7a60"
          fillRule="evenodd"
          d="M2 0H14V4H16V6H14V8H13V10H12V8H11V10H10V8H6V10H5V8H4V10H3V8H2V6H0V4H2ZM4 2V4H5V2ZM11 2V4H12V2Z"
        />
      </svg>
    );
  }
  return (
    <svg {...frame} viewBox="-4 0 32 24">
      <linearGradient id={gradient} gradientUnits="userSpaceOnUse" x1="0" x2="0" y1="0" y2="24">
        <stop stopColor="#b1a7ff" />
        <stop offset=".5" stopColor="#7a9dff" />
        <stop offset="1" stopColor="#4e57ff" />
      </linearGradient>
      {/* Six circles that all meet in the middle. */}
      <g fill={`url(#${gradient})`}>
        {[15, 75, 135, 195, 255, 315].map((degrees) => {
          const angle = (degrees * Math.PI) / 180;
          return <circle key={degrees} r="6.1" cx={12 + 6.1 * Math.cos(angle)} cy={12 + 6.1 * Math.sin(angle)} />;
        })}
      </g>
      <path
        d="M6.6 8.7 8.5 12.1 6.6 15.4M12.8 15.4H17.5"
        fill="none"
        stroke="#fff"
        strokeWidth="2"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </svg>
  );
}
