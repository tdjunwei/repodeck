// What a repo's host and its pull requests are called (GitHub, GitLab "merge request", ...).
import { t } from "./i18n/index.svelte";
import { api, type Site } from "./api";

const fallback: Site = { kind: "github", name: "GitHub", noun: "pull request" };
const known = $state<Record<string, Site>>({});
const asked = new Set<string>();

/** The repo's site; GitHub's words until the app has answered. */
export function siteOf(path: string): Site {
  if (path && !asked.has(path)) {
    asked.add(path);
    api.prSite(path).then(
      (s) => {
        known[path] = s;
      },
      () => asked.delete(path),
    );
  }
  return known[path] ?? fallback;
}

/** Ask again next time (accounts changed). */
export function forgetSites() {
  asked.clear();
  for (const k of Object.keys(known)) delete known[k];
}

/** "pull request", or what the host calls it, in the app's language. */
export function nounOf(site: Site): string {
  return site.noun === "merge request" ? t("noun.mergeRequest") : t("noun.pullRequest");
}

/** "#12" or GitLab's "!12". */
export function refOf(site: Site, n: number): string {
  return `${site.kind === "gitlab" ? "!" : "#"}${n}`;
}

export function cap(s: string): string {
  return s.charAt(0).toUpperCase() + s.slice(1);
}

/** Labels for the merge methods the app offers. */
export function methodLabel(method: string): string {
  switch (method) {
    case "merge":
      return t("method.merge");
    case "squash":
      return t("method.squash");
    case "rebase":
      return t("method.rebase");
    case "fast_forward":
      return t("method.fastForward");
    default:
      return method;
  }
}
