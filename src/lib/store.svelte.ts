import { api, errorText, type Profile, type RepoStatus, type Settings } from "./api";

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
  toasts = $state<Toast[]>([]);
  profiles = $state<Profile[]>([]);
  /** Settings dialog: which tab, and which profile to select. */
  settingsOpen = $state<{ tab: "folders" | "profiles"; profileId?: string; origin?: string } | null>(null);

  /** origin: the config file a repo's identity really comes from, when it is not a profile. */
  openSettings(tab: "folders" | "profiles", profileId?: string, origin?: string) {
    this.settingsOpen = { tab, profileId, origin };
  }
  /** True while a file diff fills the centre; the repo list folds away. */
  diffOpen = $state(false);
  /** Bumped after any write action so open views reload. */
  version = $state(0);
  private toastId = 0;

  async init() {
    this.settings = await api.getSettings();
    await this.loadProfiles();
    await this.rescan();
    const last = this.settings.lastRepo;
    if (last && this.repoPaths.includes(last)) this.selected = last;
  }

  async rescan() {
    if (!this.settings) return;
    this.scanning = true;
    try {
      this.repoPaths = await api.scanRepos(this.settings.roots, this.settings.scanDepth);
      await this.refreshAll();
    } catch (e) {
      this.toast("error", errorText(e));
    } finally {
      this.scanning = false;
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

  async refreshAll() {
    this.refreshing = true;
    try {
      const list = await api.repoStatuses(this.repoPaths);
      const next: Record<string, RepoStatus> = {};
      for (const s of list) next[s.path] = s;
      this.statuses = next;
    } catch (e) {
      this.toast("error", errorText(e));
    } finally {
      this.refreshing = false;
    }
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

  async togglePin(path: string) {
    if (!this.settings) return;
    const pins = this.settings.pinned;
    this.settings.pinned = pins.includes(path) ? pins.filter((p) => p !== path) : [...pins, path];
    await this.saveSettings();
  }

  /**
   * Run a git write action on a repo, show the result, and refresh.
   * Returns true on success.
   */
  async run(path: string, label: string, action: string, args: string[] = []): Promise<boolean> {
    this.busy[path] = label;
    try {
      const out = await api.action(path, action, args);
      this.toast("success", out ? `${label}\n${lastLines(out)}` : `${label}: done`);
      return true;
    } catch (e) {
      this.toast("error", `${label} failed\n${errorText(e)}`);
      return false;
    } finally {
      delete this.busy[path];
      await this.refreshOne(path);
      this.version++;
    }
  }

  /** Fetch every repo, four at a time. */
  async fetchAll() {
    const queue = [...this.repoPaths];
    let failed = 0;
    const worker = async () => {
      while (queue.length) {
        const p = queue.shift()!;
        this.busy[p] = "Fetching";
        try {
          await api.action(p, "fetch");
        } catch {
          failed++;
        } finally {
          delete this.busy[p];
        }
      }
    };
    await Promise.all([worker(), worker(), worker(), worker()]);
    await this.refreshAll();
    this.version++;
    this.toast(failed ? "error" : "success", failed ? `Fetch all: ${failed} repo(s) failed` : "Fetched all repos");
  }

  toast(kind: Toast["kind"], text: string) {
    const id = ++this.toastId;
    this.toasts.push({ id, kind, text });
    setTimeout(() => this.dismiss(id), kind === "error" ? 12000 : 4000);
  }

  dismiss(id: number) {
    this.toasts = this.toasts.filter((t) => t.id !== id);
  }
}

function lastLines(s: string, n = 4): string {
  return s.trim().split("\n").slice(-n).join("\n");
}

export const app = new AppStore();
