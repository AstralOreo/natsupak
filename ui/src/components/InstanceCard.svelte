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
    oncheck,
  }: {
    inst: Instance;
    layout?: "grid" | "list";
    selected?: boolean;
    oncontext?: (e: MouseEvent, inst: Instance) => void;
    /** Ctrl/Shift+click (or any click while a selection exists) selects instead of opening. */
    onselect?: (e: MouseEvent, inst: Instance) => boolean;
    /** The tile's selection box was clicked (shown on hover when given). */
    oncheck?: (e: MouseEvent, inst: Instance) => void;
  } = $props();

  let busy = $derived(inst.state !== "idle");
</script>

<!-- A card is a link to the instance; the play button is a separate control inside it. -->
<div
  class="card {layout}"
  class:selected
  class:busy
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
    <!-- CurseForge's tile: the full square art, version boxes in its top
         corner, and a 72px info strip below it that slides up over the art on
         hover to show Play. -->
    <div class="art"><InstanceIcon {inst} fill /></div>
    <div class="strip-space" aria-hidden="true"></div>
    <div class="boxes">
      <span class="box num">{inst.config.minecraft_version}</span>
      {#if inst.config.loader}<span class="box">{loaderLabel(inst.config, false)}</span>{/if}
    </div>
    {#if oncheck}
      <div class="check-wrap">
        <input
          type="checkbox"
          class="check"
          checked={selected}
          aria-label="Select {inst.config.name}"
          onclick={(e) => {
            e.stopPropagation();
            oncheck(e, inst);
          }}
        />
      </div>
    {/if}
    <div class="bottom">
      <div class="content">
        <h3 title={inst.config.name}>{inst.config.name}</h3>
        <p class="sub">
          {inst.config.last_played ? `Played ${ago(inst.config.last_played).toLowerCase()}` : "Never played"}
        </p>
        <div class="play-row"><PlayButton {inst} /></div>
      </div>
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
    cursor: pointer;
  }

  /* Grid tile ------------------------------------------------------------ */

  .card.grid {
    display: flex;
    flex-direction: column;
    overflow: hidden;
    font-size: 14px;
    background: var(--surface);
  }

  .card.grid.selected {
    box-shadow: 0 0 0 2px var(--accent);
  }

  .art {
    opacity: 0.85;
    transition: opacity 50ms;
  }

  .card.grid:hover .art {
    opacity: 1;
  }

  .strip-space {
    height: 72px;
  }

  .boxes {
    position: absolute;
    top: 0;
    right: 0;
    display: flex;
    justify-content: flex-end;
    gap: 3px;
    max-width: 100%;
    padding: 3px;
  }

  .box {
    position: relative;
    height: 28px;
    padding: 4px 8px;
    color: var(--text);
    font-size: 14px;
    line-height: 20px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    isolation: isolate;
  }

  .box::before {
    content: "";
    position: absolute;
    inset: 0;
    z-index: -1;
    background: var(--rail);
    opacity: 0.8;
  }

  /* The selection box fades in on hover, over a shade at the top. */
  .check-wrap {
    position: absolute;
    top: 0;
    left: 0;
    right: 0;
    padding: 12px;
    background: linear-gradient(180deg, var(--rail) 0%, transparent 100%);
    opacity: 0;
    transition: opacity 0.2s;
  }

  .card.grid:hover .check-wrap,
  .card.grid.selected .check-wrap {
    opacity: 1;
  }

  .check {
    appearance: none;
    display: grid;
    place-items: center;
    width: 20px;
    height: 20px;
    margin: 0;
    padding: 0;
    border: 1px solid var(--text-dim);
    background: color-mix(in srgb, var(--rail) 60%, transparent);
    cursor: pointer;
  }

  .check:checked {
    border-color: var(--accent);
    background: var(--accent);
  }

  .check:checked::after {
    content: "";
    width: 5px;
    height: 10px;
    margin-top: -2px;
    border: solid var(--accent-ink);
    border-width: 0 2px 2px 0;
    transform: rotate(45deg);
  }

  .bottom {
    position: absolute;
    left: 0;
    right: 0;
    bottom: 0;
    overflow: hidden;
  }

  /* Name and subtitle fill the 72px strip; the 50px Play row hangs below
     the edge until hovered. */
  .content {
    padding: 12px 12px 0;
    background: var(--surface);
    transform: translateY(50px);
    transition: transform 0.2s, background 0.15s;
  }

  .card.grid:hover .content,
  .card.grid:focus-within .content,
  .card.grid.busy .content {
    transform: translateY(0);
    background: var(--surface-2);
  }

  h3 {
    color: var(--text);
    font-size: 16px;
    line-height: 24px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .sub {
    margin: 2px 0 14px;
    color: var(--text-dim);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .play-row {
    display: flex;
    align-items: center;
    height: 50px;
    padding-bottom: 12px;
  }

  .play-row :global(.play) {
    width: 100%;
    min-width: 0;
  }

  /* List row ------------------------------------------------------------- */

  .list {
    display: grid;
    grid-template-columns: auto 1fr 150px 120px auto;
    align-items: center;
    gap: var(--s3);
    min-height: 64px;
    padding: var(--s2) var(--s3);
    background: var(--surface);
    transition: background 0.12s;
  }

  .list:hover {
    background: var(--surface-2);
  }

  .list.selected {
    background: var(--accent-soft);
    box-shadow: inset 4px 0 0 var(--accent);
  }

  .text {
    display: grid;
    min-width: 0;
  }

  .meta {
    display: flex;
    align-items: center;
    gap: var(--s2);
  }

  .col {
    font-size: 14px;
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
