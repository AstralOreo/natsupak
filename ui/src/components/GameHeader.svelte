<script lang="ts">
  import type { Snippet } from "svelte";
  import { app } from "../lib/store.svelte";

  // The game page header shared by the instance list and the mod browser,
  // like CurseForge's: the game's name with page actions, then the tab strip.
  let { active, actions }: { active: "instances" | "browse"; actions?: Snippet } = $props();

  const tabs = [
    { view: "instances", label: "My Instances" },
    { view: "browse", label: "Browse Mods" },
  ] as const;
</script>

<header class="game-header">
  <div class="head">
    <h1>Minecraft</h1>
    <span class="sep" aria-hidden="true"></span>
    <div class="actions">{@render actions?.()}</div>
  </div>
  <nav class="tabs" aria-label="Minecraft">
    {#each tabs as t (t.view)}
      <button
        class:on={active === t.view}
        aria-current={active === t.view ? "page" : undefined}
        onclick={() => app.go({ view: t.view })}>{t.label}</button
      >
    {/each}
  </nav>
</header>

<style>
  .game-header {
    display: grid;
    gap: 12px;
    padding: var(--page-top) var(--page-x) 0;
  }

  .head {
    display: flex;
    align-items: center;
    gap: 20px;
    min-height: 36px;
  }

  h1 {
    font-size: 24px;
    line-height: 32px;
    white-space: nowrap;
  }

  .sep {
    align-self: stretch;
    width: 1px;
    min-height: 36px;
    background: var(--border);
  }

  .actions {
    display: flex;
    flex: 1;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--s2);
    min-width: 0;
  }

  /* CurseForge's tab strip: 18px labels, a divider under the row, the open
     tab underlined by a 2px accent line that grows from the centre. */
  .tabs {
    display: flex;
    gap: 12px;
    border-bottom: 1px solid var(--border);
  }

  .tabs button {
    position: relative;
    padding: 4px 16px 8px;
    border: 0;
    background: transparent;
    color: var(--text-faint);
    font: inherit;
    font-size: 18px;
    line-height: 24px;
    white-space: nowrap;
    cursor: pointer;
    transition: color 0.15s;
  }

  .tabs button::before {
    content: "";
    position: absolute;
    left: 0;
    right: 0;
    bottom: 0;
    width: 0;
    height: 2px;
    margin: auto;
    background: var(--accent);
    transition: width 0.15s ease-in;
  }

  .tabs button:hover,
  .tabs button.on {
    color: var(--text);
  }

  .tabs button.on::before {
    width: 100%;
  }
</style>
