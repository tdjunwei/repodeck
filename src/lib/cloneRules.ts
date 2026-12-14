// Same rule as manage::check_clone_identity in the backend, so the Clone
// dialog can explain it before the user presses Clone.
import type { Profile } from "./api";

function inside(path: string, folder: string): boolean {
  const f = folder.replace(/\/+$/, "");
  return path === f || path.startsWith(f + "/");
}

const sameAccount = (host: string, username: string) => (a: { host: string; username: string }) =>
  a.host.toLowerCase() === host.toLowerCase() && a.username.toLowerCase() === username.toLowerCase();

/** The profile that names this account for this host, if any. */
export function ownerProfile(profiles: Profile[], host: string, username: string): Profile | undefined {
  return profiles.find((p) => !p.isDefault && p.accounts.some(sameAccount(host, username)));
}

/** Why this account may not clone into `dest`, or null when it may. */
export function cloneBlocked(profiles: Profile[], host: string, username: string, dest: string): string | null {
  const owner = ownerProfile(profiles, host, username);
  const atDest = profiles.find((p) => !p.isDefault && p.folders.some((f) => inside(dest, f)));
  if (owner) {
    return atDest?.id === owner.id
      ? null
      : `${username} belongs to profile "${owner.label}". Clone it into ${owner.folders.join(" or ")}.`;
  }
  const pinned = atDest?.accounts.find((a) => a.host.toLowerCase() === host.toLowerCase());
  return atDest && pinned
    ? `This folder belongs to profile "${atDest.label}", which uses ${pinned.username} on ${host}. ${username} can't clone here.`
    : null;
}
