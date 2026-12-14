import { describe, expect, it } from "vitest";
import { groupRefs } from "./refs";

const local = new Set(["develop", "staging", "feature/x"]);
const remote = new Set(["origin/develop", "origin/staging", "origin/main", "upstream/develop"]);

describe("groupRefs", () => {
  it("merges a local branch and its remote copies into one label, head first", () => {
    const g = groupRefs(["origin/develop", "HEAD -> develop", "upstream/develop"], local, remote);
    expect(g).toHaveLength(1);
    expect(g[0]).toMatchObject({ label: "develop", local: "develop", isHead: true });
    expect(g[0].remotes).toEqual(["origin/develop", "upstream/develop"]);
  });

  it("orders head, local, remote-only, then tags", () => {
    const g = groupRefs(["tag: v1.0", "origin/main", "staging", "HEAD -> develop"], local, remote);
    expect(g.map((x) => x.label)).toEqual(["develop", "staging", "main", "v1.0"]);
    expect(g[2]).toMatchObject({ local: null, remotes: ["origin/main"] });
    expect(g[3].tag).toBe(true);
  });

  it("keeps slashes in local branch names", () => {
    const g = groupRefs(["feature/x"], local, remote);
    expect(g[0]).toMatchObject({ label: "feature/x", local: "feature/x" });
  });

  it("hides the remote default-branch pointer origin/HEAD", () => {
    const g = groupRefs(["HEAD -> develop", "origin/HEAD", "origin/develop"], local, remote);
    expect(g).toHaveLength(1);
    expect(g[0].remotes).toEqual(["origin/develop"]);
  });

  it("marks a detached HEAD", () => {
    const g = groupRefs(["HEAD", "origin/main"], local, remote);
    expect(g[0]).toMatchObject({ label: "HEAD", detached: true });
  });
});
