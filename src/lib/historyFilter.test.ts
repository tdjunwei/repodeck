import { describe, expect, it } from "vitest";
import { authorsOf, isActive, matcher, type HistoryFilter } from "./historyFilter";

const at = (iso: string) => Math.floor(new Date(iso).getTime() / 1000);
const c = (sha: string, author: string, email: string, iso: string, subject: string) => ({ sha, author, email, time: at(iso), subject });
const commits = [
  c("aaa111", "Alice", "alice@x.com", "2026-12-14T10:00:00", "Fix login"),
  c("bbb222", "Bob", "bob@x.com", "2026-12-01T09:00:00", "Add JCB config"),
  c("ccc333", "Alice", "alice@x.com", "2026-11-20T09:00:00", "Release 1.2"),
];
const none: HistoryFilter = { text: "", author: "", since: "", until: "" };
const shas = (f: HistoryFilter) => commits.filter(matcher(f)).map((x) => x.sha);

describe("history filter", () => {
  it("is off when nothing is set", () => {
    expect(isActive(none)).toBe(false);
    expect(shas(none)).toEqual(["aaa111", "bbb222", "ccc333"]);
  });

  it("text matches message, author, email or sha prefix, ignoring case", () => {
    expect(shas({ ...none, text: "jcb" })).toEqual(["bbb222"]);
    expect(shas({ ...none, text: "BOB@" })).toEqual(["bbb222"]);
    expect(shas({ ...none, text: "ccc3" })).toEqual(["ccc333"]);
  });

  it("author picks by email", () => {
    expect(shas({ ...none, author: "alice@x.com" })).toEqual(["aaa111", "ccc333"]);
  });

  it("dates are whole local days, both ends included", () => {
    expect(shas({ ...none, since: "2026-12-01" })).toEqual(["aaa111", "bbb222"]);
    expect(shas({ ...none, until: "2026-12-01" })).toEqual(["bbb222", "ccc333"]);
    expect(shas({ ...none, since: "2026-12-01", until: "2026-12-01", author: "bob@x.com" })).toEqual(["bbb222"]);
  });

  it("lists authors by how many commits they made", () => {
    expect(authorsOf(commits)).toEqual([
      { email: "alice@x.com", name: "Alice", count: 2 },
      { email: "bob@x.com", name: "Bob", count: 1 },
    ]);
  });
});
