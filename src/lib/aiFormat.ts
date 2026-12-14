import type { AiFinding, AiSent } from "./api";

const PROVIDER: Record<string, string> = {
  claude: "Claude Code",
  codex: "Codex",
  anthropic: "Anthropic API",
  openai: "OpenAI API",
};

/** One line saying what went to the AI. */
export function sentNote(s: AiSent): string {
  const who = PROVIDER[s.provider] ?? s.provider;
  const files = `${s.files.length} file${s.files.length === 1 ? "" : "s"}`;
  const cut = s.truncated ? ", large diffs cut" : "";
  const kept = s.excluded.length ? `; not sent: ${s.excluded.join(", ")}` : "";
  const over = s.skipped.length ? `; left out (too large): ${s.skipped.join(", ")}` : "";
  return `Sent to ${who}: ${files}${cut}${kept}${over}`;
}

const ORDER: Record<string, number> = { high: 0, medium: 1, low: 2 };

export function sortFindings(f: AiFinding[]): AiFinding[] {
  return [...f].sort((a, b) => (ORDER[a.severity] ?? 3) - (ORDER[b.severity] ?? 3));
}

/** A review as one Markdown comment for the pull request. */
export function reviewComment(f: AiFinding[]): string {
  if (!f.length) return "Review: no problems found.";
  const lines = sortFindings(f).map(
    (x) => `- **${x.severity}** \`${x.file}${x.line ? `:${x.line}` : ""}\` ${x.title}\n  ${x.detail.replace(/\n/g, "\n  ")}`,
  );
  return `Review findings:\n\n${lines.join("\n")}`;
}
