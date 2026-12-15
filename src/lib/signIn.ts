// Waiting for a browser sign-in to be approved on the website. Apart from the
// page, so it can be tested.
import type { PollResult } from "./api";

export type Answer = Extract<PollResult, { status: "done" | "denied" }> | { status: "expired" };

const sleep = (ms: number) => new Promise<void>((r) => setTimeout(r, ms));

/**
 * Ask until there is an answer. `current` says whether this sign-in is still the one
 * on screen; once it isn't, this stops and gives null. The exception is an approval that
 * arrives just then: the account is already connected, so the caller has to hear of it.
 */
export async function waitForApproval(
  code: { interval: number; expiresIn: number },
  poll: () => Promise<PollResult>,
  current: () => boolean,
): Promise<Answer | null> {
  let wait = code.interval * 1000;
  const deadline = Date.now() + code.expiresIn * 1000;
  while (Date.now() < deadline) {
    await sleep(wait);
    if (!current()) return null;
    const r = await poll();
    if (r.status === "done") return r;
    if (!current()) return null;
    if (r.status === "denied") return r;
    if (r.status === "slowDown") wait += 5000;
  }
  return { status: "expired" };
}

/** Wait for something that may never finish, but no longer than this. */
export const atMost = (ms: number, what: Promise<unknown>): Promise<unknown> => Promise.race([what, sleep(ms)]);
