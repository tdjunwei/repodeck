// Turn a commit's decorations into GitKraken-style labels: a local branch and its
// remote copies with the same short name become one label with laptop/cloud markers.

export interface RefGroup {
  /** Short name shown on the label, e.g. "develop". */
  label: string;
  local: string | null; // "develop"
  remotes: string[]; // ["origin/develop"]
  isHead: boolean;
  tag: boolean;
  detached: boolean;
}

export function groupRefs(refs: string[], localNames: Set<string>, remoteNames: Set<string>): RefGroup[] {
  const groups = new Map<string, RefGroup>();
  const get = (label: string) => {
    let g = groups.get(label);
    if (!g) {
      g = { label, local: null, remotes: [], isHead: false, tag: false, detached: false };
      groups.set(label, g);
    }
    return g;
  };

  for (const r of refs) {
    // "origin/HEAD" is the remote's default-branch pointer, not a branch
    if (/^[^/]+\/HEAD$/.test(r) && !localNames.has(r)) continue;
    if (r.startsWith("tag: ")) {
      const name = r.slice(5);
      groups.set("tag:" + name, { label: name, local: null, remotes: [], isHead: false, tag: true, detached: false });
    } else if (r === "HEAD") {
      groups.set("HEAD", { label: "HEAD", local: null, remotes: [], isHead: true, tag: false, detached: true });
    } else if (r.startsWith("HEAD -> ")) {
      const g = get(r.slice(8));
      g.local = r.slice(8);
      g.isHead = true;
    } else if (localNames.has(r) || !remoteNames.has(r)) {
      get(r).local = r;
    } else {
      const short = r.includes("/") ? r.slice(r.indexOf("/") + 1) : r;
      get(short).remotes.push(r);
    }
  }

  const rank = (g: RefGroup) => (g.isHead ? 0 : g.local ? 1 : g.tag ? 3 : 2);
  return [...groups.values()].sort((a, b) => rank(a) - rank(b));
}
