// Names the app gives things itself, in the app's language.
import { t } from "./i18n/index.svelte";
import { isWindows } from "./platform";

/** A profile's name; the default one has no name of its own. */
export const profileName = (p: { label: string; isDefault: boolean }): string => (p.isDefault ? t("profile.default") : p.label);

/** The file manager of this computer. */
export const fileManagerName = (): string => (isWindows ? t("app.explorer") : t("app.finder"));

/** "merge", "rebase", ... as the backend reports what is in progress. */
export function operationName(op: string): string {
  switch (op) {
    case "merge":
      return t("op.merge");
    case "rebase":
      return t("op.rebase");
    case "cherry-pick":
      return t("op.cherryPick");
    case "revert":
      return t("op.revert");
    default:
      return op;
  }
}
