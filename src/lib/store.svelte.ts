import { check, type Update } from "@tauri-apps/plugin-updater";
import { relaunch } from "@tauri-apps/plugin-process";
import { homeDir } from "@tauri-apps/api/path";
import { getCurrentWebview } from "@tauri-apps/api/webview";

/** Text size range; the backend clamps to the same values. */
export const UI_SCALE_MIN = 0.85;
export const UI_SCALE_MAX = 1.2;
import { toSlash } from "./platform";
import { locale, t, useLanguage } from "./i18n/index.svelte";
import type { LanguageSetting } from "./i18n/locale";
import { forgetSites } from "./site.svelte";
import { moveItem } from "./grouping";
import { pullNeedsChoice, pushNeedsChoice } from "./sync";
import { api, errorText, isUntrusted, onTrustNeeded, type Connection, type Divergence, type Profile, type RepoStatus, type Settings } from "./api";

export interface Toast {
  id: number;
  kind: "info" | "error" | "success";
  text: string;
}

class AppStore {
  settings = $state<Settings | null>(null);
  repoPaths = $state<string[]>([]);
  statuses = $state<Record<string, RepoStatus>>({});
  selected = $state<string | null>(null);
  scanning = $state(false);
  refreshing = $state(false);
  busy = $state<Record<string, string>>({}); // repo path -> what is running
  committing = $state<Record<string, boolean>>({}); // repo path -> a commit is being made
  toasts = $state<Toast[]>([]);
  profiles = $state<Profile[]>([]);
  connections = $state<Connection[]>([]);
  /** The user's home folder, to expand ~ in profile folders. */
  home = $state("");
  /** A newer version found by the updater, and what the install is doing. */
  update = $state<{ version: string; notes?: string; handle: Update } | null>(null);
  /** The new version's notes are on screen. */
  notesOpen = $state(false);
  updateState = $state<"idle" | "checking" | "downloading" | "error">("idle");
  updateProgress = $state(0);
  updateMessage = $state<(() => string) | null>(null);
  /** Settings dialog: which tab, and which profile to select. */
  settingsOpen = $state<{ tab: "folders" | "profiles" | "ai" | "about"; profileId?: string; origin?: string } | null>(null);

  /** origin: the config file a repo's identity really comes from, when it is not a profile. */
  openSettings(tab: "folders" | "profiles" | "ai" | "about", profileId?: string, origin?: string) {
    this.settingsOpen = { tab, profileId, origin };
  }
  /** True while a file diff fills the centre; the repo list folds away. */
  diffOpen = $state(false);
  /** Bumped after any write action so open views reload. */
  version = $state(0);
  private toastId = 0;

  /** Zoom the whole window so text and layout grow together. */
  async applyScale(scale: number) {
    const s = Math.min(UI_SCALE_MAX, Math.max(UI_SCALE_MIN, scale || 1));
    await getCurrentWebview().setZoom(s).catch(() => {});
  }

  async init() {
    onTrustNeeded((path) => this.askTrust(path));
    this.settings = await api.getSettings();
    this.applyLanguage();
    window.addEventListener("languagechange", () => this.applyLanguage());
    await this.applyScale(this.settings.uiScale);
    this.home = toSlash(await homeDir().catch(() => "")).replace(/\/+$/, "");
    await this.loadProfiles();
    await this.loadConnections();
    await this.rescan();
    const last = this.settings.lastRepo;
    if (last && this.repoPaths.includes(last)) this.selected = last;
  }

  /** Show the chosen language, in the window and the menu bar. */
  private applyLanguage() {
    useLanguage(this.settings?.language);
    api.menuLanguage(locale()).catch(() => {});
  }

  /** Change the language at once, and keep it. */
  async setLanguage(language: LanguageSetting) {
    if (!this.settings) return;
    this.settings.language = language;
    this.applyLanguage();
    try {
      await this.saveSettings();
    } catch (e) {
      this.toast("error", errorText(e));
    }
  }

  async rescan() {
    if (!this.settings) return;
    this.scanning = true;
    try {
      const scanned = await api.scanRepos(this.settings.roots, this.settings.scanDepth);
      const extra = this.settings.extraRepos.filter((p) => !scanned.includes(p));
      this.repoPaths = [...scanned, ...extra].sort((a, b) => a.toLowerCase().localeCompare(b.toLowerCase()));
      await this.refreshAll();
    } catch (e) {
      this.toast("error", errorText(e));
    } finally {
      this.scanning = false;
    }
  }

