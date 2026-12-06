<script lang="ts">
  // The bar above every page: back and forward through the pages visited.
  // Also driven by Alt+←/→ (see native.ts) and the mouse's side buttons.
  import { ArrowLeft, ArrowRight } from "@lucide/svelte";
  import { app } from "../lib/store.svelte";

  /** A key-binding field waiting for a mouse button gets the side buttons. */
  const bindingListens = () => !!document.querySelector(".bind .key.listening");

  function mouse(e: MouseEvent) {
    if (e.button !== 3 && e.button !== 4) return;
    if (bindingListens()) return;
    e.preventDefault();
    if (e.button === 3) app.goBack();
    else app.goForward();
  }

  $effect(() => {
    const back = () => app.goBack();
    const forward = () => app.goForward();
    window.addEventListener("app:back", back);
    window.addEventListener("app:forward", forward);
    return () => {
      window.removeEventListener("app:back", back);
      window.removeEventListener("app:forward", forward);
    };
  });
</script>

<svelte:window onmouseup={mouse} />

<!-- CurseForge's title bar, inside the system frame: logo and wordmark, then
     back and forward. -->
<div class="topbar">
  <span class="logo">
    <img src="/logo.svg" alt="" draggable="false" />
    <span class="wordmark brand">Natsu<span>pak</span></span>
  </span>
  <nav class="arrows" aria-label="History">
    <button class="nav" disabled={!app.canGoBack} title="Back (Alt+←)" aria-label="Back" onclick={() => app.goBack()}>
      <ArrowLeft size={20} strokeWidth={1.8} />
    </button>
    <button
      class="nav"
      disabled={!app.canGoForward}
      title="Forward (Alt+→)"
      aria-label="Forward"
      onclick={() => app.goForward()}
    >
      <ArrowRight size={20} strokeWidth={1.8} />
    </button>
  </nav>
</div>

<style>
  .topbar {
    grid-area: title;
    display: flex;
    align-items: center;
    height: 30px;
    background:
      linear-gradient(90deg, var(--rail) 0%, color-mix(in srgb, var(--rail) 47%, transparent) 57%, transparent 108%),
      color-mix(in srgb, var(--text) 5%, var(--bg-fill));
  }

  .logo {
    display: flex;
    align-items: center;
    gap: 6px;
    height: 30px;
    padding: 5px 12px;
  }

  .logo img {
    width: 20px;
    height: 20px;
  }

  .wordmark {
    color: var(--text);
    font-size: 17px;
    font-weight: 600;
    line-height: 1;
  }

  .wordmark span {
    color: #c0283a;
  }

  :global(:root:not([data-scheme="light"])) .wordmark span {
    color: #f6a1a8;
  }

  .arrows {
    display: flex;
  }

  .nav {
    display: grid;
    place-items: center;
    width: 30px;
    height: 30px;
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--text-dim);
    cursor: pointer;
  }

  .nav:hover:not(:disabled) {
    background: var(--surface-3);
    color: var(--text);
  }

  .nav:disabled {
    opacity: 0.4;
    cursor: default;
  }
</style>
