// The browser sign-in that is under way. It belongs to the app, not to the accounts
// panel: the panel goes when another profile or tab is opened or the settings are
// closed, and its code and Cancel button have to be there again on the way back.
import type { Connection, DeviceStart, PollResult, Profile, ProviderId } from "./api";
import { atMost, waitForApproval } from "./signIn";

/** What was asked for. */
export interface Asked {
  provider: ProviderId;
  host: string;
  /** Of the server's own OAuth application, if it needs one. */
  ownClientId: string | null;
  /** The profile the account goes to: the one that was open at the start. */
  profile: Profile;
}
/** The website gave a code; it has to be approved there. */
export type Waiting = Asked & DeviceStart;

/** An accounts panel on screen. */
export interface Panel {
  profileId: string;
  /** An account was added, to this profile or another. */
  connected(profileId: string): void;
  failed(text: string): void;
}

interface Deps {
  start(provider: ProviderId, host: string, clientId: string | null): Promise<DeviceStart>;
  poll(w: Waiting): Promise<PollResult>;
  openPage(url: string): Promise<unknown>;
  copy(text: string): Promise<unknown>;
  /** The account is saved: show it. */
  added(): Promise<unknown>;
  toast(kind: "success" | "error", text: string): void;
  say: { connected(c: Connection, p: Profile): string; expired(): string; denied(message: string): string; error(e: unknown): string };
}

export class BrowserSignIn {
  waiting = $state<Waiting | null>(null);
  /** The website was asked for a code. */
  starting = $state<Asked | null>(null);
  /** Whether the code is on the clipboard; null: not known yet. */
  copied = $state<boolean | null>(null);
  /** Counts sign-ins: whatever belongs to an earlier or cancelled one stops. */
  private attempt = 0;
  private panels = new Set<Panel>();

  constructor(private deps: Deps) {}

  /** The one waiting for this profile. */
  of(profileId: string): Waiting | null {
    return this.waiting?.profile.id === profileId ? this.waiting : null;
  }

  /** The one this profile is still to get a code for. */
  startingFor(profileId: string): Asked | null {
    return this.starting?.profile.id === profileId ? this.starting : null;
  }

  /** The profile that is signing in. */
  get profileId(): string | null {
    return (this.waiting ?? this.starting)?.profile.id ?? null;
  }

  /** Tell a panel what happens while it is on screen; call the result when it goes. */
  watch(panel: Panel): () => void {
    this.panels.add(panel);
    return () => void this.panels.delete(panel);
  }

  /** There is one at a time: a new one takes the place of the one before. */
  async begin(asked: Asked) {
    const { provider, host, ownClientId, profile } = asked;
    this.cancel();
    const mine = this.attempt;
    this.starting = asked;
    try {
      const d = await this.deps.start(provider, host, ownClientId);
      if (mine !== this.attempt) return;
      const w: Waiting = { ...asked, ...d };
      this.waiting = w;
      this.finish(mine, w);
      // the page takes the focus, and copying needs it; but copying may also never end
      await atMost(1000, this.copy());
      if (mine === this.attempt) await this.deps.openPage(d.verificationUri);
    } catch (e) {
      if (mine === this.attempt) this.fail(profile, this.deps.say.error(e));
    } finally {
      if (mine === this.attempt) this.starting = null;
    }
  }

  async copy() {
    const mine = this.attempt;
    const code = this.waiting?.userCode;
    if (!code) return;
    this.copied = null;
    let ok = true;
    try {
      await this.deps.copy(code);
    } catch {
      ok = false;
    }
    if (mine === this.attempt) this.copied = ok;
  }

  async openAgain() {
    const w = this.waiting;
    if (!w) return;
    try {
      await this.deps.openPage(w.verificationUri);
    } catch (e) {
      this.fail(w.profile, this.deps.say.error(e));
    }
  }

  cancel() {
    this.attempt++;
    this.waiting = null;
    this.copied = null;
    this.starting = null;
  }

  private async finish(mine: number, w: Waiting) {
    const current = () => mine === this.attempt;
    try {
      const r = await waitForApproval(w, () => this.deps.poll(w), current);
      if (!r) return;
      if (r.status === "done") {
        // also when it was cancelled just then: the account is connected all the same
        if (current()) this.cancel();
        await this.deps.added();
        for (const p of this.panels) p.connected(w.profile.id);
        this.deps.toast("success", this.deps.say.connected(r.connection, w.profile));
        return;
      }
      this.cancel();
      this.fail(w.profile, r.status === "denied" ? this.deps.say.denied(r.message) : this.deps.say.expired());
    } catch (e) {
      if (!current()) return;
      this.cancel();
      this.fail(w.profile, this.deps.say.error(e));
    }
  }

  /** In the profile's panel, or as a message when that isn't on screen. */
  private fail(profile: Profile, text: string) {
    const here = [...this.panels].filter((p) => p.profileId === profile.id);
    for (const p of here) p.failed(text);
    if (!here.length) this.deps.toast("error", text);
  }
}
