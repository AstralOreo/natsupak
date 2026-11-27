<script lang="ts">
  import { Play, Square } from "@lucide/svelte";
  import { stageLabel } from "../lib/format";
  import { app } from "../lib/store.svelte";
  import type { Instance } from "../lib/types";

  // Play → (fills like a horizon while preparing) → Stop.
  let { inst, compact = false }: { inst: Instance; compact?: boolean } = $props();

  let task = $derived(app.taskFor(inst.id));
  let pct = $derived.by(() => {
    if (!task) return 0;
    if (task.total_bytes > 0) return Math.min(100, (task.done_bytes / task.total_bytes) * 100);
    if (task.total_files > 0) return Math.min(100, (task.done_files / task.total_files) * 100);
    return 0;
  });
  let stage = $derived(task ? (stageLabel[task.stage] ?? task.stage) : "Starting");

  function click(e: MouseEvent) {
    e.stopPropagation();
    if (inst.state === "idle") app.play(inst.id);
    else app.stop(inst.id);
  }
</script>

{#if inst.state === "preparing"}
  <button
    class="play preparing"
    class:compact
    onclick={click}
    title="Cancel launch"
    aria-label="Preparing {inst.config.name}, {Math.round(pct)}%. Click to cancel."
  >
    <span class="fill" style:width="{pct}%"></span>
    {#if compact}
      <span class="label num">{Math.round(pct)}%</span>
    {:else}
      <span class="label">
        <span class="stage">{stage}</span>
        <span class="num">{Math.round(pct)}%</span>
      </span>
      <span class="label hover">Cancel</span>
    {/if}
  </button>
{:else if inst.state === "running"}
  <button class="play running" class:compact onclick={click} aria-label="Stop {inst.config.name}">
    <Square size={compact ? 12 : 14} fill="currentColor" />
    {#if !compact}Stop{/if}
  </button>
{:else}
  <button class="play" class:compact onclick={click} aria-label="Play {inst.config.name}">
    <Play size={compact ? 13 : 15} fill="currentColor" />
    {#if !compact}Play{/if}
  </button>
{/if}

<style>
  .play {
    position: relative;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: var(--s2);
    min-width: 120px;
    height: 36px;
    padding: 0 var(--s4);
    border: 0;
    border-radius: var(--radius);
    background: var(--accent);
    color: var(--accent-ink);
    font: inherit;
    font-size: 14px;
    font-weight: 600;
    cursor: pointer;
    overflow: hidden;
    isolation: isolate;
  }

  .play:hover {
    background: var(--accent-hover);
  }

  .play.compact {
    min-width: 0;
    width: 30px;
    height: 30px;
    padding: 0;
    border-radius: 50%;
    font-size: 11px;
  }

  .play.running,
  .play.running:hover {
    background: var(--surface-2);
    color: var(--danger);
    box-shadow: inset 0 0 0 1px var(--danger);
  }

  /* The horizon: an empty track that fills with sunset as files arrive. */
  .play.preparing,
  .play.preparing:hover {
    background: var(--surface-3);
    color: var(--text);
  }

  .play.preparing.compact {
    width: 42px;
    border-radius: 15px;
  }

  .fill {
    position: absolute;
    inset: 0 auto 0 0;
    z-index: -1;
    background: var(--horizon);
    transition: width 0.35s ease-out;
  }

  .label {
    display: inline-flex;
    gap: var(--s2);
    font-size: 12px;
    text-shadow: 0 0 6px var(--surface-3);
  }

  .stage {
    font-weight: 500;
  }

  .label.hover {
    display: none;
  }

  .play.preparing:not(.compact):hover .label {
    display: none;
  }

  .play.preparing:not(.compact):hover .label.hover {
    display: inline-flex;
  }
</style>
