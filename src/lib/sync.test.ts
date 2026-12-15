import { describe, expect, it } from "vitest";
import type { Divergence } from "./api";
import { forceOffered, lostCount, pullNeedsChoice, pushNeedsChoice, suggested } from "./sync";

const d = (replaced: boolean[], count = replaced.length, mineCount = 1): Divergence => ({
  branch: "main",
  remote: "origin",
  target: "main",
  localSha: "a",
  remoteSha: "b",
  mine: [],
  mineCount,
  theirs: replaced.map((r, i) => ({ sha: String(i), author: "A", time: 0, subject: "s", replaced: r, messageLost: false })),
  theirsCount: count,
  dirty: false,
});

describe("sync", () => {
  it("recognises a push the remote is ahead of, and no other refusal", () => {
    expect(pushNeedsChoice(" ! [rejected]        main -> main (non-fast-forward)\nerror: failed")).toBe(true);
    expect(pushNeedsChoice(" ! [rejected]        main -> main (fetch first)")).toBe(true);
    expect(pushNeedsChoice(" ! [remote rejected] main -> main (protected branch hook declined)")).toBe(false);
    expect(pushNeedsChoice(" ! [rejected] v1 -> v1 (already exists)")).toBe(false);
  });
  it("recognises a pull that needs merge or rebase", () => {
    expect(pullNeedsChoice("fatal: Need to specify how to reconcile divergent branches.")).toBe(true);
    expect(pullNeedsChoice("fatal: Not possible to fast-forward, aborting.")).toBe(true);
    expect(pullNeedsChoice("CONFLICT (content): Merge conflict in a.txt")).toBe(false);
  });
  it("suggests replacing the remote only when nothing is lost", () => {
    expect(suggested(d([true, true]), "push")).toBe("force");
    expect(suggested(d([true, false]), "push")).toBe("rebase");
    expect(suggested(d([false]), "pull")).toBe("merge");
    expect(suggested(d([true], 1, 0), "push")).toBe("rebase");
  });
  it("offers a force push while pulling only when it is harmless", () => {
    expect(forceOffered(d([false]), "push")).toBe(true);
    expect(forceOffered(d([false]), "pull")).toBe(false);
    expect(forceOffered(d([true]), "pull")).toBe(true);
    const feature = { ...d([true]), branch: "feature" };
    expect(forceOffered(feature, "pull")).toBe(false);
    expect(suggested(feature, "pull")).toBe("merge");
  });
  it("counts commits too many to list as lost", () => {
    expect(lostCount(d([true], 150))).toBe(149);
  });
});
