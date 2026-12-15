// Filling in messages. Pure, so it can be unit-tested.
//
//   {name}              the value called name
//   {n|file|files}      "file" when n is 1, else "files" (for languages with a plural)
//   <b> <code> <em>     only in messages shown with Rich.svelte

/** The names of the values a message needs. */
export type ParamsOf<S extends string> = S extends `${string}{${infer P}}${infer Rest}`
  ? (P extends `${infer Name}|${string}` ? Name : P) | ParamsOf<Rest>
  : never;

const PLACEHOLDER = /\{(\w+)(?:\|([^|{}]*)\|([^|{}]*))?\}/g;

const HAN_OR_KANA = /[\u3040-\u30ff\u3400-\u9fff]/;
const joins = (a: string, b: string) => HAN_OR_KANA.test(a) && HAN_OR_KANA.test(b);

/** Korean writes "을(를)" when it can't know the word before; after a Korean word it can. */
function particle(word: string, rest: string): { text: string; length: number } | null {
  const code = word.charCodeAt(word.length - 1) - 0xac00;
  if (!(code >= 0 && code < 11172)) return null;
  const final = code % 28; // 0: ends in a vowel, 8: in ㄹ
  const m = /^(?:([은이을])\(([는가를])\)|와\(과\)|\(으\)로)/.exec(rest);
  if (!m) return null;
  const text = m[1] ? (final ? m[1] : m[2]) : m[0] === "와(과)" ? (final ? "과" : "와") : final && final !== 8 ? "으로" : "로";
  return { text, length: m[0].length };
}

export function format(template: string, params: Record<string, string | number> = {}): string {
  let out = "";
  let at = 0;
  for (const m of template.matchAll(PLACEHOLDER)) {
    const [whole, name, one, other] = m;
    const v = params[name];
    const text = v === undefined ? whole : one === undefined ? String(v) : Number(v) === 1 ? one : other;
    let before = template.slice(at, m.index);
    at = m.index + whole.length;
    // Chinese and Japanese put a space around a Latin word, such as a branch
    // name, but not around one of their own
    if (before.endsWith(" ") && joins(before.slice(-2, -1), text.slice(0, 1))) before = before.slice(0, -1);
    if (template[at] === " " && joins(text.slice(-1), template.slice(at + 1, at + 2))) at++;
    out += before + text;
    const p = particle(text, template.slice(at, at + 4));
    if (p) {
      out += p.text;
      at += p.length;
    }
  }
  return out + template.slice(at);
}

/** The names of the values in a message, each once. */
export function placeholders(template: string): string[] {
  return [...new Set([...template.matchAll(PLACEHOLDER)].map((m) => m[1]))].sort();
}

export type RichPart = { tag: "b" | "code" | "em"; parts: RichPart[] } | string;

/** A message with <b>, <code> and <em> as a tree. Values go in after the tags are read, so they can't add any. */
export function richParts(template: string, params: Record<string, string | number> = {}): RichPart[] {
  const out: RichPart[] = [];
  let at = 0;
  for (const m of template.matchAll(/<(b|code|em)>(.*?)<\/\1>/gs)) {
    if (m.index > at) out.push(format(template.slice(at, m.index), params));
    out.push({ tag: m[1] as "b" | "code" | "em", parts: richParts(m[2], params) });
    at = m.index + m[0].length;
  }
  if (at < template.length) out.push(format(template.slice(at), params));
  return out;
}
