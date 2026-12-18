<script lang="ts" module>
  export interface LightboxImage {
    src: string;
    title?: string | null;
    /** Smaller text under the title (a date, a description). */
    caption?: string | null;
  }
</script>

<script lang="ts">
  // Full-window image viewer for galleries and screenshots: arrows (buttons,
  // ← →, Home/End) move between the pictures, Escape or a click beside the
  // picture closes it. Pictures are scaled to fill the space, so small
  // gallery images are shown as large as the window allows.
  import { ChevronLeft, ChevronRight, ExternalLink, X } from "@lucide/svelte";
  import { scrimHandlers } from "../lib/dismiss";

  let {
    images,
    index = $bindable<number | null>(null),
    onopen,
  }: {
    images: LightboxImage[];
    index?: number | null;
    /** Shows an "Open" button for the current picture (e.g. in the desktop's viewer). */
    onopen?: (i: number) => void;
  } = $props();

  let current = $derived(index !== null ? images[index] : undefined);
  let many = $derived(images.length > 1);

  const close = () => (index = null);
  function go(delta: number) {
    if (index === null || !images.length) return;
    index = (index + delta + images.length) % images.length;
  }

  function keydown(e: KeyboardEvent) {
    if (index === null) return;
    if (e.key === "Escape") close();
    else if (e.key === "ArrowLeft" && !e.altKey) go(-1);
    else if (e.key === "ArrowRight" && !e.altKey) go(1);
    else if (e.key === "Home") index = 0;
    else if (e.key === "End") index = images.length - 1;
    else return;
    e.preventDefault();
    e.stopPropagation();
  }

  // The neighbours load ahead, so moving on shows them at once. Each address
  // once: with two pictures both neighbours are the same one, and the keyed
  // list below must not repeat a key.
  let ahead = $derived(
    index === null || !many
      ? []
      : [
          ...new Set([images[(index + 1) % images.length].src, images[(index - 1 + images.length) % images.length].src]),
        ].filter((src) => src !== images[index!].src),
  );
</script>

<svelte:window onkeydown={keydown} />

{#if current && index !== null}
  <div class="lightbox" role="dialog" aria-modal="true" aria-label={current.title ?? "Picture"}>
    <!-- Clicking beside the picture closes it. -->
    <div class="scrim" {...scrimHandlers(close)}></div>

    <!-- svelte-ignore a11y_missing_attribute -->
    {#key current.src}<img class="pic" src={current.src} alt={current.title ?? ""} draggable="false" />{/key}

    {#if many}
      <button class="nav prev" aria-label="Previous picture" title="Previous (←)" onclick={() => go(-1)}>
        <ChevronLeft size={30} />
      </button>
      <button class="nav next" aria-label="Next picture" title="Next (→)" onclick={() => go(1)}>
        <ChevronRight size={30} />
      </button>
    {/if}

    <div class="top">
      {#if many}<span class="count num">{index + 1} / {images.length}</span>{/if}
      {#if onopen}
        <button class="tool" title="Open in the image viewer" onclick={() => index !== null && onopen?.(index)}>
          <ExternalLink size={16} /> Open
        </button>
      {/if}
      <button class="tool" aria-label="Close" title="Close (Esc)" onclick={close}><X size={18} /></button>
    </div>

    {#if current.title || current.caption}
      <div class="info">
        {#if current.title}<span class="title">{current.title}</span>{/if}
        {#if current.caption}<span class="caption">{current.caption}</span>{/if}
      </div>
    {/if}

    {#each ahead as src (src)}<link rel="preload" as="image" href={src} />{/each}
  </div>
{/if}

<style>
  .lightbox {
    position: fixed;
    inset: 0;
    z-index: 70;
    display: grid;
    place-items: center;
    /* Room for the arrows at the sides and the bars above and below. */
    padding: 56px 88px 72px;
    background: rgb(0 0 0 / 0.88);
  }

  .scrim {
    position: absolute;
    inset: 0;
    cursor: zoom-out;
  }

  /* Fills the free space whatever the picture's own size: small gallery
     images are scaled up, large ones down, the aspect ratio kept. */
  .pic {
    position: relative;
    width: 100%;
    height: 100%;
    min-width: 0;
    min-height: 0;
    object-fit: contain;
    user-select: none;
    pointer-events: none;
  }

  .nav {
    position: absolute;
    top: 50%;
    display: grid;
    place-items: center;
    width: 56px;
    height: 56px;
    margin-top: -28px;
    padding: 0;
    border: 0;
    border-radius: 50%;
    background: rgb(255 255 255 / 0.1);
    color: #fff;
    cursor: pointer;
    transition: background-color 0.15s;
  }

  .nav:hover {
    background: rgb(255 255 255 / 0.22);
  }

  .prev {
    left: 16px;
  }

  .next {
    right: 16px;
  }

  .top {
    position: absolute;
    top: 12px;
    right: 16px;
    display: flex;
    align-items: center;
    gap: 8px;
    color: #fff;
  }

  .count {
    padding: 0 8px;
    font-size: 14px;
    opacity: 0.85;
  }

  .tool {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 36px;
    min-width: 36px;
    justify-content: center;
    padding: 0 10px;
    border: 0;
    background: rgb(255 255 255 / 0.1);
    color: #fff;
    font: inherit;
    font-size: 14px;
    cursor: pointer;
  }

  .tool:hover {
    background: rgb(255 255 255 / 0.22);
  }

  .info {
    position: absolute;
    left: 88px;
    right: 88px;
    bottom: 16px;
    display: grid;
    justify-items: center;
    gap: 2px;
    color: #fff;
    text-align: center;
    pointer-events: none;
  }

  .title {
    font-weight: 700;
  }

  .caption {
    max-width: 80ch;
    opacity: 0.75;
    font-size: 13px;
  }
</style>
