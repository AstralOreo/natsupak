<script lang="ts">
  // The icon field of an instance: its current image on a button that opens
  // the gallery (IconGallery) to choose another one.
  import { convertFileSrc } from "@tauri-apps/api/core";
  import { ImageIcon } from "@lucide/svelte";
  import { api } from "../lib/api";
  import { hue } from "../lib/format";
  import type { IconInfo } from "../lib/types";
  import IconGallery from "./IconGallery.svelte";

  let {
    selected = $bindable(null),
    name = "",
    onchange,
  }: { selected?: string | null; name?: string; onchange?: (icon: string | null) => void } = $props();

  let gallery = $state(false);
  let icons = $state<IconInfo[]>([]);

  async function load() {
    icons = await api.listIcons().catch(() => []);
  }
  load();

  let image = $derived(icons.find((i) => i.name === selected));
  let letter = $derived(name.trim().charAt(0).toUpperCase() || "?");
  let h = $derived(hue(name || "instance"));

  function choose(icon: string | null) {
    selected = icon;
    onchange?.(icon);
    load();
  }
</script>

<button type="button" class="picker" onclick={() => (gallery = true)} aria-label="Change image">
  <span class="thumb" style:--h={h}>
    {#if image}
      <img src="{convertFileSrc(image.path)}?v={image.version}" alt="" draggable="false" />
    {:else}
      {letter}
    {/if}
  </span>
  <span class="text"><ImageIcon size={14} /> Change image…</span>
</button>

<IconGallery bind:open={gallery} current={selected} {name} onchoose={choose} />

<style>
  .picker {
    display: inline-flex;
    align-items: center;
    gap: var(--s3);
    justify-self: start;
    padding: var(--s1) var(--s3) var(--s1) var(--s1);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--surface-2);
    color: var(--text);
    font: inherit;
    cursor: pointer;
  }

  .picker:hover {
    background: var(--surface-3);
  }

  .thumb {
    display: grid;
    place-items: center;
    width: 44px;
    height: 44px;
    border-radius: var(--radius-sm);
    overflow: hidden;
    background: linear-gradient(160deg, hsl(var(--h) 45% 42%), hsl(calc(var(--h) + 30) 50% 26%));
    color: hsl(var(--h) 70% 92%);
    font-size: 20px;
    font-weight: 700;
  }

  .thumb img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .text {
    display: inline-flex;
    align-items: center;
    gap: var(--s2);
    color: var(--text-dim);
  }
</style>
