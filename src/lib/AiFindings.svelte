<script lang="ts">
  import { t } from "./i18n/index.svelte";
  import type { AiReview } from "./api";
  import { sentNote, severityName, sortFindings } from "./aiFormat";

  let { review, onclose }: { review: AiReview; onclose: () => void } = $props();
  const list = $derived(sortFindings(review.findings));
</script>

<div class="rev">
  <div class="head">
    <span>{list.length ? t("ai.findings", { n: list.length }) : t("ai.noFindings")}</span>
    <button class="x" onclick={onclose} title={t("common.hide")}>✕</button>
  </div>
  {#each list as f, i (i)}
    <div class="f">
      <div class="t"><span class="sev {f.severity}">{severityName(f.severity)}</span> {f.title}</div>
      <div class="where">{f.file}{f.line ? `:${f.line}` : ""}</div>
      <div class="d">{f.detail}</div>
    </div>
  {/each}
  <div class="sent">{sentNote(review.sent)}</div>
</div>

<style>
  .rev {
    display: flex;
    flex-direction: column;
    gap: 6px;
    border: 1px solid var(--line);
    border-radius: 8px;
    padding: 8px 10px;
    background: var(--bg);
  }
  .head {
    display: flex;
    align-items: center;
    font-size: 11px;
    color: var(--muted);
    text-transform: uppercase;
    letter-spacing: 0.04em;
  }
  .head span {
    flex: 1;
  }
  .x {
    all: unset;
    cursor: pointer;
    padding: 0 4px;
  }
  .f {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding-top: 6px;
    border-top: 1px solid var(--line);
  }
  .t {
    font-size: 12.5px;
    font-weight: 600;
  }
  .sev {
    font-size: 10px;
    padding: 0 6px;
    border-radius: 8px;
    font-weight: 600;
    text-transform: uppercase;
    background: var(--hover);
  }
  .sev.high {
    background: color-mix(in srgb, var(--bad) 30%, transparent);
  }
  .sev.medium {
    background: color-mix(in srgb, var(--warn) 30%, transparent);
  }
  .where {
    font-family: var(--mono);
    font-size: 11px;
    color: var(--muted);
  }
  .d {
    font-size: 12px;
    line-height: 1.45;
    white-space: pre-wrap;
  }
  .sent {
    font-size: 11px;
    color: var(--muted);
  }
</style>
