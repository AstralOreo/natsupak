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

<div class="topbar">
  <button class="nav" disabled={!app.canGoBack} title="Back (Alt+←)" aria-label="Back" onclick={() => app.goBack()}>
    <ArrowLeft size={18} strokeWidth={1.8} />
  </button>
  <button
    class="nav"
    disabled={!app.canGoForward}
    title="Forward (Alt+→)"
    aria-label="Forward"
    onclick={() => app.goForward()}
  >
    <ArrowRight size={18} strokeWidth={1.8} />
  </button>
</div>

<style>
  .topbar {
    display: flex;
    align-items: center;
    gap: 2px;
    height: 36px;
    padding: 0 var(--s3);
    border-bottom: 1px solid var(--border);
    background: var(--bg-fill);
  }

  .nav {
    display: grid;
    place-items: center;
    width: 28px;
    height: 28px;
    padding: 0;
    border: 0;
    border-radius: var(--radius-sm);
    background: transparent;
    color: var(--text-dim);
    cursor: pointer;
  }

  .nav:hover:not(:disabled) {
    background: var(--surface-2);
    color: var(--text);
  }

  .nav:disabled {
    color: var(--text-faint);
    opacity: 0.5;
    cursor: default;
  }
</style>
