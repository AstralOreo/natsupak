<script lang="ts">
  import { ago, loaderLabel, playtime } from "../lib/format";
  import { app } from "../lib/store.svelte";
  import type { Instance } from "../lib/types";
  import InstanceIcon from "./InstanceIcon.svelte";
  import PlayButton from "./PlayButton.svelte";

  let {
    inst,
    layout = "grid",
    selected = false,
    oncontext,
    onselect,
  }: {
    inst: Instance;
    layout?: "grid" | "list";
    selected?: boolean;
    oncontext?: (e: MouseEvent, inst: Instance) => void;
    /** Ctrl/Shift+click (or any click while a selection exists) selects instead of opening. */
    onselect?: (e: MouseEvent, inst: Instance) => boolean;
  } = $props();

  let busy = $derived(inst.state !== "idle");
</script>

<!-- A card is a link to the instance; the play button is a separate control inside it. -->
<div
  class="card {layout}"
  class:selected
  role="link"
  tabindex="0"
  aria-label="{inst.config.name}, Minecraft {inst.config.minecraft_version}"
  aria-current={selected || undefined}
  onmousedown={(e) => e.shiftKey && e.preventDefault()}
  onclick={(e) => {
    if (onselect?.(e, inst)) return;
    app.openInstance(inst.id);
  }}
  onkeydown={(e) => e.key === "Enter" && e.target === e.currentTarget && app.openInstance(inst.id)}
  oncontextmenu={(e) => {
    e.preventDefault();
    oncontext?.(e, inst);
  }}
>
  {#if layout === "grid"}
    <div class="art">
      <InstanceIcon {inst} fill />
      {#if inst.state === "running"}<span class="badge">Playing</span>{/if}
      <div class="overlay" class:busy><PlayButton {inst} /></div>
    </div>
    <div class="info">
      <h3 title={inst.config.name}>{inst.config.name}</h3>
      <p class="meta dim">{inst.config.minecraft_version} · {loaderLabel(inst.config, false)}</p>
      <p class="last faint">{inst.config.last_played ? `Played ${ago(inst.config.last_played).toLowerCase()}` : "Never played"}</p>
    </div>
  {:else}
    <InstanceIcon {inst} size={40} />
    <div class="text">
      <h3 title={inst.config.name}>{inst.config.name}</h3>
      <p class="meta dim">
        {inst.config.minecraft_version} · {loaderLabel(inst.config)}
        {#if inst.state === "running"}<span class="chip running">Playing</span>{/if}
      </p>
    </div>
    <span class="col dim num">{playtime(inst.config.playtime_secs)}</span>
    <span class="col dim">{ago(inst.config.last_played)}</span>
    <div class="action"><PlayButton {inst} compact /></div>
  {/if}
</div>

<style>
  .card {
    position: relative;
    border-radius: var(--radius-lg);
    background: var(--surface);
    cursor: pointer;
    transition: background 0.12s;
  }

  .card:hover {
    background: var(--surface-2);
  }

  .card.selected {
    background: var(--accent-soft);
    box-shadow: inset 0 0 0 2px var(--accent);
  }

  /* Grid tile ------------------------------------------------------------ */

  .grid {
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }

  .art {
    position: relative;
  }

  .badge {
    position: absolute;
    top: var(--s2);
    left: var(--s2);
    padding: 2px var(--s2);
    border-radius: var(--radius-sm);
    background: var(--ok);
    color: var(--bg);
    font-size: 11px;
    font-weight: 700;
  }

  .overlay {
    position: absolute;
    inset: 0;
    display: flex;
    align-items: flex-end;
    justify-content: center;
    padding: var(--s3);
    background: linear-gradient(180deg, transparent 45%, rgb(0 0 0 / 0.6));
    opacity: 0;
    transition: opacity 0.15s;
  }

  .card:hover .overlay,
  .card:focus-within .overlay,
  .overlay.busy {
    opacity: 1;
  }

  .overlay :global(.play) {
    width: 100%;
    min-width: 0;
  }

  .info {
    display: grid;
    gap: 2px;
    padding: var(--s2) var(--s3) var(--s3);
    min-width: 0;
  }

  h3 {
    font-size: 14px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .meta {
    display: flex;
    align-items: center;
    gap: var(--s2);
    font-size: 12px;
  }

  .last {
    font-size: 11px;
  }

  /* List row ------------------------------------------------------------- */

  .list {
    display: grid;
    grid-template-columns: auto 1fr 150px 120px auto;
    align-items: center;
    gap: var(--s3);
    padding: var(--s2) var(--s3);
    border-radius: var(--radius);
    border-bottom: var(--sep) solid var(--border);
  }

  .text {
    display: grid;
    gap: 2px;
    min-width: 0;
  }

  .col {
    font-size: 12px;
  }

  @media (max-width: 700px) {
    .list {
      grid-template-columns: auto 1fr auto;
    }

    .list .col {
      display: none;
    }
  }
</style>
