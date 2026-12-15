<script lang="ts">
  import { t } from "./i18n/index.svelte";
  // A thin vertical handle that resizes the pane next to it.
  import { ui } from "./ui.svelte";

  let {
    value,
    min,
    max,
    onchange,
    invert = false,
  }: {
    value: number;
    min: number;
    max: number;
    onchange: (v: number) => void;
    /** For a pane on the right: dragging left makes it wider. */
    invert?: boolean;
  } = $props();

  let start: { x: number; v: number } | null = null;

  function down(e: PointerEvent) {
    if (e.button !== 0) return;
    e.preventDefault();
    e.stopPropagation();
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
    start = { x: e.clientX, v: value };
    document.body.classList.add("resizing");
  }

  function move(e: PointerEvent) {
    if (!start) return;
    const dx = (e.clientX - start.x) * (invert ? -1 : 1);
    onchange(Math.round(Math.max(min, Math.min(max, start.v + dx))));
  }

  function up() {
    if (!start) return;
    start = null;
    document.body.classList.remove("resizing");
    ui.save();
  }
</script>

<div
  class="splitter"
  role="separator"
  aria-orientation="vertical"
  onpointerdown={down}
  onpointermove={move}
  onpointerup={up}
  onpointercancel={up}
  title={t("common.dragToResize")}
></div>

<style>
  .splitter {
    flex: 0 0 6px;
    width: 6px;
    margin: 0 -3px;
    position: relative;
    z-index: 5;
    cursor: col-resize;
    align-self: stretch;
  }
  .splitter::after {
    content: "";
    position: absolute;
    left: 3px;
    top: 0;
    bottom: 0;
    width: 1px;
    background: var(--line);
    transition: background 0.1s;
  }
  .splitter:hover::after {
    width: 2px;
    left: 2.5px;
    background: var(--accent);
  }
</style>
