// Layout and expand/collapse state, kept in localStorage so the app opens the way it was left.

const KEY = "repodeck.ui.v1";

export interface Layout {
  sidebarW: number;
  branchesW: number;
  refsW: number;
  graphW: number;
  detailW: number;
}

const DEFAULTS: Layout = { sidebarW: 270, branchesW: 200, refsW: 180, graphW: 160, detailW: 380 };

function read(): { layout?: Partial<Layout>; collapsed?: Record<string, boolean> } {
  try {
    return JSON.parse(localStorage.getItem(KEY) ?? "{}");
  } catch {
    return {};
  }
}

class UiState {
  layout = $state<Layout>({ ...DEFAULTS, ...read().layout });
  collapsed = $state<Record<string, boolean>>(read().collapsed ?? {});
  /** The repo list folded into a narrow strip of icons. */
  rail = $state<boolean>(!!(read() as { rail?: boolean }).rail);

  toggleRail() {
    this.rail = !this.rail;
    this.save();
  }

  save() {
    localStorage.setItem(
      KEY,
      JSON.stringify({ layout: $state.snapshot(this.layout), collapsed: $state.snapshot(this.collapsed), rail: this.rail }),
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
