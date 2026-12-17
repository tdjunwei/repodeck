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
  /** The button that goes ahead, when it is asked. */
  confirmButton?: string;
  /** Disabled with this explanation. */
  blockedBy?: string;
  /** Said next to it, for example that another branch gets checked out. */
  hint?: string;
  /** Opens a submenu instead of running. */
  children?: ActionSpec[];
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
      confirmButton: t("drop.resetButton"),
      blockedBy: blocked,
    },
  ];
}

function checkoutFirst(subject: Ref, ctx: Ctx): ActionSpec[] {
  if (subject.remote || ctx.head === subject.name) return [];
  return [{ label: t("action.checkout", { name: subject.name }), op: { kind: "checkout", name: subject.name } }, sep];
}

/** `src` was dragged onto `dst`: fast-forward and merge change `dst`, the rest changes `src`. */
export function dropOnBranch(src: Ref, dst: Ref, ctx: Ctx): ActionSpec[] {
  if (src.name === dst.name && src.remote === dst.remote) return [];
  const noun = ctx.noun ?? t("noun.pullRequest");

  if (src.remote && dst.remote) {
    return [{ label: t("drop.pull", { noun, base: dst.name, head: src.name }), op: { kind: "pr", base: dst.name, head: src.name } }];
  }

  // A remote branch can't be changed here, so then it is the local one that changes.
  const into = dst.remote ? src : dst;
  const from = dst.remote ? dst : src;
  const moved = src.remote ? dst : src;
  const other = src.remote ? src : dst;
  const switches = (name: string) => (ctx.head === name ? undefined : t("drop.switches", { name }));

  const items: ActionSpec[] = [
    {
      label: t("drop.fastForward", { name: into.name, other: from.name }),
      op: { kind: "git", action: "fastForward", args: [into.name, from.name] },
    },
    {
      label: t("drop.merge", { name: into.name, other: from.name }),
      op: { kind: "git", action: "merge", args: [into.name, from.name] },
      hint: switches(into.name),
    },
    {
      label: t("drop.rebase", { name: moved.name, other: other.name }),
      op: { kind: "git", action: "rebase", args: [moved.name, other.name] },
      hint: switches(moved.name),
    },
    sep,
  ];

  const otherRemote = remoteOf(other);
  if (moved === src && otherRemote) {
    items.push({
      label: t("drop.push", { name: moved.name, remote: otherRemote }),
      op: { kind: "git", action: "pushTo", args: [moved.name, otherRemote] },
      danger: true,
      confirm: t("drop.askPush", { name: moved.name, remote: otherRemote }),
      confirmButton: t("action.push"),
    });
  }

  const blocked = ctx.head === moved.name ? undefined : t("drop.checkoutFirst", { name: moved.name });
  const [title, ...modes] = resetItems(moved, other.sha, blocked);
  items.push({ label: title.header, blockedBy: blocked, children: modes });

  // The pull request goes the way of the drag: the dragged branch into the one it is dropped on,
  // even when it is the local branch that changes above.
  const base = remoteOf(dst);
  const head = remoteOf(src) ?? `origin/${src.name}`;
  if (base && base !== head) {
    items.push(sep, {
      // a branch that was never pushed is pushed when the pull request is created
      label: remoteOf(src)
        ? t("drop.pull", { noun, base, head })
        : t("drop.pushPull", { noun, base, head: src.name }),
      op: { kind: "pr", base, head },
    });
  }
  return items;
}

export function dropOnCommit(src: Ref, sha: string, ctx: Ctx): ActionSpec[] {
  if (src.remote) return [];
  const needsHead = ctx.head === src.name ? undefined : t("drop.checkoutFirst", { name: src.name });
  return [...checkoutFirst(src, ctx), ...resetItems(src, sha, needsHead)];
}
