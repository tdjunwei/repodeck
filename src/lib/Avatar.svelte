<script lang="ts">
  import { avatarUrl, failed, hue, initials } from "./avatars";
  import { app } from "./store.svelte";

  let {
    name,
    email,
    size = 22,
    ring,
    tip = true,
    picture,
  }: { name: string; email: string; size?: number; ring?: string; picture?: string; /** native name tooltip */ tip?: boolean } = $props();

  let url = $state<string | null>(null);
  let broken = $state(false);
  $effect(() => {
    const e = email;
    const known = picture;
    url = null;
    broken = false;
    if (app.settings?.remoteAvatars === false) return;
    if (known) {
      url = known;
      broken = failed.has(known);
      return;
    }
    avatarUrl(e).then((u) => {
      if (e === email) {
        url = u;
        broken = !!u && failed.has(u);
      }
    });
  });
</script>

<span
  class="avatar"
  style="--s:{size}px; --h:{hue(email)}; {ring ? `--ring:${ring}` : ''}"
  title={tip ? `${name} <${email}>` : undefined}
>
  {#if url && !broken}
    <img
      src={url}
      alt=""
      loading="lazy"
      referrerpolicy="no-referrer"
      onerror={() => {
        failed.add(url!);
        broken = true;
      }}
    />
  {:else}
    <span class="ini" style="font-size:{Math.round(size * 0.42)}px">{initials(name)}</span>
  {/if}
</span>

<style>
  .avatar {
    width: var(--s);
    height: var(--s);
    flex: 0 0 var(--s);
    border-radius: 50%;
    overflow: hidden;
    display: inline-grid;
    place-items: center;
    background: hsl(var(--h) 45% 38%);
    box-shadow: 0 0 0 2px var(--ring, transparent);
    box-sizing: border-box;
  }
  img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
  }
  .ini {
    color: white;
    font-weight: 700;
    line-height: 1;
    letter-spacing: -0.02em;
  }
</style>
