import { useState } from "react";
import { Choice, NameField } from "../../components/Controls";
import type { Effort } from "../../types";
import { EFFORTS, nextLower, type Models } from "./models";

const OTHER = "other…";

interface Props<T> {
  models: Models;
  label?: string;
  value: T | null;
  disabled?: boolean;
  onChange: (value: T | null) => void;
}

interface ModelProps extends Props<string> {
  /** What it is called when no model is chosen. */
  none?: string;
}

export function ModelChoice({ models, value, none = "Default model", onChange, ...rest }: ModelProps) {
  const [naming, setNaming] = useState(false);
  if (naming) {
    return (
      <NameField
        label="Full name of the model"
        placeholder={models.example}
        initial={value ?? ""}
        onCancel={() => setNaming(false)}
        onSubmit={(name) => {
          setNaming(false);
          onChange(name);
        }}
      />
    );
  }
  const isListed = !value || models.groups.some(([, entries]) => entries.some(([model]) => model === value));
  return (
    <Choice<string>
      {...rest}
      value={value ?? ""}
      options={[["", none], ...(isListed ? [] : [[value, value] as const])]}
      groups={models.groups}
      last={[OTHER, "Another model…"]}
      onChange={(model) => (model === OTHER ? setNaming(true) : onChange(model || null))}
    />
  );
}

interface EffortProps extends Props<Effort> {
  model: string | null;
  /** Stands by itself, without a text beside it that says what it is. */
  alone?: boolean;
}

/** How hard an agent thinks, in the levels its model has. */
export function EffortChoice({ models, model, value, alone, disabled, onChange, ...rest }: EffortProps) {
  const levels = models.efforts(model);
  const lower = value && nextLower(value, levels);
  const lacking =
    value && !levels.includes(value)
      ? [[value, lower ? `${EFFORTS[value]}, runs as ${EFFORTS[lower]}` : EFFORTS[value]] as const]
      : [];
  return levels.length ? (
    <Choice<Effort | "">
      {...rest}
      disabled={disabled}
      value={value ?? ""}
      shown={alone && value && lacking.length === 0 ? `${EFFORTS[value]} effort` : undefined}
      options={[["", "Default effort"], ...levels.map((level) => [level, EFFORTS[level]] as const), ...lacking]}
      onChange={(level) => onChange(level || null)}
    />
  ) : (
    <Choice {...rest} disabled value="" options={[["", "Has no effort levels"]]} onChange={() => {}} />
  );
}
