// How wide the panes and columns of the open repo are shown. In a narrow window the ones that still have
// their first width give way, so a commit's message stays in view. A width the user set is kept.

/** The graph's author and date columns together. */
export const EXTRA = 184;
/** They are only shown when the graph is wider than this (the same number is in RepoView's styles). */
export const EXTRA_FROM = 720;
/** The message column gets this much, as far as the others can give it. */
const MSG_WANT = 240;
/** Below this the graph scrolls sideways instead. */
export const MSG_MIN = 160;
const REFS_LEAST = 118;
const GRAPH_LEAST = 60;
const DETAIL_LEAST = 300;
const BRANCHES_LEAST = 176;
/** What the graph needs before the details get their full width. */
const GRAPH_PANE = 520;

/** `total` is the whole width of the open repo. The branch panel gives way last, when the rest is at its least. */
export function branchesWidth(width: number, set: boolean, total: number): number {
  if (set || total <= 0) return width;
  const others = DETAIL_LEAST + REFS_LEAST + GRAPH_LEAST + MSG_MIN + 12; // 12: the splitters between them
  return Math.round(Math.max(Math.min(width, BRANCHES_LEAST), Math.min(width, total - others)));
}

/** `rest` is what the graph and the details share. */
export function detailWidth(width: number, set: boolean, rest: number): number {
  if (set || rest <= 0) return width;
  return Math.round(Math.max(Math.min(width, DETAIL_LEAST), Math.min(width, rest - GRAPH_PANE)));
}

export function graphColumns(
  refs: { width: number; set: boolean },
  graph: { width: number; set: boolean },
  pane: number,
): { refs: number; graph: number; min: number } {
  const extra = pane > EXTRA_FROM ? EXTRA : 0;
  const over = pane > 0 ? refs.width + graph.width + MSG_WANT + extra - pane : 0;
  const give = (c: { width: number; set: boolean }, least: number) => (c.set ? 0 : Math.max(0, c.width - least));
  const r = give(refs, REFS_LEAST);
  const g = give(graph, GRAPH_LEAST);
  const part = over > 0 && r + g > 0 ? Math.min(1, over / (r + g)) : 0;
  const shown = { refs: Math.round(refs.width - r * part), graph: Math.round(graph.width - g * part) };
  return { ...shown, min: shown.refs + shown.graph + MSG_MIN + extra };
}
