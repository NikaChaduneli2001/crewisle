const PAUSE = 1000;

/** The same, but not more often than once a second. An agent at work reports many steps, and each look at its folder takes a moment. */
export function paced<T>(load: () => Promise<T>) {
  let next = 0;
  const run = async () => {
    const wait = next - Date.now();
    if (wait > 0) await new Promise((resolve) => setTimeout(resolve, wait));
    next = Date.now() + PAUSE;
    return load();
  };
  /** The next look does not wait. What a person did themselves is to be seen at once. */
  run.hurry = () => {
    next = 0;
  };
  return run;
}