  /** silent: on startup, stay quiet when offline or when no release exists yet. */
  async checkForUpdates(silent = false) {
    this.updateState = "checking";
    this.updateMessage = null;
    try {
      const u = await check();
      this.update = u ? { version: u.version, notes: u.body ?? undefined, handle: u } : null;
      this.updateState = "idle";
      if (!u && !silent) this.updateMessage = () => t("update.latest");
    } catch (e) {
      this.updateState = silent ? "idle" : "error";
      if (!silent) this.updateMessage = () => t("update.cantCheck", { error: errorText(e) });
    }
  }

  async installUpdate() {
    if (!this.update) return;
    this.updateState = "downloading";
    this.updateProgress = 0;
    let total = 0;
    let done = 0;
    try {
      await this.update.handle.downloadAndInstall((ev) => {
        if (ev.event === "Started") total = ev.data.contentLength ?? 0;
        else if (ev.event === "Progress") {
          done += ev.data.chunkLength;
          this.updateProgress = total ? Math.round((done / total) * 100) : 0;
        }
      });
      await relaunch();
    } catch (e) {
      this.updateState = "error";
      this.updateMessage = () => t("update.failed", { error: errorText(e) });
    }
  }

  async loadConnections() {
    try {
      this.connections = await api.listConnections();
      forgetSites(); // a new or removed account can change what a repo's host is
    } catch (e) {
      this.toast("error", errorText(e));
    }
  }

  /** The profile chosen in the switcher (Default when none or it was removed). */
  get currentProfile(): Profile | undefined {
    const id = this.settings?.currentProfile;
    return this.profiles.find((p) => p.id === id) ?? this.profiles.find((p) => p.isDefault);
  }

  /** A profile folder as a real path (git expands a leading ~/). */
  expand(folder: string): string {
    return folder.startsWith("~/") && this.home ? `${this.home}/${folder.slice(2)}` : folder;
  }

  /** Accounts connected to a profile. */
  connectionsOf(profileId: string | undefined): Connection[] {
    return this.connections.filter((c) => c.profile === profileId);
  }

  /** Repos shown in the list: all, or only the current profile's (by includeIf folders). */
  get visibleRepos(): string[] {
    if (this.settings?.listScope !== "profile") return this.repoPaths;
    const cur = this.currentProfile?.id;
    return this.repoPaths.filter((r) => (this.profileOf(r) ?? this.profileForPath(r))?.id === cur);
  }

  async switchProfile(id: string) {
    if (!this.settings) return;
    const before = this.settings.currentProfile;
    this.settings.currentProfile = id;
    try {
      await api.saveSettings($state.snapshot(this.settings));
    } catch (e) {
      this.settings.currentProfile = before;
      this.toast("error", errorText(e));
      return;
    }
    if (!this.settings.switchGhWithProfile) return;
    const gh = this.connectionsOf(id).find((c) => c.host === "github.com");
    if (!gh) return;
    try {
      await api.ghSwitch(gh.username);
      this.toast("info", t("toast.ghNow", { user: gh.username }));
    } catch (e) {
      this.toast("error", errorText(e));
    }
  }

  async loadProfiles() {
    try {
      this.profiles = await api.listProfiles();
    } catch (e) {
      this.toast("error", errorText(e));
    }
  }

  /** The profile a repo commits with, if it comes from a known profile file. */
  profileOf(path: string): Profile | undefined {
    const origin = this.statuses[path]?.profile;
    return origin ? this.profiles.find((p) => p.id === origin) : undefined;
  }

  /** The profile git would use for a repo at `path` (by includeIf folders), else Default. */
  profileForPath(path: string): Profile | undefined {
    const match = this.profiles.find(
      (p) =>
        !p.isDefault &&
        p.folders.map((f) => this.expand(f)).some((f) => path === f || path.startsWith(f.replace(/\/+$/, "") + "/")),
    );
    return match ?? this.profiles.find((p) => p.isDefault);
  }

  /** Re-read everything that can change outside the app: profiles and their
   *  identities (git config edited in Terminal or another client), connected
   *  accounts, and every repo's status. Only a refresh the user asked for
   *  (`byUser`) turns the Refresh button's spinner on; the rest is silent. */
  async refreshAll(byUser = false) {
    if (byUser) this.refreshing = true;
    try {
      await Promise.all([this.loadProfiles(), this.loadConnections()]);
      const list = await api.repoStatuses(this.repoPaths);
      const next: Record<string, RepoStatus> = {};
      for (const s of list) next[s.path] = s;
      this.statuses = next;
    } catch (e) {
      this.toast("error", errorText(e));
    } finally {
      if (byUser) this.refreshing = false;
    }
  }

