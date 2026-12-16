import { describe, expect, it } from "vitest";
import { pickFilter } from "./pickFilter";

const all = ["feature/staging-fix", "fix/main-menu", "main", "master", "release/2.0", "staging"];

describe("finding a branch by typing", () => {
  it("gives everything, in its order, for no text", () => {
    expect(pickFilter(all, "  ")).toEqual(all);
  });

  it("puts the exact name first, then names and parts that start with it", () => {
    expect(pickFilter(all, "staging")).toEqual(["staging", "feature/staging-fix"]);
    expect(pickFilter(all, "ma")).toEqual(["main", "master", "fix/main-menu"]);
    expect(pickFilter(["x-main", "fix/main"], "main")).toEqual(["fix/main", "x-main"]);
  });

  it("ignores case and takes several words in any order", () => {
    expect(pickFilter(all, "FIX stag")).toEqual(["feature/staging-fix"]);
    expect(pickFilter(all, "nothing")).toEqual([]);
  });

  it("searches what is shown", () => {
    expect(pickFilter(["0123456789", "main"], "commit", (v) => (v === "main" ? v : "commit 0123456"))).toEqual(["0123456789"]);
  });
});
