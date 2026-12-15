import { backendText, t } from "./i18n/index.svelte";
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
  const sent = t("ai.sent", { who, n: s.files.length });
  const cut = s.truncated ? t("ai.sentCut") : "";
  const kept = s.excluded.length ? t("ai.sentKept", { files: s.excluded.map(backendText).join(", ") }) : "";
  const over = s.skipped.length ? t("ai.sentOver", { files: s.skipped.join(", ") }) : "";
  return `${sent}${cut}${kept}${over}`;
}

/** How serious a finding is, in the app's language. */
export function severityName(s: string): string {
  return s === "high" ? t("ai.high") : s === "medium" ? t("ai.medium") : s === "low" ? t("ai.low") : s;
}

const ORDER: Record<string, number> = { high: 0, medium: 1, low: 2 };

export function sortFindings(f: AiFinding[]): AiFinding[] {
  return [...f].sort((a, b) => (ORDER[a.severity] ?? 3) - (ORDER[b.severity] ?? 3));
}

/** A review as one Markdown comment for the pull request. In English: it is for everyone there, not for this screen. */
export function reviewComment(f: AiFinding[]): string {
  if (!f.length) return "Review: no problems found.";
  const lines = sortFindings(f).map(
    (x) => `- **${x.severity}** \`${x.file}${x.line ? `:${x.line}` : ""}\` ${x.title}\n  ${x.detail.replace(/\n/g, "\n  ")}`,
  );
  return `Review findings:\n\n${lines.join("\n")}`;
}
