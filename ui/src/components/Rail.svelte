<script lang="ts">
  // The side rail, laid out like CurseForge's: Home and the game on top with a
  // "+" (new instance) below them, account, downloads and settings at the
  // bottom.
  import { CircleArrowUp, Download, LogIn, Plus, Settings } from "@lucide/svelte";
  import { app, type View } from "../lib/store.svelte";
  import Avatar from "./Avatar.svelte";
  import NewInstanceDialog from "./NewInstanceDialog.svelte";

  let creating = $state(false);

  let current = $derived.by((): View | "minecraft" => {
    const v = app.route.view;
    if (v === "instances" || v === "instance" || v === "browse" || v === "project") return "minecraft";
    return v;
  });
  let busy = $derived(app.activeTasks.length);

  // A 16×16 grass block, drawn here (green top with a ragged edge over dirt).
  const dirt = [
    [2, 8], [6, 7], [11, 9], [14, 7], [4, 11], [9, 12], [13, 12], [1, 14], [6, 14], [11, 15], [3, 9], [8, 10],
  ];
  const dark = [
    [5, 10], [12, 11], [2, 12], [9, 14], [14, 14], [7, 9],
  ];
</script>

<nav class="rail" aria-label="Main">
  <ul class="games">
    <li>
      <button
        class="game"
        class:active={current === "home"}
        title="Home"
        aria-label="Home"
        aria-current={current === "home" ? "page" : undefined}
        onclick={() => app.go({ view: "home" })}
      >
        <svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 3 2 11.5h3V21h5.5v-6h3v6H19v-9.5h3z" fill="currentColor" /></svg>
      </button>
    </li>
    <li>
      <button
        class="game"
        class:active={current === "minecraft"}
        title="Minecraft"
        aria-label="Minecraft"
        aria-current={current === "minecraft" ? "page" : undefined}
        onclick={() => app.go({ view: "instances" })}
      >
        <svg viewBox="0 0 16 16" shape-rendering="crispEdges" aria-hidden="true">
          <rect width="16" height="16" fill="#8b5a36" />
          {#each dirt as [x, y] (`${x},${y}`)}<rect {x} {y} width="1" height="1" fill="#6b4226" />{/each}
          {#each dark as [x, y] (`${x},${y}`)}<rect {x} {y} width="1" height="1" fill="#a3714a" />{/each}
          <rect width="16" height="4" fill="#5d9e34" />
          <rect x="0" y="4" width="2" height="1" fill="#5d9e34" />
          <rect x="3" y="4" width="3" height="2" fill="#5d9e34" />
          <rect x="7" y="4" width="1" height="1" fill="#5d9e34" />
          <rect x="9" y="4" width="2" height="2" fill="#5d9e34" />
          <rect x="12" y="4" width="1" height="1" fill="#5d9e34" />
          <rect x="14" y="4" width="2" height="2" fill="#5d9e34" />
          <rect x="2" y="1" width="2" height="1" fill="#79c04a" />
          <rect x="8" y="2" width="2" height="1" fill="#79c04a" />
          <rect x="12" y="0" width="2" height="1" fill="#79c04a" />
          <rect x="5" y="3" width="1" height="1" fill="#4a8228" />
          <rect x="11" y="3" width="1" height="1" fill="#4a8228" />
        </svg>
      </button>
    </li>
    <li class="add">
      <button class="add-btn" title="Create instance" aria-label="Create instance" onclick={() => (creating = true)}>
        <Plus size={32} strokeWidth={2} />
      </button>
    </li>
  </ul>

  <ul class="system">
    {#if app.update?.available}
      <li>
        <button
          class="sys new-update"
          title={app.update.ready ? "Update downloaded: restart to use it" : `Natsupak ${app.update.latest} is available`}
          aria-label="Update available"
          onclick={() => app.go({ view: "settings" })}
        >
          <CircleArrowUp size={24} strokeWidth={1.6} />
        </button>
      </li>
    {/if}
    <li>
      <button
        class="sys"
        class:active={current === "accounts"}
        title={app.activeAccount ? `Account: ${app.activeAccount.username}` : "Sign in"}
        aria-label="Accounts"
        onclick={() => app.go({ view: "accounts" })}
      >
        {#if app.activeAccount}
          <Avatar account={app.activeAccount} size={24} />
        {:else}
          <LogIn size={24} strokeWidth={1.6} />
        {/if}
      </button>
    </li>
    <li>
      <button
        class="sys"
        class:active={current === "downloads"}
        title="Downloads"
        aria-label="Downloads"
        onclick={() => app.go({ view: "downloads" })}
      >
        <Download size={24} strokeWidth={1.6} />
        {#if busy > 0}<span class="badge num">{busy}</span>{/if}
      </button>
    </li>
    <li class="settings">
      <button
        class="sys"
        class:active={current === "settings"}
        title="Settings"
        aria-label="Settings"
        onclick={() => app.go({ view: "settings" })}
      >
        <Settings size={24} strokeWidth={1.6} />
      </button>
    </li>
  </ul>
</nav>

<NewInstanceDialog bind:open={creating} />

<style>
  .rail {
    grid-area: rail;
    display: grid;
    grid-template-rows: 1fr auto;
    width: 64px;
    min-height: 0;
    background: var(--rail-fill);
  }

  ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .games {
    overflow: auto;
  }

  .games::-webkit-scrollbar {
    width: 0;
  }

  /* Game entries: 64×56, a 32px picture, an accent bar that grows on the left. */
  .game {
    position: relative;
    display: flex;
    align-items: center;
    justify-content: center;
    width: 64px;
    height: 56px;
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--text-dim);
    cursor: pointer;
  }

  .game svg {
    position: relative;
    z-index: 1;
    width: 32px;
    height: 32px;
  }

  .game::before {
    content: "";
    position: absolute;
    inset: 0;
    background: var(--surface-3);
    opacity: 0;
    transition: opacity 0.2s;
  }

  .game::after {
    content: "";
    position: absolute;
    top: 0;
    bottom: 0;
    left: 0;
    z-index: 1;
    width: 4px;
    height: 0;
    margin: auto;
    background: var(--accent);
    transition: height 0.2s ease-in;
  }

  .game:hover::before {
    opacity: 0.5;
  }

  .game.active {
    color: var(--text);
  }

  .game.active::before {
    opacity: 1;
  }

  .game.active::after {
    height: 56px;
  }

  .add {
    padding: 8px 12px;
  }

  .add-btn {
    display: grid;
    place-items: center;
    width: 40px;
    height: 40px;
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--text-dim);
    cursor: pointer;
  }

  .add-btn:hover {
    background: var(--surface-3);
    color: var(--text);
  }

  /* System entries: 24px icons, 16px apart; the open one becomes a 56px tab. */
  .system {
    display: flex;
    flex-direction: column;
    gap: 16px;
    padding: 8px 0 24px;
  }

  .settings {
    margin-top: 16px;
  }

  .sys {
    position: relative;
    display: flex;
    align-items: center;
    justify-content: center;
    width: 100%;
    height: 32px;
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--text-dim);
    cursor: pointer;
  }

  .sys:hover {
    color: var(--text);
  }

  /* Like CurseForge's update button: the accent color. */
  .sys.new-update {
    color: var(--accent);
  }

  .sys.new-update:hover {
    color: var(--accent-hover);
  }

  .sys.active {
    height: 56px;
    margin: -12px 0;
    background: var(--surface-3);
    color: var(--text);
  }

  .sys.active::before {
    content: "";
    position: absolute;
    top: 0;
    bottom: 0;
    left: 0;
    border-left: 4px solid var(--accent);
  }

  .badge {
    position: absolute;
    top: 0;
    right: 12px;
    min-width: 16px;
    height: 16px;
    padding: 0 4px;
    border-radius: 8px;
    background: var(--accent);
    color: var(--accent-ink);
    font-size: 10px;
    font-weight: 700;
    line-height: 16px;
  }
</style>
