// What to offer when one branch is dropped on another branch or on a commit.
// Mirrors GitKraken's drag-and-drop menu. Pure, so it can be unit-tested.

export interface Ref {
  name: string; // "development" or "origin/staging"
  remote: boolean;
  sha: string;
  upstream: string | null; // for local branches, e.g. "origin/development"
}

export interface Ctx {
  head: string | null; // checked-out local branch
}

export type Op =
  | { kind: "git"; action: string; args: string[] }
  | { kind: "pr"; base: string; head: string }
  | { kind: "checkout"; name: string };

export interface ActionSpec {
  label?: string;
  header?: string;
  separator?: boolean;
  op?: Op;
  danger?: boolean;
  /** Ask before running, with this question. */
  confirm?: string;
  /** Disabled with this explanation. */
  blockedBy?: string;
}

const sep: ActionSpec = { separator: true };

function remoteOf(ref: Ref): string | null {
  return ref.remote ? ref.name : ref.upstream;
}

function resetItems(subject: Ref, sha: string, blocked: string | undefined): ActionSpec[] {
  const short = sha.slice(0, 7);
  return [
    { header: `Reset ${subject.name} to ${short}` },
    {
      label: "Soft — keep all changes staged",
      op: { kind: "git", action: "reset", args: [subject.name, sha, "soft"] },
      blockedBy: blocked,
    },
    {
      label: "Mixed — keep changes in the working tree",
      op: { kind: "git", action: "reset", args: [subject.name, sha, "mixed"] },
      blockedBy: blocked,
    },
    {
      label: "Hard — discard all changes",
      op: { kind: "git", action: "reset", args: [subject.name, sha, "hard"] },
      danger: true,
      confirm: `Hard reset ${subject.name} to ${short}? Uncommitted changes and commits after it on this branch will be lost.`,
      blockedBy: blocked,
    },
  ];
}

function checkoutFirst(subject: Ref, ctx: Ctx): ActionSpec[] {
  if (subject.remote || ctx.head === subject.name) return [];
  return [{ label: `Checkout ${subject.name}`, op: { kind: "checkout", name: subject.name } }, sep];
}

export function dropOnBranch(src: Ref, dst: Ref, ctx: Ctx): ActionSpec[] {
  if (src.name === dst.name) return [];

  if (src.remote && dst.remote) {
    return [
      {
        label: `Start a pull request to ${dst.name} from ${src.name}`,
        op: { kind: "pr", base: dst.name, head: src.name },
      },
    ];
  }

  // The local branch is the one that gets changed.
  const subject = src.remote ? dst : src;
  const other = src.remote ? src : dst;
  const needsHead = ctx.head === subject.name ? undefined : `checkout ${subject.name} first`;

  const items: ActionSpec[] = [...checkoutFirst(subject, ctx)];
  items.push(
    {
      label: `Fast-forward ${subject.name} to ${other.name}`,
      op: { kind: "git", action: "fastForward", args: [subject.name, other.name] },
    },
    {
      label: `Merge ${other.name} into ${subject.name}`,
      op: { kind: "git", action: "merge", args: [subject.name, other.name] },
      blockedBy: needsHead,
    },
    {
      label: `Rebase ${subject.name} onto ${other.name}`,
      op: { kind: "git", action: "rebase", args: [subject.name, other.name] },
      blockedBy: needsHead,
    },
  );

  const otherRemote = remoteOf(other);
  if (subject === src && otherRemote) {
    items.push(sep, {
      label: `Push ${subject.name} to ${otherRemote}`,
      op: { kind: "git", action: "pushTo", args: [subject.name, otherRemote] },
      danger: true,
      confirm: `Push local ${subject.name} to ${otherRemote}? This updates the remote branch ${otherRemote}.`,
    });
  }

  items.push(sep, ...resetItems(subject, other.sha, needsHead));

  const subjectRemote = remoteOf(subject) ?? `origin/${subject.name}`;
  if (otherRemote && otherRemote !== subjectRemote) {
    items.push(sep, {
      label: `Start a pull request to ${otherRemote} from ${subjectRemote}`,
      op: { kind: "pr", base: otherRemote, head: subjectRemote },
    });
  }
  return items;
}

export function dropOnCommit(src: Ref, sha: string, ctx: Ctx): ActionSpec[] {
  if (src.remote) return [];
  const needsHead = ctx.head === src.name ? undefined : `checkout ${src.name} first`;
  return [...checkoutFirst(src, ctx), ...resetItems(src, sha, needsHead)];
}
