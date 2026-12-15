<script lang="ts">
  import { t, dateTime } from "./i18n/index.svelte";
  import Rich from "./Rich.svelte";
  // One Jira issue in the detail pane: what it is, and a branch for it. Read-only.
  import { openUrl } from "@tauri-apps/plugin-opener";
  import { api, errorText, type JiraIssue } from "./api";
  import { branchForIssue } from "./jira";

  let {
    path,
    issueKey,
    onbranch,
    onclose,
  }: { path: string; issueKey: string; onbranch: (name: string) => void; onclose: () => void } = $props();

  let issue = $state<JiraIssue | null>(null);
  let error = $state<unknown>(null); // as it came, so it follows the language

  $effect(() => {
    const k = issueKey;
    const p = path;
    issue = null;
    error = null;
    api.jiraIssue(p, k).then(
      (i) => k === issueKey && (issue = i),
      (e) => k === issueKey && (error = e),
    );
  });


</script>

<div class="ji">
  <div class="top">
    <span class="muted small"><Rich k="jira.issue" args={{ key: issueKey }} /></span>
    <span class="spacer"></span>
    {#if issue}<button class="mini" onclick={() => openUrl(issue!.url)}>{t("jira.open")}</button>{/if}
    <button class="mini" onclick={onclose} title={t("common.backToCommit")}>✕</button>
  </div>

  {#if error}
    <div class="error">{errorText(error)}</div>
  {:else if !issue}
    <div class="muted small">{t("common.loading")}</div>
  {:else}
    <h3>{issue.summary}</h3>
    <div class="facts">
      <span class="pill {issue.statusCategory}">{issue.status}</span>
      <span>{issue.issueType}</span>
      {#if issue.priority}<span class="muted">· {issue.priority}</span>{/if}
    </div>
    <dl>
      <dt>{t("jira.assignee")}</dt><dd>{issue.assignee || t("jira.unassigned")}</dd>
      <dt>{t("jira.reporter")}</dt><dd>{issue.reporter || "—"}</dd>
      <dt>{t("jira.updated")}</dt><dd>{dateTime(issue.updated)}</dd>
    </dl>
    <div class="actions">
      <button class="primary" onclick={() => onbranch(branchForIssue(issue!))}>{t("jira.createBranch")}</button>
    </div>
    {#if issue.description.trim()}
      <pre class="desc">{issue.description}</pre>
    {:else}
      <div class="muted small">{t("jira.noDescription")}</div>
    {/if}
  {/if}
</div>

<style>
  .ji {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 12px;
    overflow-y: auto;
    overflow-x: hidden;
    min-height: 0;
  }
  .top {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .spacer {
    flex: 1;
  }
  h3 {
    margin: 0;
    font-size: 15px;
    overflow-wrap: anywhere;
  }
  .facts {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    font-size: 12.5px;
  }
  .pill {
    font-size: 11px;
    padding: 1px 8px;
    border-radius: 8px;
    background: var(--hover);
  }
  .pill.indeterminate {
    background: color-mix(in srgb, #4c9aff 25%, transparent);
  }
  .pill.done {
    background: color-mix(in srgb, #36b37e 25%, transparent);
  }
  dl {
    display: grid;
    grid-template-columns: auto 1fr;
    gap: 4px 12px;
    margin: 0;
    font-size: 12.5px;
  }
  dt {
    color: var(--muted);
  }
  dd {
    margin: 0;
    min-width: 0;
    overflow-wrap: anywhere;
  }
  .actions {
    display: flex;
    gap: 8px;
  }
  .desc {
    margin: 0;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    font-family: var(--sans);
    font-size: 12.5px;
    line-height: 1.5;
    border-top: 1px solid var(--line);
    padding-top: 10px;
  }
  .small {
    font-size: 12px;
  }
  .muted {
    color: var(--muted);
  }
  .error {
    color: var(--bad, #f66);
    font-size: 12.5px;
  }
</style>
