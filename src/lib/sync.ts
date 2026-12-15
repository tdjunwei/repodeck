// When pulling or pushing needs the user to decide. Pure, so it can be unit-tested.
import type { Divergence } from "./api";

/** git refused to push because the remote branch has commits this one doesn't. */
export function pushNeedsChoice(error: string): boolean {
  return /\[rejected\][^\n]*\((non-fast-forward|fetch first)\)/.test(error);
}

/** git refused to pull because both sides have new commits and nothing says how to combine them. */
export function pullNeedsChoice(error: string): boolean {
  return /divergent branches|not possible to fast-forward/i.test(error);
}

/** Remote commits a force push would really lose: not just old versions of the user's own. */
export function lostCount(d: Divergence): number {
  return d.theirsCount - d.theirs.filter((c) => c.replaced).length;
}

/** Someone pulling is only offered a force push when it loses nothing, and never over a branch by another name. */
export function forceOffered(d: Divergence, mode: "pull" | "push"): boolean {
  return mode === "push" || (d.mineCount > 0 && lostCount(d) === 0 && d.target === d.branch);
}

/** What to suggest: replace the remote only when it holds nothing but old versions. */
export function suggested(d: Divergence, mode: "pull" | "push"): "rebase" | "merge" | "force" {
  if (forceOffered(d, mode) && d.theirsCount > 0 && lostCount(d) === 0 && d.mineCount > 0) return "force";
  return mode === "push" || d.mineCount === 0 ? "rebase" : "merge";
}
