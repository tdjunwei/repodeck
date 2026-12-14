import { describe, expect, it } from "vitest";
import { dropOnBranch, dropOnCommit, type Ref } from "./dropActions";

const dev: Ref = { name: "development", remote: false, sha: "d".repeat(40), upstream: "origin/development" };
const staging: Ref = { name: "staging", remote: false, sha: "s".repeat(40), upstream: "origin/staging" };
const originStaging: Ref = { name: "origin/staging", remote: true, sha: "o".repeat(40), upstream: null };
const originDev: Ref = { name: "origin/development", remote: true, sha: "p".repeat(40), upstream: null };

const labels = (items: ReturnType<typeof dropOnBranch>) => items.filter((i) => i.label).map((i) => i.label);

describe("dropOnBranch", () => {
  it("offers the GitKraken set when dragging the checked-out branch onto another local branch", () => {
    const items = dropOnBranch(dev, staging, { head: "development" });
    expect(labels(items)).toEqual([
      "Fast-forward development to staging",
      "Merge staging into development",
      "Rebase development onto staging",
      "Push development to origin/staging",
      "Soft — keep all changes staged",
      "Mixed — keep changes in the working tree",
      "Hard — discard all changes",
      "Start a pull request to origin/staging from origin/development",
    ]);
    expect(items.every((i) => !i.blockedBy)).toBe(true);
    const merge = items.find((i) => i.label?.startsWith("Merge"))!;
    expect(merge.op).toEqual({ kind: "git", action: "merge", args: ["development", "staging"] });
    const push = items.find((i) => i.label?.startsWith("Push"))!;
    expect(push.op).toEqual({ kind: "git", action: "pushTo", args: ["development", "origin/staging"] });
    expect(push.confirm).toBeTruthy();
  });

  it("blocks merge/rebase/reset and offers checkout when the dragged branch is not checked out", () => {
    const items = dropOnBranch(dev, staging, { head: "staging" });
    expect(items[0].label).toBe("Checkout development");
    expect(items.find((i) => i.label?.startsWith("Merge"))!.blockedBy).toBe("checkout development first");
    expect(items.find((i) => i.label?.startsWith("Fast-forward"))!.blockedBy).toBeUndefined();
  });

  it("treats the local branch as the one being changed when a remote branch is dragged onto it", () => {
    const items = dropOnBranch(originStaging, dev, { head: "development" });
    expect(labels(items)).toContain("Merge origin/staging into development");
    expect(labels(items)).toContain("Fast-forward development to origin/staging");
    expect(labels(items).some((l) => l?.startsWith("Push"))).toBe(false);
  });

  it("only offers a pull request between two remote branches", () => {
    const items = dropOnBranch(originDev, originStaging, { head: "development" });
    expect(items).toHaveLength(1);
    expect(items[0].op).toEqual({ kind: "pr", base: "origin/staging", head: "origin/development" });
  });

  it("offers nothing when a branch is dropped on itself", () => {
    expect(dropOnBranch(dev, dev, { head: "development" })).toEqual([]);
  });

  it("hard reset asks for confirmation", () => {
    const hard = dropOnBranch(dev, staging, { head: "development" }).find((i) => i.label?.startsWith("Hard"))!;
    expect(hard.danger).toBe(true);
    expect(hard.confirm).toContain("Hard reset development");
    expect(hard.op).toEqual({ kind: "git", action: "reset", args: ["development", staging.sha, "hard"] });
  });
});

describe("dropOnCommit", () => {
  it("offers reset modes for a local branch", () => {
    const items = dropOnCommit(dev, "abc1234def", { head: "development" });
    expect(items[0].header).toBe("Reset development to abc1234");
    expect(labels(items)).toHaveLength(3);
  });

  it("offers nothing for a remote branch", () => {
    expect(dropOnCommit(originDev, "abc", { head: "development" })).toEqual([]);
  });
});
