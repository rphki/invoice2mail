let tail = Promise.resolve();

/** Runs work after the previous CLI command has finished. */
export function enqueueCli<T>(work: () => Promise<T>): Promise<T> {
  const run = tail.then(work, work);
  tail = run.then(
    () => undefined,
    () => undefined,
  );
  return run;
}
