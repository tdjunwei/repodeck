// The Markdown people write in pull requests, read into a tree that components draw. No HTML is ever made from
// it: the text comes from anyone who can open a pull request. What isn't understood stays as it was written.

export type Inline =
  | { type: "text"; text: string }
  | { type: "code"; text: string }
  | { type: "strong" | "em" | "del"; children: Inline[] }
  | { type: "link"; href: string; children: Inline[] }
  | { type: "br" };

export type Align = "left" | "center" | "right" | null;
export interface Item {
  /** null: not a task */
  done: boolean | null;
  blocks: Block[];
}
export type Block =
  | { type: "heading"; level: number; children: Inline[] }
  | { type: "para"; children: Inline[] }
  | { type: "code"; text: string }
  | { type: "quote"; blocks: Block[] }
  | { type: "list"; ordered: boolean; start: number; items: Item[] }
  | { type: "table"; align: Align[]; head: Inline[][]; rows: Inline[][][] }
  | { type: "rule" };

const DEPTH = 12; // nesting deeper than this is shown as text
const REACH = 4000; // how far a closing mark is looked for, so odd text can't take forever
// More than anyone writes by hand. Every row is drawn as wide as the head, so a short text can ask for millions.
const CELLS = 5000;
const LENGTH = 200_000;

let cellsLeft = CELLS; // for the text being read

/** `share`: how many texts are shown together, as the comments of one pull request. */
export function markdown(text: string, share = 1): Block[] {
  cellsLeft = Math.max(200, Math.floor(CELLS / share));
  if (text.length > LENGTH) return [{ type: "code", text }];
  return blocks(uncomment(text.replace(/\r\n?/g, "\n")).split("\n"), 0);
}

/** Only https opens, as in capabilities/default.json; anything else (javascript:, file:, a path) is no link. */
export function safeHref(href: string): string | null {
  return /^https:\/\/[^\s]+$/i.test(href) ? href : null;
}

const FENCE = /^ {0,3}(`{3,}|~{3,})([^`]*)$/;
const HEADING = /^ {0,3}(#{1,6})(?: +(.*))?$/;
const QUOTE = /^ {0,3}> ?/;
const MARK = /^( *)([-*+]|\d{1,9}[.)])(?: (.*)|)$/;

const indentOf = (line: string) => line.length - line.trimStart().length;

function isRule(line: string): boolean {
  const s = line.replace(/ /g, "");
  return indentOf(line) < 4 && s.length >= 3 && "-*_".includes(s[0]) && s === s[0].repeat(s.length);
}

/** Templates are full of <!-- comments -->; they aren't meant to be read. Code keeps them. */
function uncomment(text: string): string {
  let fence = "";
  let hidden = false;
  const out: string[] = [];
  for (const line of text.split("\n")) {
    const f = hidden ? null : FENCE.exec(line);
    const inCode = !!fence || !!f;
    if (f && !fence) fence = f[1];
    else if (f && f[1].startsWith(fence) && !f[2].trim()) fence = "";
    if (inCode) {
      out.push(line);
      continue;
    }
    let kept = "";
    let rest = line;
    let cut = hidden;
    while (rest) {
      const at = rest.indexOf(hidden ? "-->" : "<!--");
      if (at < 0) {
        if (!hidden) kept += rest;
        break;
      }
      if (!hidden) kept += rest.slice(0, at);
      rest = rest.slice(at + (hidden ? 3 : 4));
      hidden = !hidden;
      cut = true;
    }
    if (!cut || kept.trim()) out.push(kept);
  }
  return out.join("\n");
}

