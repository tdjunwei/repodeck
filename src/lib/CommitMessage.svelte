<script lang="ts">
  // A commit's message in the detail pane; click it (or the pencil) to change it.
  import { api, errorText, type AiSent } from "./api";
  import { app } from "./store.svelte";
  import { sentNote } from "./aiFormat";

  let {
    path,
    sha,
    message,
    editing = $bindable(false),
    ondone,
  }: { path: string; sha: string; message: string; editing?: boolean; ondone: () => void } = $props();

  const subject = $derived(message.split("\n")[0]);
  const rest = $derived(message.split("\n").slice(1).join("\n").trim());

  let summary = $state("");
  let body = $state("");
  let info = $state<{ after: number; pushed: boolean; blocked: string | null } | null>(null);
  let busy = $state<"save" | "ai" | null>(null);
  let error = $state<string | null>(null);
  let aiSent = $state<AiSent | null>(null);

  // entering edit mode (from here or the commit's menu) loads the message and what it would change
  let openFor = "";
  $effect(() => {
    const key = editing ? sha : "";
    if (key === openFor) return;
    openFor = key;
    if (!editing) return;
    summary = subject;
    body = rest;
    error = null;
    aiSent = null;
    info = null;
    api.rewordInfo(path, sha).then((i) => sha === openFor && (info = i));
  });

  // long messages show folded with "Show more"; a new commit starts folded again
  let expanded = $state(false);
  let clipped = $state(false);
  let subjectEl = $state<HTMLElement | null>(null);
  let bodyEl = $state<HTMLElement | null>(null);
  $effect(() => {
    void sha;
    expanded = false;
  });
  $effect(() => {
    const els = [subjectEl, bodyEl].filter((e): e is HTMLElement => !!e);
    if (expanded || !els.length) return;
    const measure = () => (clipped = els.some((e) => e.scrollHeight > e.clientHeight + 1));
    const ro = new ResizeObserver(measure);
    els.forEach((e) => ro.observe(e));
    measure();
    return () => ro.disconnect();
  });

  const full = $derived(body.trim() ? `${summary.trim()}\n\n${body.trim()}` : summary.trim());

  async function save() {
    busy = "save";
    error = null;
    try {
      await api.rewordCommit(path, sha, full);
      editing = false;
      app.toast("success", "Commit message changed");
      ondone();
    } catch (e) {
      error = errorText(e);
    } finally {
      busy = null;
    }
  }

  async function ai() {
    busy = "ai";
    error = null;
    const s = sha;
    try {
      const d = await api.aiMessageForCommit(path, s);
      if (s !== sha || !editing) return;
      summary = d.title;
      body = d.body;
      aiSent = d.sent;
    } catch (e) {
      error = errorText(e);
    } finally {
      busy = null;
    }
  }
</script>

{#if !editing}
  <button class="view" onclick={() => (editing = true)} title="Click to edit the commit message">
    <span class="subject" class:folded={!expanded} bind:this={subjectEl}>{subject}</span>
    <span class="pen" aria-hidden="true">✎</span>
  </button>
  {#if rest}<pre class="body-text" class:folded={!expanded} class:fade={!expanded && clipped} bind:this={bodyEl}>{rest}</pre>{/if}
  {#if clipped || expanded}
    <button class="link more" onclick={() => (expanded = !expanded)}>{expanded ? "Show less" : "Show more"}</button>
  {/if}
{:else}
  <div class="edit">
    <div class="line">
      <input bind:value={summary} placeholder="Summary" />
      <span class="count" class:over={summary.length > 72}>{72 - summary.length}</span>
      <button class="ai" onclick={ai} disabled={!!busy} title="Rewrite the message with AI from this commit's changes"
        >{busy === "ai" ? "…" : "AI"}</button
      >
    </div>
    <textarea bind:value={body} rows="4" placeholder="Description"></textarea>
    {#if aiSent}<div class="note">{sentNote(aiSent)}</div>{/if}
    {#if info?.blocked}
      <div class="warn">{info.blocked}</div>
    {:else if info}
      <div class="note">
        {info.after
          ? `Changing this message rebuilds the ${info.after} commit${info.after === 1 ? "" : "s"} after it (same files and authors).`
          : "This is the latest commit; staged changes stay staged."}
        {#if info.pushed}<span class="warn"> It's already pushed: you'll need to force push.</span>{/if}
      </div>
    {/if}
    {#if error}<div class="error">{error}</div>{/if}
    <div class="buttons">
      <button class="update" onclick={save} disabled={!!busy || !summary.trim() || !!info?.blocked}
        >{busy === "save" ? "Updating…" : "Update message"}</button
      >
      <button class="cancel" onclick={() => (editing = false)} disabled={busy === "save"}>Cancel</button>
    </div>
  </div>
{/if}

<style>
  .view {
    all: unset;
    display: flex;
    align-items: flex-start;
    gap: 6px;
    cursor: text;
    border-radius: 6px;
    padding: 2px 4px;
    margin: -2px -4px;
  }
  .view:hover {
    background: var(--hover);
  }
  .subject {
    font-weight: 600;
    flex: 1;
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .subject.folded {
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 3;
    line-clamp: 3;
    overflow: hidden;
  }
  .pen {
    opacity: 0;
    color: var(--muted);
    font-size: 14px;
  }
  .view:hover .pen {
    opacity: 1;
  }
  .body-text {
    margin: 0;
    white-space: pre-wrap;
    font-family: var(--sans);
    font-size: 12px;
    color: var(--muted);
    overflow-wrap: anywhere;
  }
  .body-text.folded {
    max-height: 7.5em;
    overflow: hidden;
  }
  .body-text.fade {
    -webkit-mask-image: linear-gradient(to bottom, #000 70%, transparent);
    mask-image: linear-gradient(to bottom, #000 70%, transparent);
  }
  .more {
    align-self: flex-start;
    font-size: 11.5px;
  }
  .edit {
    display: flex;
    flex-direction: column;
    gap: 8px;
    border: 1px solid var(--line);
    border-radius: 8px;
    padding: 8px;
    background: var(--bg);
  }
  .line {
    display: flex;
    gap: 6px;
    align-items: center;
  }
  .line input {
    flex: 1;
    min-width: 0;
    font-weight: 600;
  }
  .count {
    font-size: 11px;
    color: var(--muted);
    min-width: 22px;
    text-align: right;
  }
  .count.over {
    color: var(--warn);
  }
  .ai {
    padding: 2px 9px;
    font-size: 12px;
    font-weight: 600;
    border-color: color-mix(in srgb, #9b7bff 60%, transparent);
  }
  textarea {
    font: inherit;
    font-size: 12.5px;
    resize: vertical;
  }
  .note {
    font-size: 11.5px;
    color: var(--muted);
    line-height: 1.45;
  }
  .warn {
    font-size: 11.5px;
    color: var(--warn);
  }
  .error {
    font-size: 11.5px;
    color: var(--bad);
    white-space: pre-wrap;
  }
  .buttons {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 8px;
  }
  .update {
    border-color: color-mix(in srgb, var(--good) 60%, transparent);
    background: color-mix(in srgb, var(--good) 18%, transparent);
  }
  .cancel {
    border-color: color-mix(in srgb, var(--bad) 60%, transparent);
    background: color-mix(in srgb, var(--bad) 14%, transparent);
  }
</style>
