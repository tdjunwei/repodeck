// Pop / apply / delete a stash, with the question before deleting. Shared by
// the branch panel and the stash detail.
import { t } from "./i18n/index.svelte";
import { ask } from "./dialog.svelte";
import { api, errorText, type Stash } from "./api";
import { app } from "./store.svelte";

export async function stashAction(path: string, s: Stash, kind: "apply" | "pop" | "drop"): Promise<boolean> {
  if (kind === "drop" && !(await ask(t("stash.askDelete", { message: s.message }), { kind: "warning" })))
    return false;
  let done = false;
  try {
    if (kind === "drop") await api.stashDrop(path, s.sha);
    else await api.stashApply(path, s.sha, kind === "pop");
    app.toast("success", kind === "drop" ? t("stash.deleted") : kind === "pop" ? t("stash.popped") : t("stash.applied"));
    done = true;
  } catch (e) {
    app.toast("error", errorText(e));
  } finally {
    await app.refreshOne(path);
    app.version++;
  }
  return done;
}
