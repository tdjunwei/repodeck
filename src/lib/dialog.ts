// The system's question box, with its buttons in the app's language.
import { ask as systemAsk } from "@tauri-apps/plugin-dialog";
import { t } from "./i18n/index.svelte";

export function ask(text: string, options: { kind?: "info" | "warning" | "error"; okLabel?: string } = {}): Promise<boolean> {
  return systemAsk(text, {
    title: "RepoDeck",
    kind: options.kind,
    okLabel: options.okLabel ?? t("common.yes"),
    cancelLabel: t("common.no"),
  });
}
