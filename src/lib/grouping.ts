// How the repo list is split into sections. Pure, so it can be unit-tested.

export type GroupMode = "folder" | "custom" | "profile";

export interface CustomGroup {
  id: string;
  name: string;
  repos: string[];
}

export interface GroupInput {
  mode: GroupMode;
  /** Visible repos, already filtered and sorted. */
  paths: string[];
  pinned: string[];
  customGroups: CustomGroup[];
  folderOf: (path: string) => string;
  profileOf: (path: string) => string;
}

export interface RepoGroup {
  key: string;
  title: string;
  kind: "pinned" | "folder" | "profile" | "custom" | "ungrouped";
  paths: string[];
  customId?: string;
}

function byKey(paths: string[], keyOf: (p: string) => string): Map<string, string[]> {
  const m = new Map<string, string[]>();
  for (const p of paths) {
    const k = keyOf(p);
    if (!m.has(k)) m.set(k, []);
    m.get(k)!.push(p);
  }
  return m;
}

export function buildGroups(input: GroupInput): RepoGroup[] {
  const pinned = input.paths.filter((p) => input.pinned.includes(p));
  const rest = input.paths.filter((p) => !input.pinned.includes(p));
  const out: RepoGroup[] = [];
  if (pinned.length) out.push({ key: "pinned", title: "Pinned", kind: "pinned", paths: pinned });

  if (input.mode === "custom") {
    const placed = new Set<string>();
    for (const g of input.customGroups) {
      const paths = rest.filter((p) => g.repos.includes(p));
      paths.forEach((p) => placed.add(p));
      out.push({ key: "custom:" + g.id, title: g.name, kind: "custom", paths, customId: g.id });
    }
    const left = rest.filter((p) => !placed.has(p));
    if (left.length) out.push({ key: "ungrouped", title: "Ungrouped", kind: "ungrouped", paths: left });
    return out;
  }

  if (input.mode === "profile") {
    const m = byKey(rest, input.profileOf);
    const names = [...m.keys()].sort((a, b) =>
      a === "Default" ? -1 : b === "Default" ? 1 : a.localeCompare(b),
    );
    for (const n of names) out.push({ key: "profile:" + n, title: n, kind: "profile", paths: m.get(n)! });
    return out;
  }

  for (const [n, paths] of byKey(rest, input.folderOf)) {
    out.push({ key: "folder:" + n, title: n, kind: "folder", paths });
  }
  return out;
}

/** Two letters for a repo in the narrow sidebar: word initials, else the first two letters. */
export function shortName(name: string): string {
  const words = name.split(/[-_.\s]+/).filter(Boolean);
  if (words.length > 1) return (words[0][0] + words[1][0]).toUpperCase();
  const w = words[0] ?? "?";
  return (w[0].toUpperCase() + (w[1] ?? "")).slice(0, 2);
}
