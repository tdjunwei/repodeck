import { describe, expect, it } from "vitest";
import { fileRows, sortFiles } from "./fileTree";

const f = (path: string, status = "M") => ({ path, status });
const files = [f("src/lib/b.ts"), f("README.md", "A"), f("src/lib/a.ts", "D"), f("src/main.ts"), f("docs/x/y/z.md")];

describe("sortFiles", () => {
  it("sorts by path, by file name or by status", () => {
    expect(sortFiles(files, "path").map((x) => x.path)).toEqual(["docs/x/y/z.md", "README.md", "src/lib/a.ts", "src/lib/b.ts", "src/main.ts"]);
    expect(sortFiles(files, "name").map((x) => x.path)).toEqual(["src/lib/a.ts", "src/lib/b.ts", "src/main.ts", "README.md", "docs/x/y/z.md"]);
    expect(sortFiles(files, "status").map((x) => x.status)).toEqual(["A", "D", "M", "M", "M"]);
  });

  it("does not change the list it was given", () => {
    const copy = [...files];
    sortFiles(files, "name");
    expect(files).toEqual(copy);
  });
});

describe("fileRows", () => {
  it("path view: one row per file, no folders", () => {
    const rows = fileRows(files, "path", "path", new Set());
    expect(rows.every((r) => r.kind === "file" && r.depth === 0)).toBe(true);
    expect(rows.length).toBe(5);
  });

  it("tree view: folders first, single-child folder chains joined, files indented", () => {
    const rows = fileRows(files, "tree", "path", new Set());
    expect(rows.map((r) => (r.kind === "dir" ? `${"  ".repeat(r.depth)}${r.name}/` : `${"  ".repeat(r.depth)}${r.file.path.split("/").pop()}`))).toEqual([
      "docs/x/y/",
      "  z.md",
      "src/",
      "  lib/",
      "    a.ts",
      "    b.ts",
      "  main.ts",
      "README.md",
    ]);
  });

  it("tree view: a folded folder hides what is inside", () => {
    const rows = fileRows(files, "tree", "path", new Set(["src/lib"]));
    const names = rows.map((r) => (r.kind === "dir" ? r.path + "/" : r.file.path));
    expect(names).toContain("src/lib/");
    expect(names).not.toContain("src/lib/a.ts");
    expect(names).toContain("src/main.ts");
    const dir = rows.find((r) => r.kind === "dir" && r.path === "src/lib");
    expect(dir).toMatchObject({ open: false, count: 2 });
  });
});
