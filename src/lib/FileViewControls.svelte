<script lang="ts">
  import { t } from "./i18n/index.svelte";
  // Path / Tree switch and the sort order for changed-file lists; remembered for every list.
  import { ui } from "./ui.svelte";
  import type { FileSort } from "./fileTree";

  const sorts = $derived<{ id: FileSort; label: string }[]>([
    { id: "path", label: t("files.sortPath") },
    { id: "name", label: t("files.sortName") },
    { id: "status", label: t("files.sortStatus") },
  ]);
</script>

<div class="fvc">
  <div class="seg" role="group" aria-label={t("files.view")}>
    <button class:on={ui.fileView === "path"} onclick={() => ((ui.fileView = "path"), ui.save())} title={t("files.pathTip")}>{t("files.path")}</button>
    <button class:on={ui.fileView === "tree"} onclick={() => ((ui.fileView = "tree"), ui.save())} title={t("files.treeTip")}>{t("files.tree")}</button>
  </div>
  <select
    value={ui.fileSort}
    title={t("files.sort")}
    onchange={(e) => ((ui.fileSort = (e.currentTarget as HTMLSelectElement).value as FileSort), ui.save())}
  >
    {#each sorts as s (s.id)}<option value={s.id}>{s.label}</option>{/each}
  </select>
</div>

<style>
  .fvc {
    display: flex;
    align-items: center;
    gap: 6px;
    flex: 0 0 auto;
  }
  .seg {
    display: inline-flex;
    border: 1px solid var(--line);
    border-radius: 6px;
    overflow: hidden;
  }
  .seg button {
    border: 0;
    border-radius: 0;
    padding: 2px 8px;
    font-size: 11.5px;
    background: transparent;
  }
  .seg button.on {
    background: color-mix(in srgb, var(--accent) 28%, transparent);
    color: var(--fg);
  }
  select {
    font-size: 11.5px;
    padding: 2px 4px;
    max-width: 120px;
  }
  /* room for the arrow drawn there */
  :global(:root.windows) select {
    padding: 2px 22px 2px 7px;
  }
</style>
