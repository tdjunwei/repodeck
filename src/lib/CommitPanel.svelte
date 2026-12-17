<script lang="ts" module>
  // unsent messages survive switching repos
  const drafts = new Map<string, { summary: string; body: string }>();
</script>

<script lang="ts">
  import { t } from "./i18n/index.svelte";
  import Rich from "./Rich.svelte";
  import { ask } from "./dialog.svelte";
  import FileList from "./FileList.svelte";
  import FileViewControls from "./FileViewControls.svelte";
  import { ui } from "./ui.svelte";
  // Stage, unstage and commit the working tree of one repo.
  import { untrack } from "svelte";
  import { api, errorText, type AiReview, type FileChange } from "./api";
  import { app } from "./store.svelte";
  import { sentNote } from "./aiFormat";
  import AiFindings from "./AiFindings.svelte";
  import Icon from "./Icon.svelte";

  let {
    path,
    files,
    selectedPath,
    onshow,
    branch = null,
  }: {
    path: string;
    files: FileChange[];
    selectedPath: string | null;
    onshow: (f: FileChange) => void;
    branch?: string | null;
  } = $props();

  let showUnstaged = $state(true);
  let showStaged = $state(true);

  /** false when nothing was discarded (empty list, or the user said no) */
  async function discard(list: FileChange[]): Promise<boolean> {
    if (!list.length) return false;
    const question = list.length === 1 ? t("commit.askDiscardOne", { file: list[0].path }) : t("commit.askDiscardMany", { n: list.length });
    const confirm = app.settings?.confirmDiscard ?? true;
    if (
      confirm &&
      !(await ask(question, { kind: "warning", okLabel: t("commit.discard") }))
    )
      return false;
    const tracked = list.filter((f) => !f.untracked).map((f) => f.path);
    const untracked = list.filter((f) => f.untracked).map((f) => f.path);
    await run(t("commit.discard"), () => api.discardChanges(path, tracked, untracked));
    app.version++;
    return true;
  }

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
    if ((summary.trim() || body.trim()) && !(await ask(t("commit.askReplace")))) return;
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
  let working = $state<string | null>(null);
  // also while a commit started earlier (before visiting another repo) is still running here
  const busy = $derived(working ?? app.busy[path] ?? null);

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
    f.conflicted ? "U" : f.untracked ? "+" : side === "index" ? f.index : f.worktree;
  const name = (p: string) => p.split("/").pop();
  const dir = (p: string) => p.split("/").slice(0, -1).join("/");

  async function run(label: string, f: () => Promise<unknown>) {
    working = label;
    try {
      await f();
    } catch (e) {
      app.toast("error", t("toast.failed", { what: label, error: errorText(e) }));
      return false;
    } finally {
      working = null;
      await app.refreshOne(path);
    }
    return true;
  }
  const stage = (paths: string[]) => run(t("commit.stage"), () => api.stageFiles(path, paths));

  /** Staging a conflicted file tells git it is resolved: check that it looks so. */
  async function resolve(list: FileChange[]): Promise<boolean> {
    const left = await api.conflictMarkers(path, list.filter((f) => f.conflicted).map((f) => f.path)).catch(() => [] as string[]);
    if (left.length) {
      const question = left.length === 1 ? t("commit.askMarkersOne", { file: left[0] }) : t("commit.askMarkersMany", { n: left.length });
      const ok = await ask(question, { kind: "warning", okLabel: t("commit.markResolved") });
      if (!ok) return false;
    }
    return stage(list.map((f) => f.path));
  }
  const unstage = (paths: string[]) => run(t("commit.unstage"), () => api.unstageFiles(path, paths));

  // files ticked for stage / unstage / discard, per list; only ones still listed count
  let ticked = $state<{ worktree: string[]; index: string[] }>({ worktree: [], index: [] });
  const pickedWork = $derived(unstaged.filter((f) => ticked.worktree.includes(f.path)));
  const pickedIndex = $derived(staged.filter((f) => ticked.index.includes(f.path)));
  $effect(() => {
    void path;
    untrack(() => (ticked = { worktree: [], index: [] }));
  });
  function tick(side: "worktree" | "index", p: string) {
    const list = ticked[side];
    ticked = { ...ticked, [side]: list.includes(p) ? list.filter((x) => x !== p) : [...list, p] };
  }
  function tickAll(side: "worktree" | "index") {
    const all = (side === "worktree" ? unstaged : staged).map((f) => f.path);
    const every = all.every((p) => ticked[side].includes(p));
    ticked = { ...ticked, [side]: every ? [] : all };
  }
  async function withTicked(side: "worktree" | "index", act: (paths: FileChange[]) => Promise<unknown>) {
    const list = side === "worktree" ? pickedWork : pickedIndex;
    if ((await act(list)) === false) return; // cancelled: keep the selection
    ticked = { ...ticked, [side]: [] };
  }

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
    const label = amend ? t("commit.amend") : t("commit.commit");
    app.busy[path] = label;
    app.committing[path] = true;
    const ok = await run(label, () => api.commitChanges(path, message, amend)).finally(() => {
      delete app.busy[path];
      delete app.committing[path];
    });
    if (!ok) return;
    app.toast("success", amend ? t("commit.amended") : t("commit.committed", { summary: summary.trim() }));
    summary = "";
    body = "";
    amend = false;
    drafts.delete(path);
    app.version++;
    if (thenPush) await app.push(path);
  }

