<script lang="ts">
  let {
    name,
    size = 13,
  }: { name: "laptop" | "cloud" | "tag" | "folder" | "expand" | "collapse"; size?: number } = $props();
</script>

<svg class="icon" width={size} height={size} viewBox="0 0 16 16" aria-hidden="true">
  {#if name === "laptop"}
    <path d="M3.5 3.5h9v6.5h-9z M1.5 12.5h13" />
  {:else if name === "cloud"}
    <path d="M4.6 12.5h6.9a3 3 0 0 0 .4-5.97A4.2 4.2 0 0 0 3.9 7.6 2.5 2.5 0 0 0 4.6 12.5z" />
  {:else if name === "expand"}
    <!-- chevrons pointing away from each other: open everything -->
    <path d="M4.5 6 8 2.5 11.5 6 M4.5 10 8 13.5 11.5 10" />
  {:else if name === "collapse"}
    <!-- chevrons pointing at each other: fold everything -->
    <path d="M4.5 2.5 8 6 11.5 2.5 M4.5 13.5 8 10 11.5 13.5" />
  {:else if name === "tag"}
    <path d="M2 2.5h5.5l6.5 6.5-5 5-6.5-6.5z" /><circle cx="5" cy="5.5" r="1" />
  {:else}
    <path d="M1.5 4h4.5l1.5 1.5h7v7.5h-13z" />
  {/if}
</svg>

<style>
  .icon {
    flex: 0 0 auto;
    fill: none;
    stroke: currentColor;
    stroke-width: 1.4;
    stroke-linejoin: round;
    stroke-linecap: round;
    vertical-align: -2px;
  }
</style>