  /** The user asks for it, by button, key or menu: every repo's status, and the open one's history too. */
  async refresh() {
    if (this.refreshing) return; // clicked again before it was done
    await this.refreshAll(true);
    this.version++;
    const text = t("main.refreshed");
    this.toasts = this.toasts.filter((x) => x.text !== text); // one message, not a pile
    this.toast("info", text);
  }

  async refreshOne(path: string) {
    try {
      this.statuses[path] = await api.repoStatus(path);
    } catch (e) {
      this.toast("error", errorText(e));
    }
  }

  async select(path: string) {
    this.selected = path;
    if (this.settings) {
      this.settings.lastRepo = path;
      await this.saveSettings();
    }
  }

  async saveSettings() {
    if (!this.settings) return;
    this.settings = await api.saveSettings($state.snapshot(this.settings));
  }

  /** Bring a repo into the list (after clone/init/browse) and open it. */
  async addRepo(path: string) {
    if (!this.settings) return;
    const underRoot = this.settings.roots.some((r) => path.startsWith(r + "/"));
    if (!this.repoPaths.includes(path)) {
      if (!underRoot && !this.settings.extraRepos.includes(path)) {
        this.settings.extraRepos = [...this.settings.extraRepos, path];
      }
      this.repoPaths = [...this.repoPaths, path].sort((a, b) => a.toLowerCase().localeCompare(b.toLowerCase()));
    }
    await this.refreshOne(path);
    await this.select(path);
  }

  /** Remove a repo that was added by hand (does not touch the files). */
  async forgetRepo(path: string) {
    if (!this.settings) return;
    this.settings.extraRepos = this.settings.extraRepos.filter((p) => p !== path);
    await this.saveSettings();
    await this.rescan();
  }

  // ---- custom groups

  async setGroupMode(mode: Settings["groupMode"]) {
    if (!this.settings) return;
    this.settings.groupMode = mode;
    await this.saveSettings();
  }

  async createGroup(name: string, firstRepo?: string) {
    if (!this.settings) return;
    const id = Math.random().toString(36).slice(2, 10);
    this.settings.customGroups = [...this.settings.customGroups, { id, name, repos: [] }];
    if (firstRepo) await this.moveRepoToGroup(firstRepo, id);
    else await this.saveSettings();
  }

  async renameGroup(id: string, name: string) {
    if (!this.settings) return;
    this.settings.customGroups = this.settings.customGroups.map((g) => (g.id === id ? { ...g, name } : g));
    await this.saveSettings();
  }

  async deleteGroup(id: string) {
    if (!this.settings) return;
    this.settings.customGroups = this.settings.customGroups.filter((g) => g.id !== id);
    await this.saveSettings();
  }

  async moveGroup(id: string, delta: -1 | 1) {
    if (!this.settings) return;
    const gs = [...this.settings.customGroups];
    const i = gs.findIndex((g) => g.id === id);
    const j = i + delta;
    if (i < 0 || j < 0 || j >= gs.length) return;
    [gs[i], gs[j]] = [gs[j], gs[i]];
    this.settings.customGroups = gs;
    await this.saveSettings();
  }

  /** Drop a repo before or after another in the list (saved, so it survives a restart). */
  async reorderRepo(path: string, target: string, after: boolean) {
    if (!this.settings) return;
    this.settings.repoOrder = moveItem(this.settings.repoOrder ?? [], this.repoPaths, path, target, after);
    await this.saveSettings();
  }

  /** Drop a group before or after another: custom groups keep their own list, the rest a saved key order. */
  async reorderGroup(key: string, target: string, after: boolean, shown: string[]) {
    if (!this.settings) return;
    if (key.startsWith("custom:") && target.startsWith("custom:")) {
      const ids = this.settings.customGroups.map((g) => g.id);
      const next = moveItem(ids, ids, key.slice(7), target.slice(7), after);
      this.settings.customGroups = next.map((id) => this.settings!.customGroups.find((g) => g.id === id)!);
    } else {
      // keep the other mode's keys (folder vs profile) where they were
      const old = this.settings.groupOrder ?? [];
      this.settings.groupOrder = [...moveItem(old, shown, key, target, after), ...old.filter((k) => !shown.includes(k))];
    }
    await this.saveSettings();
  }

