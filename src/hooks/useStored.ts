import { useState } from "react";

/** A choice that is still the same when the app is opened again. */
export function useStored<T extends string>(key: string, options: readonly [T, ...T[]]) {
  const [value, setValue] = useState<T>(() => options.find((option) => option === localStorage.getItem(key)) ?? options[0]);
  const choose = (next: T) => {
    setValue(next);
    localStorage.setItem(key, next);
  };
  return [value, choose] as const;
}
