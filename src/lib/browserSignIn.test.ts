import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Connection, PollResult, Profile } from "./api";
import { BrowserSignIn } from "./browserSignIn.svelte";

const work = { id: "work" } as Profile;
const home = { id: "home" } as Profile;
const connection = { id: "a" } as Connection;

describe("the browser sign-in under way", () => {
  beforeEach(() => void vi.useFakeTimers());
  afterEach(() => void vi.useRealTimers());

  let answer: PollResult;
  let polled: string[];
  let toasts: string[];
  let opened: number;
  let copy: () => Promise<unknown>;
  let start: () => Promise<{ deviceCode: string; userCode: string; verificationUri: string; interval: number; expiresIn: number; clientId: string }>;
  let signIn: BrowserSignIn;

  beforeEach(() => {
    answer = { status: "pending" };
    polled = [];
    toasts = [];
    opened = 0;
    copy = async () => {};
    start = async () => ({ deviceCode: "d", userCode: "AB-12", verificationUri: "https://x", interval: 1, expiresIn: 60, clientId: "c" });
    signIn = new BrowserSignIn({
      start: () => start(),
      poll: async (w) => (polled.push(w.profile.id), answer),
      openPage: async () => void opened++,
      copy: () => copy(),
      added: async () => {},
      toast: (kind, text) => void toasts.push(`${kind}: ${text}`),
      say: { connected: (_, p) => `connected to ${p.id}`, expired: () => "expired", denied: (m) => m, error: String },
    });
  });

  function panel(profileId: string) {
    const seen: string[] = [];
    const close = signIn.watch({ profileId, connected: (to) => void seen.push(`connected ${to}`), failed: (text) => void seen.push(text) });
    return { seen, close };
  }
  const seconds = (n: number) => vi.advanceTimersByTimeAsync(n * 1000);
  const begin = async (p = work) => {
    signIn.begin({ provider: "github", host: "github.com", ownClientId: null, profile: p });
    await seconds(0);
  };

  it("is still there, with its code, when its panel comes back", async () => {
    const first = panel("work");
    await begin();
    first.close();
    expect(signIn.of("home")).toBeNull();
    await seconds(3);
    expect(signIn.of("work")?.userCode).toBe("AB-12");
    signIn.cancel();
    expect(signIn.of("work")).toBeNull();
    polled = [];
    await seconds(5);
    expect(polled).toEqual([]);
  });

  it("connects the profile it was started in while another is open", async () => {
    await begin();
    const other = panel("home");
    answer = { status: "done", connection };
    await seconds(2);
    expect(new Set(polled)).toEqual(new Set(["work"]));
    expect(other.seen).toEqual(["connected work"]);
    expect(toasts).toEqual(["success: connected to work"]);
    expect(signIn.waiting).toBeNull();
  });

  it("says why it failed in the panel, or as a message when that is away", async () => {
    const here = panel("work");
    await begin();
    answer = { status: "denied", message: "declined" };
    await seconds(2);
    expect([here.seen, toasts]).toEqual([["declined"], []]);

    here.close();
    const other = panel("home");
    await begin();
    await seconds(2);
    expect([other.seen, toasts]).toEqual([[], ["error: declined"]]);
    expect(signIn.waiting).toBeNull();
  });

  it("knows its profile from the start until the end", async () => {
    expect(signIn.profileId).toBeNull();
    await begin(home);
    expect(signIn.profileId).toBe("home");
    answer = { status: "done", connection };
    await seconds(2);
    expect(signIn.profileId).toBeNull();
  });

  it("makes way for a new one", async () => {
    await begin(work);
    await begin(home);
    polled = [];
    await seconds(3);
    expect(polled).toEqual(["home", "home", "home"]);
    expect(signIn.of("work")).toBeNull();
  });

  it("opens no page when it was cancelled before the code came", async () => {
    const asked = start;
    start = async () => (await new Promise((r) => setTimeout(r, 2000)), asked());
    signIn.begin({ provider: "github", host: "github.com", ownClientId: null, profile: work });
    expect(signIn.startingFor("work")).toMatchObject({ provider: "github", host: "github.com" });
    expect([signIn.startingFor("home"), signIn.profileId]).toEqual([null, "work"]);
    signIn.cancel();
    await seconds(5);
    expect([opened, polled.length, signIn.waiting, signIn.starting]).toEqual([0, 0, null, null]);
  });

  it("opens the page when copying hangs, and says when it fails", async () => {
    copy = () => new Promise(() => {});
    await begin();
    expect(opened).toBe(0);
    await seconds(1);
    expect([opened, signIn.copied]).toEqual([1, null]);
    copy = () => Promise.reject(new Error("no"));
    await signIn.copy();
    expect(signIn.copied).toBe(false);
  });
});
