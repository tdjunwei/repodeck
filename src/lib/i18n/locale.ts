// Which language the app speaks. Pure, so it can be unit-tested.

export const LOCALES = ["en", "zh-Hans", "zh-Hant", "ja", "ko"] as const;
export type Locale = (typeof LOCALES)[number];
/** What Settings keeps: a language, or whatever the system uses. */
export type LanguageSetting = "system" | Locale;

/** Each language by its own name, so it can be found whatever is on screen now. */
export const LOCALE_NAMES: Record<Locale, string> = {
  en: "English",
  "zh-Hans": "简体中文",
  "zh-Hant": "繁體中文",
  ja: "日本語",
  ko: "한국어",
};

/** The supported language for a tag such as "zh-TW", "zh-Hans-CN" or "en_GB", or null. */
export function matchLocale(tag: string): Locale | null {
  const [lang, ...rest] = tag.toLowerCase().split(/[-_.@]/);
  if (lang === "zh") {
    // the script says it outright; without one, the region does
    if (rest.includes("hans")) return "zh-Hans";
    if (rest.includes("hant")) return "zh-Hant";
    return rest.some((r) => r === "tw" || r === "hk" || r === "mo") ? "zh-Hant" : "zh-Hans";
  }
  return lang === "en" || lang === "ja" || lang === "ko" ? lang : null;
}

/** The language to show: the chosen one, else the first of the system's that is supported, else English. */
export function resolveLocale(setting: string | null | undefined, system: readonly string[]): Locale {
  const chosen = LOCALES.find((l) => l === setting);
  if (chosen) return chosen;
  for (const tag of system) {
    const l = matchLocale(tag);
    if (l) return l;
  }
  return "en";
}
