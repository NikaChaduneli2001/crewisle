import { Columns2, Rows2 } from "lucide-react";
import { Segments } from "../../components/Controls";

export type Layout = "split" | "unified";

/** Whether a file before and after stand beside each other or one below the other. */
export const LayoutChoice = ({ value, onChange }: { value: Layout; onChange: (layout: Layout) => void }) => (
  <Segments
    label="Layout"
    value={value}
    onChange={onChange}
    options={[
      { value: "split", label: <><Columns2 size={14} aria-hidden /> Split</> },
      { value: "unified", label: <><Rows2 size={14} aria-hidden /> Unified</> },
    ]}
  />
);
