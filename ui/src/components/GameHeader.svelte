<script lang="ts">
  import type { Snippet } from "svelte";
  import { app } from "../lib/store.svelte";

  // Top bar shared by the instance list and the mod browser: big text tabs
  // on the left, page actions on the right.
  let { active, actions }: { active: "instances" | "browse"; actions?: Snippet } = $props();

  const tabs = [
    { view: "instances", label: "My Instances" },
    { view: "browse", label: "Browse Mods" },
  ] as const;
</script>

<header class="game-header">
  <nav class="tabs" aria-label="Minecraft">
    {#each tabs as t (t.view)}
      <button
        class:on={active === t.view}
        aria-current={active === t.view ? "page" : undefined}
        onclick={() => app.go({ view: t.view })}>{t.label}</button
      >
    {/each}
  </nav>
  <div class="actions">{@render actions?.()}</div>
</header>

<style>
  .game-header {
    display: flex;
    align-items: stretch;
    justify-content: space-between;
    gap: var(--s4);
    min-height: 56px;
    padding: 0 var(--s5);
    border-bottom: 1px solid var(--border);
    background: var(--bg-fill);
  }

  .tabs {
    display: flex;
    gap: var(--s5);
  }

  .tabs button {
    position: relative;
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--text-dim);
    font: inherit;
    font-family: var(--font-brand);
    font-size: 16px;
    font-weight: 600;
    white-space: nowrap;
    cursor: pointer;
  }

  .tabs button:hover,
  .tabs button.on {
    color: var(--text);
  }

  .tabs button.on::after {
    content: "";
    position: absolute;
    left: 0;
    right: 0;
    bottom: -1px;
    height: 3px;
    border-radius: 3px 3px 0 0;
    background: var(--accent);
  }

  .actions {
    display: flex;
    align-items: center;
    gap: var(--s2);
  }

  @media (max-width: 620px) {
    .tabs {
      gap: var(--s4);
    }

    .tabs button {
      font-size: 14px;
    }
  }
</style>
