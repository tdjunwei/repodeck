<script lang="ts" module>
  const tagCache = new Map<string, import("./api").Tag[]>();
  const releaseCache = new Map<string, import("./api").Release[]>();
</script>

<script lang="ts">
  import { t } from "./i18n/index.svelte";
  // Tags of the repo, with their GitHub release when there is one.
  import { api, relativeTime, type Release, type Tag } from "./api";
  import { ui } from "./ui.svelte";
  import Icon from "./Icon.svelte";

  let {
    path,
    filter = "",
    reload = 0,
    selectedRelease = null,
    onjump,
    onrelease,
  }: {
    path: string;
    filter?: string;
    reload?: number;
    selectedRelease?: string | null;
    onjump: (tag: Tag) => void;
    onrelease: (r: Release) => void;
  } = $props();

  let tags = $state<Tag[]>([]);
  let releases = $state<Release[]>([]);

  const same = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b);
  let shownFor = "";
  $effect(() => {
    const p = path;
    if (p !== shownFor) {
      shownFor = p;
      tags = tagCache.get(p) ?? [];
      releases = releaseCache.get(p) ?? [];
    }
  });
  $effect(() => {
    const p = path;
    void reload;
    api
      .listTags(p)
      .catch(() => [] as Tag[])
      .then((t) => {
        tagCache.set(p, t);
        if (p === path && !same(t, tags)) tags = t;
      });
    // releases need a GitHub origin and an account; without them tags still show
    api
      .listReleases(p)
      .catch(() => [] as Release[])
      .then((r) => {
        releaseCache.set(p, r);
        if (p === path && !same(r, releases)) releases = r;
      });
  });

  const releaseOf = $derived(new Map(releases.map((r) => [r.tag, r])));
  // releases whose tag isn't here yet (drafts, not fetched)
  const loose = $derived(releases.filter((r) => !tags.some((t) => t.name === r.tag)));
  const q = $derived(filter.trim().toLowerCase());
  const shownTags = $derived(
    q ? tags.filter((t) => `${t.name} ${t.message} ${releaseOf.get(t.name)?.name ?? ""}`.toLowerCase().includes(q)) : tags,
  );
  const shownLoose = $derived(q ? loose.filter((r) => `${r.tag} ${r.name}`.toLowerCase().includes(q)) : loose);
  // closed unless opened (the key stores "open" so new users start folded)
  const closed = $derived(!ui.isCollapsed("tags-open") && !q);
  const kind = (r: Release) => (r.draft ? "draft" : r.prerelease ? "pre-release" : "release");
  const kindName = (r: Release) => (r.draft ? t("tags.draft") : r.prerelease ? t("release.pre") : t("release.release"));
</script>

<button class="section" class:open-head={!closed} onclick={() => ui.toggle("tags-open")}>
  <span class="caret" class:open={!closed}><Icon name="chevron" size={13} /></span>
  <Icon name="tag" />
  <span class="sname">{t("tags.title")}</span>
  <span class="count">{tags.length + loose.length}</span>
</button>
{#if !closed}
  <div class="sec-body">
  {#each shownLoose as r (r.tag)}
    <button class="row" class:sel={selectedRelease === r.tag} onclick={() => onrelease(r)} title={r.name}>
      <span class="name">{r.tag}</span>
      <span class="badge {kind(r)}">{kindName(r)}</span>
    </button>
  {/each}
  {#each shownTags as tag (tag.name)}
    {@const r = releaseOf.get(tag.name)}
    <div class="row" class:sel={selectedRelease === tag.name}>
      <button class="jump" onclick={() => onjump(tag)} title={`${tag.name}${tag.message ? ` — ${tag.message}` : ""}\n${t("release.goToCommit")}`}>
        <span class="name">{tag.name}</span>
        <span class="when">{relativeTime(tag.time)}</span>
      </button>
      {#if r}
        <button class="badge {kind(r)}" onclick={() => onrelease(r)} title={t("tags.notesTip")}>{kindName(r)}</button>
      {/if}
    </div>
  {/each}
  {#if !shownTags.length && !shownLoose.length}
    <div class="note">{q ? t("tags.noMatch") : t("tags.none")}</div>
  {/if}
  </div>
{/if}

<style>
  .section {
    all: unset;
    box-sizing: border-box;
    display: flex;
    align-items: center;
    gap: 6px;
    width: 100%;
    padding: 9px 12px 5px;
    color: var(--muted);
    cursor: pointer;
    font-size: 11px;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.05em;
  }
  .section:hover {
    color: var(--fg);
  }
  .caret {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 14px;
    flex: 0 0 14px;
    transition: transform 0.12s ease;
  }
  .caret.open {
    transform: rotate(90deg);
  }
  .sname {
    flex: 1;
    min-width: 0;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .count {
    font-size: 11px;
    font-weight: 400;
    background: var(--hover);
    border-radius: 8px;
    padding: 0 7px;
    text-transform: none;
  }
  .row {
    all: unset;
    box-sizing: border-box;
    width: 100%;
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 3px 10px 3px 10px;
    border-radius: 6px;
    cursor: pointer;
  }
  .row:hover {
    background: var(--hover);
  }
  .row.sel {
    background: color-mix(in srgb, var(--accent) 22%, transparent);
  }
  .jump {
    all: unset;
    flex: 1;
    min-width: 0;
    display: flex;
    gap: 6px;
    align-items: baseline;
    cursor: pointer;
  }
  .name {
    font-size: 12.5px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .when {
    font-size: 11px;
    color: var(--muted);
    white-space: nowrap;
  }
  .badge {
    all: unset;
    cursor: pointer;
    font-size: 10.5px;
    padding: 0 6px;
    border-radius: 8px;
    background: color-mix(in srgb, var(--good) 25%, transparent);
    white-space: nowrap;
  }
  .badge.pre-release {
    background: color-mix(in srgb, var(--warn) 25%, transparent);
  }
  .badge.draft {
    background: var(--hover);
  }
  .note {
    font-size: 11.5px;
    color: var(--muted);
    padding: 4px 12px 6px 10px;
  }
  /* open sections: header on top while scrolling, contents on a guide line */
  .open-head {
    color: var(--fg);
    position: sticky;
    top: 0;
    z-index: 2;
    background: var(--panel);
  }
  .sec-body {
    margin: 0 6px 8px 17px;
    border-left: 1px solid color-mix(in srgb, var(--accent) 25%, var(--line));
  }
</style>
