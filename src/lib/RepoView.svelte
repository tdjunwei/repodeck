<script lang="ts" module>
  // author pictures per repo, kept while the app runs
  const pictureCache = new Map<string, Record<string, string>>();
</script>

<script lang="ts">
  import { t } from "./i18n/index.svelte";
  import { ask } from "./dialog.svelte";
  import { tick, untrack } from "svelte";
  import { authorsOf, emptyFilter, isActive, matcher, type HistoryFilter } from "./historyFilter";
  import { fileManagerName, operationName, profileName } from "./names";
  import { save } from "@tauri-apps/plugin-dialog";
  import {
    api,
    changeCount,
    errorText,
    formatDate,
    relativeTime,
    type Branch,
    type ChangedFile,
    type CommitDetail,
    type Graph,
    type GraphRow,
    type Identity,
  } from "./api";
  import { app } from "./store.svelte";
  import BlameView from "./BlameView.svelte";
  import FileHistory from "./FileHistory.svelte";
  import ContextMenu, { type MenuItem } from "./ContextMenu.svelte";
  import DiffView from "./DiffView.svelte";
  import InputDialog from "./InputDialog.svelte";
  import { dropOnBranch, dropOnCommit, type ActionSpec, type Ref } from "./dropActions";
  import { groupRefs, type RefGroup } from "./refs";
  import { DEFAULTS, ui } from "./ui.svelte";
  import { branchesWidth, detailWidth, graphColumns } from "./columns";
  import Splitter from "./Splitter.svelte";
  import Icon from "./Icon.svelte";
  import Avatar from "./Avatar.svelte";
  import PullsSection from "./PullsSection.svelte";
  import PullDetail from "./PullDetail.svelte";
  import CreatePullDialog from "./CreatePullDialog.svelte";
  import TagsSection from "./TagsSection.svelte";
  import CommitPanel from "./CommitPanel.svelte";
  import CommitMessage from "./CommitMessage.svelte";
  import CommitHoverCard from "./CommitHoverCard.svelte";
  import StashWorktreeSections from "./StashWorktreeSections.svelte";
  import WorktreeDialog from "./WorktreeDialog.svelte";
  import ReleaseDetail from "./ReleaseDetail.svelte";
  import JiraSection from "./JiraSection.svelte";
  import AgentsSection from "./AgentsSection.svelte";
  import JiraDetail from "./JiraDetail.svelte";
  import FileList from "./FileList.svelte";
  import FileViewControls from "./FileViewControls.svelte";
  import { fileRows } from "./fileTree";
  import { HoverIntent } from "./hoverIntent";
  import type { Release, Stash, Tag } from "./api";
  import { stashAction } from "./stashActions";
  import { shortcut } from "./platform";
  import { nounOf, siteOf } from "./site.svelte";

  let props: { path: string } = $props();
  // This view belongs to one repo for its whole life (the page makes a new one per
  // repo). Read once: the prop would already name the next repo while something
  // started here, such as a slow commit hook, is still finishing.
  const path = untrack(() => props.path);

  const ROW = 34;
  // wide enough for an author picture on each lane
  const LANE = 26;
  const FACE = 22;
  const COLORS = ["#4fa3ff", "#f5a524", "#3ccf8e", "#e45ba8", "#9b7bff", "#2ad1d1", "#ff6b5b", "#c4d14a"];

  let graph = $state<Graph | null>(null);
  let identity = $state<Identity | null>(null);
  let branches = $state<Branch[]>([]);
  let loadError = $state<unknown>(null); // as it came, so it follows the language
  let loading = $state(false);

  // selection: "WIP" or a commit sha
  let selected = $state<string | null>(null);
  let detail = $state<CommitDetail | null>(null);
  let selectedFile = $state<{ path: string; orig: string | null; untracked?: boolean } | null>(null);
  let diff = $state<string | null>(null);
  let diffLoading = $state(false);

  let menu = $state<{ x: number; y: number; items: MenuItem[] } | null>(null);

  // pull requests: the one shown in the detail pane, the create dialog, list reloads
  let pullShown = $state<number | null>(null);
  const pullOpen = $derived(pullShown !== null);
  let pullReload = $state(0);
  let newPull = $state<{ base: string; head: string; title: string } | null>(null);
  // the detail pane's message is being edited
  let editingMessage = $state(false);
  /** Base of the worktree being created (branch or commit), or null. */
  let newWorktree = $state<string | null>(null);
  let stashes = $state<Stash[]>([]);
  const stashCount = $derived(stashes.length);
  $effect(() => {
    const p = path;
    void app.version;
    api.stashList(p).then((s) => p === path && (stashes = s)).catch(() => (stashes = []));
  });
  // the commit in the detail pane is a stash: show it as one
  const stashShown = $derived(detail ? (stashes.find((s) => s.sha === detail!.sha) ?? null) : null);
  function showStash(s: Stash) {
    if (graph?.rows.some((r) => r.commit.sha === s.sha)) scrollToSha(s.sha);
    else selected = s.sha;
  }

  function stashNow() {
    input = {
      title: t("repo.stashTitle"),
      placeholder: t("repo.stashPlaceholder"),
      confirm: t("action.stash"),
      optional: true,
      submit: async (msg) => {
        input = null;
        try {
          await api.stashPush(path, msg, true);
          app.toast("success", t("repo.stashed"));
        } catch (e) {
          app.toast("error", errorText(e));
        } finally {
          await app.refreshOne(path);
          app.version++;
        }
      },
    };
  }

  async function popNow() {
    try {
      const [latest] = await api.stashList(path);
      if (!latest) return;
      await api.stashApply(path, latest.sha, true);
      app.toast("success", t("stash.popped"));
    } catch (e) {
      app.toast("error", errorText(e));
    } finally {
      await app.refreshOne(path);
      app.version++;
    }
  }
  $effect(() => {
    void selected;
    untrack(() => (editingMessage = false));
  });

  async function revertCommit(sha: string, subject: string) {
    const pushed = await api.commitPushed(path, sha).catch(() => false);
    const ok = await ask(t(pushed ? "repo.askRevertPushed" : "repo.askRevert", { subject }), { kind: "warning" });
    if (!ok) return;
    try {
      await api.revertCommit(path, sha);
      app.toast("success", t("repo.reverted", { sha: sha.slice(0, 7) }));
    } catch (e) {
      app.toast("error", t("repo.revertStopped", { error: errorText(e) }));
    } finally {
      await app.refreshOne(path);
      app.version++;
    }
  }
  let releaseShown = $state<Release | null>(null);
  let jiraShown = $state<string | null>(null);
  $effect(() => {
    // picking a commit (or another repo) goes back to commit details
    void selected;
    void path;
    untrack(() => {
      pullShown = null;
      releaseShown = null;
      jiraShown = null;
    });
  });
  function jumpToTag(tag: Tag): boolean {
    if (!graph?.rows.some((r) => r.commit.sha === tag.sha)) {
      app.toast("info", t("repo.tagTooOld", { tag: tag.name, n: graph?.rows.length ?? 0 }));
      return false;
    }
    scrollToSha(tag.sha);
    return true;
  }
  function tagOf(name: string): Tag | undefined {
    return knownTags.find((t) => t.name === name);
  }
  let knownTags = $state<Tag[]>([]);
  $effect(() => {
    const p = path;
    void app.version;
    api.listTags(p).then((t) => p === path && (knownTags = t)).catch(() => (knownTags = []));
  });
  const branchNames = $derived(
    [...new Set(branches.map((b) => b.name.replace(/^origin\//, "")).filter((n) => n !== "HEAD"))].sort(),
  );
  function defaultBase(): string {
    const names = branchNames;
    return ["main", "master", "develop", "development", "staging"].find((n) => names.includes(n)) ?? names[0] ?? "main";
  }
  function tipSubject(branch: string): string {
    const b = branch.replace(/^origin\//, "");
    const row = graph?.rows.find((r) =>
      r.commit.refs.some((x) => x === b || x === `origin/${b}` || x === `HEAD -> ${b}`),
    );
    return row?.commit.subject ?? b;
  }
  function openNewPull(base: string, headBranch: string) {
    newPull = { base, head: headBranch, title: tipSubject(headBranch) };
  }
  let input = $state<{ title: string; placeholder: string; value?: string; confirm: string; optional?: boolean; submit: (v: string) => void } | null>(null);

  const status = $derived(app.statuses[path]);
  const head = $derived(status?.branch.head ?? null);
  const wipCount = $derived(changeCount(status));
  /** The checked-out branch. The status knows a switch first; the list follows a moment later. */
  const isCurrent = (b: Branch) => (status && !status.error ? !b.remote && b.name === head : b.isHead);
  const busy = $derived(app.busy[path]);

  const localNames = $derived(new Set(branches.filter((b) => !b.remote).map((b) => b.name)));
  const remoteNames = $derived(new Set(branches.filter((b) => b.remote).map((b) => b.name)));
  const byName = $derived(new Map(branches.map((b) => [(b.remote ? "r:" : "l:") + b.name, b])));
  const remoteGroups = $derived.by(() => {
    const m = new Map<string, Branch[]>();
    for (const b of branches.filter((b) => b.remote)) {
      const r = b.name.split("/")[0];
      if (!m.has(r)) m.set(r, []);
      m.get(r)!.push(b);
    }
    return [...m.entries()];
  });

  // ------------------------------------------------------------ loading

  // author pictures from GitHub, asked once per repo with its profile's account
  let pictures = $state<Record<string, string>>({});
  async function loadPictures() {
    pictures = pictureCache.get(path) ?? {};
    if (pictureCache.has(path) || app.settings?.remoteAvatars === false) return;
    try {
      pictures = await api.commitAvatars(path);
      pictureCache.set(path, pictures);
    } catch {
      pictureCache.set(path, {}); // offline or no access: initials / Gravatar
    }
  }
  const pictureOf = (email: string) => pictures[email.trim().toLowerCase()];

  let loads = 0;
  async function load() {
    // reloads can overlap; only the newest one counts
    const mine = ++loads;
    loading = true;
    loadError = null;
    const limit = app.settings?.graphLimit ?? 1500;
    try {
      // who commits here takes longest to find out, and nothing else waits for it
      const who = api.identity(path);
      who.then((id) => mine === loads && (identity = id)).catch(() => {}); // the rest says what is wrong
      const [g, b] = await Promise.all([api.loadGraph(path, limit), api.listBranches(path)]);
      if (mine !== loads) return;
      graph = g;
      branches = b;
      if (selected && selected !== "WIP" && !g.rows.some((r) => r.commit.sha === selected)) selected = null;
      if (!selected) selected = wipCount ? "WIP" : (g.rows[0]?.commit.sha ?? null);
    } catch (e) {
      if (mine === loads) loadError = e;
    } finally {
      if (mine === loads) loading = false;
    }
  }

  untrack(loadPictures);
  $effect(() => {
    void app.version; // and again after a write action
    untrack(load);
  });

  $effect(() => {
    const sel = selected;
    shows++;
    selectedFile = null;
    diff = null;
    diffLoading = false;
    if (!sel || sel === "WIP") {
      detail = null;
      return;
    }
    api
      .commitDetail(path, sel)
      .then((d) => {
        if (selected === sel) detail = d;
      })
      .catch((e) => app.toast("error", errorText(e)));
  });

  let shows = 0;
  async function showFile(file: { path: string; orig: string | null; untracked?: boolean }) {
    // a big file's diff may arrive after the next file was clicked
    const mine = ++shows;
    selectedFile = file;
    diffLoading = true;
    try {
      const got =
        selected === "WIP"
          ? await api.worktreeFileDiff(path, file.path, file.orig, !!file.untracked)
          : await api.commitFileDiff(path, selected!, file.path, file.orig);
      if (mine === shows) diff = got;
    } catch (e) {
      if (mine === shows) diff = errorText(e);
    } finally {
      if (mine === shows) diffLoading = false;
    }
  }

  // a working-tree diff on screen follows the file as it changes (the repo is watched)
  $effect(() => {
    void status;
    untrack(() => {
      const f = selectedFile;
      if (selected !== "WIP" || !f) return;
      api.worktreeFileDiff(path, f.path, f.orig, !!f.untracked).then(
        (d) => selectedFile === f && d !== diff && (diff = d),
        () => {},
      );
    });
  });

  // ------------------------------------------------------------ history search (⌘F)

  let find = $state<HistoryFilter>(emptyFilter());
  let findOpen = $state(false);
  let onlyMatches = $state(false);
  let findInput = $state<HTMLInputElement | null>(null);
  const filtering = $derived(isActive(find));
  const matches = $derived.by(() => {
    if (!filtering) return [] as string[];
    const m = matcher(find);
    return (graph?.rows ?? []).filter((r) => m(r.commit)).map((r) => r.commit.sha);
  });
  const matchSet = $derived(new Set(matches));
  // "Only matches" lists the matching commits without the graph's lines
  const flat = $derived(filtering && onlyMatches);
  const shownRows = $derived(flat ? (graph?.rows ?? []).filter((r) => matchSet.has(r.commit.sha)) : (graph?.rows ?? []));
  const showWip = $derived(!!wipCount && !flat);
  const authors = $derived(findOpen ? authorsOf((graph?.rows ?? []).map((r) => r.commit)) : []);
  const matchPos = $derived(selected ? matches.indexOf(selected) : -1);

  let seenFind = ui.findTick;
  $effect(() => {
    const t = ui.findTick;
    if (t === seenFind) return;
    seenFind = t;
    openFind();
  });
  // another repo starts without a search
  $effect(() => {
    void path;
    untrack(() => closeFind());
  });

  async function openFind() {
    await showGraph();
    findOpen = true;
    await tick();
    findInput?.focus();
    findInput?.select();
  }
  function closeFind() {
    findOpen = false;
    find = emptyFilter();
    onlyMatches = false;
  }
  function stepMatch(d: number) {
    if (!matches.length) return;
    const i = matchPos < 0 ? (d > 0 ? 0 : matches.length - 1) : (matchPos + d + matches.length) % matches.length;
    scrollToSha(matches[i]);
  }
  function findKey(e: KeyboardEvent) {
    if (e.key === "Enter") {
      e.preventDefault();
      stepMatch(e.shiftKey ? -1 : 1);
    } else if (e.key === "Escape") {
      e.preventDefault();
      closeFind();
    }
  }

  // ------------------------------------------------------------ virtual list

  let scroller = $state<HTMLDivElement>();
  let scrollTop = $state(0);
  let viewHeight = $state(600);
  const totalRows = $derived(shownRows.length + (showWip ? 1 : 0));
  const first = $derived(Math.max(0, Math.floor(scrollTop / ROW) - 8));
  const last = $derived(Math.min(totalRows, Math.ceil((scrollTop + viewHeight) / ROW) + 8));
  // the graph column is as wide as the user dragged it, but never wider than the graph needs
  const graphWidth = $derived(Math.max(1, graph?.width ?? 1) * LANE + 14);
  const graphCol = $derived(Math.max(48, Math.min(ui.layout.graphW, graphWidth + 8)));
  const isSet = (k: keyof typeof DEFAULTS) => ui.layout[k] !== DEFAULTS[k];
  /** Below its least room a pane with its first width gives way before one the user set. */
  const shrink = (k: keyof typeof DEFAULTS) => (isSet(k) ? 1 : 1000);
  let wrapW = $state(0);
  let toolbarW = $state(0);
  const cols = $derived(
    graphColumns({ width: ui.layout.refsW, set: isSet("refsW") }, { width: graphCol, set: isSet("graphW") }, wrapW),
  );
  const branchesW = $derived(branchesWidth(ui.layout.branchesW, isSet("branchesW"), toolbarW));
  const detailW = $derived(detailWidth(ui.layout.detailW, isSet("detailW"), toolbarW - (selectedFile ? 0 : branchesW)));
  let headEl = $state<HTMLDivElement>();

  // the toolbar drops button labels when they don't fit (measured, so page zoom can't fool it)
  let actionsW = $state(0);
  let fullActionsW = $state(0);
  $effect(() => {
    if (!toolbarCompact && actionsW) fullActionsW = actionsW;
  });
  const toolbarCompact = $derived(!!fullActionsW && toolbarW < fullActionsW + 330);

  // hovering a commit for a moment shows its full message in a floating card
  let hoverCard = $state<{ row: GraphRow; anchor: { x: number; top: number; bottom: number } } | null>(null);
  const hover = new HoverIntent(() => (hoverCard = null));
  $effect(() => () => hover.end());
  function hoverStart(e: PointerEvent, row: GraphRow) {
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    const x = e.clientX;
    hover.enter(row.commit.sha, () => {
      if (menu || drag?.active) return false;
      hoverCard = { row, anchor: { x, top: r.top, bottom: r.bottom } };
      return true;
    });
  }
  const hoverEnd = () => hover.end();

  function rowAt(i: number): GraphRow | "WIP" | undefined {
    if (showWip) return i === 0 ? "WIP" : shownRows[i - 1];
    return shownRows[i];
  }

  async function scrollToSha(sha: string) {
    await showGraph();
    const idx = shownRows.findIndex((r) => r.commit.sha === sha);
    if (idx < 0 || !scroller) return;
    const i = idx + (showWip ? 1 : 0);
    scroller.scrollTop = Math.max(0, i * ROW - scroller.clientHeight / 3);
    selected = sha;
  }
  /** Back from a pull request, which covers the graph. */
  async function showGraph() {
    if (pullShown === null) return;
    pullShown = null;
    await tick();
  }

  function onKey(e: KeyboardEvent) {
    if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
    const target = e.target as HTMLElement;
    if (target.tagName === "INPUT") return;
    e.preventDefault();
    const ids: string[] = [...(showWip ? ["WIP"] : []), ...shownRows.map((r) => r.commit.sha)];
    const cur = selected ? ids.indexOf(selected) : -1;
    const next = Math.max(0, Math.min(ids.length - 1, cur + (e.key === "ArrowDown" ? 1 : -1)));
    selected = ids[next];
    if (scroller) {
      const top = next * ROW;
      if (top < scroller.scrollTop) scroller.scrollTop = top;
      else if (top + ROW > scroller.scrollTop + viewHeight) scroller.scrollTop = top + ROW - viewHeight;
    }
  }

  // ------------------------------------------------------------ graph drawing

  const x = (col: number) => col * LANE + 12;
  function seg(from: number, to: number, y1: number, y2: number) {
    const x1 = x(from),
      x2 = x(to);
    if (x1 === x2) return `M${x1} ${y1} L${x2} ${y2}`;
    const ym = (y1 + y2) / 2;
    return `M${x1} ${y1} C${x1} ${ym} ${x2} ${ym} ${x2} ${y2}`;
  }

  // ------------------------------------------------------------ refs

  function labelsFor(row: GraphRow): RefGroup[] {
    return groupRefs(row.commit.refs, localNames, remoteNames);
  }

  /** The ref a label stands for when dragged or right-clicked: the local branch if there is one. */
  function refForLabel(g: RefGroup, sha: string): Ref | null {
    const name = g.local ?? g.remotes[0];
    if (!name || g.tag) return null;
    const remote = !g.local;
    const b = byName.get((remote ? "r:" : "l:") + name);
    return { name, remote, sha: b?.sha ?? sha, upstream: b?.upstream ?? null };
  }

  function labelTitle(g: RefGroup): string {
    if (g.tag) return t("repo.tagTip", { name: g.label });
    const names = [g.local, ...g.remotes].filter(Boolean).join("\n");
    return g.isHead ? names : `${names}\n${t("repo.dblclickTip")}`;
  }

  /** Double-click a branch (panel row or graph label): check it out. */
  async function checkoutRef(ref: Ref | null) {
    if (!ref || switching || (!ref.remote && ref.name === head)) return;
    switching = refKey(ref);
    try {
      await app.run(path, t("action.checkout", { name: ref.name }), "checkout", [ref.name, ref.remote ? "remote" : "local"]);
    } finally {
      switching = null;
    }
  }

  const refKey = (r: Ref) => (r.remote ? "r:" : "l:") + r.name;
  /** The branch being checked out right now (its row and label shimmer). */
  let switching = $state<string | null>(null);
  /** The branch that just became the current one, for as long as its entrance plays. */
  let arrived = $state<string | null>(null);

  // however the branch changed (here, a menu, a terminal), the new one makes an entrance
  let lastHead: { path: string; head: string | null } | null = null;
  $effect(() => {
    if (!status) return;
    const now = { path, head };
    const before = lastHead;
    lastHead = now;
    if (!before || before.path !== now.path) {
      arrived = null;
    } else if (before.head !== now.head) {
      arrived = now.head;
    }
  });
  $effect(() => {
    if (!arrived) return;
    const t = setTimeout(() => (arrived = null), 2500);
    return () => clearTimeout(t);
  });

  /** A double-click acts on the branch; it must not select its name as text. */
  function noTextSelect(e: MouseEvent) {
    if (e.detail > 1) e.preventDefault();
  }

  function labelsMenu(e: MouseEvent, labels: RefGroup[], sha: string) {
    e.stopPropagation();
    const items: MenuItem[] = [{ header: t("repo.refsHere") }];
    for (const g of labels) {
      const ref = refForLabel(g, sha);
      items.push({
        label: g.tag ? `🏷 ${g.label}` : [g.local, ...g.remotes].filter(Boolean).join("  ·  "),
        hint: g.isHead ? t("repo.checkedOut") : ref ? t("repo.checkoutHint") : "",
        disabled: !ref || g.isHead,
        run: () => checkoutRef(ref),
      });
    }
    menu = { x: e.clientX, y: e.clientY, items };
  }

  // ------------------------------------------------------------ branch tree

  let branchFilter = $state("");

  // GitKraken-style: hovering the refs cell of a row unfolds every label on that commit
  let expandedRow = $state<string | null>(null);

  interface TreeItem {
    key: string;
    prefix: string;
    folder?: string;
    branches?: Branch[];
    branch?: Branch;
  }

  /** One level of folders: "feature/a" and "feature/b" sit under "feature". */
  function tree(list: Branch[], base: string, strip: string): TreeItem[] {
    const items: TreeItem[] = [];
    const folders = new Map<string, Branch[]>();
    for (const b of list) {
      const short = b.name.slice(strip.length);
      const i = short.indexOf("/");
      if (i > 0) {
        const f = short.slice(0, i);
        if (!folders.has(f)) {
          folders.set(f, []);
          items.push({ key: `${base}:dir:${f}`, prefix: strip + f + "/", folder: f });
        }
        folders.get(f)!.push(b);
      } else {
        items.push({ key: `${base}:b:${b.name}`, prefix: strip, branch: b });
      }
    }
    for (const it of items) if (it.folder) it.branches = folders.get(it.folder);
    return items;
  }

  const sections = $derived.by(() => {
    const q = branchFilter.trim().toLowerCase();
    const match = (b: Branch) => !q || b.name.toLowerCase().includes(q);
    const local = branches.filter((b) => !b.remote && match(b));
    const lk = `br:${path}:local`;
    const out = [{ key: lk, local: true, title: t("repo.local"), count: local.length, items: tree(local, lk, "") }];
    for (const [remote, list] of remoteGroups) {
      const l = list.filter(match);
      const rk = `br:${path}:remote:${remote}`;
      out.push({ key: rk, local: false, title: remote, count: l.length, items: tree(l, rk, remote + "/") });
    }
    return out;
  });
  const branchKeys = $derived(sections.flatMap((s) => [s.key, ...s.items.filter((i) => i.folder).map((i) => i.key)]));

  function refOfBranch(b: Branch): Ref {
    return { name: b.name, remote: b.remote, sha: b.sha, upstream: b.upstream };
  }

  // ------------------------------------------------------------ drag & drop

  let drag = $state<{ ref: Ref; x: number; y: number; active: boolean; startX: number; startY: number } | null>(null);
  let hoverTarget = $state<string | null>(null);

  function startDrag(e: PointerEvent, ref: Ref | null) {
    if (!ref || e.button !== 0) return;
    drag = { ref, x: e.clientX, y: e.clientY, active: false, startX: e.clientX, startY: e.clientY };
  }

  function dropTargetAt(px: number, py: number): { branch?: Ref; sha?: string; key: string } | null {
    const el = document.elementFromPoint(px, py) as HTMLElement | null;
    const chip = el?.closest<HTMLElement>("[data-ref]");
    if (chip) {
      const ref = JSON.parse(chip.dataset.ref!) as Ref;
      return { branch: ref, key: (ref.remote ? "r:" : "l:") + ref.name };
    }
    const row = el?.closest<HTMLElement>("[data-sha]");
    if (row) return { sha: row.dataset.sha!, key: "c:" + row.dataset.sha };
    return null;
  }

  function onPointerMove(e: PointerEvent) {
    if (!drag) return;
    drag.x = e.clientX;
    drag.y = e.clientY;
    if (!drag.active && Math.hypot(e.clientX - drag.startX, e.clientY - drag.startY) > 5) drag.active = true;
    if (drag.active) hoverTarget = dropTargetAt(e.clientX, e.clientY)?.key ?? null;
  }

  function onPointerUp(e: PointerEvent) {
    const d = drag;
    drag = null;
    hoverTarget = null;
    if (!d?.active) return;
    const at = dropTargetAt(e.clientX, e.clientY);
    if (!at) return;
    const specs = at.branch ? dropOnBranch(d.ref, at.branch, { head, noun: nounOf(siteOf(path)) }) : dropOnCommit(d.ref, at.sha!, { head });
    if (specs.length) menu = { x: e.clientX, y: e.clientY, items: specs.map(toMenuItem) };
  }

  // ------------------------------------------------------------ running actions

  function toMenuItem(s: ActionSpec): MenuItem {
    if (s.separator) return { separator: true };
    if (s.header) return { header: s.header };
    return {
      label: s.label,
      danger: s.danger,
      disabled: !!s.blockedBy,
      hint: s.blockedBy ?? s.hint,
      children: s.children?.map(toMenuItem),
      run: () => runSpec(s),
    };
  }

  async function runSpec(s: ActionSpec) {
    if (s.confirm && !(await ask(s.confirm, { kind: "warning", okLabel: s.confirmButton }))) return;
    const op = s.op!;
    if (op.kind === "checkout") {
      await app.run(path, t("action.checkout", { name: op.name }), "checkout", [op.name, "local"]);
    } else if (op.kind === "pr") {
      openNewPull(op.base, op.head);
    } else {
      await app.run(path, s.label ?? op.action, op.action, op.args);
    }
  }

  async function copyBranchName(name: string) {
    try {
      await navigator.clipboard.writeText(name);
      app.toast("success", t("common.copied", { what: name }));
    } catch (e) {
      app.toast("error", t("repo.cantCopy", { name, error: errorText(e) }));
    }
  }

  /** Keys on a focused branch row (click it first). */
  function onBranchKey(e: KeyboardEvent, b: Branch) {
    if (e.key === "Enter") scrollToSha(b.sha);
    else if (e.key.toLowerCase() === "c" && (e.metaKey || e.ctrlKey) && !e.shiftKey && !e.altKey) {
      e.preventDefault();
      copyBranchName(b.name);
    }
  }

  function branchMenu(e: MouseEvent, ref: Ref) {
    e.preventDefault();
    const items: MenuItem[] = [];
    const isHead = !ref.remote && ref.name === head;
    if (!isHead) {
      items.push({
        label: ref.remote ? t("repo.checkoutTracking", { name: ref.name }) : t("action.checkout", { name: ref.name }),
        hint: t("repo.orDblclick"),
        run: () => checkoutRef(ref),
      });
    }
    if (isHead) {
      items.push(
        { label: t("action.pull"), run: () => app.pull(path) },
        { label: t("action.push"), run: () => app.push(path) },
      );
      if (status?.branch.behind) items.push({ label: t("repo.forcePushMenu"), danger: true, run: () => app.openDiverged(path, "push") });
    }
    items.push({
      label: t("repo.branchFrom", { name: ref.name }),
      run: () => newBranch(ref.name),
    });
    const remote = ref.remote ? ref.name : ref.upstream;
    if (remote) {
      items.push({
        label: t("repo.pullFrom", { noun: nounOf(siteOf(path)), name: ref.name }),
        run: () => openNewPull(defaultBase(), remote),
      });
    }
    items.push({ separator: true }, { label: t("repo.copyBranch"), hint: shortcut("C"), run: () => copyBranchName(ref.name) });
    if (!ref.remote && !isHead) {
      items.push({
        label: t("action.delete", { name: ref.name }),
        danger: true,
        run: async () => {
          if (!(await ask(t("repo.askDelete", { name: ref.name }), { kind: "warning" }))) return;
          const ok = await app.run(path, t("action.delete", { name: ref.name }), "deleteBranch", [ref.name, "safe"]);
          if (!ok && (await ask(t("repo.askForceDelete", { name: ref.name }), { kind: "warning" }))) {
            await app.run(path, t("action.forceDelete", { name: ref.name }), "deleteBranch", [ref.name, "force"]);
          }
        },
      });
    }
    menu = { x: e.clientX, y: e.clientY, items };
  }

  function commitMenu(e: MouseEvent, row: GraphRow) {
    e.preventDefault();
    const c = row.commit;
    const sha = c.sha;
    const short = sha.slice(0, 7);
    const noHead = head ? undefined : t("repo.noBranch");
    const r: Ref | null = head ? { name: head, remote: false, sha: status?.branch.oid ?? "", upstream: status?.branch.upstream ?? null } : null;
    const resets = r ? dropOnCommit(r, sha, { head }).filter((s) => !s.header && !s.separator).map(toMenuItem) : [];
    const items: MenuItem[] = [
      { label: t("repo.checkoutCommit"), hint: t("common.detached"), run: () => app.run(path, t("action.checkout", { name: short }), "checkoutCommit", [sha]) },
      { separator: true },
      { label: t("repo.treeFromCommit"), run: () => (newWorktree = sha) },
      { separator: true },
      { label: t("repo.branchHere"), run: () => newBranch(sha) },
      {
        label: t("repo.cherryPickMenu"),
        hint: noHead ?? (head ? t("repo.onto", { name: head }) : ""),
        disabled: !head || sha === status?.branch.oid,
        run: () => app.run(path, t("action.cherryPick", { name: short }), "cherryPick", [sha]),
      },
      {
        label: head ? t("repo.rebaseOnto", { name: head }) : t("repo.rebaseOntoNoHead"),
        hint: noHead,
        disabled: !head || sha === status?.branch.oid,
        run: async () => {
          const ok = await ask(t("repo.askRebase", { name: head!, sha: short }), { kind: "warning" });
          if (ok) app.run(path, t("action.rebase", { name: head! }), "rebase", [head!, sha]);
        },
      },
      { label: head ? t("repo.resetTo", { name: head }) : t("repo.resetToNoHead"), hint: noHead, disabled: !head, children: resets },
      { label: t("repo.revertMenu"), run: () => revertCommit(sha, c.subject) },
      {
        label: t("repo.editMessage"),
        run: () => {
          selected = sha;
          // after the detail pane has switched to this commit
          setTimeout(() => (editingMessage = true), 0);
        },
      },
      { separator: true },
      { label: t("repo.copySha"), run: () => copySha(sha) },
      { label: t("repo.copyMessage"), run: () => navigator.clipboard.writeText(c.subject) },
      { label: t("repo.copyLink"), run: () => copyLink(sha) },
      { label: t("repo.savePatchMenu"), run: () => savePatch(sha, c.subject) },
      { separator: true },
      { label: t("repo.tagHere"), run: () => newTag(sha, false) },
      { label: t("repo.annotatedTagHere"), run: () => newTag(sha, true) },
    ];
    menu = { x: e.clientX, y: e.clientY, items };
  }

  async function copyLink(sha: string) {
    try {
      const url = await api.commitUrl(path, sha);
      await navigator.clipboard.writeText(url);
      app.toast("success", t("repo.copiedLink"));
    } catch (err) {
      app.toast("error", errorText(err));
    }
  }

  async function savePatch(sha: string, subject: string) {
    const name = `${sha.slice(0, 7)}-${subject.toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "").slice(0, 50) || "commit"}.patch`;
    const dest = await save({ title: t("repo.savePatch"), defaultPath: name, filters: [{ name: t("repo.patch"), extensions: ["patch"] }] });
    if (!dest) return;
    try {
      await api.savePatch(path, sha, dest);
      app.toast("success", t("repo.saved", { file: dest.split(/[\\/]/).pop() ?? dest }));
    } catch (err) {
      app.toast("error", errorText(err));
    }
  }

  function newTag(sha: string, annotated: boolean) {
    const short = sha.slice(0, 7);
    input = {
      title: t(annotated ? "repo.newAnnotatedTag" : "repo.newTag", { sha: short }),
      placeholder: "v1.2.0",
      confirm: annotated ? t("repo.next") : t("repo.createTag"),
      submit: (name) => {
        if (!annotated) {
          input = null;
          app.run(path, t("action.tag", { name }), "createTag", [name, sha]);
          return;
        }
        input = {
          title: t("repo.tagMessage", { name }),
          placeholder: t("repo.tagMessagePlaceholder"),
          confirm: t("repo.createTag"),
          submit: (msg) => {
            input = null;
            app.run(path, t("action.tag", { name }), "createTag", [name, sha, msg]);
          },
        };
      },
    };
  }

  async function copySha(sha: string) {
    await navigator.clipboard.writeText(sha);
    app.toast("success", t("common.copied", { what: sha.slice(0, 10) }));
  }

  function newBranch(at: string, name = "") {
    input = {
      title: t("repo.newBranchFrom", { name: at.length === 40 ? at.slice(0, 7) : at }),
      placeholder: "feature/my-branch",
      value: name,
      confirm: t("repo.createCheckout"),
      submit: (name) => {
        input = null;
        app.run(path, t("action.create", { name }), "createBranch", [name, at, "checkout"]);
      },
    };
  }

  const wipFiles = $derived(status?.files ?? []);

  // the list the open diff belongs to, for ‹ › stepping
  // in the order the lists show them
  const fileList = $derived.by<{ path: string; orig: string | null; untracked?: boolean; status: string }[]>(() => {
    const list =
      selected === "WIP"
        ? wipFiles.map((f) => ({ path: f.path, orig: f.orig, untracked: f.untracked, status: wipLetter(f) }))
        : (detail?.files ?? []).map((f) => ({ path: f.path, orig: f.orig, status: f.status }));
    return fileRows(list, ui.fileView, ui.fileSort, new Set()).flatMap((r) => (r.kind === "file" ? [r.file] : []));
  });
  const fileIndex = $derived(selectedFile ? fileList.findIndex((f) => f.path === selectedFile!.path) : -1);
  const currentStatus = $derived(fileList[fileIndex]?.status ?? "");

  $effect(() => {
    app.diffOpen = !!selectedFile;
  });
  $effect(() => () => (app.diffOpen = false));

  function stepFile(delta: number) {
    const next = fileList[fileIndex + delta];
    if (next) showFile(next);
  }

  function closeDiff() {
    selectedFile = null;
    diff = null;
  }

  // ------------------------------------------------------------ one file: its diff, history or blame

  type FileTab = "diff" | "history" | "blame";
  let fileTab = $state<FileTab>("diff");
  $effect(() => {
    if (!selectedFile) fileTab = "diff";
  });
  /** Where the open file's past is read: the commit shown, or the last one for uncommitted changes. */
  const filePast = $derived.by(() => {
    const f = selectedFile;
    if (!f || !selected) return null;
    if (selected !== "WIP") return { rev: selected, file: f.path, gone: currentStatus === "D" };
    const now = wipFiles.find((w) => w.path === f.path);
    // a new file has no past yet
    if (f.untracked || (now?.index === "A" && !f.orig)) return null;
    return { rev: status?.branch.oid ?? "HEAD", file: f.orig ?? f.path, gone: false };
  });
  // as plain text, so that a status read again with nothing new doesn't load the page again
  const pastRev = $derived(filePast?.rev ?? "");
  const pastFile = $derived(filePast?.file ?? "");
  const tabShown = $derived<FileTab>(!filePast || (fileTab === "blame" && filePast.gone) ? "diff" : fileTab);

  async function showCommit(sha: string) {
    closeDiff();
    if (shownRows.some((r) => r.commit.sha === sha)) await scrollToSha(sha);
    else selected = sha; // older than what the graph has loaded, or left out by the search: the details alone
  }

  function onWindowKey(e: KeyboardEvent) {
    if (menu || input) return;
    if (pullOpen && !selectedFile) {
      const typing = /^(INPUT|TEXTAREA|SELECT)$/.test((e.target as HTMLElement).tagName);
      if (e.key === "Escape" && !typing && !document.querySelector(".overlay, dialog[open]")) pullShown = null;
      return;
    }
    if (!selectedFile) return;
    if (e.key === "Escape") closeDiff();
    else if (tabShown === "history") return; // the arrows go through its commits
    else if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      stepFile(e.key === "ArrowDown" ? 1 : -1);
    }
  }
  function wipLetter(f: { index: string; worktree: string; untracked: boolean; conflicted: boolean }) {
    if (f.conflicted) return "U";
    if (f.untracked) return "+";
    return f.worktree !== "." ? f.worktree : f.index;
  }
  function fileName(p: string) {
    return p.split("/").pop();
  }
  function fileDir(p: string) {
    const i = p.lastIndexOf("/");
    return i > 0 ? p.slice(0, i) : "";
  }
</script>

{#snippet labelChip(g: RefGroup, sha: string, color: number)}
  {@const ref = refForLabel(g, sha)}
  <span
    class="chip"
    class:head={g.isHead}
    class:tag={g.tag}
    class:remote-only={!g.local && !g.tag && !g.detached}
    class:drop={ref && hoverTarget === refKey(ref)}
    class:switching={ref && switching === refKey(ref)}
    class:arrived={g.isHead && !!arrived && g.local === arrived}
    style="--c:{COLORS[color % COLORS.length]}"
    data-ref={ref ? JSON.stringify(ref) : undefined}
    role="button"
    tabindex="-1"
    onpointerdown={(e) => startDrag(e, ref)}
    onmousedown={noTextSelect}
    ondblclick={(e) => {
      e.stopPropagation();
      checkoutRef(ref);
    }}
    oncontextmenu={(e) => {
      if (ref) {
        e.stopPropagation();
        branchMenu(e, ref);
      }
    }}
    aria-label={labelTitle(g)}
  >
    {#if g.isHead && !g.detached}<span class="check">✓</span>{/if}
    <span class="clabel">{g.label}</span>
    {#if g.tag}<Icon name="tag" size={13} />{/if}
    {#if g.local}<Icon name="laptop" size={13} />{/if}
    {#if g.remotes.length}<Icon name="cloud" size={13} />{/if}
  </span>
{/snippet}

{#snippet branchRow(b: Branch, prefix: string, nested: boolean)}
  {@const ref = refOfBranch(b)}
  {@const current = isCurrent(b)}
  <div
    class="branch"
    class:nested
    class:head={current}
    class:drop={hoverTarget === refKey(ref)}
    class:switching={switching === refKey(ref)}
    class:arrived={current && arrived === b.name}
    aria-current={current ? "true" : undefined}
    data-ref={JSON.stringify(ref)}
    role="button"
    tabindex="0"
    onpointerdown={(e) => startDrag(e, ref)}
    onmousedown={noTextSelect}
    onclick={() => scrollToSha(b.sha)}
    ondblclick={() => checkoutRef(ref)}
    oncontextmenu={(e) => branchMenu(e, ref)}
    onkeydown={(e) => onBranchKey(e, b)}
    title={`${b.name}\n${t("repo.branchTip")}`}
  >
    {#if current}<span class="here" aria-hidden="true"></span>{/if}
    <span class="bname">{b.name.slice(prefix.length)}</span>
    {#if current}<span class="here-tag">{t("repo.current")}</span>{/if}
    {#if b.track}<span class="track">{b.track.replace(/[[\]]/g, "").replace("ahead ", "↑").replace("behind ", "↓").replace("gone", t("repo.gone"))}</span>{/if}
  </div>
{/snippet}

<svelte:window onpointermove={onPointerMove} onpointerup={onPointerUp} onkeydown={onWindowKey} />

<section class="repo" class:dragging={drag?.active}>
  <!-- toolbar -->
  <header class="toolbar" class:compact={toolbarCompact} bind:clientWidth={toolbarW}>
    <div class="title">
      <div class="repo-name">{status?.name ?? path.split("/").pop()}</div>
      <div class="repo-path" title={path}>{path}</div>
    </div>
    {#if identity?.pushHost && !identity.pushAccount && app.connectionsOf(app.profileOf(path)?.id).filter((c) => c.host === identity!.pushHost).length > 1}
      <button
        class="pick-account"
        onclick={() => app.openSettings("profiles", app.profileOf(path)?.id)}
        title={t("repo.chooseAccountTip")}
      >
        ⚠ {t("repo.chooseAccount", { host: identity.pushHost })}
      </button>
    {/if}
    {#if identity}
      <button
        class="identity"
        onclick={() => {
          const prof = app.profileOf(path);
          app.openSettings("profiles", prof?.id, prof ? undefined : (app.statuses[path]?.profile ?? undefined));
        }}
        title={`${t("repo.identityTip", { name: identity.name ?? "?", email: identity.email ?? "?", file: identity.source ?? "?" })}${identity.pushAccount ? `\n${t("repo.identityPush", { host: identity.pushHost ?? "?", user: identity.pushAccount })}` : ""}\n\n${t("repo.identityWhy")}`}
      >
        <span class="avatar">{(identity.name ?? "?").slice(0, 1).toUpperCase()}</span>
        <div class="id-text">
          <div class="id-name">{identity.name ?? t("repo.noUserName")}{#if identity.pushAccount}<span class="muted">{" · "}@{identity.pushAccount}</span>{/if}</div>
          <div class="id-src">{identity.source ?? ""}</div>
        </div>
      </button>
    {/if}
    <div class="actions" bind:clientWidth={actionsW}>
      <button onclick={() => app.run(path, t("action.fetch"), "fetch")} disabled={!!busy} title={t("action.fetch")}><Icon name="fetch" /> <span class="lbl">{t("action.fetch")}</span></button>
      <button onclick={() => app.pull(path)} disabled={!!busy || !head} title={t("action.pull")}>
        <Icon name="pull" /> <span class="lbl">{t("action.pull")}</span>{#if status?.branch.behind}<span class="badge info">{status.branch.behind}</span>{/if}
      </button>
      <button onclick={() => app.push(path)} disabled={!!busy || !head} title={t("action.push")}>
        <Icon name="push" /> <span class="lbl">{t("action.push")}</span>{#if status?.branch.ahead}<span class="badge good">{status.branch.ahead}</span>{/if}
      </button>
      <button onclick={() => newBranch(head ?? "HEAD")} disabled={!!busy} title={t("repo.newBranch")}><Icon name="branch" /> <span class="lbl">{t("repo.branchButton")}</span></button>
      <button onclick={stashNow} disabled={!!busy || !wipCount} title={t("repo.stashTip")}
        ><Icon name="stash" /> <span class="lbl">{t("action.stash")}</span></button
      >
      <button onclick={popNow} disabled={!!busy || !stashCount} title={t("repo.popTip")}
        ><Icon name="pop" /> <span class="lbl">{t("repo.pop")}</span></button
      >
      <button onclick={openFind} class:on={findOpen} title={t("repo.searchTip", { key: shortcut("F") })}
        ><Icon name="search" /> <span class="lbl">{t("repo.search")}</span></button
      >
      <span class="divider"></span>
      <button onclick={() => api.openIn("vscode", path)} title={t("common.openVscode")}><Icon name="code" /> <span class="lbl">VS Code</span></button>
      <button onclick={() => api.openIn("terminal", path)} title={t("common.openTerminal")}><Icon name="terminal" /> <span class="lbl">{t("repo.terminal")}</span></button>
      <button onclick={() => api.openIn("finder", path)} title={t("common.showIn", { app: fileManagerName() })}><Icon name="open" /> <span class="lbl">{fileManagerName()}</span></button>
    </div>
    {#if busy}<div class="busy">{busy}…</div>{/if}
  </header>

  {#if status?.operation}
    <div class="banner">
      <strong>{t("repo.inProgress", { what: operationName(status.operation) })}</strong>
      {status.conflicted ? t("repo.conflicts", { n: status.conflicted }) : t("repo.noConflictsLeft")}
      <span class="spacer"></span>
      <button
        disabled={!!busy || !!status.conflicted}
        title={status.conflicted ? t("repo.resolveFirst") : undefined}
        onclick={() => app.run(path, t("action.continue", { what: operationName(status!.operation!) }), "continue", [status!.operation!])}>{t("repo.continue")}</button>
      <button class="danger" disabled={!!busy} onclick={() => app.run(path, t("action.abort", { what: operationName(status!.operation!) }), "abort", [status!.operation!])}>{t("repo.abort")}</button>
    </div>
  {/if}

  <div class="body">
    <!-- branches -->
    {#if !selectedFile}
      <nav class="branches" style="width:{branchesW}px; flex-shrink:{shrink("branchesW")}">
        <div class="b-tools">
          <input class="b-filter" placeholder={t("repo.filterBranches")} bind:value={branchFilter} />
          {#if branchFilter.trim()}
            <button
              class="link to-history"
              title={t("repo.searchHistoryTip")}
              onclick={() => {
                find.text = branchFilter.trim();
                openFind();
              }}><Icon name="search" size={12} /> {t("repo.searchHistoryFor", { text: branchFilter.trim() })}</button
            >
          {/if}
          <div class="b-fold">
            <button class="mini" title={t("repo.expandTip")} onclick={() => ui.setAll(branchKeys, false)}
              ><Icon name="expand" /> <span class="lbl">{t("common.expand")}</span></button
            >
            <button class="mini" title={t("repo.collapseTip")} onclick={() => ui.setAll(branchKeys, true)}
              ><Icon name="collapse" /> <span class="lbl">{t("common.collapse")}</span></button
            >
          </div>
        </div>
        <div class="b-list">
          {#each sections as sec (sec.key)}
            {@const closed = ui.isCollapsed(sec.key) && !branchFilter}
            <button class="section" class:open={!closed} onclick={() => ui.toggle(sec.key)}>
              <span class="caret" class:open={!closed}><Icon name="chevron" size={13} /></span>
              {#if sec.local}<Icon name="laptop" />{:else}<Icon name="cloud" />{/if}
              <span class="sname">{sec.title}</span>
              <span class="count">{sec.count}</span>
            </button>
            {#if !closed}
              <div class="sec-body">
              {#each sec.items as item (item.key)}
                {#if item.folder}
                  {@const fclosed = ui.isCollapsed(item.key) && !branchFilter}
                  <button class="folder" onclick={() => ui.toggle(item.key)}>
                    <span class="caret" class:open={!fclosed}><Icon name="chevron" size={13} /></span>
                    <Icon name="folder" />
                    <span class="sname">{item.folder}</span>
                    <span class="count">{item.branches?.length}</span>
                  </button>
                  {#if !fclosed}
                    <div class="sub-body">
                      {#each item.branches ?? [] as b (b.name)}
                        {@render branchRow(b, item.prefix, true)}
                      {/each}
                    </div>
                  {/if}
                {:else if item.branch}
                  {@render branchRow(item.branch, item.prefix, false)}
                {/if}
              {/each}
              </div>
            {/if}
          {/each}
          <PullsSection
            {path}
            selected={pullShown}
            filter={branchFilter}
            reload={pullReload}
            onselect={(p) => {
              releaseShown = null;
              jiraShown = null;
              pullShown = p.number;
            }}
            oncreate={() => openNewPull(defaultBase(), head ?? defaultBase())}
          />
          <AgentsSection {path} filter={branchFilter} onmenu={(e, items) => (menu = { x: e.clientX, y: e.clientY, items })} />
          <StashWorktreeSections
            {path}
            filter={branchFilter}
            onmenu={(e, items) => (menu = { x: e.clientX, y: e.clientY, items })}
            onnewworktree={() => (newWorktree = head ?? defaultBase())}
            selected={stashShown?.sha ?? null}
            onselect={showStash}
          />
          <TagsSection
            {path}
            filter={branchFilter}
            reload={app.version}
            selectedRelease={releaseShown?.tag ?? null}
            onjump={jumpToTag}
            onrelease={(r) => {
              pullShown = null;
              jiraShown = null;
              releaseShown = r;
            }}
          />
          {#if app.settings?.experimental}
            <JiraSection
              {path}
              branch={head}
              selected={jiraShown}
              filter={branchFilter}
              reload={app.version}
              onselect={(k) => {
                pullShown = null;
                releaseShown = null;
                jiraShown = k;
              }}
            />
          {/if}
        </div>
      </nav>
      <Splitter value={branchesW} min={140} max={520} onchange={(v) => (ui.layout.branchesW = v)} />
    {/if}

    <!-- diff of the selected file takes the centre; the graph stays mounted underneath -->
    {#if selectedFile}
      <div class="center-diff">
        <div class="diff-head">
          <span class="st st-{currentStatus === "+" ? "A" : currentStatus}">{currentStatus}</span>
          <span class="diff-path" title={selectedFile.path}>{selectedFile.path}</span>
          <span class="muted small">{fileIndex + 1} / {fileList.length}</span>
          <span class="spacer"></span>
          <div class="file-tabs" role="group" aria-label={t("file.view")}>
            <button class:on={tabShown === "diff"} aria-pressed={tabShown === "diff"} onclick={() => (fileTab = "diff")}>{t("file.diff")}</button>
            <button
              class:on={tabShown === "history"}
              aria-pressed={tabShown === "history"}
              disabled={!filePast}
              title={filePast ? t("file.historyTip") : t("file.noPast")}
              onclick={() => (fileTab = "history")}>{t("file.history")}</button
            >
            <button
              class:on={tabShown === "blame"}
              aria-pressed={tabShown === "blame"}
              disabled={!filePast || filePast.gone}
              title={!filePast ? t("file.noPast") : filePast.gone ? t("file.gone") : t("file.blameTip")}
              onclick={() => (fileTab = "blame")}>{t("file.blame")}</button
            >
          </div>
          <button onclick={() => stepFile(-1)} disabled={fileIndex <= 0} title={t("repo.previousFile")}>‹</button>
          <button onclick={() => stepFile(1)} disabled={fileIndex >= fileList.length - 1} title={t("repo.nextFile")}>›</button>
          <button onclick={() => api.openIn("vscode", path + "/" + selectedFile!.path)} title={t("repo.openFileVscode")}>VS Code</button>
          <button onclick={closeDiff} title={t("repo.backToGraph")}>✕</button>
        </div>
        <div class="diff-body">
          {#if filePast && tabShown === "history"}
            <FileHistory {path} rev={pastRev} file={pastFile} {pictureOf} onjump={showCommit} />
          {:else if filePast && tabShown === "blame"}
            <BlameView {path} rev={pastRev} file={pastFile} note={selected === "WIP" ? t("file.blameHead") : undefined} onjump={showCommit} />
          {:else}
            <DiffView {diff} loading={diffLoading} />
          {/if}
        </div>
      </div>
    {/if}

    <!-- a pull request is for reading: it takes the graph's place and the details' -->
    {#if pullOpen}
      <div class="center-diff">
        <PullDetail {path} number={pullShown!} onchanged={() => pullReload++} onclose={() => (pullShown = null)} />
      </div>
    {/if}

    <!-- graph -->
    <div class="graph-wrap" class:hidden={!!selectedFile || pullOpen} bind:clientWidth={wrapW}>
      {#if findOpen}
        <div class="findbar">
          <span class="f-icon"><Icon name="search" size={13} /></span>
          <input
            class="f-text"
            bind:this={findInput}
            bind:value={find.text}
            onkeydown={findKey}
            placeholder={t("repo.findPlaceholder")}
            aria-label={t("repo.searchHistory")}
          />
          <select bind:value={find.author} aria-label={t("repo.author")} class="f-author">
            <option value="">{t("repo.allAuthors")}</option>
            {#each authors as a (a.email)}<option value={a.email}>{a.name} ({a.count})</option>{/each}
          </select>
          <label class="f-date">{t("repo.since")} <input type="date" bind:value={find.since} max={find.until || undefined} /></label>
          <label class="f-date">{t("repo.until")} <input type="date" bind:value={find.until} min={find.since || undefined} /></label>
          <label class="f-only"><input type="checkbox" bind:checked={onlyMatches} /> {t("repo.onlyMatches")}</label>
          <span class="f-count">{filtering ? (matches.length ? `${matchPos >= 0 ? matchPos + 1 : "–"} / ${matches.length}` : t("repo.noMatches")) : ""}</span>
          <button class="mini" onclick={() => stepMatch(-1)} disabled={!matches.length} title={t("repo.previousMatch")}>‹</button>
          <button class="mini" onclick={() => stepMatch(1)} disabled={!matches.length} title={t("repo.nextMatch")}>›</button>
          <button class="mini" onclick={closeFind} title={t("repo.closeSearch")}>✕</button>
        </div>
        {#if filtering && graph?.truncated}
          <div class="f-note">{t("repo.searchLimit", { n: graph.rows.length })}</div>
        {/if}
      {/if}
      <div class="graph-head" bind:this={headEl}>
        <div class="gh-inner" style="min-width:{cols.min}px">
        <span class="c-refs" style="width:{cols.refs}px">{t("repo.colRefs")}</span>
        <Splitter value={cols.refs} min={80} max={520} onchange={(v) => (ui.layout.refsW = v)} />
        <span class="c-graph" style="width:{cols.graph}px">{t("repo.colGraph")}</span>
        <Splitter value={cols.graph} min={48} max={700} onchange={(v) => (ui.layout.graphW = v)} />
        <span class="c-msg">{t("repo.colMessage")}</span>
        <span class="c-author">{t("repo.author")}</span>
        <span class="c-date">{t("repo.colDate")}</span>
      </div>
      </div>
      {#if loadError}
        <div class="note error">{errorText(loadError)}</div>
      {:else if loading && !graph}
        <div class="note late">{t("repo.loadingHistory")}</div>
      {/if}
      <div
        class="graph"
        bind:this={scroller}
        bind:clientHeight={viewHeight}
        onscroll={(e) => {
          const el = e.currentTarget as HTMLDivElement;
          scrollTop = el.scrollTop;
          hoverEnd();
          if (headEl) headEl.scrollLeft = el.scrollLeft;
        }}
        onkeydown={onKey}
        tabindex="0"
        role="listbox"
      >
        <div style="height:{totalRows * ROW}px; position:relative; min-width:{cols.min}px">
          {#each Array.from({ length: Math.max(0, last - first) }, (_, k) => first + k) as i (i)}
            {@const row = rowAt(i)}
            {#if row === "WIP"}
              <div
                class="row wip"
                class:sel={selected === "WIP"}
                style="top:{i * ROW}px"
                role="option"
                aria-selected={selected === "WIP"}
                tabindex="-1"
                onclick={() => (selected = "WIP")}
                onkeydown={() => {}}
              >
                <span class="c-refs" style="width:{cols.refs}px"></span>
                <span class="c-graph" style="width:{cols.graph}px">
                  <svg width={graphWidth} height={ROW}>
                    {#if graph?.rows.length}
                      <path d={seg(graph.rows[0].col, graph.rows[0].col, ROW / 2, ROW)} class="dash" />
                    {/if}
                    <circle cx={x(graph?.rows[0]?.col ?? 0)} cy={ROW / 2} r="6" class="wip-dot" />
                  </svg>
                </span>
                <span class="c-msg"><em>// WIP</em> &nbsp;<span class="muted">{t("repo.wipFiles", { n: wipCount })}</span></span>
                <span class="c-author"></span>
                <span class="c-date"></span>
              </div>
            {:else if row}
              {@const c = row.commit}
              {@const labels = labelsFor(row)}
              <div
                class="row"
                class:sel={selected === c.sha}
                class:dim={filtering && !flat && !matchSet.has(c.sha)}
                class:drop={hoverTarget === "c:" + c.sha}
                style="top:{i * ROW}px"
                data-sha={c.sha}
                role="option"
                aria-selected={selected === c.sha}
                tabindex="-1"
                onclick={() => (selected = c.sha)}
                onpointerenter={(e) => hoverStart(e, row)}
                onpointerleave={() => hover.leave()}
                onpointerdown={hoverEnd}
                oncontextmenu={(e) => (hoverEnd(), commitMenu(e, row))}
                onkeydown={() => {}}
              >
                <span
                  class="c-refs"
                  class:unfolded={expandedRow === c.sha}
                  style="width:{cols.refs}px"
                  role="presentation"
                  onpointerenter={() => labels.length > 1 && !drag?.active && (expandedRow = c.sha)}
                >
                  {#if labels.length}
                    {@render labelChip(labels[0], c.sha, row.color)}
                    {#if labels.length > 1}
                      <button
                        class="more"
                        style="--c:{COLORS[row.color % COLORS.length]}"
                        title={labels.slice(1).map(labelTitle).join("\n")}
                        onclick={(e) => labelsMenu(e, labels, c.sha)}>+{labels.length - 1}</button
                      >
                    {/if}
                  {/if}
                </span>
                {#if expandedRow === c.sha}
                  <div
                    class="ref-stack"
                    style="min-width:{cols.refs}px"
                    role="presentation"
                    onpointerleave={() => (expandedRow = null)}
                  >
                    {#each labels as g (g.label + (g.tag ? ":tag" : ""))}
                      <div class="stack-item">{@render labelChip(g, c.sha, row.color)}</div>
                    {/each}
                  </div>
                {/if}
                <span class="c-graph" style="width:{cols.graph}px">
                  <svg width={graphWidth} height={ROW}>
                    {#if !flat}
                    {#each row.up as s, k (k)}
                      <path d={seg(s.from, s.to, 0, ROW / 2)} stroke={COLORS[s.color % COLORS.length]} />
                    {/each}
                    {#each row.down as s, k (k)}
                      <path d={seg(s.from, s.to, ROW / 2, ROW)} stroke={COLORS[s.color % COLORS.length]} />
                    {/each}
                    {/if}
                    {#if c.parents.length > 1}
                      <circle cx={x(flat ? 0 : row.col)} cy={ROW / 2} r="4.5" fill={COLORS[row.color % COLORS.length]} />
                    {/if}
                  </svg>
                  {#if c.parents.length <= 1}
                    <span class="face" style="left:{x(flat ? 0 : row.col) - FACE / 2}px; top:{(ROW - FACE) / 2}px">
                      <Avatar
                        name={c.author}
                        email={c.email}
                        picture={pictureOf(c.email)}
                        size={FACE}
                        ring={COLORS[row.color % COLORS.length]}
                        tip={false}
                      />
                    </span>
                  {/if}
                </span>
                <!-- no title tooltips: the hover card shows the full message, author and date -->
                <span class="c-msg">{c.subject}</span>
                <span class="c-author">{c.author}</span>
                <span class="c-date">{relativeTime(c.time)}</span>
              </div>
            {/if}
          {/each}
        </div>
        {#if graph?.truncated}
          <div class="note">{t("repo.showingLatest", { n: graph.rows.length })}</div>
        {/if}
      </div>
    </div>

    <!-- detail -->
    {#if !pullOpen}
    <Splitter value={detailW} min={280} max={960} invert onchange={(v) => (ui.layout.detailW = v)} />
    <aside class="detail" style="width:{detailW}px; flex-shrink:{shrink("detailW")}">
      {#if selected !== "WIP" && wipCount > 0}
        <div class="wip-bar">
          <span>{t("repo.wipBar", { n: wipCount })}</span>
          <button onclick={() => (selected = "WIP")}>{t("repo.viewChanges")}</button>
        </div>
      {/if}
      {#if releaseShown}
        {@const rel = releaseShown}
        {@const tag = tagOf(rel.tag)}
        <ReleaseDetail
          release={rel}
          onjump={tag ? () => jumpToTag(tag) : undefined}
          onclose={() => (releaseShown = null)}
        />
      {:else if jiraShown}
        <JiraDetail
          {path}
          issueKey={jiraShown}
          onbranch={(name) => newBranch(head ?? "HEAD", name)}
          onclose={() => (jiraShown = null)}
        />
      {:else if selected === "WIP"}
        <CommitPanel
          {path}
          files={wipFiles}
          branch={head}
          selectedPath={selectedFile?.path ?? null}
          onshow={(f) => showFile({ path: f.path, orig: f.orig, untracked: f.untracked })}
        />
      {:else if detail}
        <div class="d-head">
          {#if stashShown}
            {@const st = stashShown}
            <div class="stash-head">
              <span class="stash-tag"><Icon name="stash" size={13} /> {t("action.stash")}</span>
              <code class="muted small">{st.name}</code>
              <span class="muted small">{relativeTime(st.time)}</span>
            </div>
            <div class="stash-msg">{st.message}</div>
            <div class="stash-actions">
              <button class="primary" disabled={!!busy} onclick={async () => (await stashAction(path, st, "pop")) && (selected = wipCount ? "WIP" : null)}
                >{t("repo.pop")}</button
              >
              <button disabled={!!busy} onclick={() => stashAction(path, st, "apply")} title={t("repo.applyTip")}>{t("repo.apply")}</button>
              <span class="spacer"></span>
              <button class="danger" disabled={!!busy} onclick={async () => (await stashAction(path, st, "drop")) && (selected = null)}>{t("repo.deleteStash")}</button>
            </div>
            <div class="muted small">{t("repo.popHelp")}</div>
          {:else}
          <CommitMessage
            {path}
            sha={detail.sha}
            message={detail.message}
            bind:editing={editingMessage}
            ondone={async () => {
              await app.refreshOne(path);
              app.version++;
            }}
          />
          {/if}
          <div class="who">
            <Avatar name={detail.author} email={detail.email} picture={pictureOf(detail.email)} size={36} />
            <div>
              <div><strong>{detail.author}</strong> <span class="muted small">{detail.email}</span></div>
              <div class="muted small">{t("repo.authored", { date: formatDate(detail.time) })}</div>
            </div>
          </div>
          <div class="small">
            <button class="sha" onclick={() => copySha(detail!.sha)} title={t("repo.copyFullSha", { sha: detail.sha })}>
              <code>{detail.sha.slice(0, 10)}</code><Icon name="copy" size={13} />
            </button>
            {#each detail.parents as p (p)}
              <span class="muted"> ← </span><button class="link" onclick={() => scrollToSha(p)}>{p.slice(0, 7)}</button>
            {/each}
          </div>
        </div>
        <div class="files-head">
          <span class="fh-title">{t("repo.wipFiles", { n: detail.files.length })}</span>
          {#if detail.files.length}<FileViewControls />{/if}
        </div>
        <div class="files">
          <FileList files={detail.files}>
            {#snippet item(f)}
              <button class="file" class:sel={selectedFile?.path === f.path} onclick={() => showFile(f as ChangedFile)} title={f.orig ? `${f.orig} → ${f.path}` : f.path}>
                <span class="st st-{f.status}">{f.status}</span>
                <span class="fname">{fileName(f.path)}</span>
                {#if ui.fileView === "path"}
                  <span class="fdir">{f.orig ? `${f.orig} → ` : ""}{fileDir(f.path)}</span>
                {:else if f.orig}
                  <span class="fdir">← {f.orig}</span>
                {/if}
              </button>
            {/snippet}
          </FileList>
          {#if !detail.files.length}<div class="note">{t("repo.noFileChanges")}</div>{/if}
        </div>
      {:else}
        <div class="note">{t("repo.selectCommit")}</div>
      {/if}
    </aside>
    {/if}
  </div>

  {#if drag?.active}
    <div class="ghost" style="left:{drag.x + 12}px; top:{drag.y + 8}px">{drag.ref.name}</div>
  {/if}
</section>

{#if hoverCard}
  <CommitHoverCard
    {path}
    commit={hoverCard.row.commit}
    anchor={hoverCard.anchor}
    picture={pictureOf(hoverCard.row.commit.email)}
    onenter={() => hover.keep()}
    onleave={() => hover.leave()}
  />
{/if}

{#if newWorktree}
  <WorktreeDialog
    {path}
    branches={branchNames}
    base={newWorktree}
    onclose={() => (newWorktree = null)}
    ondone={async (dir) => {
      newWorktree = null;
      app.toast("success", t("repo.treeCreated", { dir }));
      app.version++;
    }}
  />
{/if}

{#if newPull}
  <CreatePullDialog
    {path}
    branches={branchNames}
    base={newPull.base}
    head={newPull.head}
    title={newPull.title}
    onclose={() => (newPull = null)}
    oncreated={(pr) => {
      newPull = null;
      pullReload++;
      pullShown = pr.number;
      app.version++;
    }}
  />
{/if}

{#if menu}
  <ContextMenu items={menu.items} x={menu.x} y={menu.y} onclose={() => (menu = null)} />
{/if}
{#if input}
  <InputDialog
    title={input.title}
    placeholder={input.placeholder}
    value={input.value}
    confirmLabel={input.confirm}
    optional={input.optional}
    onsubmit={input.submit}
    oncancel={() => (input = null)}
  />
{/if}

<style>
  .repo {
    flex: 1;
    display: flex;
    flex-direction: column;
    min-width: 0;
  }
  .repo.dragging {
    cursor: grabbing;
    user-select: none;
  }
  .toolbar {
    container-type: inline-size;
    display: flex;
    align-items: center;
    gap: 16px;
    padding: 8px 12px;
    border-bottom: 1px solid var(--line);
    background: var(--panel);
    position: relative;
  }
  .title {
    min-width: 90px;
    flex: 0 1 auto;
  }
  .repo-name {
    font-weight: 700;
    font-size: 15px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .actions {
    flex-shrink: 0;
  }
  /* not enough room: icons only (each button keeps its tooltip) */
  .toolbar.compact .actions .lbl {
    display: none;
  }
  .toolbar {
    min-width: 0;
    overflow: hidden;
  }
  .identity {
    min-width: 44px;
  }
  .repo-path {
    font-size: 11px;
    color: var(--muted);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    max-width: 360px;
  }
  .pick-account {
    color: var(--warn);
    border-color: color-mix(in srgb, var(--warn) 50%, transparent);
    font-size: 12px;
  }
  .identity {
    background: transparent;
    text-align: left;
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 4px 10px 4px 4px;
    border: 1px solid var(--line);
    border-radius: 18px;
    min-width: 0;
    max-width: 280px;
    flex: 0 1 auto;
    overflow: hidden;
  }
  .id-text {
    min-width: 0;
    overflow: hidden;
  }
  .avatar {
    width: 26px;
    height: 26px;
    flex: 0 0 26px;
    border-radius: 50%;
    display: grid;
    place-items: center;
    font-weight: 700;
    background: var(--fill);
    color: white;
  }
  .id-name {
    font-size: 12.5px;
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .id-src {
    font-size: 11px;
    color: var(--muted);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    max-width: 220px;
  }
  .actions {
    display: flex;
    gap: 6px;
    align-items: center;
    margin-left: auto;
  }
  .divider {
    width: 1px;
    height: 20px;
    background: var(--line);
    margin: 0 4px;
  }
  .badge {
    margin-left: 5px;
    padding: 0 5px;
    border-radius: 8px;
    font-size: 11px;
    color: white;
  }
  .badge.info {
    background: var(--fill);
  }
  .badge.good {
    color: var(--on-good);
    background: var(--fill-good);
  }
  .busy {
    position: absolute;
    left: 0;
    right: 0;
    bottom: -1px;
    height: 2px;
    font-size: 0;
    background: linear-gradient(90deg, transparent, var(--accent), transparent);
    background-size: 50% 100%;
    animation: slide 1s linear infinite;
  }
  @keyframes slide {
    from {
      background-position: -50% 0;
    }
    to {
      background-position: 150% 0;
    }
  }
  .banner {
    display: flex;
    gap: 8px;
    align-items: center;
    padding: 8px 12px;
    background: var(--warn-bg);
    border-bottom: 1px solid var(--line);
  }
  .spacer {
    flex: 1;
  }
  .body {
    flex: 1;
    display: flex;
    min-height: 0;
  }
  .branches {
    flex: 0 1 auto;
    min-width: 140px;
    display: flex;
    flex-direction: column;
    min-height: 0;
    font-size: 13px;
    background: var(--panel);
  }
  .b-tools {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 8px;
    border-bottom: 1px solid var(--line);
  }
  .b-fold {
    display: flex;
    gap: 4px;
  }
  .b-fold .mini {
    flex: 1 1 0;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 4px;
  }
  .branches {
    container-type: inline-size;
  }
  /* a narrow branch panel: the fold buttons show only their arrows */
  @container (max-width: 190px) {
    .b-fold .lbl {
      display: none;
    }
  }
  .to-history {
    display: flex;
    align-items: center;
    gap: 5px;
    font-size: 12px;
    text-align: left;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    max-width: 100%;
  }
  .b-filter {
    min-width: 0;
    padding: 4px 8px;
    font-size: 12px;
  }
  .mini {
    padding: 2px 7px;
    font-size: 12px;
  }
  .b-list {
    flex: 1;
    overflow-y: auto;
    padding-bottom: 24px;
  }
  .section,
  .folder {
    all: unset;
    display: flex;
    align-items: center;
    gap: 6px;
    width: calc(100% - 24px);
    padding: 9px 12px 5px;
    color: var(--muted);
    cursor: pointer;
  }
  .section {
    font-size: 11px;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.05em;
  }
  .folder {
    padding: 5px 12px 5px 24px;
    width: calc(100% - 36px);
    font-size: 12.5px;
  }
  .section:hover,
  .folder:hover {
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
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .count {
    font-size: 11px;
    font-weight: 400;
    background: var(--hover);
    border-radius: 8px;
    padding: 0 7px;
    text-transform: none;
  }
  .branch {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 6px;
    padding: 5px 12px 5px 30px;
    cursor: grab;
    white-space: nowrap;
  }
  .branch.nested {
    padding-left: 44px;
  }
  .branch:hover {
    background: var(--hover);
  }
  .branch,
  .chip {
    -webkit-user-select: none;
    user-select: none;
  }
  .branch .bname {
    flex: 1;
  }
  /* the checked-out branch: a lit pill with a beacon, unlike any other row */
  .branch.head {
    position: relative;
    overflow: hidden;
    margin: 2px 6px;
    /* with the beacon, the name still lines up with the other rows */
    padding-left: 11px;
    padding-right: 6px;
    border-radius: 7px;
    font-weight: 700;
    color: white;
    background: var(--head);
    box-shadow: 0 1px 8px color-mix(in srgb, var(--head) 40%, transparent);
  }
  .branch.head.nested {
    padding-left: 25px;
  }
  .branch.head .track {
    color: white;
  }
  .here {
    position: relative;
    flex: 0 0 7px;
    height: 7px;
    border-radius: 50%;
    background: #6dffc0;
  }
  .here::after {
    content: "";
    position: absolute;
    inset: 0;
    border-radius: 50%;
    background: #6dffc0;
    animation: beacon 2.4s ease-out infinite;
  }
  /* the name comes first: a narrow panel has no room for the word */
  @container (max-width: 280px) {
    .branch .here-tag {
      display: none;
    }
  }
  .here-tag {
    flex: 0 0 auto;
    padding: 1px 6px;
    border-radius: 6px;
    font-size: 10px;
    font-weight: 700;
    letter-spacing: 0.04em;
    text-transform: uppercase;
    background: rgba(255, 255, 255, 0.2);
  }
  /* being checked out: a light runs across until git is done */
  .branch.switching,
  .chip.switching {
    position: relative;
    overflow: hidden;
  }
  .branch.switching {
    background: color-mix(in srgb, var(--accent) 18%, transparent);
  }
  .branch.switching::after,
  .chip.switching::after,
  .branch.arrived::after,
  .chip.arrived::after {
    content: "";
    position: absolute;
    inset: 0;
    pointer-events: none;
    background: linear-gradient(105deg, transparent 30%, rgba(255, 255, 255, 0.55) 50%, transparent 70%);
    transform: translateX(-100%);
  }
  .branch.switching::after,
  .chip.switching::after {
    animation: sweep 0.8s linear infinite;
  }
  /* just checked out: pops in, flashes a ring, and one last sweep of light */
  .branch.arrived,
  .chip.arrived {
    animation:
      arrive 0.55s cubic-bezier(0.2, 1.5, 0.4, 1),
      ring 0.9s ease-out;
  }
  .branch.arrived::after,
  .chip.arrived::after {
    animation: sweep 0.8s 0.15s ease-out;
  }
  @keyframes beacon {
    from {
      transform: scale(1);
      opacity: 0.8;
    }
    70%,
    to {
      transform: scale(2.8);
      opacity: 0;
    }
  }
  @keyframes sweep {
    to {
      transform: translateX(100%);
    }
  }
  @keyframes arrive {
    from {
      transform: scale(0.92);
    }
  }
  @keyframes ring {
    from {
      box-shadow:
        0 0 0 0 #6dffc0,
        0 0 22px 5px var(--head);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .here::after,
    .branch.switching::after,
    .chip.switching::after,
    .branch.arrived,
    .chip.arrived,
    .branch.arrived::after,
    .chip.arrived::after {
      animation: none;
    }
  }
  .check {
    margin-right: 5px;
  }
  .branch.drop,
  .chip.drop,
  .row.drop {
    outline: 2px dashed var(--accent);
    outline-offset: -2px;
  }
  .bname {
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .track {
    color: var(--muted);
    font-size: 11px;
  }
  .graph-wrap {
    flex: 1;
    display: flex;
    flex-direction: column;
    min-width: 260px;
  }
  .graph-wrap {
    container-type: inline-size;
  }
  /* narrow window: drop the author and date columns before squeezing the message */
  @container (max-width: 720px) {
    .c-author,
    .c-date {
      display: none;
    }
  }
  .graph-head {
    overflow: hidden;
    flex: 0 0 auto;
    font-size: 11px;
    color: var(--muted);
    padding: 4px 0;
    border-bottom: 1px solid var(--line);
  }
  .graph {
    flex: 1;
    overflow: auto;
    outline: none;
  }
  .row {
    position: absolute;
    left: 0;
    right: 0;
    height: 34px;
    display: flex;
    align-items: center;
    cursor: default;
    font-size: 13.5px;
  }
  .row:hover {
    background: var(--hover);
  }
  .row.sel {
    background: var(--selected);
  }
  .c-refs {
    flex: 0 0 auto;
    display: flex;
    gap: 4px;
    align-items: center;
    justify-content: flex-end;
    overflow: hidden;
    /* room for the ring around the checked-out branch */
    padding: 4px 8px;
    min-width: 0;
  }
  /* while the stack is open it replaces the cell's own labels */
  .c-refs.unfolded > :global(*) {
    visibility: hidden;
  }
  .graph-head .c-refs {
    justify-content: flex-start;
    padding-block: 0;
    padding-left: 12px;
  }
  .c-graph {
    flex: 0 0 auto;
    height: 34px;
    overflow: hidden;
    position: relative;
  }
  .face {
    position: absolute;
    display: flex;
    pointer-events: none;
  }
  .who {
    display: flex;
    gap: 10px;
    align-items: center;
    margin: 6px 0;
  }
  .graph-head .c-graph {
    height: auto;
    padding-left: 8px;
  }
  .gh-inner {
    display: flex;
  }
  .c-msg {
    flex: 1;
    min-width: 0;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    padding-left: 10px;
  }
  .c-author {
    flex: 0 0 120px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    color: var(--muted);
    font-size: 12px;
  }
  .c-date {
    flex: 0 0 64px;
    color: var(--muted);
    font-size: 12px;
    text-align: right;
    padding-right: 12px;
  }
  svg path {
    fill: none;
    stroke-width: 2.2;
  }
  svg path.dash {
    stroke: var(--muted);
    stroke-dasharray: 3 3;
  }
  .wip-dot {
    fill: none;
    stroke: var(--muted);
    stroke-width: 2;
    stroke-dasharray: 3 2;
  }
  .chip {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    height: 24px;
    min-width: 0;
    padding: 0 8px;
    border-radius: 5px;
    font-size: 12.5px;
    font-weight: 600;
    white-space: nowrap;
    color: #0d1117;
    background: var(--c);
    cursor: grab;
  }
  .chip.remote-only {
    color: var(--fg);
    background: color-mix(in srgb, var(--c) 22%, transparent);
    border: 1px dashed var(--c);
  }
  .chip.head {
    position: relative;
    overflow: hidden;
    color: white;
    background: var(--head);
    /* a ring set off from the label: no lane colour has one */
    box-shadow:
      0 0 0 1.5px var(--bg),
      0 0 0 3px var(--head);
  }
  .chip.tag {
    color: var(--fg);
    background: transparent;
    border: 1px solid var(--muted);
    cursor: default;
  }
  .clabel {
    overflow: hidden;
    text-overflow: ellipsis;
    min-width: 0;
  }
  .ref-stack {
    position: absolute;
    left: 0;
    top: 0;
    z-index: 20;
    display: flex;
    flex-direction: column;
    align-items: flex-end;
    gap: 5px;
    /* same padding as the refs cell, so the first label stays exactly where it was */
    padding: 5px 8px;
    pointer-events: auto;
  }
  .stack-item {
    display: flex;
    border-radius: 6px;
    box-shadow:
      0 0 0 2px var(--bg),
      0 6px 16px rgba(0, 0, 0, 0.5);
  }
  /* unfolded labels show their full names */
  .stack-item :global(.clabel) {
    overflow: visible;
  }
  .more {
    flex: 0 0 auto;
    height: 24px;
    padding: 0 7px;
    border-radius: 5px;
    font-size: 11.5px;
    border: 1px solid var(--c);
    background: color-mix(in srgb, var(--c) 15%, transparent);
  }
  .detail {
    flex: 0 1 auto;
    min-width: 260px;
    border-left: none;
    display: flex;
    flex-direction: column;
    min-height: 0;
  }
  .d-head {
    padding: 12px;
    border-bottom: 1px solid var(--line);
    display: flex;
    flex-direction: column;
    gap: 6px;
    /* a long message scrolls here; the file list below always keeps room */
    flex: 0 1 auto;
    min-height: 0;
    max-height: 60%;
    overflow-y: auto;
    overflow-x: hidden;
  }
  .subject {
    font-weight: 600;
  }
  .body-text {
    margin: 0;
    white-space: pre-wrap;
    font-family: var(--sans);
    font-size: 12px;
    color: var(--muted);
    max-height: 120px;
    overflow: auto;
  }
  .small {
    font-size: 12px;
  }
  .muted {
    color: var(--muted);
  }
  .link {
    all: unset;
    font-family: var(--mono);
    color: var(--accent);
    cursor: pointer;
  }
  .files-head {
    padding: 8px 12px 4px;
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }
  .fh-title {
    flex: 1 0 auto;
    font-size: 11px;
    color: var(--muted);
    text-transform: uppercase;
    letter-spacing: 0.04em;
    white-space: nowrap;
  }
  .stash-head {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }
  .stash-tag {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    font-size: 11.5px;
    font-weight: 600;
    padding: 1px 8px;
    border-radius: 8px;
    background: color-mix(in srgb, var(--accent) 25%, transparent);
  }
  .stash-msg {
    font-weight: 600;
    overflow-wrap: anywhere;
  }
  .stash-actions {
    display: flex;
    gap: 8px;
    align-items: center;
  }
  .stash-actions .spacer {
    flex: 1;
  }
  .sha {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 1px 7px;
    font-size: 12px;
    vertical-align: middle;
  }
  .sha code {
    font-size: 12px;
  }
  .files {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 0 0 16px;
  }
  .hidden {
    display: none !important;
  }
  .findbar {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 6px 8px;
    padding: 6px 10px;
    border-bottom: 1px solid var(--line);
    background: var(--panel);
  }
  .f-icon {
    color: var(--muted);
    display: inline-flex;
  }
  .f-text {
    flex: 1 1 180px;
    min-width: 120px;
  }
  .f-author {
    max-width: 180px;
  }
  .f-date,
  .f-only {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    font-size: 12px;
    color: var(--muted);
    white-space: nowrap;
  }
  .f-date input {
    font-size: 12px;
  }
  .f-count {
    font-size: 12px;
    color: var(--muted);
    min-width: 64px;
    text-align: right;
    white-space: nowrap;
  }
  .f-note {
    font-size: 11.5px;
    color: var(--muted);
    padding: 4px 12px;
    border-bottom: 1px solid var(--line);
  }
  .row.dim {
    opacity: 0.28;
  }
  .center-diff {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }
  .diff-head {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px 10px;
    border-bottom: 1px solid var(--line);
    background: var(--panel);
  }
  .diff-path {
    font-family: var(--mono);
    font-size: 12px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    min-width: 0;
  }
  .diff-head > :not(.diff-path) {
    flex-shrink: 0;
  }
  .file-tabs {
    display: inline-flex;
    border: 1px solid var(--line);
    border-radius: 6px;
    overflow: hidden;
  }
  .file-tabs button {
    border: 0;
    border-radius: 0;
    padding: 3px 9px;
    font-size: 12px;
    white-space: nowrap;
    background: transparent;
  }
  .file-tabs button.on {
    background: color-mix(in srgb, var(--accent) 28%, transparent);
    color: var(--fg);
  }
  .diff-body {
    flex: 1;
    min-height: 0;
  }
  .file {
    all: unset;
    display: flex;
    gap: 8px;
    align-items: baseline;
    width: calc(100% - 24px);
    padding: 3px 12px;
    font-size: 12.5px;
    cursor: default;
    white-space: nowrap;
  }
  .file:hover {
    background: var(--hover);
  }
  .file.sel {
    background: var(--selected);
  }
  .fname {
    font-weight: 500;
  }
  .fdir {
    color: var(--muted);
    font-size: 11px;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .staged {
    color: var(--good);
    font-size: 9px;
    margin-left: auto;
  }
  .st {
    width: 14px;
    flex: 0 0 14px;
    text-align: center;
    font-family: var(--mono);
    font-size: 11px;
    font-weight: 700;
    color: var(--warn);
  }
  .st-A,
  .st-\? {
    color: var(--good);
  }
  .st-D {
    color: var(--bad);
  }
  .st-R {
    color: var(--info);
  }
  .st-U {
    color: var(--bad);
  }
  /* usually done before anyone could read it */
  .note.late {
    animation: late 0.3s step-end;
  }
  @keyframes late {
    from {
      visibility: hidden;
    }
  }
  .note {
    padding: 14px;
    color: var(--muted);
  }
  .note.error {
    color: var(--bad);
    white-space: pre-wrap;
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
    box-shadow: 0 6px 20px rgba(0, 0, 0, 0.4);
  }
  button.danger {
    color: var(--bad);
  }
  .wip-bar {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 10px;
    padding: 7px 10px;
    font-size: 12.5px;
    background: color-mix(in srgb, var(--accent) 22%, var(--panel));
    border-bottom: 1px solid color-mix(in srgb, var(--accent) 45%, transparent);
  }
  .wip-bar button {
    padding: 2px 10px;
    font-size: 12px;
  }
  /* open sections: header on top while scrolling, contents on a guide line */
  .section.open {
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
  .sub-body {
    margin-left: 17px;
    border-left: 1px dashed var(--line);
  }
  .section:not(.open):hover {
    background: var(--hover);
  }
</style>
