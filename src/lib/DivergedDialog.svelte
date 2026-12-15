<script lang="ts">
  // The branch and its remote copy both have commits the other doesn't:
  // merge, rebase, or replace the remote branch.
  import { untrack } from "svelte";
  import type { Divergence, SideCommit } from "./api";
  import { forceOffered, lostCount, suggested } from "./sync";
  import { app } from "./store.svelte";

  let { path, mode, info, onclose }: { path: string; mode: "pull" | "push"; info: Divergence; onclose: () => void } = $props();

  const there = $derived(`${info.remote}/${info.target}`);
  const lost = $derived(lostCount(info));
  const reworded = $derived(info.mine.filter((c) => c.messageLost));
  const plural = (n: number) => `${n} commit${n === 1 ? "" : "s"}`;

  let choice = $state(untrack(() => suggested(info, mode)));
  let remember = $state(false);
  let sure = $state(false);
  let busy = $state(false);
  const canForce = $derived(forceOffered(info, mode));
  const ready = $derived(!busy && (choice !== "force" || lost === 0 || sure));

  async function go() {
    busy = true;
    // the pull may only be there to make the push possible (props are gone once the dialog closes)
    const repo = path;
    const pushNext = choice !== "force" && mode === "push" && info.mineCount > 0;
    const ok =
      choice === "force"
        ? await app.run(path, `Force push ${info.branch}`, "forcePush", [info.branch, info.localSha, info.target, info.remoteSha])
        : await app.run(path, choice === "merge" ? "Pull (merge)" : "Pull (rebase)", "pullWith", [choice, remember ? "remember" : "once"]);
    onclose();
    if (ok && pushNext && !app.statuses[repo]?.operation) await app.push(repo);
  }
</script>

<svelte:window onkeydown={(e) => e.key === "Escape" && !busy && onclose()} />

