import { describe, expect, it } from "vitest";
import { markdown, safeHref, type Block, type Inline } from "./markdown";

// a short notation, so the tests read like the text
const say = (n: Inline): string => {
  if (n.type === "text") return n.text;
  if (n.type === "code") return `<c ${n.text}>`;
  if (n.type === "br") return "<br>";
  const inner = n.children.map(say).join("");
  return n.type === "link" ? `<a ${n.href}|${inner}>` : `<${n.type} ${inner}>`;
};
const all = (c: Inline[]) => c.map(say).join("");
const mark = (done: boolean | null) => (done === null ? "" : done ? "[x]" : "[ ]");
const show = (b: Block): string => {
  switch (b.type) {
    case "heading":
      return `h${b.level}:${all(b.children)}`;
    case "para":
      return `p:${all(b.children)}`;
    case "code":
      return `code:${b.text}`;
    case "quote":
      return `quote(${b.blocks.map(show).join(" ")})`;
    case "rule":
      return "rule";
    case "table":
      return `table[${b.align.join()}](${[b.head, ...b.rows].map((r) => r.map(all).join("|")).join(" / ")})`;
    case "list":
      return `${b.ordered ? `ol${b.start}` : "ul"}(${b.items.map((i) => mark(i.done) + i.blocks.map(show).join(" ")).join("; ")})`;
  }
};
const read = (s: string) => markdown(s).map(show);

describe("markdown in pull requests", () => {
  it("reads headings, paragraphs and nested lists", () => {
    const text = "Moves the app to 2.0.\n\n## Approval for `x` (AB-1)\n\n- One that goes on\n  here. Then:\n  1. raises,\n  2. puts back.\n- Two `a-b`";
    expect(read(text)).toEqual([
      "p:Moves the app to 2.0.",
      "h2:Approval for <c x> (AB-1)",
      "ul(p:One that goes on<br>here. Then: ol1(p:raises,; p:puts back.); p:Two <c a-b>)",
    ]);
  });

  it("reads tasks, wrapped lines and blank lines in lists", () => {
    expect(read("- [x] done\n- [ ] open\nwrapped\n\n- [ ] later\n\n  more\n\nafter")).toEqual([
      "ul([x]p:done; [ ]p:open<br>wrapped; [ ]p:later p:more)",
      "p:after",
    ]);
    expect(read("3. c\n4. d\n- e")).toEqual(["ol3(p:c; p:d)", "ul(p:e)"]);
    expect(read("In\n1986. was no list")).toEqual(["p:In<br>1986. was no list"]);
  });

  it("reads code, quotes, rules, tables and underlined headings", () => {
    expect(read("```ts\nconst a = `1`;\n  # no heading\n```\n> quoted **text**\n> - item\n\n---\n\nTitle\n===\n\n    indented")).toEqual([
      "code:const a = `1`;\n  # no heading",
      "quote(p:quoted <strong text> ul(p:item))",
      "rule",
      "h1:Title",
      "code:indented",
    ]);
    expect(read("| a | b |\n|:--|--:|\n| `x` | 1 \\| 2 |\n| only |")).toEqual(["table[left,right](a|b / <c x>|1 | 2 / only|)"]);
    expect(read("- a\n  ```\n  x\n    y\n  ```")).toEqual(["ul(p:a code:x\n  y)"]);
    expect(read("```\nnever closed")).toEqual(["code:never closed"]);
  });

  it("reads emphasis, and leaves names and sums alone", () => {
    expect(read("**bold** *em* _em_ ~~gone~~ ***both***")).toEqual(["p:<strong bold> <em em> <em em> <del gone> <strong <em both>>"]);
    expect(read("snake_case_name 2 * 3 * 4 **open \\*no\\*")).toEqual(["p:snake_case_name 2 * 3 * 4 **open *no*"]);
    expect(read("**see `a**b` now**")).toEqual(["p:<strong see <c a**b> now>"]);
  });

  it("links web addresses and nothing else", () => {
    expect(read('[site](https://a.example/x_(y) "t") https://b.example/p?q=1. (https://c.example) <https://d.example>')).toEqual([
      "p:<a https://a.example/x_(y)|site> <a https://b.example/p?q=1|https://b.example/p?q=1>. (<a https://c.example|https://c.example>) <a https://d.example|https://d.example>",
    ]);
    expect(read("[a](javascript:alert(1)) [b](file:///etc/passwd) [c](../x.md) [d](data:text/html,x)")).toEqual(["p:a b c d"]);
    expect(["JavaScript:x", " https://a", "vscode://x", "http://a.example", "HTTPS://a.example"].map(safeHref)).toEqual([null, null, null, null, "HTTPS://a.example"]);
    expect(read("[old](http://a.example/x) [mail](mailto:a@b.example) http://c.example <http://d.example> <me@b.example>")).toEqual([
      "p:old (http://a.example/x) mail (mailto:a@b.example) http://c.example http://d.example me@b.example",
    ]);
  });

  it("never loads a picture, and keeps html as words only", () => {
    expect(read('![shot](https://a.example/1.png) <img alt="two" src="https://a.example/2.png">')).toEqual([
      "p:<a https://a.example/1.png|shot> <a https://a.example/2.png|two>",
    ]);
    expect(read("<details><summary>More</summary>\n\nText<br>next <script>alert(1)</script>\n\n</details>")).toEqual([
      "p:More",
      "p:Text<br>next <script>alert(1)</script>",
    ]);
    expect(read("a <!-- hidden\nstill -->b\n<!-- gone -->\nc &amp; d &lt;e&gt; 1 < 2")).toEqual(["p:a<br>b<br>c & d <e> 1 < 2"]);
    expect(read("```\n<!-- kept -->\n```")).toEqual(["code:<!-- kept -->"]);
  });

  it("doesn't blow a small text up into millions of cells", () => {
    const table = (wide: number, rows: number) => `|${"a|".repeat(wide)}\n|${"-|".repeat(wide)}\n${"|\n".repeat(rows)}\nafter`;
    expect(markdown(table(4000, 4000)).map((b) => b.type)).toEqual(["code", "para"]);
    expect(markdown(table(10, 100)).map((b) => b.type)).toEqual(["table", "para"]);
    expect(markdown("x\n".repeat(150_000)).map((b) => b.type)).toEqual(["code"]);
    // many small ones count together, and so do many comments
    const tables = markdown(`${table(70, 60)}\n\n`.repeat(150)).filter((b) => b.type === "table");
    expect(tables.length).toBe(1);
    expect(markdown(table(10, 100), 20).map((b) => b.type)).toEqual(["code", "para"]);
    expect(markdown(table(3, 8), 500).map((b) => b.type)).toEqual(["table", "para"]);
  });

  it("finishes on odd text", () => {
    for (const s of ["[", "*", "`a", "_a ", "**a", "<", "> ", "- ", "| ", "(", "![", "~~a ", "&", "https://a.b(", "\\", "#", "1. ", "<!--", "  - "]) {
      const t0 = performance.now();
      markdown(s.repeat(60_000 / s.length));
      markdown((s + "\n").repeat(8_000));
      markdown(Array.from({ length: 300 }, (_, i) => " ".repeat(i * 2) + s + " x").join("\n"));
      expect(performance.now() - t0, JSON.stringify(s)).toBeLessThan(10_000);
    }
  }, 240_000);
});
