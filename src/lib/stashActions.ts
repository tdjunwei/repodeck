// Pop / apply / delete a stash, with the question before deleting. Shared by
// the branch panel and the stash detail.
import { ask } from "@tauri-apps/plugin-dialog";
import { api, errorText, type Stash } from "./api";
import { app } from "./store.svelte";

export async function stashAction(path: string, s: Stash, kind: "apply" | "pop" | "drop"): Promise<boolean> {
  if (kind === "drop" && !(await ask(`Delete the stash "${s.message}"? This can't be undone.`, { title: "RepoDeck", kind: "warning" })))
    return false;
  let done = false;
  try {
    if (kind === "drop") await api.stashDrop(path, s.name);
    else await api.stashApply(path, s.name, kind === "pop");
    app.toast("success", kind === "drop" ? "Stash deleted" : kind === "pop" ? "Stash popped" : "Stash applied");
    done = true;
  } catch (e) {
    app.toast("error", errorText(e));
  } finally {
    await app.refreshOne(path);
    app.version++;
  }
  return done;
}
