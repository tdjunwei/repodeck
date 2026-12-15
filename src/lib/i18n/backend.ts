// The backend writes its messages in English (src-tauri/src). This finds which
// one a text is, so it can be shown in the app's language. Anything else, git's
// own output above all, comes through as it is. Pure, so it can be unit-tested.
import { format } from "./format";

/** Values that may run over several lines, such as what git said. */
const LONG = new Set(["error", "output"]);

interface Pattern {
  key: string;
  re: RegExp;
  names: string[];
}

function compile(templates: Record<string, string>): Pattern[] {
  return Object.entries(templates)
    .map(([key, text]) => {
      const names: string[] = [];
      const source = text
        .split(/(\{\w+\})/)
        .map((part) => {
          const name = /^\{(\w+)\}$/.exec(part)?.[1];
          if (!name) return part.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
          if (names.includes(name)) return `\\${names.indexOf(name) + 1}`;
          names.push(name);
          // a ": " starts the next part of the message, not more of a short value
          return LONG.has(name) ? "([\\s\\S]*)" : "((?:(?!: ).)*?)";
        })
        .join("");
      const open = text.startsWith("{") ? 0 : 1;
      return { key, names, re: new RegExp(`^${source}$`), open, literal: text.replace(/\{\w+\}/g, "").length };
    })
    // the most specific first
    .sort((a, b) => b.open - a.open || b.literal - a.literal);
}

/** A translator from English backend messages (key -> template) to whatever `lookup` gives for the key. */
export function translator(templates: Record<string, string>, lookup: (key: string) => string) {
  const patterns = compile(templates);
  const one = (text: string): string | null => {
    for (const p of patterns) {
      const m = p.re.exec(text);
      if (!m) continue;
      // a value can be one of the backend's own phrases, e.g. "Listing repositories"
      const params = Object.fromEntries(p.names.map((n, i) => [n, translate(m[i + 1])]));
      return format(lookup(p.key), params);
    }
    return null;
  };
  const translate = (text: string): string => {
    const whole = one(text);
    if (whole !== null) return whole;
    // "Reading the pull request: <what the server said>"
    const i = text.indexOf(": ");
    const head = i > 0 ? one(text.slice(0, i)) : null;
    return head === null ? text : `${head}: ${translate(text.slice(i + 2))}`;
  };
  return translate;
}
