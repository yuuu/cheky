/**
 * Wrap an async action so it cannot run concurrently: calls made while a previous run
 * is still pending are ignored (resolve to `undefined`). Used for save / copy / drag so
 * that e.g. repeated ⌘S presses don't stack up several save dialogs.
 */
export function exclusive<A extends unknown[], R>(fn: (...args: A) => Promise<R>) {
  let running = false;
  const run = async (...args: A): Promise<R | undefined> => {
    if (running) return undefined;
    running = true;
    try {
      return await fn(...args);
    } finally {
      running = false;
    }
  };
  return Object.assign(run, { isRunning: () => running });
}
