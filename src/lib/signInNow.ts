// The app's one browser sign-in, with the real backend behind it.
import { openUrl } from "@tauri-apps/plugin-opener";
import { api, errorText } from "./api";
import { BrowserSignIn } from "./browserSignIn.svelte";
import { backendText, t } from "./i18n/index.svelte";
import { profileName } from "./names";
import { app } from "./store.svelte";

export const signIn = new BrowserSignIn({
  start: (provider, host, clientId) => api.deviceStart(provider, host, clientId),
  poll: (w) => api.devicePoll(w.provider, w.host, w.clientId, w.deviceCode, !!w.ownClientId, w.profile.id),
  openPage: (url) => openUrl(url),
  copy: (text) => navigator.clipboard.writeText(text),
  added: () => Promise.all([app.loadConnections(), app.loadProfiles()]),
  toast: (kind, text) => app.toast(kind, text),
  say: {
    connected: (c, p) => t("accounts.connected", { user: c.username, host: c.host, profile: profileName(p) }),
    expired: () => t("accounts.codeExpired"),
    denied: (message) => backendText(message),
    error: errorText,
  },
});
