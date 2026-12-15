import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import service from "../../src-tauri/src/accounts/service.rs?raw";
import type { Connection, PollResult } from "./api";
import api from "./api.ts?raw";
import { atMost, waitForApproval } from "./signIn";
import code from "./signIn.ts?raw";

// The page waits for a browser sign-in by comparing the backend's status names.
// A name written differently never matches, and the page waits on after the sign-in.
describe("browser sign-in", () => {
  const body = /rename_all = "camelCase", tag = "status"\)\]\s*pub enum PollView \{([\s\S]*?)\n\}/.exec(service.replace(/\r\n/g, "\n"))?.[1] ?? "";
  const sent = [...body.matchAll(/^    ([A-Z]\w*)/gm)].map((m) => m[1][0].toLowerCase() + m[1].slice(1)).sort();

  it("knows the statuses the backend sends", () => {
    const type = /export type PollResult =([\s\S]*?);\r?\n\r?\n/.exec(api)?.[1] ?? "";
    expect(sent).toContain("done");
    expect([...type.matchAll(/status: "(\w+)"/g)].map((m) => m[1]).sort()).toEqual(sent);
  });

  it("acts on every status but waiting", () => {
    const handled = [...code.matchAll(/r\.status === "(\w+)"/g)].map((m) => m[1]).sort();
    expect([...new Set(handled)]).toEqual(sent.filter((s) => s !== "pending"));
  });
});

describe("waiting for the approval", () => {
  beforeEach(() => void vi.useFakeTimers());
  afterEach(() => void vi.useRealTimers());

  const connection = { id: "a" } as Connection;
  /** Answers in turn, the last one for good; `at` has the second of each question. */
  function asked(...answers: PollResult[]) {
    const from = Date.now();
    const at: number[] = [];
    const poll = async () => {
      at.push((Date.now() - from) / 1000);
      return answers[Math.min(at.length, answers.length) - 1];
    };
    return { at, poll };
  }
  const five = { interval: 5, expiresIn: 60 };

  it("ends with the approval", async () => {
    const q = asked({ status: "pending" }, { status: "done", connection });
    const r = waitForApproval(five, q.poll, () => true);
    await vi.advanceTimersByTimeAsync(60_000);
    expect(await r).toEqual({ status: "done", connection });
    expect(q.at).toEqual([5, 10]);
  });

  it("ends when it is declined or the code runs out", async () => {
    const no = waitForApproval(five, asked({ status: "denied", message: "no" }).poll, () => true);
    const late = waitForApproval(five, asked({ status: "pending" }).poll, () => true);
    await vi.advanceTimersByTimeAsync(70_000);
    expect(await no).toEqual({ status: "denied", message: "no" });
    expect(await late).toEqual({ status: "expired" });
  });

  it("asks less often when told to", async () => {
    const q = asked({ status: "slowDown" }, { status: "pending" });
    waitForApproval(five, q.poll, () => true);
    await vi.advanceTimersByTimeAsync(26_000);
    expect(q.at).toEqual([5, 15, 25]);
  });

  it("a cancelled sign-in asks no more when the next one starts", async () => {
    let attempt = 1;
    const [first, second] = [asked({ status: "pending" }), asked({ status: "pending" })];
    const old = waitForApproval(five, first.poll, () => attempt === 1);
    await vi.advanceTimersByTimeAsync(7_000);
    attempt = 2;
    waitForApproval(five, second.poll, () => attempt === 2);
    await vi.advanceTimersByTimeAsync(20_000);
    expect(await old).toBeNull();
    expect(first.at).toEqual([5]);
    expect(second.at).toHaveLength(4);
  });

  it("tells of an approval that arrives while it is cancelled", async () => {
    let current = true;
    const r = waitForApproval(five, async () => ((current = false), { status: "done", connection }), () => current);
    await vi.advanceTimersByTimeAsync(5_000);
    expect(await r).toEqual({ status: "done", connection });
  });

  it("goes on when copying never ends", async () => {
    let on = false;
    atMost(1000, new Promise(() => {})).then(() => (on = true));
    await vi.advanceTimersByTimeAsync(1000);
    expect(on).toBe(true);
  });
});
