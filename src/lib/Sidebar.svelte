<script lang="ts">
  import { t } from "./i18n/index.svelte";
  import { ask } from "./dialog.svelte";
  import { fileManagerName, operationName, profileName } from "./names";
  import { toSlash } from "./platform";
  import { open } from "@tauri-apps/plugin-dialog";
  import { app } from "./store.svelte";
  import { ui } from "./ui.svelte";
  import { isWindows, shortcut } from "./platform";
  import { changeCount, api, errorText, isUntrusted, type RepoStatus } from "./api";
  import { shortName, buildGroups, orderBy, type GroupMode, type RepoGroup } from "./grouping";
  import ContextMenu, { type MenuItem } from "./ContextMenu.svelte";
  import InputDialog from "./InputDialog.svelte";
  import CloneDialog from "./CloneDialog.svelte";
  import InitDialog from "./InitDialog.svelte";
  import Icon from "./Icon.svelte";

  let { onsettings }: { onsettings: () => void } = $props();

  const currentName = $derived(app.currentProfile ? profileName(app.currentProfile) : "?");
  let query = $state("");
  let onlyChanged = $state(false);
  /** "" = all profiles, otherwise a profile id */
  let dialog = $state<"clone" | "init" | null>(null);
  let menu = $state<{ x: number; y: number; items: MenuItem[] } | null>(null);
  let input = $state<{ title: string; value: string; confirm: string; submit: (v: string) => void } | null>(null);

  const mode = $derived<GroupMode>(app.settings?.groupMode ?? "folder");

  function folderOf(path: string): string {
    const root = app.settings?.roots.find((r) => path.startsWith(r + "/"));
    if (!root) return "Added";
    const parts = path.slice(root.length + 1).split("/");
    return parts.length > 1 ? parts.slice(0, -1).join("/") : "(top level)";
  }

  /** Groups the app names itself; their keys stay in English, the saved order depends on them. */
  function groupTitle(g: RepoGroup): string {
    if (g.kind === "pinned") return t("sidebar.pinned");
    if (g.kind === "ungrouped") return t("sidebar.ungrouped");
    if (g.key === "folder:Added") return t("sidebar.added");
    if (g.key === "folder:(top level)") return t("sidebar.topLevel");
    if (g.key === "profile:Default") return t("profile.default");
    if (g.key === "profile:Other") return t("sidebar.otherProfile");
    return g.title;
  }

  function needsAttention(s: RepoStatus | undefined): boolean {
    if (!s) return false;
    return (
      changeCount(s) > 0 ||
      s.branch.ahead > 0 ||
      s.branch.behind > 0 ||
      !!s.operation ||
      !!s.error
    );
  }

  const groups = $derived.by(() => {
    const q = query.trim().toLowerCase();
    const visible = orderBy(app.visibleRepos, app.settings?.repoOrder ?? []).filter((p) => {
      if (q && !p.toLowerCase().includes(q)) return false;
      if (onlyChanged && !needsAttention(app.statuses[p])) return false;
      return true;
    });
    return buildGroups({
      mode,
      paths: visible,
      pinned: app.settings?.pinned ?? [],
      customGroups: app.settings?.customGroups ?? [],
      groupOrder: app.settings?.groupOrder ?? [],
      folderOf,
      profileOf: (p) => {
        const pr = app.profileOf(p);
        return pr ? pr.label : app.statuses[p]?.profile ? "Other" : "Default";
      },
    });
  });

  const totals = $derived.by(() => {
    let dirty = 0,
      behind = 0,
      ahead = 0;
    for (const s of Object.values(app.statuses)) {
      if (changeCount(s) > 0) dirty++;
      if (s.branch.behind > 0) behind++;
      if (s.branch.ahead > 0) ahead++;
    }
    return { dirty, behind, ahead };
  });

  const groupKey = (g: RepoGroup) => `repo-group:${mode}:${g.key}`;
  const allKeys = $derived(groups.map(groupKey));

  // ---------------------------------------------------------------- open a folder

  async function browse() {
    const picked = await open({ directory: true, multiple: false, defaultPath: app.settings?.roots[0] });
    if (typeof picked !== "string") return;
    const folder = toSlash(picked);
    try {
      const root = await api.findRepoRoot(folder);
      if (root) {
        await app.addRepo(root);
        return;
      }
      if (await ask(t("sidebar.askCreate", { folder }))) {
        const path = await api.initRepo(folder);
        await app.addRepo(path);
      }
    } catch (e) {
      app.toast("error", errorText(e));
    }
  }

  // ---------------------------------------------------------------- custom groups

  function newGroup(firstRepo?: string) {
    input = {
      title: t("sidebar.newGroup"),
      value: "",
      confirm: t("common.create"),
      submit: (name) => {
        input = null;
        app.createGroup(name, firstRepo);
      },
    };
  }

  function groupMenu(e: MouseEvent, g: RepoGroup) {
    if (g.kind !== "custom" || !g.customId) return;
    e.preventDefault();
    const id = g.customId;
    menu = {
      x: e.clientX,
      y: e.clientY,
      items: [
        {
          label: t("sidebar.renameMenu"),
          run: () =>
            (input = {
              title: t("sidebar.renameGroup"),
              value: g.title,
              confirm: t("sidebar.rename"),
              submit: (name) => {
                input = null;
                app.renameGroup(id, name);
              },
            }),
        },
        { label: t("sidebar.moveUp"), run: () => app.moveGroup(id, -1) },
        { label: t("sidebar.moveDown"), run: () => app.moveGroup(id, 1) },
        { separator: true },
        {
          label: t("sidebar.deleteGroup"),
          danger: true,
          hint: t("sidebar.deleteGroupHint"),
          run: async () => {
            if (await ask(t("sidebar.askDeleteGroup", { name: g.title })))
              app.deleteGroup(id);
          },
        },
      ],
    };
  }

  function repoMenu(e: MouseEvent, path: string) {
    e.preventDefault();
    const pinned = app.settings?.pinned.includes(path);
    const groupsList = app.settings?.customGroups ?? [];
    const current = groupsList.find((g) => g.repos.includes(path));
    const items: MenuItem[] = [
      { label: pinned ? t("sidebar.unpin") : t("sidebar.pin"), run: () => app.togglePin(path) },
      { separator: true },
      { header: t("sidebar.moveToGroup") },
      ...groupsList.map((g) => ({
        label: g.name,
        disabled: g.id === current?.id,
        hint: g.id === current?.id ? t("sidebar.currentGroup") : "",
        run: () => app.moveRepoToGroup(path, g.id),
      })),
      { label: t("sidebar.newGroupMenu"), run: () => newGroup(path) },
    ];
    if (current) items.push({ label: t("sidebar.removeFromGroup", { name: current.name }), run: () => app.moveRepoToGroup(path, null) });
    if (mode !== "custom" && groupsList.length)
      items.push({ header: t("sidebar.groupsHint") });
    items.push(
      { separator: true },
      { label: t("common.openVscode"), run: () => api.openIn("vscode", path) },
      { label: t("common.openTerminal"), run: () => api.openIn("terminal", path) },
      { label: t("common.showIn", { app: fileManagerName() }), run: () => api.openIn("finder", path) },
    );
    if (app.settings?.extraRepos.includes(path)) {
      items.push({ separator: true }, { label: t("sidebar.removeFromList"), hint: t("sidebar.filesStay"), run: () => app.forgetRepo(path) });
    }
    menu = { x: e.clientX, y: e.clientY, items };
  }

  // ---------------------------------------------------------------- drag to reorder
  // A repo dropped on another repo goes before / after it (and into its custom group);
  // dropped on a group header it joins that group (custom, pinned). A group header
  // dropped on another header moves the group. The order is saved in Settings.

  type Drag = { kind: "repo" | "group"; id: string; label: string; x: number; y: number; sx: number; sy: number; active: boolean };
  let drag = $state<Drag | null>(null);
  let dropGroup = $state<string | null>(null);
  let dropAt = $state<{ kind: "repo" | "group"; id: string; after: boolean } | null>(null);

  function startDrag(e: PointerEvent, path: string) {
    if (e.button !== 0 || query.trim()) return;
    drag = { kind: "repo", id: path, label: path.split("/").pop() ?? path, x: e.clientX, y: e.clientY, sx: e.clientX, sy: e.clientY, active: false };
  }
  function startGroupDrag(e: PointerEvent, g: RepoGroup) {
    if (e.button !== 0 || g.kind === "pinned" || g.kind === "ungrouped") return;
    drag = { kind: "group", id: g.key, label: groupTitle(g), x: e.clientX, y: e.clientY, sx: e.clientX, sy: e.clientY, active: false };
  }

  function groupAt(x: number, y: number): string | null {
    const el = document.elementFromPoint(x, y) as HTMLElement | null;
    return el?.closest<HTMLElement>("[data-group]")?.dataset.group ?? null;
  }
  /** The repo row or group header under the pointer, and which half of it. */
  function targetAt(x: number, y: number): { kind: "repo" | "group"; id: string; after: boolean } | null {
    const el = document.elementFromPoint(x, y) as HTMLElement | null;
    const row = el?.closest<HTMLElement>("[data-repo], [data-group-head]");
    if (!row) return null;
    const r = row.getBoundingClientRect();
    const after = y > r.top + r.height / 2;
    return row.dataset.repo ? { kind: "repo", id: row.dataset.repo, after } : { kind: "group", id: row.dataset.groupHead!, after };
  }

  function onMove(e: PointerEvent) {
    if (!drag) return;
    drag.x = e.clientX;
    drag.y = e.clientY;
    if (!drag.active && Math.hypot(e.clientX - drag.sx, e.clientY - drag.sy) > 5) drag.active = true;
    if (!drag.active) return;
    const t = targetAt(e.clientX, e.clientY);
    if (drag.kind === "group") {
      dropAt = t?.kind === "group" && t.id !== drag.id && t.id !== "pinned" && t.id !== "ungrouped" ? t : null;
      dropGroup = null;
    } else {
      dropAt = t?.kind === "repo" && t.id !== drag.id ? t : null;
      dropGroup = dropAt ? null : groupAt(e.clientX, e.clientY);
    }
  }

  let justDragged = false;

  async function onUp(e: PointerEvent) {
    const d = drag;
    const at = dropAt;
    drag = null;
    dropGroup = null;
    dropAt = null;
    if (!d?.active) return;
    justDragged = true;
    setTimeout(() => (justDragged = false), 0);
    if (d.kind === "group") {
      if (at) await app.reorderGroup(d.id, at.id, at.after, groups.filter((g) => g.kind !== "pinned").map((g) => g.key));
      return;
    }
    if (at) {
      // into the target's custom group too, when the list is grouped that way
      if (mode === "custom") {
        const tg = groups.find((g) => g.paths.includes(at.id));
        const from = groups.find((g) => g.paths.includes(d.id));
        if (tg && tg.key !== from?.key) {
          if (tg.kind === "custom") await app.moveRepoToGroup(d.id, tg.customId!);
          else if (tg.kind === "ungrouped") await app.moveRepoToGroup(d.id, null);
        }
      }
      await app.reorderRepo(d.id, at.id, at.after);
      return;
    }
    const target = groupAt(e.clientX, e.clientY);
    if (target === "ungrouped") app.moveRepoToGroup(d.id, null);
    else if (target === "pinned") {
      if (!app.settings?.pinned.includes(d.id)) app.togglePin(d.id);
    } else if (target?.startsWith("custom:")) app.moveRepoToGroup(d.id, target.slice(7));
  }

  const profileLine = (p: typeof app.currentProfile) => (p ? profileName(p) + (p.userEmail ? ` · ${p.userEmail}` : "") : "");

  // the narrow bar's profile menu
  let profilePop = $state(false);
  let avatarEl = $state<HTMLButtonElement>();
  const popTop = $derived(avatarEl && profilePop ? avatarEl.getBoundingClientRect().top - 8 : 0);
  function closePop(e: PointerEvent) {
    if (!profilePop) return;
    const t = e.target as HTMLElement;
    if (!t.closest(".pp") && !t.closest(".r-avatar")) profilePop = false;
  }

  // the narrow bar: a card with the full name, path and state of the hovered repo
  let peek = $state<{ path: string; top: number } | null>(null);
  let peekH = $state(0);
  function showPeek(e: PointerEvent, p: string) {
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    peek = { path: p, top: r.top + r.height / 2 };
  }
  const peekTop = $derived(peek ? Math.max(8, Math.min(peek.top - peekH / 2, window.innerHeight - peekH - 8)) : 0);

  /** A drag ends in a click on the row; swallow it so the repo isn't opened. */
  function clickRepo(p: string) {
    if (justDragged) return;
    app.select(p);
  }
