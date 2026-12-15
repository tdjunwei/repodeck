// Yes-or-no questions, asked in the app's own window: the system's question box has
// "yes" as its default button, so a stray Enter would discard or delete.
import { t } from "./i18n/index.svelte";

export interface Question {
  text: string;
  yes: string;
  no: string;
  /** Something could be lost: Enter means no. */
  careful: boolean;
  answer: (yes: boolean) => void;
}

/** The question on screen (ConfirmDialog.svelte). */
export const asking = $state<{ now: Question | null }>({ now: null });

export function ask(text: string, options: { kind?: "info" | "warning" | "error"; okLabel?: string } = {}): Promise<boolean> {
  asking.now?.answer(false); // one question at a time
  return new Promise((done) => {
    asking.now = {
      text,
      yes: options.okLabel ?? t("common.yes"),
      no: options.okLabel ? t("common.cancel") : t("common.no"),
      careful: options.kind === "warning",
      answer: (yes) => {
        asking.now = null;
        done(yes);
      },
    };
  });
}
