<script lang="ts">
  import { convertFileSrc } from "@tauri-apps/api/core";
  import { open } from "@tauri-apps/plugin-dialog";
  import { ImagePlus, X } from "@lucide/svelte";
  import { api, message } from "../lib/api";
  import { hue } from "../lib/format";
  import { app } from "../lib/store.svelte";
  import type { IconInfo } from "../lib/types";

  // Picks an icon from the shared library (data folder's icons/) or imports
  // a new image, which the backend crops to a centered square.
  let {
    selected = $bindable(null),
    name = "",
    onchange,
  }: { selected?: string | null; name?: string; onchange?: (icon: string | null) => void } = $props();

  let icons = $state<IconInfo[]>([]);
  let importing = $state(false);

  async function load() {
    try {
      icons = await api.listIcons();
    } catch (e) {
      app.error(message(e));
    }
  }
  load();

  function choose(icon: string | null) {
    if (selected === icon) return;
    selected = icon;
    onchange?.(icon);
  }

  async function importImage() {
    const p = await open({
      title: "Choose an image for the icon",
      filters: [{ name: "Images", extensions: ["png", "jpg", "jpeg", "webp"] }],
    });
    if (typeof p !== "string") return;
    importing = true;
    try {
      const icon = await api.importIcon(p);
      await load();
      choose(icon.name);
    } catch (e) {
      app.error(message(e));
    } finally {
      importing = false;
    }
  }

  async function remove(e: MouseEvent, icon: IconInfo) {
    e.stopPropagation();
    try {
      await api.deleteIcon(icon.name);
      icons = icons.filter((i) => i.name !== icon.name);
    } catch (err) {
      app.error(message(err));
    }
  }

  let letter = $derived(name.trim().charAt(0).toUpperCase() || "?");
  let h = $derived(hue(name || "instance"));
</script>

<div class="grid" role="radiogroup" aria-label="Icon">
  <button
    type="button"
    class="tile placeholder"
    class:on={selected === null}
    role="radio"
    aria-checked={selected === null}
    title="No icon (first letter of the name)"
    style:--h={h}
    onclick={() => choose(null)}>{letter}</button
  >
  {#each icons as icon (icon.name)}
    <!-- svelte-ignore a11y_click_events_have_key_events -->
    <div class="cell">
      <button
        type="button"
        class="tile"
        class:on={selected === icon.name}
        role="radio"
        aria-checked={selected === icon.name}
        title={icon.name}
        onclick={() => choose(icon.name)}
      >
        <img src="{convertFileSrc(icon.path)}?v={icon.version}" alt="" draggable="false" />
      </button>
      {#if selected !== icon.name}
        <button type="button" class="remove" title="Delete from library" aria-label="Delete icon {icon.name}" onclick={(e) => remove(e, icon)}>
          <X size={11} strokeWidth={3} />
        </button>
      {/if}
    </div>
  {/each}
  <button type="button" class="tile add" disabled={importing} title="Import an image" onclick={importImage}>
    <ImagePlus size={20} strokeWidth={1.6} />
    <span>{importing ? "Importing…" : "Import"}</span>
  </button>
</div>

<style>
  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, 52px);
    gap: var(--s2);
    max-height: 176px;
    overflow-y: auto;
    padding: 2px;
  }

  .cell {
    position: relative;
  }

  .tile {
    position: relative;
    display: grid;
    place-items: center;
    width: 52px;
    height: 52px;
    padding: 0;
    border: 2px solid transparent;
    border-radius: var(--radius);
    background: var(--surface-2);
    overflow: hidden;
    cursor: pointer;
  }

  .tile:hover {
    border-color: var(--surface-3);
  }

  .tile.on {
    border-color: var(--accent);
  }

  .tile img {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .placeholder {
    color: hsl(var(--h) 70% 92%);
    background: linear-gradient(160deg, hsl(var(--h) 45% 42%), hsl(calc(var(--h) + 30) 50% 26%));
    font-size: 22px;
    font-weight: 700;
  }

  .add {
    gap: 0;
    align-content: center;
    border: 1px dashed var(--surface-3);
    background: transparent;
    color: var(--text-dim);
    font: inherit;
    font-size: 10px;
  }

  .add:hover:not(:disabled) {
    color: var(--text);
    border-color: var(--accent);
  }

  .remove {
    position: absolute;
    top: -4px;
    right: -4px;
    display: none;
    place-items: center;
    width: 18px;
    height: 18px;
    padding: 0;
    border: 0;
    border-radius: 50%;
    background: var(--danger);
    color: #fff;
    cursor: pointer;
  }

  .cell:hover .remove,
  .remove:focus-visible {
    display: grid;
  }
</style>
