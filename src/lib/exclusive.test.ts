import { describe, expect, it } from "vitest";
import { exclusive } from "./exclusive";

function deferred<T>() {
  let resolve!: (v: T) => void;
  let reject!: (e: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

describe("exclusive", () => {
  it("ignores calls while a run is pending", async () => {
    const d = deferred<string>();
    let calls = 0;
    const run = exclusive(async () => {
      calls++;
      return d.promise;
    });
    const first = run();
    expect(run.isRunning()).toBe(true);
    expect(await run()).toBeUndefined();
    expect(calls).toBe(1);
    d.resolve("done");
    expect(await first).toBe("done");
    expect(run.isRunning()).toBe(false);
  });

  it("allows a new run after the previous one finishes", async () => {
    let calls = 0;
    const run = exclusive(async (n: number) => {
      calls++;
      return n * 2;
    });
    expect(await run(1)).toBe(2);
    expect(await run(2)).toBe(4);
    expect(calls).toBe(2);
  });

  it("releases the lock when the action throws", async () => {
    const run = exclusive(async () => {
      throw new Error("boom");
    });
    await expect(run()).rejects.toThrow("boom");
    expect(run.isRunning()).toBe(false);
    await expect(run()).rejects.toThrow("boom");
  });
});
