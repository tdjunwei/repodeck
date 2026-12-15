// Same rule as manage::check_clone_profile in the backend, so the Clone
// dialog can explain it before the user presses Clone.
import { t } from "./i18n/index.svelte";
import { profileName } from "./names";
import type { Profile } from "./api";

function inside(path: string, folder: string): boolean {
  const f = folder.replace(/\/+$/, "");
  return path === f || path.startsWith(f + "/");
}

/** The profile a destination belongs to: the profile whose folders contain it, else Default. */
export function profileForDest(profiles: Profile[], dest: string): Profile | undefined {
  return (
    profiles.find((p) => !p.isDefault && p.folders.some((f) => inside(dest, f))) ?? profiles.find((p) => p.isDefault)
  );
}

/** Why an account of `accountProfile` may not clone into `dest`, or null when it may. */
export function cloneBlocked(profiles: Profile[], accountProfile: string, username: string, dest: string): string | null {
  const at = profileForDest(profiles, dest);
  if (at?.id === accountProfile) return null;
  const owner = profiles.find((p) => p.id === accountProfile);
  if (!owner) return t("cloneRule.gone", { user: username });
  if (!owner.isDefault) return t("cloneRule.into", { user: username, profile: owner.label, folders: owner.folders.join(t("common.or")) });
  return t("cloneRule.elsewhere", { user: username, profile: profileName(owner), other: at ? profileName(at) : "?" });
}