</script>

<div class="cp">
  <div class="top">
    <div class="what">
    <button class="trash" title={t("commit.discardAll")} disabled={!files.length || !!busy} onclick={() => discard(files)}
      ><Icon name="trash" size={15} /></button
    >
    <span class="summary-line" title={branch ?? undefined}
      >{#if branch}<Rich k="commit.changesOn" args={{ n: files.length, branch }} />{:else}{t("commit.changes", { n: files.length })}{/if}</span
    >
    </div>
    {#if files.length}<FileViewControls />{/if}
  </div>

  {#snippet row(f: FileChange, side: "index" | "worktree")}
    {@const on = ticked[side].includes(f.path)}
    <div class="file" class:sel={selectedPath === f.path} class:ticked={on}>
      <input
        type="checkbox"
        class="pick"
        class:shown={ticked[side].length > 0}
        checked={on}
        disabled={!!busy}
        onchange={() => tick(side, f.path)}
        aria-label={t("commit.select", { file: f.path })}
        title={t("commit.selectTip")}
      />
      <button class="frow" onclick={() => onshow(f)} title={f.path}>
        <span class="st st-{letter(f, side) === "+" ? "A" : letter(f, side)}" title={f.untracked ? t("commit.newFile") : undefined}>{letter(f, side)}</span>
        <span class="fpath"
          >{#if ui.fileView === "path"}<span class="fdir">{dir(f.path) ? dir(f.path) + "/" : ""}</span>{/if}<span class="fname">{name(f.path)}</span></span
        >
      </button>
      {#if side === "worktree"}
        <button class="act discard" title={t("commit.discardFile")} disabled={!!busy} onclick={() => discard([f])}><Icon name="trash" size={13} /></button>
        {#if f.conflicted}
          <button class="act stage always" title={t("commit.resolveTip")} disabled={!!busy} onclick={() => resolve([f])}
            >{t("commit.markResolved")}</button
          >
        {:else}
          <button class="act stage" title={t("commit.stage")} disabled={!!busy} onclick={() => stage([f.path])}>{t("commit.stage")}</button>
        {/if}
      {:else}
        <button class="act" title={t("commit.unstage")} disabled={!!busy} onclick={() => unstage([f.path])}>{t("commit.unstage")}</button>
      {/if}
    </div>
  {/snippet}

  <div class="list-head">
    {#if unstaged.length}
      <input
        type="checkbox"
        class="pick-all"
        checked={pickedWork.length === unstaged.length}
        indeterminate={pickedWork.length > 0 && pickedWork.length < unstaged.length}
        onchange={() => tickAll("worktree")}
        aria-label={t("commit.selectUnstaged")}
        title={t("commit.selectAll")}
      />
    {/if}
    <div class="fold" role="button" tabindex="0" onclick={() => (showUnstaged = !showUnstaged)} onkeydown={(e) => (e.key === "Enter" || e.key === " ") && (showUnstaged = !showUnstaged)}
      ><span class="caret" class:open={showUnstaged}><Icon name="chevron" size={13} /></span><span class="fold-label">{t("commit.unstagedFiles", { n: unstaged.length })}</span></div
    >
    {#if pickedWork.length}
      <button class="discard-some" disabled={!!busy} onclick={() => withTicked("worktree", (l) => discard(l))} title={t("commit.discardSelected")}
        >{t("commit.discardN", { n: pickedWork.length })}</button
      >
      <button class="stage-all" disabled={!!busy} onclick={() => withTicked("worktree", (l) => resolve(l))}
        >{t("commit.stageN", { n: pickedWork.length })}</button
      >
    {:else}
      <button class="stage-all" disabled={!unstaged.some((f) => !f.conflicted) || !!busy} onclick={() => stage(unstaged.filter((f) => !f.conflicted).map((f) => f.path))}
        >{t("commit.stageAll")}</button
      >
    {/if}
  </div>
  {#if showUnstaged}
    <div class="files">
      {#if unstaged.length}
        <FileList files={unstaged}>{#snippet item(f)}{@render row(f, "worktree")}{/snippet}</FileList>
      {:else}<div class="empty">{t("commit.noUnstaged")}</div>{/if}
    </div>
  {/if}

  <div class="list-head">
    {#if staged.length}
      <input
        type="checkbox"
        class="pick-all"
        checked={pickedIndex.length === staged.length}
        indeterminate={pickedIndex.length > 0 && pickedIndex.length < staged.length}
        onchange={() => tickAll("index")}
        aria-label={t("commit.selectStaged")}
        title={t("commit.selectAll")}
      />
    {/if}
    <div class="fold" role="button" tabindex="0" onclick={() => (showStaged = !showStaged)} onkeydown={(e) => (e.key === "Enter" || e.key === " ") && (showStaged = !showStaged)}
      ><span class="caret" class:open={showStaged}><Icon name="chevron" size={13} /></span><span class="fold-label">{t("commit.stagedFiles", { n: staged.length })}</span></div
    >
    {#if pickedIndex.length}
      <button class="unstage-all" disabled={!!busy} onclick={() => withTicked("index", (l) => unstage(l.map((f) => f.path)))}>{t("commit.unstageN", { n: pickedIndex.length })}</button>
    {:else}
      <button class="unstage-all" disabled={!staged.length || !!busy} onclick={() => unstage(staged.map((f) => f.path))}>{t("commit.unstageAll")}</button>
    {/if}
  </div>
  {#if showStaged}
    <div class="files">
      {#if staged.length}
        <FileList files={staged}>{#snippet item(f)}{@render row(f, "index")}{/snippet}</FileList>
      {:else}<div class="empty">{t("commit.noStaged")}</div>{/if}
    </div>
  {/if}

  <div class="msg">
    <div class="msg-head">
      <label class="check"><input type="checkbox" checked={amend} onchange={toggleAmend} /> {t("commit.amendPrevious")}</label>
      <span class="spacer"></span>
      <button class="mini" disabled={!staged.length || !!aiBusy} onclick={aiReview} title={t("commit.reviewTip")}
        >{aiBusy === "review" ? t("common.reviewing") : t("common.aiReview")}</button
      >
    </div>
    <div class="box">
      <div class="sumline">
        <input bind:value={summary} placeholder={t("commit.summary")} maxlength="200" />
        <span class="left" class:over={summary.length > 72}>{72 - summary.length}</span>
        <button class="ai" disabled={!staged.length || !!aiBusy} onclick={aiMessage} title={t("commit.aiTip")}
          >{aiBusy === "message" ? "…" : "AI"}</button
        >
      </div>
      <textarea bind:value={body} rows="4" placeholder={t("common.description")}></textarea>
    </div>
    {#if aiNote}<div class="note">{aiNote}</div>{/if}
    {#if review}<div class="pad"><AiFindings {review} onclose={() => (review = null)} /></div>{/if}
    {#if conflicted}<div class="warn">{t("commit.resolveFirst")}</div>{/if}
    <div class="actions">
      <button class="commit" disabled={!canCommit} onclick={() => commit(false)}>
        {#if app.committing[path]}{t("commit.committing")}
        {:else if amend}{t("commit.amendPrevious")}
        {:else if !staged.length}{t("commit.stageFirst")}
        {:else}{branch ? t("commit.commitTo", { branch }) : t("commit.commitChanges")}{/if}
      </button>
      <button disabled={!canCommit} onclick={() => commit(true)} title={t("commit.pushTip")}>{t("commit.andPush")}</button>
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
  .top {
    display: flex;
    flex-wrap: wrap; /* a long branch name gets the line to itself */
    align-items: center;
    justify-content: flex-end;
    gap: 8px 10px;
    padding: 8px 12px;
    border-bottom: 1px solid var(--line);
  }
  .what {
    display: flex;
    flex: 1 1 auto;
    align-items: center;
    gap: 10px;
    min-width: 0;
    max-width: 100%;
  }
  .summary-line {
    flex: 1 1 auto;
    min-width: 0;
    text-align: center;
    font-size: 14px;
    /* a name that still doesn't fit goes on in a second and third line */
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 3;
    line-clamp: 3;
    line-height: 1.5;
    overflow: hidden;
    overflow-wrap: anywhere;
  }
  .summary-line :global(strong) {
    -webkit-box-decoration-break: clone;
    box-decoration-break: clone;
    font-weight: inherit;
    padding: 1px 7px;
    border-radius: 5px;
    background: color-mix(in srgb, var(--accent) 30%, transparent);
  }
  .trash {
    padding: 3px 7px;
    line-height: 0;
    color: var(--bad);
    border-color: color-mix(in srgb, var(--bad) 55%, transparent);
  }
  .fold {
    display: flex;
    min-width: 0;
    align-items: center;
    gap: 4px;
    cursor: pointer;
    flex: 1;
    font-size: 13.5px;
    font-weight: 600;
    color: var(--fg);
    text-transform: none;
    letter-spacing: 0;
  }
  .caret {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 14px;
    height: 14px;
    flex: 0 0 14px;
    transition: transform 0.12s ease;
  }
  .fold-label {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    min-width: 0;
  }
  .caret.open {
    transform: rotate(90deg);
  }
  .stage-all,
  .unstage-all {
    flex-shrink: 0;
    padding: 4px 12px;
    font-size: 12.5px;
    text-transform: none;
    letter-spacing: 0;
  }
  .stage-all {
    border-color: transparent;
    background: var(--fill-good);
    color: var(--on-good);
    font-weight: 600;
  }
  .stage-all:hover:not(:disabled) {
    background: color-mix(in srgb, var(--fill-good) 80%, #fff);
  }
  .stage-all:disabled {
    background: color-mix(in srgb, var(--good) 25%, transparent);
    color: var(--muted);
  }
  .fpath {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 13px;
  }
  .box {
    margin: 0 12px;
    border: 1px solid var(--line);
    border-radius: 8px;
    background: var(--bg);
    display: flex;
    flex-direction: column;
  }
  .box input,
  .box textarea {
    border: none;
    background: transparent;
    margin: 0;
  }
  .sumline {
    display: flex;
    align-items: center;
    gap: 6px;
    padding-right: 6px;
  }
  .sumline input {
    flex: 1;
    min-width: 0;
    font-weight: 600;
  }
  .left {
    font-size: 11px;
    color: var(--muted);
  }
  .left.over {
    color: var(--warn);
  }
  .ai {
    padding: 1px 8px;
    font-size: 11.5px;
    font-weight: 700;
    border-color: color-mix(in srgb, #9b7bff 60%, transparent);
  }
  .commit {
    flex: 1 1 0;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    border-color: color-mix(in srgb, var(--good) 60%, transparent);
    background: color-mix(in srgb, var(--good) 18%, transparent);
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
  .file.ticked {
    background: color-mix(in srgb, var(--accent) 14%, transparent);
  }
  /* the tick box shows on hover, and on every row once something is ticked */
  .pick {
    margin: 0 0 0 8px;
    flex: 0 0 auto;
    opacity: 0;
    cursor: pointer;
  }
  .file:hover .pick,
  .pick.shown,
  .pick:focus-visible {
    opacity: 1;
  }
  .pick-all {
    margin: 0;
    cursor: pointer;
  }
  .discard-some {
    padding: 3px 10px;
    font-size: 12px;
    color: var(--bad);
    border-color: color-mix(in srgb, var(--bad) 50%, var(--line));
  }
  .frow {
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
    font-size: 13px;
    white-space: nowrap;
  }
  .fdir {
    font-size: 12px;
    color: var(--muted);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .act {
    padding: 2px 8px;
    font-size: 12px;
    line-height: 18px;
    opacity: 0;
  }
  .file:hover .act,
  .act.always,
  .act:focus {
    opacity: 1;
  }
  /* stage reads as "go" (green), discard as "lose" (red) */
  .act.stage {
    color: var(--on-good);
    background: var(--fill-good);
    border-color: transparent;
    font-weight: 600;
  }
  .act.stage:hover:not(:disabled) {
    background: color-mix(in srgb, var(--fill-good) 80%, #fff);
  }
  .act.discard {
    display: inline-flex;
    align-items: center;
    margin-right: 6px;
    color: var(--bad);
    background: color-mix(in srgb, var(--bad) 12%, transparent);
    border-color: color-mix(in srgb, var(--bad) 45%, var(--line));
  }
  .act.discard:hover:not(:disabled) {
    color: #fff;
    background: var(--fill-bad);
    border-color: transparent;
  }
  .empty {
    font-size: 12.5px;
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
  .msg-head .check {
    text-transform: none;
    letter-spacing: 0;
    color: var(--fg);
    margin: 0;
    flex: 0 0 auto;
    white-space: nowrap;
  }
  .check input {
    margin: 0;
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
    min-width: 0;
  }
  .actions > button {
    flex-shrink: 1;
    min-width: 0;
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