{#snippet side(title: string, list: SideCommit[], count: number)}
  <div class="side">
    <h3>{title} <span class="count">{count}</span></h3>
    <div class="list">
      {#each list as c (c.sha)}
        <div class="commit" class:old={c.replaced} title={`${c.sha.slice(0, 7)} · ${c.author} · ${new Date(c.time * 1000).toLocaleString()}\n${c.subject}`}>
          <span class="subject">{c.subject}</span>
          <span class="who">{c.replaced ? "older version of yours" : c.author}</span>
        </div>
      {:else}
        <div class="who">Nothing new</div>
      {/each}
      {#if count > list.length}<div class="who">…and {count - list.length} more</div>{/if}
    </div>
  </div>
{/snippet}

{#snippet option(value: "merge" | "rebase" | "force", title: string, text: string)}
  <label class="option" class:on={choice === value} class:danger={value === "force" && lost > 0}>
    <input type="radio" name="how" {value} bind:group={choice} disabled={busy} />
    <span><strong>{title}</strong><span class="text">{text}</span></span>
  </label>
{/snippet}

<div class="overlay" role="presentation" onpointerdown={(e) => e.target === e.currentTarget && !busy && onclose()}>
  <div class="dialog" role="dialog" aria-modal="true" aria-labelledby="diverged-title">
    <h2 id="diverged-title">{info.branch} and {there} have different commits</h2>
    <p class="muted">in {path.split("/").pop()}</p>
    <div class="sides">
      {@render side(`Only in your ${info.branch}`, info.mine, info.mineCount)}
      {@render side(`Only in ${there}`, info.theirs, info.theirsCount)}
    </div>

    <div class="options">
      {#if info.mineCount === 0}
        <!-- nothing to combine: either way of pulling only catches up -->
        {@render option("rebase", "Pull", `Brings your ${info.branch} up to ${there}.`)}
      {:else}
        {@render option("merge", mode === "push" ? "Pull with a merge, then push" : "Merge", "Keeps every commit as it is and adds a merge commit that joins the two.")}
        {@render option("rebase", mode === "push" ? "Pull with a rebase, then push" : "Rebase", `Puts your ${plural(info.mineCount)} on top of ${there}, in a straight line.`)}
      {/if}
      {#if canForce}
        {@render option(
          "force",
          "Force push",
          lost === 0
            ? `Replaces ${there} with your ${info.branch}. It only holds older versions of your own commits, so nothing is lost.`
            : `Replaces ${there} with your ${info.branch}. ${plural(lost)} there would be lost.`,
        )}
      {/if}
    </div>

    {#if choice === "force"}
      {#if lost > 0}
        <label class="check warn"><input type="checkbox" bind:checked={sure} disabled={busy} /> Remove {plural(lost)} from {there}</label>
      {/if}
      <p class="muted">If anyone pushes to {there} before you confirm, nothing is overwritten.</p>
    {:else}
      {#if choice === "rebase" && reworded.length}
        <p class="muted warn">
          {reworded.length === 1 ? `Your new message “${reworded[0].subject}”` : `The new messages of ${reworded.length} of your commits`}
          would be lost. {there} already has the same changes, and a rebase keeps the {reworded.length === 1 ? "message" : "messages"}
          there.{lost === 0 ? " Force push to keep yours." : " Merge to keep yours."}
        </p>
      {/if}
      {#if info.mineCount > 0}<label class="check"><input type="checkbox" bind:checked={remember} disabled={busy} /> Always {choice} when pulling in this repo</label>{/if}
      {#if info.dirty}
        <p class="muted">
          {choice === "rebase"
            ? "Your uncommitted changes are put aside during the rebase and brought back after it."
            : "You have uncommitted changes. Git stops without changing anything if the merge touches the same files."}
        </p>
      {/if}
    {/if}

    <div class="actions">
      <button onclick={onclose} disabled={busy}>Cancel</button>
      <button class={choice === "force" && lost > 0 ? "danger" : "primary"} onclick={go} disabled={!ready}
        >{busy ? "Working…" : choice === "force" ? "Force push" : mode === "push" && info.mineCount > 0 ? "Pull and push" : "Pull"}</button
      >
    </div>
  </div>
</div>

<style>
  .overlay {
    position: fixed;
    inset: 0;
    background: rgba(0, 0, 0, 0.45);
    display: grid;
    place-items: center;
    z-index: 60;
  }
  .dialog {
    width: 640px;
    max-width: calc(100vw - 40px);
    max-height: calc(100vh - 40px);
    overflow-y: auto;
    background: var(--panel);
    border: 1px solid var(--line);
    border-radius: 12px;
    padding: 18px 20px;
    display: flex;
    flex-direction: column;
    gap: 14px;
  }
  h2 {
    margin: 0;
    font-size: 17px;
    overflow-wrap: anywhere;
  }
  h3 {
    margin: 0 0 6px;
    font-size: 12px;
    font-weight: 600;
    color: var(--muted);
    overflow-wrap: anywhere;
  }
  .count {
    padding: 0 7px;
    border-radius: 8px;
    background: var(--hover);
    font-weight: 400;
  }
  .sides {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 12px;
  }
  .side {
    min-width: 0;
  }
  .list {
    max-height: 150px;
    overflow-y: auto;
    padding: 6px 10px;
    border: 1px solid var(--line);
    border-radius: 8px;
    background: var(--bg);
  }
  .commit {
    padding: 4px 0;
  }
  .subject,
  .who {
    display: block;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .who {
    font-size: 11px;
    color: var(--muted);
  }
  .commit.old .subject {
    color: var(--muted);
    text-decoration: line-through;
  }
  .options {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }
  .option {
    display: flex;
    gap: 10px;
    align-items: flex-start;
    padding: 9px 12px;
    border: 1px solid var(--line);
    border-radius: 8px;
    cursor: pointer;
  }
  .option.on {
    border-color: var(--accent);
    background: color-mix(in srgb, var(--accent) 12%, transparent);
  }
  .option.danger.on {
    border-color: var(--bad);
    background: color-mix(in srgb, var(--bad) 10%, transparent);
  }
  .text {
    display: block;
    margin-top: 2px;
    font-size: 12px;
    line-height: 1.45;
    color: var(--muted);
  }
  .check {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 12.5px;
  }
  .check.warn {
    color: var(--bad);
  }
  .muted {
    margin: 0;
    font-size: 12px;
    line-height: 1.5;
    color: var(--muted);
  }
  .muted.warn {
    color: var(--warn);
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
  }
  button.danger {
    background: var(--bad);
    border-color: var(--bad);
    color: #1a0606;
  }
</style>
