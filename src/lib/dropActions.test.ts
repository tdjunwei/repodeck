import { describe, expect, it } from "vitest";
import { dropOnBranch, dropOnCommit, type Ref } from "./dropActions";

const dev: Ref = { name: "development", remote: false, sha: "d".repeat(40), upstream: "origin/development" };
const staging: Ref = { name: "staging", remote: false, sha: "s".repeat(40), upstream: "origin/staging" };
const originStaging: Ref = { name: "origin/staging", remote: true, sha: "o".repeat(40), upstream: null };
const originDev: Ref = { name: "origin/development", remote: true, sha: "p".repeat(40), upstream: null };

const labels = (items: ReturnType<typeof dropOnBranch>) => items.filter((i) => i.label).map((i) => i.label);
const find = (items: ReturnType<typeof dropOnBranch>, start: string) => items.find((i) => i.label?.startsWith(start))!;

describe("dropOnBranch", () => {
  it("offers the GitKraken set: the dragged branch goes into the one it is dropped on", () => {
    const items = dropOnBranch(dev, staging, { head: "development" });
    expect(labels(items)).toEqual([
      "Fast-forward staging to development",
      "Merge development into staging",
      "Rebase development onto staging",
      "Push development to origin/staging",
      "Reset development to sssssss",
      "Start a pull request to origin/staging from origin/development",
    ]);
    expect(items.every((i) => !i.blockedBy)).toBe(true);
    expect(find(items, "Fast-forward").op).toEqual({ kind: "git", action: "fastForward", args: ["staging", "development"] });
    const merge = find(items, "Merge");
    expect(merge.op).toEqual({ kind: "git", action: "merge", args: ["staging", "development"] });
    expect(merge.hint).toBe("checks out staging");
    expect(find(items, "Rebase").op).toEqual({ kind: "git", action: "rebase", args: ["development", "staging"] });
    expect(find(items, "Rebase").hint).toBeUndefined();
    const push = find(items, "Push");
    expect(push.op).toEqual({ kind: "git", action: "pushTo", args: ["development", "origin/staging"] });
    expect(push.confirm).toBeTruthy();
  });

  it("merges into the checked-out branch as it is, and only blocks a reset of another", () => {
    const items = dropOnBranch(dev, staging, { head: "staging" });
    expect(find(items, "Merge").hint).toBeUndefined();
    expect(find(items, "Rebase").hint).toBe("checks out development");
    expect(items.filter((i) => i.blockedBy).map((i) => i.label)).toEqual(["Reset development to sssssss"]);
    expect(find(items, "Reset").children!.every((i) => i.blockedBy === "checkout development first")).toBe(true);
  });

  it("says that a branch without a remote is pushed for its pull request", () => {
    const items = dropOnBranch({ ...dev, name: "fix/cart", upstream: null }, staging, { head: "fix/cart" });
    const pr = items.at(-1)!;
    expect(pr.label).toBe("Push fix/cart and start a pull request to origin/staging");
    expect(pr.op).toEqual({ kind: "pr", base: "origin/staging", head: "origin/fix/cart" });
  });

  it("changes the local branch when a remote branch is dragged onto it", () => {
    const items = dropOnBranch(originStaging, dev, { head: "development" });
    expect(labels(items)).toContain("Merge origin/staging into development");
    expect(labels(items)).toContain("Fast-forward development to origin/staging");
    expect(labels(items)).toContain("Rebase development onto origin/staging");
    expect(labels(items).some((l) => l?.startsWith("Push"))).toBe(false);
  });

  it("starts the pull request the way of the drag when a remote branch is dragged onto a local one", () => {
    const pr = dropOnBranch(originStaging, dev, { head: "development" }).at(-1)!;
    expect(pr.label).toBe("Start a pull request to origin/development from origin/staging");
    expect(pr.op).toEqual({ kind: "pr", base: "origin/development", head: "origin/staging" });
    // its own local branch: nothing to ask for
    const own = dropOnBranch(originStaging, staging, { head: "staging" });
    expect(own.some((i) => i.op?.kind === "pr")).toBe(false);
    // a local branch that was never pushed has nowhere to take a pull request
    const unpushed = dropOnBranch(originStaging, { ...dev, upstream: null }, { head: "development" });
    expect(unpushed.some((i) => i.op?.kind === "pr")).toBe(false);
  });

  it("starts the pull request into the remote branch a local one is dropped on", () => {
    const pr = dropOnBranch(dev, originStaging, { head: "development" }).at(-1)!;
    expect(pr.op).toEqual({ kind: "pr", base: "origin/staging", head: "origin/development" });
  });

  it("changes the local branch when it is dropped on a remote branch, which can only be pushed to", () => {
    const items = dropOnBranch(dev, originStaging, { head: "development" });
    expect(find(items, "Merge").op).toEqual({ kind: "git", action: "merge", args: ["development", "origin/staging"] });
    expect(find(items, "Fast-forward").op).toEqual({ kind: "git", action: "fastForward", args: ["development", "origin/staging"] });
    expect(find(items, "Push").op).toEqual({ kind: "git", action: "pushTo", args: ["development", "origin/staging"] });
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
    const hard = find(find(dropOnBranch(dev, staging, { head: "development" }), "Reset").children!, "Hard");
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
