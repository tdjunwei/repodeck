import type { Account, Profile } from "./api";

/** A profile's form while it is being edited; `id` is null for one that doesn't exist yet. */
export interface Draft {
  id: string | null;
  label: string;
  userName: string;
  userEmail: string;
  accounts: Account[];
  folders: string[];
}

export function draftOf(p: Profile): Draft {
  return {
    id: p.id,
    label: p.label,
    userName: p.userName ?? "",
    userEmail: p.userEmail ?? "",
    accounts: p.accounts.map((a) => ({ ...a })),
    folders: [...p.folders],
  };
}

/** The form after a save: the saved values, except the fields changed since `base` while it was saving. */
export function keepTyping(now: Draft, base: Draft, saved: Profile): Draft {
  const after = draftOf(saved);
  const typed = (f: keyof Draft) => f !== "id" && JSON.stringify(now[f]) !== JSON.stringify(base[f]);
  return Object.fromEntries((Object.keys(after) as (keyof Draft)[]).map((f) => [f, typed(f) ? now[f] : after[f]])) as unknown as Draft;
}
