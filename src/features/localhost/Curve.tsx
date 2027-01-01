import { useId } from "react";

interface Props {
  /** Each with its time, the oldest first. */
  points: readonly (readonly [number, number])[];
  /** The times at its left and right end. */
  from: number;
  to: number;
  /** What its upper edge stands for. */
  top: number;
  height: number;
  color: string;
  label: string;
  lines?: boolean;
}

const WIDTH = 1000;
/** When nobody looked for longer than this, such as while the Mac was asleep, nothing is known in between. */
const GAP = 90_000;

/** How much was used over a time. It is as wide as its place. */
export function Curve({ points, from, to, top, height, color, label, lines }: Props) {
  const fill = useId();
  const x = (at: number) => ((at - from) / (to - from)) * WIDTH;
  const y = (value: number) => height - 1.5 - Math.min(1, value / top) * (height - 4);

  const parts: (readonly [number, number])[][] = [];
  for (const point of points) {
    if (point[0] < from) continue;
    const before = parts.at(-1)?.at(-1);
    if (!before || point[0] - before[0] > GAP) parts.push([point]);
    else parts.at(-1)!.push(point);
  }
  const line = (part: (readonly [number, number])[]) =>
    part.map(([at, value], index) => `${index ? "L" : "M"}${x(at).toFixed(1)} ${y(value).toFixed(1)}`).join("");

  return (
    <svg
      role="img"
      aria-label={label}
      width="100%"
      height={height}
      viewBox={`0 0 ${WIDTH} ${height}`}
      preserveAspectRatio="none"
      className="block"
    >
      <linearGradient id={fill} x1="0" x2="0" y1="0" y2="1">
        <stop stopColor={color} stopOpacity=".28" />
        <stop offset="1" stopColor={color} stopOpacity="0" />
      </linearGradient>
      {lines &&
        [0.25, 0.5, 0.75].map((share) => (
          <line key={share} x2={WIDTH} y1={height * share} y2={height * share} stroke="#ffffff0d" vectorEffect="non-scaling-stroke" />
        ))}
      {parts.map((part) => (
        <g key={part[0]![0]}>
          <path d={`${line(part)}L${x(part.at(-1)![0])} ${height}L${x(part[0]![0])} ${height}Z`} fill={`url(#${fill})`} />
          {/* One point alone would be no line, so it is as long as a dot is wide. */}
          <path
            d={part.length > 1 ? line(part) : `${line(part)}h3`}
            fill="none"
            stroke={color}
            strokeWidth="1.6"
            strokeLinejoin="round"
            strokeLinecap="round"
            vectorEffect="non-scaling-stroke"
          />
        </g>
      ))}
    </svg>
  );
}
