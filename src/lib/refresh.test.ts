import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { api, type RepoStatus } from "./api";
import { app } from "./store.svelte";

describe("a refresh the user asks for", () => {
  let reads: ((list: RepoStatus[]) => void)[];

  beforeEach(() => {
    vi.useFakeTimers();
    reads = [];
    app.toasts = [];
    vi.spyOn(app, "loadProfiles").mockResolvedValue(undefined);
    vi.spyOn(app, "loadConnections").mockResolvedValue(undefined);
    vi.spyOn(api, "repoStatuses").mockImplementation(() => new Promise((done) => void reads.push(done)));
  });
  afterEach(() => {
    vi.restoreAllMocks();
    vi.useRealTimers();
  });

  it("runs once, however often it is asked for meanwhile", async () => {
    const before = app.version;
    const all = Array.from({ length: 8 }, () => app.refresh());
    await vi.advanceTimersByTimeAsync(0);
    expect(reads.length).toBe(1);
    reads.forEach((done) => done([]));
    await Promise.all(all);
    expect([app.version - before, app.toasts.length, app.refreshing]).toEqual([1, 1, false]);
  });

  it("can be asked for again afterwards, and still shows one message", async () => {
    for (let i = 0; i < 2; i++) {
      const one = app.refresh();
      await vi.advanceTimersByTimeAsync(0);
      reads[i]([]);
      await one;
    }
    expect([reads.length, app.toasts.length]).toEqual([2, 1]);
  });
});
