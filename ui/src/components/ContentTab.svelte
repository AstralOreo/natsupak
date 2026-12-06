<script lang="ts">
  import { convertFileSrc } from "@tauri-apps/api/core";
  import { Earth, FolderOpen, Image, Palette, RefreshCw, Search, Sparkles } from "@lucide/svelte";
  import { openFolder } from "../lib/actions";
  import { browse } from "../lib/browse.svelte";
  import { api, message } from "../lib/api";
  import { ago, bytes } from "../lib/format";
  import { app } from "../lib/store.svelte";
  import type { Content, FileEntry, Instance } from "../lib/types";
  import Lightbox from "./Lightbox.svelte";

  type ContentKind = "resourcepacks" | "shaders" | "worlds" | "screenshots";

  let { inst, kind }: { inst: Instance; kind: ContentKind } = $props();

  let content = $state<Content | null>(null);
  let error = $state<string | null>(null);
  let query = $state("");

  async function load() {
    try {
      content = await api.listContent(inst.id);
      error = null;
    } catch (e) {
      error = message(e);
    }
  }
  load();

  // New worlds and screenshots appear after a session.
  let wasActive = false;
  $effect(() => {
    const active = inst.state !== "idle";
    if (wasActive && !active) load();
    wasActive = active;
  });

  const info = {
    resourcepacks: {
      noun: "resource packs",
      icon: Palette,
      empty: "Drop .zip resource packs into the folder, or pick them in game under Options → Resource Packs.",
    },
    shaders: {
      noun: "shader packs",
      icon: Sparkles,
      empty: "Shaders need a loader such as Iris or OptiFine. Drop shader .zip files into the folder.",
    },
    worlds: { noun: "worlds", icon: Earth, empty: "No worlds yet. Worlds you create in game appear here." },
    screenshots: { noun: "screenshots", icon: Image, empty: "Press F2 in game to take a screenshot." },
  } as const;

  let meta = $derived(info[kind]);
  let all = $derived.by((): FileEntry[] => {
    if (!content) return [];
    return {
      resourcepacks: content.resource_packs,
      shaders: content.shader_packs,
      worlds: content.worlds,
      screenshots: content.screenshots,
    }[kind];
  });
  let dir = $derived.by(() => {
    if (!content) return "";
    return {
      resourcepacks: content.dirs.resource_packs,
      shaders: content.dirs.shader_packs,
      worlds: content.dirs.worlds,
      screenshots: content.dirs.screenshots,
    }[kind];
  });
  let shown = $derived.by(() => {
    const q = query.trim().toLowerCase();
    return q ? all.filter((f) => f.name.toLowerCase().includes(q)) : all;
  });

  const secs = (e: FileEntry) => Math.floor(e.modified / 1000);
  // Screenshots open in the app's viewer (arrows between them); "Open" there
  // hands one to the desktop's image viewer.
  let shots = $derived(shown.slice(0, 120));
  let viewing = $state<number | null>(null);
</script>

<svelte:window onfocus={load} />

