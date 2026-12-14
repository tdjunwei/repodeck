<script lang="ts" module>
  // unsent messages survive switching repos
  const drafts = new Map<string, { summary: string; body: string }>();
</script>

<script lang="ts">
  // Stage, unstage and commit the working tree of one repo.
  import { untrack } from "svelte";
  import { ask } from "@tauri-apps/plugin-dialog";
  import { api, errorText, type AiReview, type FileChange } from "./api";
  import { app } from "./store.svelte";
  import { sentNote } from "./aiFormat";
  import AiFindings from "./AiFindings.svelte";

  let {
    path,
    files,
    selectedPath,
    onshow,
  }: {
    path: string;
    files: FileChange[];
    selectedPath: string | null;
    onshow: (f: FileChange) => void;
  } = $props();

  let aiBusy = $state<"message" | "review" | null>(null);
  let aiNote = $state<string | null>(null);
  let review = $state<AiReview | null>(null);
  $effect(() => {
    void path;
    untrack(() => {
      review = null;
      aiNote = null;
    });
  });

  async function aiMessage() {
    if ((summary.trim() || body.trim()) && !(await ask("Replace the message you wrote with the AI's?", { title: "RepoDeck" }))) return;
    const p = path;
    aiBusy = "message";
    aiNote = null;
    try {
      const d = await api.aiCommitMessage(p);
      if (p !== path) return; // switched repo meanwhile
      summary = d.title;
      body = d.body;
      aiNote = sentNote(d.sent);
    } catch (e) {
      app.toast("error", errorText(e));
    } finally {
      aiBusy = null;
    }
  }

  async function aiReview() {
    const p = path;
    aiBusy = "review";
    try {
      const r = await api.aiReviewStaged(p);
      if (p !== path) return;
      review = r;
    } catch (e) {
      app.toast("error", errorText(e));
    } finally {
      aiBusy = null;
    }
  }

  let summary = $state("");
  let body = $state("");
  let amend = $state(false);
  let busy = $state<string | null>(null);

  // load / keep the draft per repo
  let loadedFor = "";
  $effect(() => {
    const p = path;
    untrack(() => {
      if (loadedFor) drafts.set(loadedFor, { summary, body });
      const d = drafts.get(p) ?? { summary: "", body: "" };
      summary = d.summary;
      body = d.body;
      amend = false;
      loadedFor = p;
    });
  });
  $effect(() => {
    drafts.set(path, { summary, body });
  });

  const unstaged = $derived(files.filter((f) => f.untracked || f.conflicted || f.worktree !== "."));
  const staged = $derived(files.filter((f) => !f.untracked && !f.conflicted && f.index !== "."));
  const conflicted = $derived(files.some((f) => f.conflicted));
  const message = $derived(body.trim() ? `${summary.trim()}\n\n${body.trim()}` : summary.trim());
  const canCommit = $derived(!!summary.trim() && (staged.length > 0 || amend) && !conflicted && !busy);

  const letter = (f: FileChange, side: "index" | "worktree") =>
    f.conflicted ? "U" : f.untracked ? "?" : side === "index" ? f.index : f.worktree;
  const name = (p: string) => p.split("/").pop();
  const dir = (p: string) => p.split("/").slice(0, -1).join("/");

  async function run(label: string, f: () => Promise<unknown>) {
    busy = label;
    try {
      await f();
    } catch (e) {
      app.toast("error", `${label} failed\n${errorText(e)}`);
      return false;
    } finally {
      busy = null;
      await app.refreshOne(path);
    }
    return true;
  }
  const stage = (paths: string[]) => run("Stage", () => api.stageFiles(path, paths));
  const unstage = (paths: string[]) => run("Unstage", () => api.unstageFiles(path, paths));

  async function toggleAmend() {
    amend = !amend;
    if (amend && !summary.trim()) {
      const last = await api.lastCommitMessage(path).catch(() => "");
      const [first, ...rest] = last.split("\n");
      summary = first ?? "";
      body = rest.join("\n").trim();
    }
  }

  async function commit(thenPush: boolean) {
    const ok = await run(amend ? "Amend" : "Commit", () => api.commitChanges(path, message, amend));
    if (!ok) return;
    app.toast("success", amend ? "Amended the last commit" : `Committed: ${summary.trim()}`);
    summary = "";
    body = "";
    amend = false;
    drafts.delete(path);
    app.version++;
    if (thenPush) await app.run(path, "Push", "push");
  }

</script>

