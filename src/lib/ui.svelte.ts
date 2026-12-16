import type { FileSort, FileView } from "./fileTree";

// Layout and expand/collapse state, kept in localStorage so the app opens the way it was left.

const KEY = "repodeck.ui.v1";

export interface Layout {
  sidebarW: number;
  branchesW: number;
  refsW: number;
  graphW: number;
  detailW: number;
}

// branchesW: "MERGE REQUESTS" fits with its count and button, also beside a scroll bar
export const DEFAULTS: Layout = { sidebarW: 270, branchesW: 256, refsW: 180, graphW: 160, detailW: 380 };

function read(): { layout?: Partial<Layout>; collapsed?: Record<string, boolean>; fileView?: FileView; fileSort?: FileSort } {
  try {
    return JSON.parse(localStorage.getItem(KEY) ?? "{}");
  } catch {
    return {};
  }
}

/** The saved widths; one that is still the old default (up to 0.4.7) gets the new one. */
function savedLayout(): Partial<Layout> {
  const { branchesW, ...rest } = read().layout ?? {};
  return branchesW === undefined || branchesW === 200 ? rest : { ...rest, branchesW };
}

class UiState {
  layout = $state<Layout>({ ...DEFAULTS, ...savedLayout() });
  collapsed = $state<Record<string, boolean>>(read().collapsed ?? {});
  /** The repo list folded into a narrow strip of icons. */
  rail = $state<boolean>(!!(read() as { rail?: boolean }).rail);
  /** Changed files as paths or as a folder tree, and their order. */
  fileView = $state<FileView>(read().fileView ?? "path");
  fileSort = $state<FileSort>(read().fileSort ?? "path");
  /** Bumped by ⌘F / Ctrl+F so the open repo shows its history search. */
  findTick = $state(0);

  /** Window width in CSS pixels (kept by the page). */
  width = $state(window.innerWidth);
  /** The user opened the list while the window is too narrow for it. */
  openWhileNarrow = $state(false);
  /** Below this the repo list shows as the narrow bar unless opened on purpose. */
  readonly narrowAt = 1080;

  get narrow() {
    return this.width < this.narrowAt;
  }
  /** Whether the repo list shows as the narrow bar right now. */
  get railShown() {
    return this.rail || (this.narrow && !this.openWhileNarrow);
  }

  toggleRail() {
    if (this.railShown) {
      // open the list; in a narrow window it stays open until closed again
      this.rail = false;
      this.openWhileNarrow = this.narrow;
    } else {
      this.rail = true;
      this.openWhileNarrow = false;
    }
    this.save();
  }

  save() {
    localStorage.setItem(
      KEY,
      JSON.stringify({
        layout: $state.snapshot(this.layout),
        collapsed: $state.snapshot(this.collapsed),
        rail: this.rail,
        fileView: this.fileView,
        fileSort: this.fileSort,
      }),
    );
  }

  isCollapsed(key: string) {
    return !!this.collapsed[key];
  }

  toggle(key: string) {
    this.collapsed[key] = !this.collapsed[key];
    this.save();
  }

  /** Collapse or expand every key in the list at once. */
  setAll(keys: string[], collapsed: boolean) {
    for (const k of keys) this.collapsed[k] = collapsed;
    this.save();
  }

  resetLayout() {
    this.layout = { ...DEFAULTS };
    this.save();
  }
}

export const ui = new UiState();
