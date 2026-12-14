import { describe, expect, it } from "vitest";
import { reviewComment, sentNote, sortFindings } from "./aiFormat";

const f = (severity: string, title: string, line: number | null = 3) => ({ severity, file: "a.rs", line, title, detail: "d" });

describe("ai formatting", () => {
  it("says what was sent and what was kept back", () => {
    expect(sentNote({ provider: "claude", files: ["a.rs"], excluded: [".env"], skipped: [], truncated: false })).toBe(
      "Sent to Claude Code: 1 file; not sent: .env",
    );
    expect(sentNote({ provider: "openai", files: ["a", "b"], excluded: [], skipped: [], truncated: true })).toBe(
      "Sent to OpenAI API: 2 files, large diffs cut",
    );
    expect(sentNote({ provider: "codex", files: ["a"], excluded: [], skipped: ["b", "c"], truncated: true })).toBe(
      "Sent to Codex: 1 file, large diffs cut; left out (too large): b, c",
    );
  });

  it("puts high severity first", () => {
    expect(sortFindings([f("low", "l"), f("high", "h"), f("medium", "m")]).map((x) => x.title)).toEqual(["h", "m", "l"]);
  });

  it("writes a PR comment without mentioning AI", () => {
    const c = reviewComment([f("low", "Name", null), f("high", "Crash")]);
    expect(c.indexOf("Crash")).toBeLessThan(c.indexOf("Name"));
    expect(c).toContain("`a.rs:3`");
    expect(c).toContain("`a.rs` Name");
    expect(c.toLowerCase()).not.toContain("ai");
    expect(reviewComment([])).toBe("Review: no problems found.");
  });
});
