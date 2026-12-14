// Changed files as a flat list of paths or as a folder tree, in the order the user picked.

export type FileView = "path" | "tree";
export type FileSort = "path" | "name" | "status";

interface HasPath {
  path: string;
  status?: string;
}

export type FileRow<T> =
  | { kind: "dir"; path: string; name: string; depth: number; open: boolean; count: number }
  | { kind: "file"; file: T; depth: number };

const cmp = (a: string, b: string) => a.localeCompare(b, undefined, { sensitivity: "base", numeric: true });
const base = (p: string) => p.slice(p.lastIndexOf("/") + 1);

/** A sorted copy. */
export function sortFiles<T extends HasPath>(files: T[], sort: FileSort): T[] {
  const out = [...files];
  if (sort === "name") out.sort((a, b) => cmp(base(a.path), base(b.path)) || cmp(a.path, b.path));
  else if (sort === "status") out.sort((a, b) => cmp(a.status ?? "", b.status ?? "") || cmp(a.path, b.path));
  else out.sort((a, b) => cmp(a.path, b.path));
  return out;
}

interface Dir<T> {
  dirs: Map<string, Dir<T>>;
  files: T[];
}

function count<T>(d: Dir<T>): number {
  let n = d.files.length;
  for (const c of d.dirs.values()) n += count(c);
  return n;
}

/**
 * The rows to draw. In the tree, folders come before files, a folder holding only
 * one folder is joined with it ("docs/x/y"), and folders in `closed` hide their contents.
 */
export function fileRows<T extends HasPath>(files: T[], view: FileView, sort: FileSort, closed: Set<string>): FileRow<T>[] {
  if (view === "path") return sortFiles(files, sort).map((file) => ({ kind: "file", file, depth: 0 }));

  const root: Dir<T> = { dirs: new Map(), files: [] };
  for (const f of files) {
    const parts = f.path.split("/");
    let d = root;
    for (const p of parts.slice(0, -1)) {
      if (!d.dirs.has(p)) d.dirs.set(p, { dirs: new Map(), files: [] });
      d = d.dirs.get(p)!;
    }
    d.files.push(f);
  }

  const rows: FileRow<T>[] = [];
  const walk = (d: Dir<T>, prefix: string, depth: number) => {
    for (const name of [...d.dirs.keys()].sort(cmp)) {
      let label = name;
      let sub = d.dirs.get(name)!;
      // join a chain of folders that each hold just one folder
      while (sub.files.length === 0 && sub.dirs.size === 1) {
        const [only, next] = [...sub.dirs.entries()][0];
        label += "/" + only;
        sub = next;
      }
      const path = prefix + label;
      const open = !closed.has(path);
      rows.push({ kind: "dir", path, name: label, depth, open, count: count(sub) });
      if (open) walk(sub, path + "/", depth + 1);
    }
    for (const file of sortFiles(d.files, sort === "status" ? "status" : "name")) rows.push({ kind: "file", file, depth });
  };
  walk(root, "", 0);
  return rows;
}