  /** A repo lives in at most one custom group; null takes it out of all of them. */
  async moveRepoToGroup(path: string, id: string | null) {
    if (!this.settings) return;
    this.settings.customGroups = this.settings.customGroups.map((g) => ({
      ...g,
      repos: g.id === id ? [...g.repos.filter((p) => p !== path), path] : g.repos.filter((p) => p !== path),
    }));
    await this.saveSettings();
  }

  async togglePin(path: string) {
    if (!this.settings) return;
    const pins = this.settings.pinned;
    this.settings.pinned = pins.includes(path) ? pins.filter((p) => p !== path) : [...pins, path];
    await this.saveSettings();
  }

  /**
   * Run a git write action on a repo, show the result, and refresh.
   * Returns true on success. `handled` may take care of an error itself.
   */
  async run(path: string, label: string, action: string, args: string[] = [], handled?: (error: string) => boolean): Promise<boolean> {
    this.busy[path] = label;
    try {
      const out = await api.action(path, action, args);
      this.toast("success", out ? `${label}\n${lastLines(out)}` : t("toast.done", { what: label }));
      return true;
    } catch (e) {
      // `handled` reads git's own words, so it gets them untranslated
      if (!handled?.(typeof e === "string" ? e : errorText(e))) this.toast("error", t("toast.failed", { what: label, error: errorText(e) }));
      return false;
    } finally {
      delete this.busy[path];
      await this.refreshOne(path);
      this.version++;
    }
  }

  /** The question whether to trust a repo, while it is on screen. */
  trustAsk = $state<{ path: string; answer: (trusted: boolean) => void } | null>(null);

  askTrust(path: string): Promise<boolean> {
    this.trustAsk?.answer(false); // one question at a time
    return new Promise((done) => {
      this.trustAsk = {
        path,
        answer: (trusted) => {
          this.trustAsk = null;
          done(trusted);
        },
      };
    });
  }

  /** Pull; when both sides have new commits, ask how to combine them. */
  async pull(path: string) {
    let ask = false;
    await this.run(path, t("action.pull"), "pull", [], (e) => (ask = pullNeedsChoice(e)));
    if (ask) await this.openDiverged(path, "pull");
  }

  /** Push; when the remote has commits this branch doesn't, ask what to do with them. */
  async push(path: string) {
    let ask = false;
    await this.run(path, t("action.push"), "push", [], (e) => (ask = pushNeedsChoice(e)));
    if (ask) await this.openDiverged(path, "push");
  }

  /** The dialog for a branch that went a different way than its remote copy. */
  diverged = $state<{ path: string; mode: "pull" | "push"; info: Divergence } | null>(null);

  async openDiverged(path: string, mode: "pull" | "push") {
    this.busy[path] = t("store.comparing");
    try {
      const info = await api.divergence(path, mode === "push");
      if (info.theirsCount === 0) this.toast("info", t("store.nothingThere", { remote: `${info.remote}/${info.target}`, branch: info.branch }));
      else this.diverged = { path, mode, info };
    } catch (e) {
      this.toast("error", t("toast.failed", { what: t("store.comparing"), error: errorText(e) }));
    } finally {
      delete this.busy[path];
    }
  }

  /** Fetch every repo, four at a time. */
  async fetchAll() {
    // repos the user hasn't trusted stay as they are; this is no moment to ask about each
    const queue = this.repoPaths.filter((p) => !isUntrusted(this.statuses[p]?.error));
    let failed = 0;
    let untrusted = this.repoPaths.length - queue.length;
    const worker = async () => {
      while (queue.length) {
        const p = queue.shift()!;
        this.busy[p] = t("store.fetching");
        try {
          await api.fetchQuietly(p);
        } catch (e) {
          if (typeof e === "string" && isUntrusted(e)) untrusted++;
          else failed++;
        } finally {
          delete this.busy[p];
        }
      }
    };
    await Promise.all([worker(), worker(), worker(), worker()]);
    await this.refreshAll();
    this.version++;
    const skipped = untrusted ? ` ${t("store.skipped", { n: untrusted })}` : "";
    this.toast(failed ? "error" : "success", (failed ? t("store.fetchFailed", { n: failed }) : t("store.fetched")) + skipped);
  }

  toast(kind: Toast["kind"], text: string) {
    const id = ++this.toastId;
    this.toasts.push({ id, kind, text });
    setTimeout(() => this.dismiss(id), kind === "error" ? 12000 : 4000);
  }

  dismiss(id: number) {
    this.toasts = this.toasts.filter((x) => x.id !== id);
  }
}

function lastLines(s: string, n = 4): string {
  return s.trim().split("\n").slice(-n).join("\n");
}

export const app = new AppStore();
