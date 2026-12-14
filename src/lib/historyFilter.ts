// Searching the loaded history: text, author and a range of days.

export interface HistoryFilter {
  /** Message, author, email or the start of a sha. */
  text: string;
  /** An author's email, or "" for everyone. */
  author: string;
  /** "YYYY-MM-DD" (local day) or "". */
  since: string;
  until: string;
}

interface CommitLike {
  sha: string;
  author: string;
  email: string;
  time: number;
  subject: string;
}

export const emptyFilter = (): HistoryFilter => ({ text: "", author: "", since: "", until: "" });

export function isActive(f: HistoryFilter): boolean {
  return !!(f.text.trim() || f.author || f.since || f.until);
}

/** Unix seconds at the start of a local day. */
function dayStart(day: string): number {
  const [y, m, d] = day.split("-").map(Number);
  return new Date(y, m - 1, d).getTime() / 1000;
}

export function matcher(f: HistoryFilter): (c: CommitLike) => boolean {
  const q = f.text.trim().toLowerCase();
  const author = f.author.toLowerCase();
  const from = f.since ? dayStart(f.since) : -Infinity;
  const to = f.until ? dayStart(f.until) + 86_400 : Infinity;
  return (c) =>
    (!author || c.email.toLowerCase() === author) &&
    c.time >= from &&
    c.time < to &&
    (!q || c.subject.toLowerCase().includes(q) || c.author.toLowerCase().includes(q) || c.email.toLowerCase().includes(q) || c.sha.startsWith(q));
}

/** Everyone who committed, most commits first. */
export function authorsOf(commits: CommitLike[]): { email: string; name: string; count: number }[] {
  const by = new Map<string, { email: string; name: string; count: number }>();
  for (const c of commits) {
    const k = c.email.toLowerCase();
    const a = by.get(k) ?? { email: c.email, name: c.author, count: 0 };
    a.count++;
    by.set(k, a);
  }
  return [...by.values()].sort((a, b) => b.count - a.count || a.name.localeCompare(b.name));
}
