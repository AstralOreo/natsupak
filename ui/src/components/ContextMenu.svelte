<script lang="ts" module>
  import type { Component } from "svelte";

  export interface MenuItem {
    label: string;
    run: () => void;
    danger?: boolean;
    disabled?: boolean;
    /** A lucide icon shown before the label. */
    icon?: Component<{ size?: number; strokeWidth?: number }>;
    /** Leaves the launcher (opens a folder or a page): shows an arrow at the end. */
    external?: boolean;
    /** Draws a line above this item. */
    divider?: boolean;
  }
</script>

<script lang="ts">
  import { ExternalLink } from "@lucide/svelte";
  import { scrimHandlers } from "../lib/dismiss";

  let {
    x,
    y,
    items,
    onclose,
  }: { x: number; y: number; items: MenuItem[]; onclose: () => void } = $props();

  let menu: HTMLDivElement | undefined = $state();
  // Chosen on release (see lib/dismiss.ts); the click that may follow is ignored.
  let done = false;
  function choose(item: MenuItem) {
    if (done || item.disabled) return;
    done = true;
    onclose();
    item.run();
  }

  // Keep the menu inside the window.
  let pos = $derived.by(() => {
    const w = 230;
    const h = items.length * 34 + items.filter((i) => i.divider).length * 9 + 8;
    // …and never past its top-left corner in a small window.
    return {
      left: Math.max(8, Math.min(x, window.innerWidth - w - 8)),
      top: Math.max(8, Math.min(y, window.innerHeight - h - 8)),
    };
  });

  $effect(() => {
    menu?.querySelector("button")?.focus();
  });
</script>

<svelte:window
  onkeydown={(e) => e.key === "Escape" && onclose()}
  onblur={onclose}
  onresize={onclose}
/>

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="scrim" {...scrimHandlers(onclose)}></div>
<div class="menu" role="menu" bind:this={menu} style:left="{pos.left}px" style:top="{pos.top}px">
  {#each items as item (item.label)}
    {#if item.divider}<hr />{/if}
    <button
      role="menuitem"
      class:danger={item.danger}
      disabled={item.disabled}
      onpointerup={(e) => e.button === 0 && choose(item)}
      onclick={() => choose(item)}
    >
      {#if item.icon}<span class="ico"><item.icon size={17} strokeWidth={1.8} /></span>{/if}
      <span class="label">{item.label}</span>
      {#if item.external}<span class="ext"><ExternalLink size={14} /></span>{/if}
    </button>
  {/each}
</div>

<style>
  .scrim {
    position: fixed;
    inset: 0;
    z-index: 50;
  }

  .menu {
    position: fixed;
    z-index: 51;
    display: grid;
    min-width: 230px;
    padding: var(--s1);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--surface);
    box-shadow: 0 10px 30px rgb(0 0 0 / 0.3);
  }

  hr {
    height: 0;
    margin: 4px var(--s2);
    border: 0;
    border-top: 1px solid var(--border);
  }

  button {
    display: flex;
    align-items: center;
    gap: var(--s3);
    height: 34px;
    padding: 0 var(--s3);
    border: 0;
    border-radius: var(--radius-sm);
    background: transparent;
    color: var(--text);
    font: inherit;
    text-align: left;
    cursor: pointer;
  }

  button + button {
    border-top: var(--sep) solid var(--border);
    border-radius: 0;
  }

  button:hover:not(:disabled),
  button:focus-visible {
    background: var(--surface-2);
    outline: none;
  }

  .ico {
    display: inline-flex;
    flex: none;
    color: var(--text-dim);
  }

  .label {
    flex: 1;
  }

  .ext {
    display: inline-flex;
    color: var(--text-faint);
  }

  .danger .ico {
    color: var(--danger);
  }

  button:disabled {
    opacity: 0.45;
    cursor: default;
  }

  .danger {
    color: var(--danger);
  }
</style>