</script>

<svelte:window onpointermove={onMove} onpointerup={onUp} onpointerdown={closePop} onkeydown={(e) => e.key === "Escape" && (profilePop = false)} />

{#if ui.railShown}
  <aside class="rail">
    <button class="r-btn toggle-side" onclick={() => ui.toggleRail()} title={t("sidebar.showTip", { key: shortcut("\\") })} aria-label={t("sidebar.show")}
      ><Icon name="sidebar" size={18} /></button
    >
    <button
      class="r-avatar"
      class:on={profilePop}
      bind:this={avatarEl}
      onclick={() => (profilePop = !profilePop)}
      title={t("sidebar.profileTip", { name: currentName })}
      aria-haspopup="menu"
      >{currentName.slice(0, 1).toUpperCase()}</button
    >
    {#if profilePop}
      <div class="pp" role="menu" style="top:{popTop}px">
        <div class="pp-title">{t("common.profile")}</div>
        {#each app.profiles as pr (pr.id)}
          {@const on = app.currentProfile?.id === pr.id}
          {@const accts = app.connectionsOf(pr.id)}
          <button
            class="pp-item"
            class:on
            role="menuitemradio"
            aria-checked={on}
            onclick={async () => {
              profilePop = false;
              if (!on) await app.switchProfile(pr.id);
            }}
          >
            <span class="pp-avatar">{profileName(pr).slice(0, 1).toUpperCase()}</span>
            <span class="pp-text">
              <span class="pp-name">{profileName(pr)}</span>
              <span class="pp-sub">{pr.userEmail ?? t("common.noEmail")}</span>
              <span class="pp-sub">{accts.length ? accts.map((c) => `${c.username} · ${c.host}`).join(", ") : t("sidebar.noAccounts")}</span>
            </span>
            {#if on}<span class="pp-check">✓</span>{/if}
          </button>
        {/each}
        <button class="pp-manage" onclick={() => ((profilePop = false), app.openSettings("profiles", app.currentProfile?.id))}
          >{t("sidebar.manageProfiles")}</button
        >
      </div>
    {/if}
    <button class="r-btn" onclick={() => (dialog = "clone")} title={t("sidebar.clone")}><Icon name="clone" size={17} /></button>
    <button class="r-btn" onclick={() => (dialog = "init")} title={t("sidebar.init")}><Icon name="plus" size={17} /></button>
    <button class="r-btn" onclick={browse} title={t("sidebar.open")}><Icon name="open" size={17} /></button>
    <button class="r-btn" onclick={() => app.refresh()} title={t("sidebar.refreshTip", { key: shortcut("R") })}
      ><span class:spin={app.refreshing}><Icon name="refresh" size={17} /></span></button
    >
    <button class="r-btn" onclick={() => app.fetchAll()} title={t("sidebar.fetchAllTip")}><Icon name="fetch" size={17} /></button>
    <button class="r-btn" onclick={onsettings} title={t("sidebar.settingsTip", { key: shortcut(",") })}><Icon name="gear" size={17} /></button>
    <div class="r-sep"></div>
    {#if peek}
      {@const ps = app.statuses[peek.path]}
      {@const changes = changeCount(ps)}
      <div class="peek" style="top:{peekTop}px" bind:clientHeight={peekH} role="tooltip">
        <div class="peek-name">{ps?.name ?? peek.path.split("/").pop()}</div>
        <div class="peek-path">{peek.path}</div>
        <div class="peek-meta">
          {#if ps?.branch.head}<span class="peek-branch"><Icon name="branch" size={12} /> {ps.branch.head}</span>{/if}
          {#if changes}<span class="peek-dirty">● {t("sidebar.changes", { n: changes })}</span>{/if}
          {#if ps?.branch.ahead}<span class="peek-ahead">↑{ps.branch.ahead}</span>{/if}
          {#if ps?.branch.behind}<span class="peek-behind">↓{ps.branch.behind}</span>{/if}
          {#if ps && !changes && !ps.branch.ahead && !ps.branch.behind}<span class="peek-clean">{t("sidebar.upToDate")}</span>{/if}
        </div>
      </div>
    {/if}
    <div class="r-repos">
      {#each groups as g (g.key)}
        {#each g.paths as p (p)}
          {@const s = app.statuses[p]}
          {@const name = s?.name ?? p.split("/").pop() ?? p}
          <button
            class="r-repo"
            class:active={app.selected === p}
            class:pinned={g.kind === "pinned"}
            onclick={() => app.select(p)}
            onpointerenter={(e) => showPeek(e, p)}
            onpointerleave={() => (peek = null)}
            aria-label={name}
          >
            {shortName(name)}
            {#if needsAttention(s)}<span class="r-dot"></span>{/if}
          </button>
        {/each}
      {/each}
    </div>
  </aside>
{:else}
<aside class="sidebar" class:dragging={drag?.active} style="width:{ui.layout.sidebarW}px">
  <div class="top">
    <div class="bar">
      <span class="bar-title">{t("sidebar.title")}</span>
      <button class="toggle-side" onclick={() => ui.toggleRail()} title={t("sidebar.hideTip", { key: shortcut("\\") })} aria-label={t("sidebar.hide")}
        ><Icon name="sidebar" size={17} /></button
      >
    </div>
    <label class="profile" title={t("sidebar.currentProfileTip")}>
      <span class="avatar">{currentName.slice(0, 1).toUpperCase()}</span>
      <select
        value={app.currentProfile?.id ?? ""}
        onchange={(e) => app.switchProfile((e.currentTarget as HTMLSelectElement).value)}
      >
        {#if isWindows}<button type="button">{profileLine(app.currentProfile)}</button>{/if}
        {#each app.profiles as pr (pr.id)}
          <option value={pr.id}>{profileLine(pr)}</option>
        {/each}
      </select>
      <span class="who muted small">
        {app.connectionsOf(app.currentProfile?.id).map((c) => c.username).join(", ") || t("sidebar.noAccounts")}
      </span>
    </label>
    <div class="row manage">
      <button onclick={() => (dialog = "clone")} title={t("sidebar.clone")}><Icon name="clone" /> {t("sidebar.cloneButton")}</button>
      <button onclick={() => (dialog = "init")} title={t("sidebar.init")}><Icon name="plus" /> {t("sidebar.initButton")}</button>
      <button onclick={browse} title={t("sidebar.openTip")}><Icon name="open" /> {t("sidebar.openButton")}</button>
    </div>
    <input class="search" placeholder={t("sidebar.filter")} bind:value={query} />
    <div class="row">
      <button onclick={() => app.refresh()} disabled={app.refreshing} title={t("sidebar.refreshLongTip", { key: shortcut("R") })}>
        <span class:spin={app.refreshing}><Icon name="refresh" /></span> {t("sidebar.refresh")}
      </button>
      <button onclick={() => app.fetchAll()} title={t("sidebar.fetchAllLongTip")}><Icon name="fetch" /> {t("sidebar.fetchAll")}</button>
      <button class="gear" onclick={onsettings} title={t("sidebar.settingsTip", { key: shortcut(",") })} aria-label={t("common.settings")}><Icon name="gear" size={18} /></button>
    </div>
    <div class="filters">
      <label class="toggle">
        <input type="checkbox" bind:checked={onlyChanged} />
        {t("sidebar.onlyChanged")}
      </label>
    </div>
    <div class="filters">
      <span class="muted small">{t("sidebar.groupBy")}</span>
      <div class="seg">
        {#each [["folder", t("sidebar.byFolder")], ["custom", t("sidebar.byCustom")], ["profile", t("common.profile")]] as [m, label] (m)}
          <button class:on={mode === m} onclick={() => app.setGroupMode(m as GroupMode)}>{label}</button>
        {/each}
      </div>
    </div>
    <div class="summary">
      <span class="muted small">{t("sidebar.totals", totals)}</span>
      <span class="spacer"></span>
      <button class="mini" onclick={() => ui.setAll(allKeys, false)} title={t("sidebar.expandTip")}
        aria-label={t("common.expand")}
        ><Icon name="expand" /><span class="word">{t("common.expand")}</span></button
      >
      <button class="mini" onclick={() => ui.setAll(allKeys, true)} title={t("sidebar.collapseTip")}
        aria-label={t("common.collapse")}
        ><Icon name="collapse" /><span class="word">{t("common.collapse")}</span></button
      >
    </div>
  </div>

  <div class="list">
    {#if app.scanning}
      <div class="empty">{t("sidebar.scanning")}</div>
    {:else if !groups.length}
      <div class="empty">{t("sidebar.empty")}</div>
    {/if}
    {#each groups as g (g.key)}
      {@const closed = ui.isCollapsed(groupKey(g))}
      <section class="sec {g.kind}" class:open={!closed} class:drop={dropGroup === g.key}>
        <button
          class="group"
          class:drop-before={dropAt?.kind === "group" && dropAt.id === g.key && !dropAt.after}
          class:drop-after={dropAt?.kind === "group" && dropAt.id === g.key && dropAt.after}
          data-group={g.key}
          data-group-head={g.key}
          onpointerdown={(e) => startGroupDrag(e, g)}
          onclick={() => !justDragged && ui.toggle(groupKey(g))}
          oncontextmenu={(e) => groupMenu(e, g)}
        >
          <span class="caret" class:open={!closed}><Icon name="chevron" size={13} /></span>
          {#if g.kind === "pinned"}<span class="star">★</span>{/if}
          <span class="gname">{groupTitle(g)}</span>
          <span class="count">{g.paths.length}</span>
        </button>
        {#if !closed}
          {#if !g.paths.length && g.kind === "custom"}
            <div class="hint" data-group={g.key}>{t("sidebar.dragHint")}</div>
          {/if}
          {#each g.paths as p (p)}
            {@const s = app.statuses[p]}
            {@const changes = changeCount(s)}
            {@const prof = app.profileOf(p)}
            {@const pinned = app.settings?.pinned.includes(p)}
            <div
              class="repo"
              data-repo={p}
              class:drop-before={dropAt?.kind === "repo" && dropAt.id === p && !dropAt.after}
              class:drop-after={dropAt?.kind === "repo" && dropAt.id === p && dropAt.after}
              class:active={app.selected === p}
              class:pinned
              role="button"
              tabindex="0"
              onpointerdown={(e) => startDrag(e, p)}
              onclick={() => clickRepo(p)}
              oncontextmenu={(e) => repoMenu(e, p)}
              onkeydown={(e) => e.key === "Enter" && app.select(p)}
              title={p}
            >
              <div class="name">
                {s?.name ?? p.split("/").pop()}
                {#if prof && !prof.isDefault}
                  <span class="prof" title={t("sidebar.commitsAs", { name: prof.userName ?? "", email: prof.userEmail ?? "", file: prof.displayPath })}
                    >{prof.label}</span
                  >
                {/if}
                {#if app.busy[p]}<span class="spin" title={app.busy[p]}>◌</span>{/if}
              </div>
              <div class="meta">
                {#if s?.error}
                  <span class="bad">{isUntrusted(s.error) ? t("sidebar.notTrusted") : t("sidebar.error")}</span>
                {:else if s}
                  <span class="branch">{s.branch.head ?? t("common.detached")}</span>
                  {#if s.operation}<span class="bad">{operationName(s.operation)}!</span>{/if}
                  {#if s.conflicted}<span class="bad">⚠{s.conflicted}</span>{/if}
                  {#if changes}<span class="dirty">●{changes}</span>{/if}
                  {#if s.branch.ahead}<span class="ahead">↑{s.branch.ahead}</span>{/if}
                  {#if s.branch.behind}<span class="behind">↓{s.branch.behind}</span>{/if}
                  {#if !s.branch.upstream && s.branch.head}<span class="muted" title={t("sidebar.noUpstream")}>⌀</span>{/if}
                {/if}
              </div>
              <button
                class="pin"
                class:on={pinned}
                title={pinned ? t("sidebar.unpin") : t("sidebar.pin")}
                onclick={(e) => {
                  e.stopPropagation();
                  app.togglePin(p);
                }}>{pinned ? "★" : "☆"}</button
              >
            </div>
          {/each}
        {/if}
      </section>
    {/each}
    {#if mode === "custom"}
      <button class="new-group" onclick={() => newGroup()}>＋ {t("sidebar.newGroup")}</button>
    {/if}
  </div>
</aside>
{/if}

{#if drag?.active}
  <div class="ghost" style="left:{drag.x + 12}px; top:{drag.y + 8}px">{drag.label}</div>
{/if}
{#if menu}
  <ContextMenu items={menu.items} x={menu.x} y={menu.y} onclose={() => (menu = null)} />
{/if}
{#if input}
  <InputDialog
    title={input.title}
    value={input.value}
    confirmLabel={input.confirm}
    onsubmit={input.submit}
    oncancel={() => (input = null)}
  />
{/if}
{#if dialog === "clone"}
  <CloneDialog onclose={() => (dialog = null)} />
{:else if dialog === "init"}
  <InitDialog onclose={() => (dialog = null)} />
{/if}

<style>
  .sidebar {
    flex: 0 1 auto;
    min-width: 200px;
    display: flex;
    flex-direction: column;
    background: var(--panel);
  }
  .sidebar.dragging {
    cursor: grabbing;
    user-select: none;
  }
  .top {
    padding: 10px;
    display: flex;
    flex-direction: column;
    gap: 8px;
    border-bottom: 1px solid var(--line);
  }
  .search {
    width: 100%;
  }
  .row {
    display: flex;
    gap: 6px;
  }
  .row button {
    flex: 1;
  }
  .manage button {
    font-weight: 600;
  }
  .filters > span {
    white-space: nowrap;
  }
  .filters {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }
  .seg {
    margin-left: auto;
    display: flex;
    background: var(--bg);
    border-radius: 7px;
    padding: 2px;
  }
  .seg button {
    border: none;
    background: transparent;
    padding: 2px 9px;
    font-size: 12px;
  }
  .seg button.on {
    background: var(--selected);
  }
  .summary {
    container-type: inline-size;
    word-break: keep-all;
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .word {
    margin-left: 4px;
  }
  /* the counts need the line: the buttons keep their icons, and their tips say what they do */
  @container (max-width: 360px) {
    .word {
      display: none;
    }
  }
  .spacer {
    flex: 1;
  }
  .mini {
    padding: 1px 7px;
    font-size: 12px;
  }
  .small {
    font-size: 12px;
  }
  .toggle {
    font-size: 12px;
    display: flex;
    gap: 6px;
    align-items: center;
  }
  .list {
    overflow-y: auto;
    flex: 1;
    padding: 6px 0 24px;
  }
  .empty {
    padding: 16px;
    color: var(--muted);
  }
  .sec {
    margin: 2px 6px;
    border-radius: 8px;
  }
  .sec.drop {
    outline: 2px dashed var(--accent);
    outline-offset: -2px;
  }
  /* pinned stands apart: tinted card with an amber edge */
  .sec.pinned {
    background: color-mix(in srgb, var(--warn) 9%, transparent);
    border: 1px solid color-mix(in srgb, var(--warn) 35%, transparent);
    margin-bottom: 10px;
    padding-bottom: 4px;
  }
  .sec.pinned .group {
    color: var(--warn);
  }
  .star {
    color: var(--warn);
  }
  .group {
    all: unset;
    display: flex;
    gap: 6px;
    align-items: center;
    width: calc(100% - 20px);
    padding: 9px 10px 5px;
    font-size: 11px;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.05em;
    color: var(--muted);
    cursor: pointer;
  }
  .group:hover {
    color: var(--fg);
  }
  .sec.custom .group {
    color: var(--accent);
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
  .gname {
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .count {
    font-weight: 400;
    background: var(--hover);
    border-radius: 8px;
    padding: 0 7px;
  }
  .hint {
    font-size: 11.5px;
    color: var(--muted);
    padding: 6px 16px 10px;
  }
  .repo {
    position: relative;
    padding: 7px 30px 7px 16px;
    cursor: pointer;
    border-left: 3px solid transparent;
    border-radius: 6px;
  }
  .repo:hover {
    background: var(--hover);
  }
  .repo.active {
    background: var(--selected);
    border-left-color: var(--accent);
  }
  .name {
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .meta {
    display: flex;
    gap: 6px;
    font-size: 12px;
    margin-top: 2px;
    white-space: nowrap;
    overflow: hidden;
  }
  .branch {
    color: var(--muted);
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .dirty {
    color: var(--warn);
  }
  .ahead {
    color: var(--good);
  }
  .behind {
    color: var(--info);
  }
  .bad {
    color: var(--bad);
  }
  .muted {
    color: var(--muted);
  }
  .prof {
    margin-left: 6px;
    font-size: 10.5px;
    font-weight: 500;
    padding: 1px 6px;
    border-radius: 8px;
    color: var(--accent);
    border: 1px solid color-mix(in srgb, var(--accent) 45%, transparent);
    vertical-align: 1px;
  }
  .pin {
    all: unset;
    position: absolute;
    right: 9px;
    top: 9px;
    cursor: pointer;
    color: transparent;
    font-size: 14px;
  }
  .repo:hover .pin {
    color: var(--muted);
  }
  .pin.on,
  .repo:hover .pin.on {
    color: var(--warn);
  }
  .new-group {
    all: unset;
    display: block;
    margin: 8px 12px;
    padding: 7px 10px;
    border: 1px dashed var(--line);
    border-radius: 8px;
    color: var(--muted);
    text-align: center;
    cursor: pointer;
  }
  .new-group:hover {
    color: var(--fg);
    border-color: var(--muted);
  }
  .spin {
    display: inline-block;
    animation: spin 1s linear infinite;
    color: var(--accent);
    margin-left: 4px;
  }
  /* where a dragged repo or group will land */
  .drop-before {
    box-shadow: inset 0 2px 0 var(--accent);
  }
  .drop-after {
    box-shadow: inset 0 -2px 0 var(--accent);
  }
  .ghost {
    position: fixed;
    z-index: 70;
    pointer-events: none;
    padding: 3px 8px;
    border-radius: 5px;
    background: var(--fill);
    color: white;
    font-size: 12px;
  }
  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
  .profile {
    display: grid;
    grid-template-columns: 26px 1fr;
    grid-template-rows: auto auto;
    column-gap: 8px;
    align-items: center;
    padding: 8px;
    border-radius: 10px;
    background: color-mix(in srgb, var(--accent) 14%, transparent);
    border: 1px solid color-mix(in srgb, var(--accent) 40%, transparent);
  }
  .profile .avatar {
    grid-row: span 2;
    width: 26px;
    height: 26px;
    border-radius: 50%;
    display: grid;
    place-items: center;
    font-weight: 700;
    background: var(--fill);
    color: white;
  }
  .profile select {
    font-weight: 600;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .profile .who {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .gear {
    display: inline-grid;
    place-items: center;
    min-width: 34px;
    padding: 4px 8px;
  }
  .spin {
    display: inline-flex;
    animation: spin 0.9s linear infinite;
  }
  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
  .bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    margin: -2px 0 2px;
  }
  .bar-title {
    font-size: 11px;
    font-weight: 600;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    color: var(--muted);
  }
  .toggle-side {
    display: grid;
    place-items: center;
    width: 30px;
    height: 26px;
    padding: 0;
    border-color: transparent;
    background: transparent;
    color: var(--muted);
  }
  .toggle-side:hover {
    color: var(--fg);
    background: var(--hover);
  }
  .rail .toggle-side {
    width: 36px;
    height: 32px;
    margin-bottom: 2px;
  }
  .rail {
    width: 52px;
    flex: 0 0 52px;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
    padding: 8px 0;
    border-right: 1px solid var(--line);
    background: var(--panel);
    min-height: 0;
  }
  .r-btn {
    width: 36px;
    height: 32px;
    padding: 0;
    display: grid;
    place-items: center;
  }
  .r-avatar {
    width: 34px;
    height: 34px;
    padding: 0;
    border-radius: 50%;
    background: var(--fill);
    color: white;
    font-weight: 700;
    border: none;
    margin-bottom: 4px;
  }
  .r-sep {
    width: 28px;
    border-top: 1px solid var(--line);
    margin: 2px 0;
  }
  .r-repos {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 5px;
    width: 100%;
    padding-bottom: 8px;
  }
  .r-repo {
    position: relative;
    width: 36px;
    height: 30px;
    padding: 0;
    flex: 0 0 auto;
    font-size: 11.5px;
    font-weight: 700;
    letter-spacing: 0.02em;
  }
  .r-repo.pinned {
    border-color: color-mix(in srgb, var(--warn) 50%, transparent);
  }
  .r-repo.active {
    background: color-mix(in srgb, var(--accent) 35%, transparent);
    border-color: var(--accent);
  }
  .r-dot {
    position: absolute;
    top: 3px;
    right: 3px;
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--warn);
  }
  .peek {
    position: fixed;
    left: 60px;
    z-index: 80;
    width: max-content;
    max-width: min(420px, calc(100vw - 76px));
    padding: 10px 14px;
    border-radius: 12px;
    background: color-mix(in srgb, var(--panel) 90%, black);
    border: 1px solid color-mix(in srgb, var(--accent) 40%, var(--line));
    box-shadow: 0 12px 36px rgba(0, 0, 0, 0.45), 0 0 0 1px rgba(255, 255, 255, 0.03);
    pointer-events: none;
    animation: peek-in 0.16s cubic-bezier(0.2, 0.9, 0.3, 1.2);
    transform-origin: left center;
  }
  .peek::before {
    content: "";
    position: absolute;
    left: -6px;
    top: 50%;
    width: 10px;
    height: 10px;
    margin-top: -5px;
    transform: rotate(45deg);
    background: inherit;
    border-left: 1px solid color-mix(in srgb, var(--accent) 40%, var(--line));
    border-bottom: 1px solid color-mix(in srgb, var(--accent) 40%, var(--line));
  }
  @keyframes peek-in {
    from {
      opacity: 0;
      transform: translateX(-8px) scale(0.96);
    }
  }
  .peek-name {
    font-weight: 700;
    font-size: 14px;
    overflow-wrap: anywhere;
  }
  .peek-path {
    font-size: 11.5px;
    color: var(--muted);
    font-family: var(--mono);
    overflow-wrap: anywhere;
    margin-top: 2px;
  }
  .peek-meta {
    display: flex;
    flex-wrap: wrap;
    gap: 10px;
    margin-top: 8px;
    font-size: 12px;
  }
  .peek-branch {
    display: inline-flex;
    gap: 4px;
    align-items: center;
    color: var(--accent);
  }
  .peek-dirty {
    color: var(--warn);
  }
  .peek-ahead,
  .peek-clean {
    color: var(--good);
  }
  .peek-behind {
    color: var(--accent);
  }
  /* an open group reads as one card: header stays on top while scrolling, repos sit on a guide line */
  .sec.open:not(.pinned) {
    background: color-mix(in srgb, var(--fg) 3.5%, transparent);
    border: 1px solid var(--line);
    margin: 6px 6px 8px;
    padding-bottom: 4px;
  }
  .sec.open > .group {
    color: var(--fg);
    position: sticky;
    top: 0;
    z-index: 2;
    background: var(--panel);
    border-radius: 8px 8px 0 0;
    width: calc(100% - 20px);
  }
  .sec.open .repo {
    margin-left: 14px;
    border-left: 2px solid color-mix(in srgb, var(--accent) 22%, transparent);
    border-radius: 0 6px 6px 0;
  }
  .sec.open .repo.active {
    border-left-color: var(--accent);
  }
  .sec:not(.open) > .group:hover {
    background: var(--hover);
    border-radius: 8px;
  }
  .r-avatar {
    transition: box-shadow 0.15s ease, transform 0.15s ease;
  }
  .r-avatar:hover,
  .r-avatar.on {
    box-shadow: 0 0 0 3px color-mix(in srgb, var(--accent) 45%, transparent);
    transform: scale(1.05);
  }
  .pp {
    position: fixed;
    left: 60px;
    z-index: 90;
    width: 300px;
    max-width: calc(100vw - 76px);
    max-height: calc(100vh - 24px);
    overflow-y: auto;
    padding: 8px;
    border-radius: 14px;
    background: color-mix(in srgb, var(--panel) 92%, black);
    border: 1px solid color-mix(in srgb, var(--accent) 40%, var(--line));
    box-shadow: 0 18px 50px rgba(0, 0, 0, 0.5);
    animation: pp-in 0.18s cubic-bezier(0.2, 0.9, 0.3, 1.15);
    transform-origin: left top;
  }
  @keyframes pp-in {
    from {
      opacity: 0;
      transform: translateX(-10px) scale(0.95);
    }
  }
  .pp-title {
    font-size: 11px;
    font-weight: 600;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    color: var(--muted);
    padding: 4px 8px 6px;
  }
  .pp-item {
    all: unset;
    box-sizing: border-box;
    width: 100%;
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 8px;
    border-radius: 10px;
    cursor: pointer;
    border: 1px solid transparent;
  }
  .pp-item:hover {
    background: var(--hover);
  }
  .pp-item.on {
    background: color-mix(in srgb, var(--accent) 20%, transparent);
    border-color: color-mix(in srgb, var(--accent) 55%, transparent);
  }
  .pp-avatar {
    width: 30px;
    height: 30px;
    flex: 0 0 30px;
    border-radius: 50%;
    display: grid;
    place-items: center;
    font-weight: 700;
    color: white;
    background: color-mix(in srgb, var(--accent) 70%, #333);
  }
  .pp-item.on .pp-avatar {
    background: var(--fill);
  }
  .pp-text {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 1px;
  }
  .pp-name {
    font-weight: 600;
    font-size: 13px;
    display: flex;
    gap: 6px;
    align-items: center;
  }
  .pp-tag {
    font-size: 10px;
    font-weight: 500;
    padding: 0 5px;
    border-radius: 5px;
    background: var(--hover);
    color: var(--muted);
  }
  .pp-sub {
    font-size: 11.5px;
    color: var(--muted);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .pp-check {
    color: var(--accent);
    font-weight: 700;
  }
  .pp-manage {
    all: unset;
    display: block;
    margin: 6px 8px 2px;
    font-size: 12px;
    color: var(--accent);
    cursor: pointer;
  }
</style>
