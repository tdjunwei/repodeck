<script lang="ts">
  let {
    name,
    size = 15,
  }: { name: | "laptop"
      | "cloud"
      | "tag"
      | "folder"
      | "expand"
      | "collapse"
      | "gear"
      | "clone"
      | "plus"
      | "open"
      | "refresh"
      | "fetch"
      | "pull"
      | "push"
      | "branch"
      | "code"
      | "terminal"
      | "chevron"
      | "pr"
      | "trash"
      | "stash"
      | "pop"
      | "sidebar"
      | "copy"
      | "search"
      | "jira"
      | "agent"; size?: number } = $props();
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
  {:else if name === "sidebar"}
    <rect x="1.5" y="2.5" width="13" height="11" rx="2" /><path d="M6 2.5v11 M3 5.5h1.5 M3 7.5h1.5" />
  {:else if name === "stash"}
    <path d="M2 9.5v4h12v-4 M5 9.5h6 M8 2v6 M5.5 5.5 8 8l2.5-2.5" />
  {:else if name === "pop"}
    <path d="M2 9.5v4h12v-4 M5 9.5h6 M8 8V2 M5.5 4.5 8 2l2.5 2.5" />
  {:else if name === "copy"}
    <rect x="5.5" y="5.5" width="8" height="8.5" rx="1.5" /><path d="M10.5 5.5V3.5A1.5 1.5 0 0 0 9 2H4A1.5 1.5 0 0 0 2.5 3.5V10A1.5 1.5 0 0 0 4 11.5h1.5" />
  {:else if name === "agent"}
    <!-- a small robot head -->
    <rect x="3" y="5" width="10" height="8" rx="2" /><path d="M8 5V2.8 M6 9h.01 M10 9h.01 M1.5 8.5v2 M14.5 8.5v2" />
  {:else if name === "jira"}
    <!-- an issue card with a check -->
    <rect x="2.5" y="2.5" width="11" height="11" rx="2" /><path d="M5.3 8.2 7.2 10l3.5-4" />
  {:else if name === "search"}
    <circle cx="7" cy="7" r="4.5" /><path d="M10.4 10.4 14 14" />
  {:else if name === "trash"}
    <path d="M2.5 4h11 M6 4V2.5h4V4 M4 4l.7 9.5h6.6L12 4 M6.7 6.5v5 M9.3 6.5v5" />
  {:else if name === "chevron"}
    <path d="M6 3.5 10.5 8 6 12.5" />
  {:else if name === "pr"}
    <circle cx="4" cy="3.5" r="1.5" /><circle cx="4" cy="12.5" r="1.5" /><circle cx="12" cy="12.5" r="1.5" />
    <path d="M4 5v6 M12 11V6.5a2 2 0 0 0-2-2H7 M8.5 3 7 4.5 8.5 6" />
  {:else if name === "clone"}
    <path d="M8 2v8 M4.5 6.5 8 10l3.5-3.5 M2.5 11.5v2h11v-2" />
  {:else if name === "plus"}
    <path d="M8 3v10 M3 8h10" />
  {:else if name === "open"}
    <path d="M1.5 4h4.5l1.5 1.5h6.5v2 M1.5 4v8.5h10.5l2.5-5h-10l-2.5 5" />
  {:else if name === "refresh"}
    <path d="M13 8a5 5 0 1 1-1.5-3.6 M13 2.5v3h-3" />
  {:else if name === "fetch"}
    <path d="M4.6 10.5h6.9a2.6 2.6 0 0 0 .3-5.2A3.7 3.7 0 0 0 4.4 6.2 2.2 2.2 0 0 0 4.6 10.5z M8 7.5v6.5 M6 12l2 2 2-2" />
  {:else if name === "pull"}
    <path d="M8 2.5v9 M4.5 8 8 11.5 11.5 8 M3 14h10" />
  {:else if name === "push"}
    <path d="M8 13.5v-9 M4.5 8 8 4.5 11.5 8 M3 2h10" />
  {:else if name === "branch"}
    <circle cx="4.5" cy="3.5" r="1.5" /><circle cx="4.5" cy="12.5" r="1.5" /><circle cx="11.5" cy="5.5" r="1.5" />
    <path d="M4.5 5v6 M11.5 7c0 2.5-7 1.5-7 4" />
  {:else if name === "code"}
    <path d="M5.5 4.5 2 8l3.5 3.5 M10.5 4.5 14 8l-3.5 3.5" />
  {:else if name === "terminal"}
    <path d="M1.5 3h13v10h-13z M4 6.5 6 8.5 4 10.5 M7.5 10.5h4" />
  {:else if name === "gear"}
    <circle cx="8" cy="8" r="2.2" />
    <path
      d="M8 1.5v2 M8 12.5v2 M1.5 8h2 M12.5 8h2 M3.4 3.4l1.4 1.4 M11.2 11.2l1.4 1.4 M3.4 12.6l1.4-1.4 M11.2 4.8l1.4-1.4"
    />
    <circle cx="8" cy="8" r="4.6" />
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
    stroke-width: 1.5;
    stroke-linejoin: round;
    stroke-linecap: round;
    vertical-align: -2px;
  }
</style>
