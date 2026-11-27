<script lang="ts">
  import { convertFileSrc } from "@tauri-apps/api/core";
  import { hue } from "../lib/format";
  import type { Instance } from "../lib/types";

  // `fill`: stretch to the parent's width as square card art.
  let { inst, size = 48, fill = false }: { inst: Instance; size?: number; fill?: boolean } = $props();

  let src = $derived(inst.icon_path ? `${convertFileSrc(inst.icon_path)}?v=${inst.icon_version}` : null);
  let letter = $derived(inst.config.name.trim().charAt(0).toUpperCase() || "?");
  let h = $derived(hue(inst.id));
</script>

<div
  class="icon"
  class:fill
  style:width={fill ? null : `${size}px`}
  style:height={fill ? null : `${size}px`}
  style:--h={h}
  style:font-size={fill ? null : `${Math.round(size * 0.45)}px`}
  style:border-radius={fill ? null : `${Math.max(4, Math.round(size * 0.16))}px`}
  aria-hidden="true"
>
  {#if src}
    <img {src} alt="" draggable="false" />
  {:else}
    <span class="letter">{letter}</span>
  {/if}
</div>

<style>
  .icon {
    position: relative;
    flex: none;
    display: grid;
    place-items: center;
    overflow: hidden;
    font-weight: 700;
    color: hsl(var(--h) 70% 92%);
    background: linear-gradient(160deg, hsl(var(--h) 45% 42%), hsl(calc(var(--h) + 30) 50% 26%));
  }

  .icon.fill {
    width: 100%;
    aspect-ratio: 1;
    container-type: inline-size;
  }

  .fill .letter {
    font-size: 36cqi;
  }

  /* Pinned to the box rather than sized by percentage: WebKitGTK can size a
     centered grid item by its natural size, leaving a margin around it.
     Icons are stored at 512px, so the webview only ever scales them down. */
  img {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
</style>
