import { useEffect, useState } from "react";

const SETTLE = 600;

/** Whether something has been there for a moment. It may come up right under a click that was meant for something else. */
export function useSettled() {
  const [settled, setSettled] = useState(false);
  useEffect(() => {
    const timer = setTimeout(() => setSettled(true), SETTLE);
    return () => clearTimeout(timer);
  }, []);
  return settled;
}
