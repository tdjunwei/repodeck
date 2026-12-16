<script lang="ts">
  import { t, dateTime } from "./i18n/index.svelte";
  import { ask } from "./dialog.svelte";
  // One pull request: description, checks, files, conversation and actions.
  import { openUrl } from "@tauri-apps/plugin-opener";
  import { api, errorText, type PullDetail } from "./api";
  import { app } from "./store.svelte";
  import Avatar from "./Avatar.svelte";
  import Markdown from "./Markdown.svelte";
  import AiFindings from "./AiFindings.svelte";
  import { reviewComment } from "./aiFormat";
  import type { AiReview } from "./api";
  import { cap, methodLabel, nounOf, refOf, siteOf } from "./site.svelte";

  let {
    path,
    number,
    onchanged,
    onclose,
  }: { path: string; number: number; onchanged: () => void; onclose: () => void } = $props();

  let pr = $state<PullDetail | null>(null);
  const site = $derived(siteOf(path));
  const ref = $derived(refOf(site, number));
  let error = $state<unknown>(null); // as it came, so it follows the language
  let busy = $state<string | null>(null);
  let method = $state("merge");
  // what is being written belongs to its pull request: another one opened meanwhile has its own
  let replies = $state<Record<number, string>>({});
  const reply = $derived(replies[number] ?? "");
  let review = $state<(AiReview & { number: number }) | null>(null);

  async function aiReview() {
    const n = number;
    busy = "review";
    try {
      const r = await api.aiReviewPull(path, n);
      if (n !== number) return; // another PR is on screen now
      review = { ...r, number: n };
    } catch (e) {
      app.toast("error", errorText(e));
    } finally {
      busy = null;
    }
  }

  async function postReview() {
    if (!review || review.number !== number) return;
    const text = reviewComment(review.findings);
    const ok = await ask(t("pull.askPost", { n: review.findings.length, ref, noun: nounOf(site) }), { kind: "info" });
    if (ok) await act("comment", () => api.prComment(path, number, text), t("pull.reviewPosted"));
  }

  async function load() {
    error = null;
    try {
      const n = number;
      const got = await api.prDetail(path, n);
      if (n !== number) return;
      pr = got;
      if (!got.mergeMethods.includes(method)) method = got.mergeMethods[0] ?? "merge";
    } catch (e) {
      error = e;
    }
  }
  $effect(() => {
    void number;
    pr = null;
    review = null;
    load();
  });

  async function act(label: string, f: () => Promise<unknown>, done: string) {
    busy = label;
    try {
      await f();
      app.toast("success", done);
      onchanged();
      await load();
      return true;
    } catch (e) {
      app.toast("error", errorText(e));
      return false;
    } finally {
      busy = null;
    }
  }

  async function merge() {
    if (!pr) return;
    const how =
      { merge: t("pull.howMerge"), squash: t("pull.howSquash"), rebase: t("pull.howRebase"), fast_forward: t("pull.howFastForward") }[method] ?? method;
    const n = number;
    const seen = pr.summary.headSha; // what is on screen is what gets merged
    const what = { ref, base: pr.summary.base, site: site.name };
    const ok = await ask(pr.mergeMethods.length > 1 ? t("pull.askMergeAs", { ...what, how }) : t("pull.askMerge", what), { kind: "warning" });
    if (ok) await act("merge", () => api.prMerge(path, n, method, seen), t("pull.merged", { ref }));
  }

  async function close() {
    if (!pr) return;
    const ok = await ask(
      site.kind.startsWith("bitbucket") ? t("pull.askCloseBitbucket", { ref }) : t("pull.askClose", { ref, site: site.name }),
      { kind: "warning" },
    );
    if (ok) await act("close", () => api.prClose(path, number), t("pull.closed", { ref }));
  }

  async function checkout() {
    if (!pr) return;
    const s = pr.summary;
    await act(
      "checkout",
      async () => {
        const b = await api.prCheckout(path, number, s.head, s.sameRepo);
        app.version++;
        return b;
      },
      t("pull.checkedOut", { ref }),
    );
  }

  async function send() {
    const n = number;
    const text = reply;
    const sent = await act("comment", () => api.prComment(path, n, text), t("pull.commentPosted"));
    if (sent && replies[n] === text) replies[n] = "";
  }

  const passed = $derived(pr?.checks.filter((c) => c.conclusion === "success" || c.conclusion === "skipped" || c.conclusion === "neutral").length ?? 0);
  const failed = $derived(pr?.checks.filter((c) => c.conclusion && !["success", "skipped", "neutral"].includes(c.conclusion)).length ?? 0);
  const running = $derived(pr?.checks.filter((c) => !c.conclusion).length ?? 0);
  const stateLabel = $derived<Record<string, string>>({
    APPROVED: t("pull.approved"),
    CHANGES_REQUESTED: t("pull.changesRequested"),
    COMMENTED: t("pull.reviewed"),
    DISMISSED: t("pull.dismissed"),
  });
