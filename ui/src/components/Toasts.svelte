<script lang="ts">
  import { X } from "@lucide/svelte";
  import { app } from "../lib/store.svelte";
  import CopyButton from "./CopyButton.svelte";
</script>

<div class="toasts" role="status" aria-live="polite">
  {#each app.toasts as t (t.id)}
    <div class="toast" class:error={t.kind === "error"}>
      <p>{t.text}</p>
      {#if t.action}
        {@const action = t.action}
        <button
          class="btn"
          onclick={() => {
            action.run();
            app.dismiss(t.id);
          }}>{action.label}</button
        >
      {/if}
      {#if t.kind === "error"}<CopyButton text={t.text} label="Copy message" />{/if}
      <button class="btn ghost icon" aria-label="Dismiss" onclick={() => app.dismiss(t.id)}>
        <X size={14} />
      </button>
    </div>
  {/each}
</div>

<style>
  .toasts {
    position: fixed;
    right: var(--s4);
    bottom: var(--s4);
    z-index: 100;
    display: grid;
    gap: var(--s2);
    width: min(420px, calc(100vw - 100px));
  }

  .toast {
    display: flex;
    align-items: center;
    gap: var(--s2);
    padding: var(--s2) var(--s2) var(--s2) var(--s3);
    border: 1px solid var(--border);
    border-left: 3px solid var(--accent);
    border-radius: var(--radius);
    background: var(--surface);
    box-shadow: 0 6px 24px rgb(0 0 0 / 0.25);
  }

  .toast.error {
    border-left-color: var(--danger);
  }

  p {
    flex: 1;
    overflow-wrap: anywhere;
  }
</style>
