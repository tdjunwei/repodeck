<script lang="ts">
  import { t, backendText } from "./i18n/index.svelte";
  // A repo brings programs of its own: say which, and let the user decide.
  import { api, errorText, type TrustFindings } from "./api";

  let {
    path,
    view,
    onanswer,
  }: {
    path: string;
    /** true: the repo isn't even looked into before it is trusted; false: it can't be changed. */
    view: boolean;
    onanswer: (trusted: boolean) => void;
  } = $props();

  const name = $derived(path.split("/").pop());
  const parent = $derived(path.split("/").slice(0, -1).join("/"));
  let found = $state<TrustFindings | null>(null);
  let error = $state<unknown>(null); // as it came, so it follows the language
  let busy = $state(false);

  $effect(() => {
    api.trustFindings(path).then(
      (f) => (found = f),
      (e) => (error = e),
    );
  });

  async function trust(folder: boolean) {
    busy = true;
    error = null;
    try {
      await api.trustAdd(folder ? parent : path, folder);
      onanswer(true);
    } catch (e) {
      error = e;
    } finally {
      busy = false;
    }
  }
</script>

<div class="question">
  <h2>{t("trust.title", { name: name ?? path })}</h2>
  <p>
    {#if view}
      {t("trust.programs")}
    {:else}
      {t("trust.hooks")}
    {/if}
  </p>
  {#if found}
    <div class="found">
      {#each [...found.programs, ...found.hooks] as f (f.name + f.value)}
        <div><code class="key">{backendText(f.name)}</code><code class="value">{backendText(f.value)}</code></div>
      {/each}
    </div>
  {/if}
  <p class="muted">{t("trust.advice")}</p>
  {#if error}<p class="error">{errorText(error)}</p>{/if}
  <div class="actions">
    {#if !view}<button onclick={() => onanswer(false)} disabled={busy}>{t("common.cancel")}</button>{/if}
    {#if parent}<button onclick={() => trust(true)} disabled={busy} title={parent}>{t("trust.folder", { folder: parent.split("/").pop() ?? parent })}</button>{/if}
    <button class:primary={!view} onclick={() => trust(false)} disabled={busy}>{t("trust.repo")}</button>
  </div>
</div>

<style>
  .question {
    display: flex;
    flex-direction: column;
    gap: 12px;
    max-width: 600px;
    text-align: left;
  }
  h2 {
    margin: 0;
    font-size: 17px;
    overflow-wrap: anywhere;
  }
  p {
    margin: 0;
    font-size: 13px;
    line-height: 1.55;
  }
  .muted {
    font-size: 12px;
    color: var(--muted);
  }
  .error {
    color: var(--bad);
    font-size: 12px;
    white-space: pre-wrap;
  }
  .found {
    display: flex;
    flex-direction: column;
    gap: 6px;
    max-height: 220px;
    overflow-y: auto;
    padding: 10px 12px;
    border: 1px solid var(--line);
    border-radius: 8px;
    background: var(--bg);
  }
  .found code {
    font-family: var(--mono);
    font-size: 12px;
    overflow-wrap: anywhere;
  }
  .key {
    margin-right: 10px;
    color: var(--warn);
  }
  .value {
    color: var(--muted);
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: 8px;
  }
</style>
