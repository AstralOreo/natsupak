<script lang="ts">
  import { Download, House, LayoutGrid, Search, Settings } from "@lucide/svelte";
  import { app, type View } from "../lib/store.svelte";
  import Avatar from "./Avatar.svelte";

  const items: { view: View; label: string; icon: typeof House }[] = [
    { view: "home", label: "Home", icon: House },
    { view: "instances", label: "Instances", icon: LayoutGrid },
    { view: "browse", label: "Browse mods", icon: Search },
    { view: "downloads", label: "Downloads", icon: Download },
  ];

  let current = $derived(
    app.route.view === "instance" ? "instances" : app.route.view === "project" ? "browse" : app.route.view,
  );
  let busy = $derived(app.activeTasks.length);
</script>

<nav class="rail" aria-label="Main">
  <img class="logo" src="/logo.svg" alt="Natsupak" draggable="false" />

  {#each items as item (item.view)}
    <button
      class="item"
      class:active={current === item.view}
      title={item.label}
      aria-label={item.label}
      aria-current={current === item.view ? "page" : undefined}
      onclick={() => app.go({ view: item.view })}
    >
      <item.icon size={20} strokeWidth={1.8} />
      {#if item.view === "downloads" && busy > 0}
        <span class="badge num">{busy}</span>
      {/if}
    </button>
  {/each}

  <span class="spacer"></span>

  <button
    class="item"
    class:active={current === "accounts"}
    title={app.activeAccount ? `Account: ${app.activeAccount.username}` : "Accounts"}
    aria-label="Accounts"
    onclick={() => app.go({ view: "accounts" })}
  >
    <Avatar account={app.activeAccount} size={24} />
  </button>
  <button
    class="item"
    class:active={current === "settings"}
    title="Settings"
    aria-label="Settings"
    onclick={() => app.go({ view: "settings" })}
  >
    <Settings size={20} strokeWidth={1.8} />
  </button>
</nav>

<style>
  .rail {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: var(--s1);
    width: 64px;
    padding: var(--s3) 0;
    background: var(--rail-fill);
  }

  .logo {
    width: 36px;
    height: 36px;
    margin-bottom: var(--s2);
  }

  .logo + .item {
    margin-top: var(--s2);
  }

  .item {
    position: relative;
    display: grid;
    place-items: center;
    width: 42px;
    height: 42px;
    border: 0;
    border-radius: var(--radius);
    background: transparent;
    color: var(--text-dim);
    cursor: pointer;
  }

  .item:hover {
    background: var(--surface);
    color: var(--text);
  }

  .item.active {
    background: var(--surface-2);
    color: var(--text);
  }

  .item.active::before {
    content: "";
    position: absolute;
    left: -11px;
    top: 8px;
    bottom: 8px;
    width: 4px;
    border-radius: 0 3px 3px 0;
    background: var(--accent);
  }

  .badge {
    position: absolute;
    top: 5px;
    right: 4px;
    min-width: 16px;
    height: 16px;
    padding: 0 4px;
    border-radius: 8px;
    background: var(--accent);
    color: var(--accent-ink);
    font-size: 10px;
    box-shadow: 0 0 0 2px var(--rail);
    font-weight: 700;
    line-height: 16px;
  }

  .spacer {
    flex: 1;
  }
</style>