function blocks(source: string[], depth: number): Block[] {
  const lines = source.map((l) => l.replace(/^[ \t]+/, (s) => s.replace(/\t/g, "    ")));
  if (depth > DEPTH) return [{ type: "para", children: [{ type: "text", text: lines.join("\n") }] }];
  const out: Block[] = [];
  let i = 0;
  while (i < lines.length) {
    const line = lines[i];
    if (!line.trim()) {
      i++;
      continue;
    }
    const fence = FENCE.exec(line);
    if (fence) {
      const strip = indentOf(line);
      const body: string[] = [];
      for (i++; i < lines.length; i++) {
        const end = FENCE.exec(lines[i]);
        if (end && end[1].startsWith(fence[1]) && !end[2].trim()) break;
        body.push(lines[i].slice(Math.min(strip, indentOf(lines[i]))));
      }
      i++;
      out.push({ type: "code", text: body.join("\n") });
      continue;
    }
    if (indentOf(line) >= 4) {
      const body: string[] = [];
      for (; i < lines.length && (!lines[i].trim() || indentOf(lines[i]) >= 4); i++) body.push(lines[i].slice(4));
      out.push({ type: "code", text: body.join("\n").trimEnd() });
      continue;
    }
    const heading = HEADING.exec(line);
    if (heading) {
      out.push({ type: "heading", level: heading[1].length, children: inline((heading[2] ?? "").trim().replace(/(^| )#+$/, "")) });
      i++;
      continue;
    }
    if (isRule(line)) {
      out.push({ type: "rule" });
      i++;
      continue;
    }
    if (QUOTE.test(line)) {
      const body: string[] = [];
      for (; i < lines.length && QUOTE.test(lines[i]); i++) body.push(lines[i].replace(QUOTE, ""));
      out.push({ type: "quote", blocks: blocks(body, depth + 1) });
      continue;
    }
    if (MARK.test(line)) {
      const [list, next] = listAt(lines, i, depth);
      out.push(list);
      i = next;
      continue;
    }
    const align = line.includes("|") && i + 1 < lines.length ? alignOf(lines[i + 1]) : null;
    const head = align && cells(line);
    if (align && head && head.length === align.length) {
      let end = i + 2;
      while (end < lines.length && lines[end].includes("|")) end++;
      cellsLeft -= (end - i) * align.length;
      if (cellsLeft < 0) {
        out.push({ type: "code", text: lines.slice(i, end).join("\n") });
        i = end;
        continue;
      }
      const rows: Inline[][][] = [];
      for (i += 2; i < end; i++) {
        const row = cells(lines[i]);
        rows.push(align.map((_, k) => inline(row[k] ?? "")));
      }
      out.push({ type: "table", align, head: head.map((c) => inline(c)), rows });
      continue;
    }
    const body = [line.trim()];
    let level = 0;
    for (i++; i < lines.length && lines[i].trim(); i++) {
      const under = /^ {0,3}(=+|-+) *$/.exec(lines[i]);
      if (under) {
        level = under[1][0] === "=" ? 1 : 2;
        i++;
        break;
      }
      if (startsBlock(lines[i])) break;
      body.push(lines[i].trim());
    }
    const children = inline(body.join("\n"));
    if (level) out.push({ type: "heading", level, children });
    else if (children.length) out.push({ type: "para", children });
  }
  return out;
}

/** Ends a paragraph without a blank line. A number does only when it is 1: "1986. was…" is no list. */
function startsBlock(line: string): boolean {
  if (FENCE.test(line) || HEADING.test(line) || isRule(line) || QUOTE.test(line)) return true;
  const mark = MARK.exec(line);
  return !!mark?.[3]?.trim() && indentOf(line) < 4 && (!/\d/.test(mark[2]) || parseInt(mark[2]) === 1);
}

function listAt(lines: string[], from: number, depth: number): [Block, number] {
  let i = from;
  const first = MARK.exec(lines[i])!;
  const kind = (mark: string) => (/\d/.test(mark) ? mark.slice(-1) : mark);
  const items: Item[] = [];
  while (i < lines.length) {
    const m = MARK.exec(lines[i]);
    if (!m || kind(m[2]) !== kind(first[2]) || isRule(lines[i])) break;
    const text = m[3] ?? "";
    const gap = text.trim() && indentOf(text) < 4 ? indentOf(text) : 0;
    const column = m[1].length + m[2].length + 1 + gap; // where the item's text starts
    const body = [text.slice(gap)];
    for (i++; i < lines.length; i++) {
      const line = lines[i];
      if (!line.trim()) {
        let k = i;
        while (k < lines.length && !lines[k].trim()) k++;
        if (k === lines.length || indentOf(lines[k]) < column) break;
        for (; i < k; i++) body.push("");
        i--;
      } else if (indentOf(line) >= column) body.push(line.slice(column));
      else if (MARK.test(line) || startsBlock(line) || !body[body.length - 1].trim()) break;
      else body.push(line.trim()); // a wrapped line that wasn't indented
    }
    const task = /^\[([ xX])\] +/.exec(body[0]);
    if (task) body[0] = body[0].slice(task[0].length);
    items.push({ done: task ? task[1] !== " " : null, blocks: blocks(body, depth + 1) });
    let k = i;
    while (k < lines.length && !lines[k].trim()) k++;
    const next = k < lines.length ? MARK.exec(lines[k]) : null;
    if (!next || next[1].length >= column) break;
    i = k;
  }
  return [{ type: "list", ordered: /\d/.test(first[2]), start: parseInt(first[2]) || 0, items }, i];
}

function alignOf(line: string): Align[] | null {
  if (!line.includes("-") || !/^[\s|:-]+$/.test(line)) return null;
  const all = cells(line);
  if (!all.every((c) => /^:?-+:?$/.test(c))) return null;
  return all.map((c) => (c.startsWith(":") && c.endsWith(":") ? "center" : c.endsWith(":") ? "right" : c.startsWith(":") ? "left" : null));
}

function cells(line: string): string[] {
  const out = [""];
  const s = line.trim();
  for (let i = s[0] === "|" ? 1 : 0; i < s.length; i++) {
    if (s[i] === "\\" && s[i + 1] === "|") out[out.length - 1] += s[++i];
    else if (s[i] !== "|") out[out.length - 1] += s[i];
    else if (i < s.length - 1) out.push("");
  }
  return out.map((c) => c.trim());
}

// HTML that GitHub allows and people use for layout: the words stay, the tags go
const TAG =
  /^<\/?(?:a|b|i|u|s|p|br|hr|em|strong|del|ins|sub|sup|kbd|code|pre|div|span|center|details|summary|picture|source|img|h[1-6]|ul|ol|li|table|thead|tbody|tr|td|th|blockquote)(?:\s[^<>]{0,2000})?\/?>/i;
const ENTITY = new Map(Object.entries({ amp: "&", lt: "<", gt: ">", quot: '"', apos: "'", nbsp: " ", "#39": "'" }));
const WORD = /[\p{L}\p{N}]/u;

export function inline(s: string, depth = 0): Inline[] {
  if (depth > DEPTH) return [{ type: "text", text: s }];
  const out: Inline[] = [];
  let text = "";
  const add = (node: Inline) => {
    if (text) out.push({ type: "text", text });
    text = "";
    out.push(node);
  };
  let i = 0;
  while (i < s.length) {
    const c = s[i];
    if (c === "\n") {
      text = text.trimEnd();
      add({ type: "br" });
      i++;
    } else if (c === "\\" && /[!-/:-@[-`{-~]/.test(s[i + 1] ?? "")) {
      text += s[i + 1];
      i += 2;
    } else if (c === "`") {
      const n = runOf(s, i);
      const end = closingTicks(s, i + n, n);
      if (end < 0) text += s.slice(i, i + n);
      else {
        const code = s.slice(i + n, end).replace(/\n/g, " ");
        add({ type: "code", text: code.trim() && code.startsWith(" ") && code.endsWith(" ") ? code.slice(1, -1) : code });
      }
      i = end < 0 ? i + n : end + n;
    } else if (c === "[" || (c === "!" && s[i + 1] === "[")) {
      const link = linkAt(s, c === "!" ? i + 1 : i);
      if (!link) {
        text += c;
        i++;
        continue;
      }
      const href = safeHref(link.href);
      const label = link.label.trim() || link.href;
      // a picture is a link too: loading it would tell its site who reads this
      const children: Inline[] = c === "!" ? [{ type: "text", text: label }] : inline(label, depth + 1);
      if (href) add({ type: "link", href, children });
      else {
        children.forEach(add);
        // an address that is worth copying is still shown
        if (/^(http:\/\/|mailto:)/i.test(link.href) && label !== link.href) text += ` (${link.href})`;
      }
      i = link.end;
    } else if (c === "<") {
      const rest = s.slice(i, i + REACH);
      const auto = /^<((?:https?:\/\/|mailto:)?[^\s<>@]+@[^\s<>]+|https?:\/\/[^\s<>]+)>/i.exec(rest);
      const tag = auto ? null : TAG.exec(rest);
      if (auto && safeHref(auto[1])) add({ type: "link", href: auto[1], children: [{ type: "text", text: auto[1] }] });
      else if (auto) text += auto[1];
      else if (tag) {
        const src = /^<img\b/i.test(tag[0]) ? safeHref(/\ssrc=["']([^"']+)["']/i.exec(tag[0])?.[1] ?? "") : null;
        if (src) add({ type: "link", href: src, children: [{ type: "text", text: /\salt=["']([^"']+)["']/i.exec(tag[0])?.[1] ?? src }] });
        else if (/^<(br|hr)\b/i.test(tag[0]) && s[i + tag[0].length] !== "\n") add({ type: "br" });
      } else text += c;
      i += auto ? auto[0].length : tag ? tag[0].length : 1;
    } else if (c === "&") {
      const entity = /^&([a-z]{2,4}|#39);/.exec(s.slice(i, i + 6));
      const known = entity && ENTITY.get(entity[1]);
      text += known ?? c;
      i += known ? entity[0].length : 1;
    } else if (c === "*" || c === "_" || c === "~") {
      const run = runOf(s, i);
      const n = c === "~" ? 2 : Math.min(run, 2);
      const inWord = c === "_" && WORD.test(s[i - 1] ?? "");
      const end = run > 3 || run < n || inWord ? -1 : closing(s, i + n, c, n);
      if (end < 0) {
        text += s.slice(i, i + run);
        i += run;
      } else {
        add({ type: c === "~" ? "del" : n === 2 ? "strong" : "em", children: inline(s.slice(i + n, end), depth + 1) });
        i = end + n;
      }
    } else if ((c === "h" || c === "H") && !WORD.test(s[i - 1] ?? "") && /^https:\/\/[^\s<>]/i.test(s.slice(i, i + 9))) {
      let url = trimUrl(/^[^\s<>`]+/.exec(s.slice(i, i + REACH))![0]);
      while (url.endsWith(")") && url.split(")").length > url.split("(").length) url = trimUrl(url.slice(0, -1));
      add({ type: "link", href: url, children: [{ type: "text", text: url }] });
      i += url.length;
    } else {
      text += c;
      i++;
    }
  }
  if (text) out.push({ type: "text", text });
  return out;
}

/** An address in a sentence doesn't take the punctuation after it. */
function trimUrl(url: string): string {
  let end = url.length;
  while (end > 8 && ".,;:!?'\"*_~".includes(url[end - 1])) end--;
  return url.slice(0, end);
}

function runOf(s: string, at: number): number {
  let k = at;
  while (s[k] === s[at]) k++;
  return k - at;
}

function closingTicks(s: string, from: number, n: number): number {
  const stop = Math.min(s.length, from + REACH);
  for (let i = from; i < stop; i++) {
    if (s[i] !== "`") continue;
    const run = runOf(s, i);
    if (run === n) return i;
    i += run;
  }
  return -1;
}

/** Where the mark that opened before `from` closes. Marks inside code don't count. */
function closing(s: string, from: number, c: string, n: number): number {
  if (!s[from] || /\s/.test(s[from])) return -1;
  const stop = Math.min(s.length, from + REACH);
  for (let i = from; i < stop; i++) {
    if (s[i] === "\\") i++;
    else if (s[i] === "`") {
      const run = runOf(s, i);
      const end = closingTicks(s, i + run, run);
      i = (end < 0 ? i : end) + run - 1;
    } else if (s[i] === c) {
      const run = runOf(s, i);
      const fits = n === 1 ? run === 1 || run === 3 : run >= 2;
      const inWord = c === "_" && WORD.test(s[i + run] ?? "");
      if (i > from && fits && !inWord && !/\s/.test(s[i - 1])) return i + run - n;
      i += run - 1;
    }
  }
  return -1;
}

function linkAt(s: string, at: number): { label: string; href: string; end: number } | null {
  const stop = Math.min(s.length, at + REACH);
  let open = 0;
  for (let i = at; i < stop; i++) {
    if (s[i] === "\\") i++;
    else if (s[i] === "[") open++;
    else if (s[i] === "]" && --open === 0) {
      if (s[i + 1] !== "(") return null;
      const to = /^\(\s*<?((?:[^\s()<>]|\([^\s()<>]*\))*)>?(?:\s+(?:"[^"]*"|'[^']*'))?\s*\)/.exec(s.slice(i + 1, i + 1 + REACH));
      return to && { label: s.slice(at + 1, i), href: to[1], end: i + 1 + to[0].length };
    }
  }
  return null;
}
