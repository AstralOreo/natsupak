<script lang="ts">
  import { X } from "@lucide/svelte";
  import type { Snippet } from "svelte";

  // Native <dialog>: focus trapping, Escape to close and inert background for free.
  let {
    open = $bindable(false),
    title,
    width = 440,
    children,
    footer,
    onclose,
  }: {
    open?: boolean;
    title: string;
    width?: number;
    children: Snippet;
    footer?: Snippet;
    onclose?: () => void;
  } = $props();

  let dialog: HTMLDialogElement | undefined = $state();

  $effect(() => {
    if (!dialog) return;
    if (open && !dialog.open) dialog.showModal();
    if (!open && dialog.open) dialog.close();
  });
</script>

<dialog
  bind:this={dialog}
  style:width="{width}px"
  onclose={() => {
    open = false;
    onclose?.();
  }}
>
  {#if open}
    <button type="button" class="x" aria-label="Close" onclick={() => (open = false)}><X size={16} /></button>
    <h2>{title}</h2>
    <div class="body">{@render children()}</div>
    {#if footer}
      <div class="footer">{@render footer()}</div>
    {/if}
  {/if}
</dialog>

<style>
  dialog {
    max-width: calc(100vw - 48px);
    padding: var(--s5);
    border: 1px solid var(--border);
    border-radius: var(--radius-lg);
    background: var(--surface);
    color: var(--text);
    box-shadow: 0 20px 60px rgb(0 0 0 / 0.35);
  }

  dialog::backdrop {
    background: rgb(10 12 20 / 0.55);
  }

  .x {
    position: absolute;
    top: var(--s2);
    right: var(--s2);
    display: grid;
    place-items: center;
    width: 26px;
    height: 26px;
    padding: 0;
    border: 0;
    border-radius: var(--radius-sm);
    background: transparent;
    color: var(--text-faint);
    cursor: pointer;
  }

  .x:hover {
    background: var(--surface-2);
    color: var(--text);
  }

  .body {
    display: grid;
    gap: var(--s4);
    margin-top: var(--s4);
  }

  .footer {
    display: flex;
    justify-content: flex-end;
    gap: var(--s2);
    margin-top: var(--s5);
  }
</style>
