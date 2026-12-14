// Author pictures for the commit graph: GitHub's picture for its noreply
// emails, Gravatar for the rest, and coloured initials when neither has one
// (or when pictures are turned off in Settings).

export function initials(name: string): string {
  const words = name.trim().split(/\s+/).filter(Boolean);
  if (!words.length) return "?";
  const first = words[0][0];
  const last = words.length > 1 ? words[words.length - 1][0] : "";
  return (first + last).toUpperCase();
}

/** A stable hue (0-359) for an email, so one author keeps one colour. */
export function hue(email: string): number {
  let h = 0;
  for (const ch of email.trim().toLowerCase()) h = (h * 31 + ch.charCodeAt(0)) >>> 0;
  return h % 360;
}

/** GitHub's picture for a users.noreply.github.com address, else null. */
export function githubAvatar(email: string): string | null {
  const m = /^(?:(\d+)\+)?([^@]+)@users\.noreply\.github\.com$/i.exec(email.trim());
  if (!m) return null;
  return m[1] ? `https://avatars.githubusercontent.com/u/${m[1]}?s=80` : `https://github.com/${m[2]}.png?size=80`;
}

const cache = new Map<string, Promise<string | null>>();
/** Pictures that failed to load (no Gravatar for that email, offline). */
export const failed = new Set<string>();

async function sha256(text: string): Promise<string> {
  const data = new TextEncoder().encode(text);
  const buf = await crypto.subtle.digest("SHA-256", data);
  return [...new Uint8Array(buf)].map((b) => b.toString(16).padStart(2, "0")).join("");
}

/** The picture URL for an email. Gravatar answers 404 when it has none (d=404). */
export function avatarUrl(email: string): Promise<string | null> {
  const key = email.trim().toLowerCase();
  if (!key) return Promise.resolve(null);
  let p = cache.get(key);
  if (!p) {
    const gh = githubAvatar(key);
    p = gh ? Promise.resolve(gh) : sha256(key).then((h) => `https://gravatar.com/avatar/${h}?s=80&d=404`);
    cache.set(key, p);
  }
  return p;
}