</script>

<div class="pr">
  <div class="page">
  <div class="top">
    <span class="muted small">{cap(nounOf(site))} {ref}</span>
    <span class="spacer"></span>
    {#if pr}<button class="mini" onclick={() => openUrl(pr!.summary.url)}>{t("common.openOn", { site: site.name })}</button>{/if}
    <button class="mini" onclick={onclose} title={t("repo.backToGraph")}>✕</button>
  </div>

  {#if error}
    <div class="error">{errorText(error)}</div>
  {:else if !pr}
    <div class="muted small">{t("common.loading")}</div>
  {:else}
    {@const s = pr.summary}
    <h3>{s.title}</h3>
    <div class="state">
      {#if pr.merged}<span class="badge merged">{t("pull.stateMerged")}</span>
      {:else if pr.state === "closed"}<span class="badge closed">{t("pull.stateClosed")}</span>
      {:else if s.draft}<span class="badge">{t("pull.stateDraft")}</span>
      {:else}<span class="badge open">{t("pull.stateOpen")}</span>{/if}
      <code>{s.sameRepo ? s.head : `${s.headOwner}:${s.head}`}</code> → <code>{s.base}</code>
    </div>
    <div class="who">
      <Avatar name={s.author} email={s.author} picture={s.authorAvatar} size={28} />
      <div>
        <strong>{s.author}</strong>
        <div class="muted small">{t("pull.inFiles", { added: pr.additions, removed: pr.deletions, n: pr.files.length })}</div>
      </div>
    </div>

    <div class="actions">
      {#if pr.state === "open"}
        <button onclick={checkout} disabled={!!busy}>{busy === "checkout" ? t("pull.checkingOut") : t("pull.checkout")}</button>
      {/if}
      <button onclick={aiReview} disabled={!!busy}>{busy === "review" ? t("common.reviewing") : t("common.aiReview")}</button>
      {#if review}<button onclick={postReview} disabled={!!busy}>{t("pull.post")}</button>{/if}
      {#if pr.state === "open"}
        <span class="spacer"></span>
        <select bind:value={method} disabled={!!busy}>
          {#each pr.mergeMethods as m (m)}<option value={m}>{methodLabel(m)}</option>{/each}
        </select>
        <button class="primary" onclick={merge} disabled={!!busy || s.draft || pr.mergeable === false}
          >{busy === "merge" ? t("pull.merging") : t("pull.merge")}</button
        >
        <button class="danger" onclick={close} disabled={!!busy}>{t("pull.close")}</button>
      {/if}
    </div>
    {#if pr.state === "open"}
      {#if pr.mergeable === false}
        <div class="warn small">{pr.mergeableState ? t("pull.cantMergeWhy", { site: site.name, why: pr.mergeableState }) : t("pull.cantMerge", { site: site.name })}</div>
      {:else if s.draft}
        <div class="muted small">{t("pull.draftHint", { site: site.name })}</div>
      {/if}
    {/if}

    {#if review}<AiFindings {review} onclose={() => (review = null)} />{/if}

    <div class="cols">
    {#if pr.checks.length}
      <div class="block checks">
        <div class="label">
          {t("pull.checks")} · <span class="good">{t("pull.passed", { n: passed })}</span>{#if failed} · <span class="bad">{t("pull.failed", { n: failed })}</span>{/if}{#if running} · {t("pull.running", { n: running })}{/if}
        </div>
        {#each pr.checks as c (c.name)}
          <div class="check">
            <span class={c.conclusion === "success" ? "good" : c.conclusion && !["skipped", "neutral"].includes(c.conclusion) ? "bad" : "muted"}
              >{c.conclusion === "success" ? "✓" : c.conclusion ? (["skipped", "neutral"].includes(c.conclusion) ? "–" : "✕") : "●"}</span
            >
            {c.name}
          </div>
        {/each}
      </div>
    {/if}
    <div class="main">
    {#if pr.body.trim()}
      <div class="block"><div class="label">{t("common.description")}</div><Markdown text={pr.body} /></div>
    {/if}
    <div class="block">
      <div class="label">{t("pull.conversation")}</div>
      {#each pr.conversation as c, i (i)}
        <div class="comment">
          <Avatar name={c.author} email={c.author} picture={c.authorAvatar} size={20} />
          <div class="cbody">
            <div class="small">
              <strong>{c.author}</strong>
              {#if c.state}<span class="rstate {c.state.toLowerCase()}">{stateLabel[c.state] ?? c.state}</span>{/if}
              <span class="muted">{dateTime(c.at)}</span>
            </div>
            {#if c.body.trim()}<Markdown text={c.body} share={pr.conversation.length} />{/if}
          </div>
        </div>
      {:else}
        <div class="muted small">{t("pull.noComments")}</div>
      {/each}
      <textarea bind:value={() => reply, (v) => (replies[number] = v)} rows="3" placeholder={t("pull.leaveComment")}></textarea>
      <div class="actions">
        <span class="spacer"></span>
        <button onclick={send} disabled={!!busy || !reply.trim()}>{busy === "comment" ? t("pull.posting") : t("pull.comment")}</button>
      </div>
    </div>
    </div>
    <div class="block files">
      <div class="label">{t("common.files")} · {pr.files.length}</div>
      {#each pr.files as f (f.filename)}
        <div class="file" title={f.filename}>
          <span class="st st-{f.status}">{f.status === "removed" ? "D" : f.status.slice(0, 1).toUpperCase()}</span>
          <span class="fname">{f.filename.split("/").pop()} <span class="muted">{f.filename.split("/").slice(0, -1).join("/")}</span></span>
          <span class="good small">+{f.additions}</span><span class="bad small">−{f.deletions}</span>
        </div>
      {/each}
    </div>
    </div>
  {/if}
  </div>
</div>

<style>
  .pr {
    height: 100%;
    overflow-y: auto;
    container-type: inline-size;
  }
  .page {
    max-width: 1240px;
    margin: 0 auto;
    padding: 14px 24px 32px;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .cols,
  .main {
    display: flex;
    flex-direction: column;
    gap: 14px;
    min-width: 0;
  }
  /* room for two columns: what to read on the left, checks and files beside it */
  @container (min-width: 1040px) {
    .cols {
      display: grid;
      grid-template-columns: minmax(0, 1fr) 300px;
      grid-template-rows: auto 1fr;
      gap: 14px 28px;
    }
    .main {
      grid-column: 1;
      grid-row: 1 / span 2;
    }
    .checks,
    .files {
      grid-column: 2;
      align-content: start;
    }
  }
  .top,
  .actions,
  .state,
  .who {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }
  .spacer {
    flex: 1;
  }
  h3 {
    margin: 0;
    font-size: 20px;
    line-height: 1.35;
    overflow-wrap: anywhere;
  }
  .badge {
    font-size: 11px;
    padding: 1px 8px;
    border-radius: 10px;
    background: var(--hover);
  }
  .badge.open {
    background: color-mix(in srgb, var(--good) 25%, transparent);
  }
  .badge.merged {
    background: color-mix(in srgb, #9b7bff 30%, transparent);
  }
  .badge.closed {
    background: color-mix(in srgb, var(--bad) 25%, transparent);
  }
  code {
    min-width: 0;
    overflow-wrap: anywhere;
    font-family: var(--mono);
    font-size: 11.5px;
  }
  .block {
    display: flex;
    flex-direction: column;
    gap: 6px;
    border-top: 1px solid var(--line);
    padding-top: 12px;
    min-width: 0;
  }
  .label {
    font-size: 11px;
    color: var(--muted);
    text-transform: uppercase;
    letter-spacing: 0.04em;
  }
  .check,
  .file {
    display: flex;
    gap: 6px;
    align-items: center;
    font-size: 12.5px;
  }
  .fname {
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .st {
    width: 14px;
    font-size: 10px;
    font-weight: 700;
    color: var(--warn);
  }
  .st-added {
    color: var(--good);
  }
  .st-removed {
    color: var(--bad);
  }
  .comment {
    display: flex;
    gap: 10px;
    align-items: flex-start;
    padding: 8px 0;
  }
  .cbody {
    min-width: 0;
    flex: 1;
  }
  .rstate {
    font-size: 11px;
    margin: 0 4px;
  }
  .rstate.approved {
    color: var(--good);
  }
  .rstate.changes_requested {
    color: var(--bad);
  }
  textarea {
    width: 100%;
    box-sizing: border-box;
    font: inherit;
    font-size: 14px;
    resize: vertical;
  }
  .mini {
    padding: 2px 8px;
    font-size: 12px;
  }
  .muted {
    color: var(--muted);
  }
  .small {
    font-size: 12px;
  }
  .good {
    color: var(--good);
  }
  .bad,
  .error,
  .danger {
    color: var(--bad);
  }
  .warn {
    color: var(--warn);
  }
  .error {
    font-size: 12px;
    white-space: pre-wrap;
  }
</style>
