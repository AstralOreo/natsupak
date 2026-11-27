<script lang="ts" module>
  export interface MenuItem {
    label: string;
    run: () => void;
    danger?: boolean;
    disabled?: boolean;
  }
</script>

<script lang="ts">
  let {
    x,
    y,
    items,
    onclose,
  }: { x: number; y: number; items: MenuItem[]; onclose: () => void } = $props();

  let menu: HTMLDivElement | undefined = $state();

  // Keep the menu inside the window.
  let pos = $derived.by(() => {
    const w = 200;
    const h = items.length * 30 + 8;
    return { left: Math.min(x, window.innerWidth - w - 8), top: Math.min(y, window.innerHeight - h - 8) };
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
<div class="scrim" onclick={onclose} oncontextmenu={(e) => (e.preventDefault(), onclose())}></div>
<div class="menu" role="menu" bind:this={menu} style:left="{pos.left}px" style:top="{pos.top}px">
  {#each items as item (item.label)}
    <button
      role="menuitem"
      class:danger={item.danger}
      disabled={item.disabled}
      onclick={() => {
        onclose();
        item.run();
      }}>{item.label}</button
    >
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
    min-width: 200px;
    padding: var(--s1);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--surface);
    box-shadow: 0 10px 30px rgb(0 0 0 / 0.3);
  }

  button {
    height: 30px;
    padding: 0 var(--s3);
    border: 0;
    border-radius: var(--radius-sm);
    background: transparent;
    color: var(--text);
    font: inherit;
    text-align: left;
    cursor: pointer;
  }

  button:hover:not(:disabled),
  button:focus-visible {
    background: var(--surface-2);
    outline: none;
  }

  button:disabled {
    opacity: 0.45;
    cursor: default;
  }

  .danger {
    color: var(--danger);
  }
</style>