<div class="cp">
  <div class="list-head">
    <span>Unstaged · {unstaged.length}</span>
    <button class="mini" disabled={!unstaged.length || !!busy} onclick={() => stage(unstaged.filter((f) => !f.conflicted).map((f) => f.path))}
      >Stage all</button
    >
  </div>
  <div class="files">
    {#each unstaged as f (f.path)}
      <div class="file" class:sel={selectedPath === f.path}>
        <button class="open" onclick={() => onshow(f)} title={f.path}>
          <span class="st st-{letter(f, 'worktree')}">{letter(f, "worktree")}</span>
          <span class="fname">{name(f.path)}</span>
          <span class="fdir">{dir(f.path)}</span>
        </button>
        {#if f.conflicted}
          <span class="hint" title="Resolve the conflict in an editor, then stage it">conflict</span>
        {:else}
          <button class="act" title="Stage" disabled={!!busy} onclick={() => stage([f.path])}>＋</button>
        {/if}
      </div>
    {:else}
      <div class="empty">Nothing to stage.</div>
    {/each}
  </div>

  <div class="list-head">
    <span>Staged · {staged.length}</span>
    <button class="mini" disabled={!staged.length || !!busy} onclick={() => unstage(staged.map((f) => f.path))}>Unstage all</button>
  </div>
  <div class="files">
    {#each staged as f (f.path)}
      <div class="file" class:sel={selectedPath === f.path}>
        <button class="open" onclick={() => onshow(f)} title={f.path}>
          <span class="st st-{letter(f, 'index')}">{letter(f, "index")}</span>
          <span class="fname">{name(f.path)}</span>
          <span class="fdir">{dir(f.path)}</span>
        </button>
        <button class="act" title="Unstage" disabled={!!busy} onclick={() => unstage([f.path])}>−</button>
      </div>
    {:else}
      <div class="empty">Stage files to commit them.</div>
    {/each}
  </div>

  <div class="msg">
    <div class="msg-head">
      <span>Commit message</span>
      <span class="spacer"></span>
      <button class="mini" disabled={!staged.length || !!aiBusy} onclick={aiReview} title="Ask AI to review the staged changes"
        >{aiBusy === "review" ? "Reviewing…" : "AI review"}</button
      >
      <button class="mini" disabled={!staged.length || !!aiBusy} onclick={aiMessage} title="Ask AI to write the message from the staged changes"
        >{aiBusy === "message" ? "Writing…" : "AI write"}</button
      >
    </div>
    <input bind:value={summary} placeholder="Summary" maxlength="200" />
    {#if review}<div class="pad"><AiFindings {review} onclose={() => (review = null)} /></div>{/if}
    {#if aiNote}<div class="note">{aiNote}</div>{/if}
    {#if summary.length > 72}<div class="warn">{summary.length} characters; keep the summary under 72.</div>{/if}
    <textarea bind:value={body} rows="5" placeholder="Description (optional)"></textarea>
    <label class="check"><input type="checkbox" checked={amend} onchange={toggleAmend} /> Amend the last commit</label>
    {#if conflicted}<div class="warn">Resolve the conflicts before committing.</div>{/if}
    <div class="actions">
      <button class="primary" disabled={!canCommit} onclick={() => commit(false)}
        >{busy === "Commit" || busy === "Amend" ? "Committing…" : amend ? "Amend" : `Commit ${staged.length || ""}`}</button
      >
      <button disabled={!canCommit} onclick={() => commit(true)} title="Commit, then push the branch">Commit & Push</button>
    </div>
  </div>
</div>

<style>
  .cp {
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
  }
  .list-head,
  .msg-head {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 8px 12px 4px;
    font-size: 11px;
    color: var(--muted);
    text-transform: uppercase;
    letter-spacing: 0.04em;
  }
  .list-head span,
  .msg-head > span:first-child {
    flex: 1;
  }
  .files {
    flex: 1 1 0;
    min-height: 60px;
    overflow-y: auto;
  }
  .file {
    display: flex;
    align-items: center;
    padding: 0 8px 0 0;
  }
  .file:hover,
  .file.sel {
    background: var(--hover);
  }
  .open {
    all: unset;
    flex: 1;
    min-width: 0;
    display: flex;
    gap: 6px;
    align-items: baseline;
    padding: 4px 12px;
    cursor: pointer;
  }
  .st {
    width: 12px;
    font-size: 10.5px;
    font-weight: 700;
    color: var(--warn);
  }
  .st-A,
  .st-\? {
    color: var(--good);
  }
  .st-D,
  .st-U {
    color: var(--bad);
  }
  .fname {
    font-size: 12.5px;
    white-space: nowrap;
  }
  .fdir {
    font-size: 11px;
    color: var(--muted);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .act {
    padding: 0 7px;
    font-size: 13px;
    line-height: 18px;
    opacity: 0;
  }
  .file:hover .act,
  .act:focus {
    opacity: 1;
  }
  .hint {
    font-size: 10.5px;
    color: var(--bad);
  }
  .empty {
    font-size: 12px;
    color: var(--muted);
    padding: 4px 12px;
  }
  .msg {
    border-top: 1px solid var(--line);
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding-bottom: 12px;
  }
  .msg input,
  .msg textarea,
  .msg .check,
  .msg .actions,
  .warn {
    margin: 0 12px;
  }
  textarea {
    font: inherit;
    font-size: 12.5px;
    resize: vertical;
  }
  .check {
    display: flex;
    gap: 6px;
    align-items: center;
    font-size: 12px;
  }
  .actions {
    display: flex;
    gap: 8px;
  }
  .actions .primary {
    flex: 1;
  }
  .warn {
    font-size: 11.5px;
    color: var(--warn);
  }
  .note {
    margin: 0 12px;
    font-size: 11px;
    color: var(--muted);
  }
  .pad {
    margin: 0 12px;
    max-height: 260px;
    overflow-y: auto;
  }
  .mini {
    padding: 1px 8px;
    font-size: 11px;
    text-transform: none;
    letter-spacing: 0;
  }
  .spacer {
    flex: 1;
  }
</style>
