import { describe, expect, it } from "vitest";
import { buildGroups, moveItem, orderBy, shortName, type GroupInput } from "./grouping";

const base = (over: Partial<GroupInput>): GroupInput => ({
  mode: "folder",
  paths: ["/w/a/one", "/w/a/two", "/w/b/three", "/w/b/four"],
  pinned: [],
  customGroups: [],
  folderOf: (p) => p.split("/")[2],
  profileOf: (p) => (p.includes("/a/") ? "work" : "Default"),
  ...over,
});

const titles = (g: ReturnType<typeof buildGroups>) => g.map((x) => `${x.title}:${x.paths.length}`);

describe("buildGroups", () => {
  it("puts pinned repos in their own first group and nowhere else", () => {
    const g = buildGroups(base({ pinned: ["/w/b/four"] }));
    expect(g[0]).toMatchObject({ kind: "pinned", paths: ["/w/b/four"] });
    expect(g.slice(1).flatMap((x) => x.paths)).not.toContain("/w/b/four");
  });

  it("groups by folder in path order", () => {
    expect(titles(buildGroups(base({})))).toEqual(["a:2", "b:2"]);
  });

  it("groups by profile with Default first", () => {
    const g = buildGroups(base({ mode: "profile" }));
    expect(titles(g)).toEqual(["Default:2", "work:2"]);
    expect(g.every((x) => x.kind === "profile")).toBe(true);
  });

  it("custom mode keeps group order, shows empty groups, and collects the rest as ungrouped", () => {
    const g = buildGroups(
      base({
        mode: "custom",
        customGroups: [
          { id: "g2", name: "Clients", repos: ["/w/b/three"] },
          { id: "g1", name: "Empty", repos: [] },
        ],
      }),
    );
    expect(titles(g)).toEqual(["Clients:1", "Empty:0", "Ungrouped:3"]);
    expect(g[0]).toMatchObject({ kind: "custom", customId: "g2" });
    expect(g[2].kind).toBe("ungrouped");
  });

  it("custom groups only list repos that are visible", () => {
    const g = buildGroups(
      base({
        mode: "custom",
        paths: ["/w/a/one"],
        customGroups: [{ id: "g", name: "G", repos: ["/w/a/one", "/gone/repo"] }],
      }),
    );
    expect(g[0].paths).toEqual(["/w/a/one"]);
    expect(g).toHaveLength(1);
  });
});

describe("short names for the narrow sidebar", () => {
  it("uses word initials or the first two letters", () => {
    expect(shortName("cctv-monitor")).toBe("CM");
    expect(shortName("repo_deck")).toBe("RD");
    expect(shortName("claudia")).toBe("Cl");
    expect(shortName("A290")).toBe("A2");
    expect(shortName("x")).toBe("X");
  });
});

describe("user order", () => {
  it("orderBy puts known items in the saved order and new ones after", () => {
    expect(orderBy(["a", "b", "c", "d"], ["c", "a"])).toEqual(["c", "a", "b", "d"]);
    expect(orderBy(["a", "b"], ["x", "b"])).toEqual(["b", "a"]);
  });

  it("moveItem drops before or after the target", () => {
    expect(moveItem([], ["a", "b", "c"], "c", "a", false)).toEqual(["c", "a", "b"]);
    expect(moveItem([], ["a", "b", "c"], "a", "c", true)).toEqual(["b", "c", "a"]);
    expect(moveItem(["c", "a", "b"], ["a", "b", "c"], "b", "b", false)).toEqual(["c", "a", "b"]);
  });

  it("folder and profile groups follow the saved group order; pinned stays first", () => {
    const g = buildGroups(base({ pinned: ["/w/a/one"], groupOrder: ["folder:b", "folder:a"] }));
    expect(g.map((x) => x.key)).toEqual(["pinned", "folder:b", "folder:a"]);
  });
});
