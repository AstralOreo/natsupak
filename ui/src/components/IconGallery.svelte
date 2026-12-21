<script lang="ts">
  // "Choose image": the icon library as a grid. The first tile uploads an
  // image (file picker, drag and drop, or a pasted path); the rest are the
  // images imported so far. Nothing changes until Choose is pressed.
  import { convertFileSrc } from "@tauri-apps/api/core";
  import { getCurrentWebview } from "@tauri-apps/api/webview";
  import { open as pickFile } from "@tauri-apps/plugin-dialog";
  import { Check, Upload, X } from "@lucide/svelte";
  import { api, message } from "../lib/api";
  import { hue } from "../lib/format";
  import { app } from "../lib/store.svelte";
  import type { IconInfo } from "../lib/types";
  import Modal from "./Modal.svelte";

  let {
    open = $bindable(false),
    current = null,
    name = "",
    onchoose,
  }: {
    open?: boolean;
    /** The icon in use now (a library file name), or null for the letter. */
    current?: string | null;
    name?: string;
    onchoose: (icon: string | null) => void;
  } = $props();

  const IMAGE = /\.(png|jpe?g|webp)$/i;

  let icons = $state<IconInfo[]>([]);
  let pick = $state<string | null>(null);
  let busy = $state(false);
  let error = $state<string | null>(null);
  let pasted = $state("");

  let letter = $derived(name.trim().charAt(0).toUpperCase() || "?");
  let h = $derived(hue(name || "instance"));

  async function load() {
    try {
      icons = await api.listIcons();
    } catch (e) {
      error = message(e);
    }
  }

  $effect(() => {
    if (!open) return;
    pick = current;
    error = null;
    pasted = "";
    load();
  });

  // Dropping files on the window imports them while the gallery is open.
  $effect(() => {
    if (!open) return;
    let off: (() => void) | undefined;
    let gone = false;
    getCurrentWebview()
      .onDragDropEvent((e) => {
        if (e.payload.type === "drop") importPaths(e.payload.paths);
      })
      .then((f) => (gone ? f() : (off = f)))
      .catch(() => {});
    return () => {
      gone = true;
      off?.();
    };
  });

  /** A path as typed or pasted: quotes, `file://` links and spaces tidied. */
  function tidy(p: string): string {
    let s = p.trim().replace(/^["']|["']$/g, "");
    if (s.startsWith("file://")) {
      s = s.slice(7);
      try {
        s = decodeURIComponent(s);
      } catch {
        /* a bare % in the name: keep the text as it is */
      }
    }
    return s;
  }

  async function importPaths(paths: string[]) {
    const files = paths.map(tidy).filter(Boolean);
    if (files.length === 0 || busy) return;
    const images = files.filter((f) => IMAGE.test(f));
    if (images.length === 0) {
      error = "Choose a PNG, JPG or WebP image.";
      return;
    }
    busy = true;
    error = null;
    try {
      let last: IconInfo | null = null;
      for (const f of images) last = await api.importIcon(f);
      await load();
      if (last) pick = last.name;
    } catch (e) {
      error = message(e);
    } finally {
      busy = false;
    }
  }

  async function upload() {
    const p = await pickFile({
      title: "Choose images",
      multiple: true,
      filters: [{ name: "Images", extensions: ["png", "jpg", "jpeg", "webp"] }],
    });
    if (p) await importPaths(Array.isArray(p) ? p : [p]);
  }

  async function importPasted() {
    await importPaths([pasted]);
    if (!error) pasted = "";
  }

  async function remove(e: MouseEvent, icon: IconInfo) {
    e.stopPropagation();
    try {
      await api.deleteIcon(icon.name);
      icons = icons.filter((i) => i.name !== icon.name);
      if (pick === icon.name) pick = null;
    } catch (err) {
      error = message(err);
    }
  }

  function choose() {
    if (pick !== current) onchoose(pick);
    open = false;
  }
</script>

<Modal bind:open title="Choose Image" width={560}>
  <div class="grid" role="radiogroup" aria-label="Images">
    <button type="button" class="tile add" disabled={busy} onclick={upload}>
      <span class="up"><Upload size={20} /></span>
      <span>{busy ? "Importing…" : "Upload or drag a PNG, JPG or WebP"}</span>
    </button>
    {#each icons as icon (icon.name)}
      <div class="cell">
        <button
          type="button"
          class="tile"
          class:on={pick === icon.name}
          role="radio"
          aria-checked={pick === icon.name}
          title={icon.name}
          onclick={() => (pick = icon.name)}
          ondblclick={() => {
            pick = icon.name;
            choose();
          }}
        >
          <img src="{convertFileSrc(icon.path)}?v={icon.version}" alt="" draggable="false" />
          {#if pick === icon.name}<span class="tick"><Check size={14} strokeWidth={3} /></span>{/if}
        </button>
        {#if current !== icon.name}
          <button
            type="button"
            class="remove"
            title="Delete from the library"
            aria-label="Delete image {icon.name}"
            onclick={(e) => remove(e, icon)}><X size={11} strokeWidth={3} /></button
          >
        {/if}
      </div>
    {/each}
  </div>

  <div class="paste">
    <input
      bind:value={pasted}
      placeholder="Or paste the path of an image, e.g. /home/you/Pictures/cat.png"
      spellcheck="false"
      aria-label="Path of an image"
      onkeydown={(e) => e.key === "Enter" && (e.preventDefault(), importPasted())}
    />
    <button type="button" class="btn" disabled={busy || !pasted.trim()} onclick={importPasted}>Import</button>
  </div>
  {#if error}<p class="err">{error}</p>{/if}

  {#snippet footer()}
    <button
      type="button"
      class="btn ghost letter"
      disabled={pick === null}
      title="No image: the first letter of the name"
      style:--h={h}
      onclick={() => (pick = null)}
    >
      <span class="chip-l">{letter}</span> Use the letter
    </button>
    <button type="button" class="btn" onclick={() => (open = false)}>Back</button>
    <button type="button" class="btn primary" disabled={pick === current} onclick={choose}>Choose</button>
  {/snippet}
</Modal>

<style>
  .grid {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: var(--s2);
    max-height: 380px;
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
    width: 100%;
    aspect-ratio: 1;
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

  .tick {
    position: absolute;
    right: 6px;
    bottom: 6px;
    display: grid;
    place-items: center;
    width: 22px;
    height: 22px;
    border-radius: 50%;
    background: var(--accent);
    color: var(--accent-ink);
  }

  .add {
    align-content: center;
    justify-items: center;
    gap: var(--s2);
    padding: var(--s3);
    border: 1px dashed var(--surface-3);
    background: transparent;
    color: var(--text-faint);
    font: inherit;
    font-size: 11px;
    line-height: 1.3;
    text-align: center;
  }

  .add:hover:not(:disabled) {
    color: var(--text);
    border-color: var(--accent);
  }

  .up {
    display: grid;
    place-items: center;
    width: 40px;
    height: 40px;
    border-radius: 50%;
    background: var(--surface-2);
    color: var(--text-dim);
  }

  .remove {
    position: absolute;
    top: 4px;
    right: 4px;
    display: none;
    place-items: center;
    width: 20px;
    height: 20px;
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

  .paste {
    display: flex;
    gap: var(--s2);
    padding-top: var(--s3);
    border-top: var(--sep) solid var(--border);
  }

  .paste input {
    flex: 1;
  }

  .err {
    color: var(--danger);
  }

  .letter {
    margin-right: auto;
    gap: var(--s2);
    color: var(--text-dim);
  }

  .chip-l {
    display: grid;
    place-items: center;
    width: 18px;
    height: 18px;
    border-radius: 4px;
    background: linear-gradient(160deg, hsl(var(--h) 45% 42%), hsl(calc(var(--h) + 30) 50% 26%));
    color: hsl(var(--h) 70% 92%);
    font-size: 11px;
    font-weight: 700;
  }
</style>
