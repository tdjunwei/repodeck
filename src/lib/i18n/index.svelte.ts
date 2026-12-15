// The app's words. `t("some.key", { name })` gives the text in the current
// language; a missing key or value is a type error. English (en.ts) is the
// reference; every other language has to have the same keys.
import { translator } from "./backend";
import { en } from "./en";
import { format, type ParamsOf } from "./format";
import { ja } from "./ja";
import { ko } from "./ko";
import { matchLocale, resolveLocale, type LanguageSetting, type Locale } from "./locale";
import { zhHans } from "./zh-Hans";
import { zhHant } from "./zh-Hant";

export type Key = keyof typeof en;
export type Messages = Record<Key, string>;
export type Args<K extends Key> = [ParamsOf<(typeof en)[K]>] extends [never]
  ? []
  : [params: Record<ParamsOf<(typeof en)[K]>, string | number>];

export const dictionaries: Record<Locale, Messages> = { en, "zh-Hans": zhHans, "zh-Hant": zhHant, ja, ko };

const now = $state<{ locale: Locale }>({ locale: "en" });

export const locale = (): Locale => now.locale;

/** Use the chosen language, or the system's. Everything on screen follows at once. */
export function useLanguage(setting: LanguageSetting | undefined) {
  now.locale = resolveLocale(setting, typeof navigator === "undefined" ? [] : navigator.languages);
  // also picks the right font for the characters Chinese, Japanese and Korean share (app.css)
  if (typeof document !== "undefined") document.documentElement.lang = now.locale;
}

export function t<K extends Key>(key: K, ...args: Args<K>): string {
  return format(dictionaries[now.locale][key], args[0]);
}

/** The message itself, with its placeholders and tags (for Rich.svelte). */
export const template = (key: Key): string => dictionaries[now.locale][key];

const backendKeys = (Object.keys(en) as Key[]).filter((k) => k.startsWith("backend."));
const translate = translator(
  Object.fromEntries(backendKeys.map((k) => [k, en[k]])),
  (key) => dictionaries[now.locale][key as Key],
);

/** A message from the backend in the app's language; what git or a server said stays as it is. */
export function backendText(text: string): string {
  return now.locale === "en" ? text : translate(text);
}

/** A moment as this language writes it; the system's own variant when it is the same language ("en-GB"). */
export function dateTime(when: string | number): string {
  if (!when) return "";
  const tag = navigator.languages.find((l) => matchLocale(l) === now.locale) ?? now.locale;
  return new Date(when).toLocaleString(tag);
}