<div class="content">
  <div class="toolbar">
    <label class="search">
      <Search size={15} />
      <input type="search" placeholder="Search {meta.noun}" bind:value={query} aria-label="Search {meta.noun}" />
    </label>
    <span class="dim num">{all.length} {meta.noun}</span>
    <span class="grow"></span>
    <button class="btn ghost icon" title="Refresh" aria-label="Refresh" onclick={load}><RefreshCw size={15} /></button>
    <button class="btn" disabled={!dir} onclick={() => openFolder(dir)}><FolderOpen size={15} /> Open folder</button>
    {#if kind === "resourcepacks" || kind === "shaders"}
      <button
        class="btn primary"
        onclick={() => browse.openFor(inst.id, kind === "resourcepacks" ? "resourcepack" : "shader")}
      >
        <Search size={15} /> Find more on Modrinth
      </button>
    {/if}
  </div>

  {#if error}
    <p class="err">{error}</p>
  {:else if content && all.length === 0}
    <div class="empty">
      <meta.icon size={40} strokeWidth={1.3} />
      <h2>No {meta.noun}</h2>
      <p>{meta.empty}</p>
    </div>
  {:else if content && kind === "screenshots"}
    <div class="shots">
      {#each shots as s, i (s.path)}
        <button class="shot" title="{s.name}, {bytes(s.size)}" onclick={() => (viewing = i)}>
          <img src={convertFileSrc(s.path)} alt={s.name} loading="lazy" />
          <span class="cap">{ago(secs(s))}</span>
        </button>
      {/each}
    </div>
    {#if shown.length > 120}<p class="faint">Showing the newest 120 of {shown.length}.</p>{/if}
    <Lightbox
      images={shots.map((s) => ({ src: convertFileSrc(s.path), title: s.name, caption: `${ago(secs(s))} · ${bytes(s.size)}` }))}
      bind:index={viewing}
      onopen={(i) => api.openPath(shots[i].path).catch((e) => app.error(message(e)))}
    />
  {:else if content}
    <div class="table" role="table" aria-label={meta.noun}>
      <div class="row head" role="row">
        <span role="columnheader">Name</span>
        <span role="columnheader" class="c-date">{kind === "worlds" ? "Last played" : "Added"}</span>
        <span role="columnheader" class="c-size num">Size</span>
      </div>
      {#each shown as f (f.path)}
        <div class="row" role="row">
          <span class="name" role="cell">
            <span class="thumb"><meta.icon size={18} strokeWidth={1.6} /></span>
            <span class="text" title={f.name}>{f.name}</span>
          </span>
          <span class="c-date dim" role="cell">{ago(secs(f))}</span>
          <span class="c-size dim num" role="cell">{kind === "worlds" ? "" : bytes(f.size)}</span>
        </div>
      {:else}
        <p class="none dim">Nothing matches “{query}”.</p>
      {/each}
    </div>
  {/if}
</div>

<style>
  .content {
    display: grid;
    align-content: start;
    gap: var(--s3);
  }

  .toolbar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--s2) var(--s3);
  }

  .grow {
    flex: 1;
  }

  .search {
    display: flex;
    align-items: center;
    gap: var(--s2);
    width: min(280px, 100%);
    height: 32px;
    padding: 0 var(--s3);
    border-radius: var(--radius);
    background: var(--surface);
    color: var(--text-faint);
  }

  .search:focus-within {
    box-shadow: inset 0 0 0 1px var(--accent);
  }

  .search input {
    flex: 1;
    height: 100%;
    padding: 0;
    border: 0;
    background: transparent;
    outline: none;
  }

  .table {
    border-radius: var(--radius-lg);
    background: var(--surface);
    overflow: hidden;
  }

  .row {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 140px 80px;
    align-items: center;
    gap: var(--s3);
    min-height: 48px;
    padding: var(--s1) var(--s4);
    border-top: 1px solid var(--border);
  }

  .row:hover:not(.head) {
    background: var(--surface-2);
  }

  .row.head {
    min-height: 40px;
    border-top: 0;
    color: var(--text-faint);
    font-size: 12px;
    font-weight: 600;
  }

  .name {
    display: flex;
    align-items: center;
    gap: var(--s3);
    min-width: 0;
  }

  .thumb {
    flex: none;
    display: grid;
    place-items: center;
    width: 32px;
    height: 32px;
    border-radius: var(--radius);
    background: var(--surface-3);
    color: var(--text-dim);
  }

  .text {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-weight: 500;
  }

  .c-date,
  .c-size {
    font-size: 12px;
  }

  .c-size {
    text-align: right;
  }

  .shots {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(200px, 1fr));
    gap: var(--s3);
  }

  .shot {
    position: relative;
    padding: 0;
    border: 0;
    border-radius: var(--radius);
    overflow: hidden;
    background: var(--surface-2);
    aspect-ratio: 16 / 9;
    cursor: zoom-in;
  }

  .shot img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
  }

  .cap {
    position: absolute;
    left: 0;
    right: 0;
    bottom: 0;
    padding: var(--s4) var(--s2) var(--s1);
    background: linear-gradient(transparent, rgb(0 0 0 / 0.65));
    color: #fff;
    font-size: 11px;
    text-align: left;
    opacity: 0;
    transition: opacity 0.15s;
  }

  .shot:hover .cap {
    opacity: 1;
  }

  .none {
    padding: var(--s4);
    border-top: 1px solid var(--border);
  }

  .empty {
    justify-items: center;
    text-align: center;
    max-width: none;
    margin: var(--s6) auto;
  }

  .empty p {
    max-width: 52ch;
  }

  .err {
    color: var(--danger);
  }

  @media (max-width: 620px) {
    .row {
      grid-template-columns: minmax(0, 1fr) 110px;
    }

    .c-size {
      display: none;
    }
  }
</style>
