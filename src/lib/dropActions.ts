// What to offer when one branch is dropped on another branch or on a commit.
// Mirrors GitKraken's drag-and-drop menu. No side effects, so it can be unit-tested.
import { t } from "./i18n/index.svelte";


export interface Ref {
  name: string; // "development" or "origin/staging"
  remote: boolean;
  sha: string;
  upstream: string | null; // for local branches, e.g. "origin/development"
}

export interface Ctx {
  head: string | null; // checked-out local branch
  noun?: string; // what the host calls a pull request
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
    { header: t("drop.resetTo", { name: subject.name, sha: short }) },
    {
      label: t("drop.soft"),
      op: { kind: "git", action: "reset", args: [subject.name, sha, "soft"] },
      blockedBy: blocked,
    },
    {
      label: t("drop.mixed"),
      op: { kind: "git", action: "reset", args: [subject.name, sha, "mixed"] },
      blockedBy: blocked,
    },
    {
      label: t("drop.hard"),
      op: { kind: "git", action: "reset", args: [subject.name, sha, "hard"] },
      danger: true,
      confirm: t("drop.askHard", { name: subject.name, sha: short }),
      blockedBy: blocked,
    },
  ];
}

function checkoutFirst(subject: Ref, ctx: Ctx): ActionSpec[] {
  if (subject.remote || ctx.head === subject.name) return [];
  return [{ label: t("action.checkout", { name: subject.name }), op: { kind: "checkout", name: subject.name } }, sep];
}

export function dropOnBranch(src: Ref, dst: Ref, ctx: Ctx): ActionSpec[] {
  if (src.name === dst.name) return [];

  if (src.remote && dst.remote) {
    return [
      {
        label: t("drop.pull", { noun: ctx.noun ?? t("noun.pullRequest"), base: dst.name, head: src.name }),
        op: { kind: "pr", base: dst.name, head: src.name },
      },
    ];
  }

  // The local branch is the one that gets changed.
  const subject = src.remote ? dst : src;
  const other = src.remote ? src : dst;
  const needsHead = ctx.head === subject.name ? undefined : t("drop.checkoutFirst", { name: subject.name });

  const items: ActionSpec[] = [...checkoutFirst(subject, ctx)];
  items.push(
    {
      label: t("drop.fastForward", { name: subject.name, other: other.name }),
      op: { kind: "git", action: "fastForward", args: [subject.name, other.name] },
    },
    {
      label: t("drop.merge", { name: subject.name, other: other.name }),
      op: { kind: "git", action: "merge", args: [subject.name, other.name] },
      blockedBy: needsHead,
    },
    {
      label: t("drop.rebase", { name: subject.name, other: other.name }),
      op: { kind: "git", action: "rebase", args: [subject.name, other.name] },
      blockedBy: needsHead,
    },
  );

  const otherRemote = remoteOf(other);
  if (subject === src && otherRemote) {
    items.push(sep, {
      label: t("drop.push", { name: subject.name, remote: otherRemote }),
      op: { kind: "git", action: "pushTo", args: [subject.name, otherRemote] },
      danger: true,
      confirm: t("drop.askPush", { name: subject.name, remote: otherRemote }),
    });
  }

  items.push(sep, ...resetItems(subject, other.sha, needsHead));

  const subjectRemote = remoteOf(subject) ?? `origin/${subject.name}`;
  if (otherRemote && otherRemote !== subjectRemote) {
    items.push(sep, {
      label: t("drop.pull", { noun: ctx.noun ?? t("noun.pullRequest"), base: otherRemote, head: subjectRemote }),
      op: { kind: "pr", base: otherRemote, head: subjectRemote },
    });
  }
  return items;
}

export function dropOnCommit(src: Ref, sha: string, ctx: Ctx): ActionSpec[] {
  if (src.remote) return [];
  const needsHead = ctx.head === src.name ? undefined : t("drop.checkoutFirst", { name: src.name });
  return [...checkoutFirst(src, ctx), ...resetItems(src, sha, needsHead)];
}
