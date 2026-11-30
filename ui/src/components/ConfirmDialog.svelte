<script lang="ts">
  // The in-app confirmation (lib/confirm.svelte.ts). Escape, the close
  // button and Cancel all answer "no".
  import { TriangleAlert } from "@lucide/svelte";
  import { confirmStore } from "../lib/confirm.svelte";
  import Modal from "./Modal.svelte";

  let open = $state(false);
  // Kept while the dialog closes, so its text doesn't vanish first.
  let shown = $state<NonNullable<typeof confirmStore.current> | null>(null);

  $effect(() => {
    const c = confirmStore.current;
    if (c) {
      shown = c;
      open = true;
    } else {
      open = false;
    }
  });
</script>

<Modal bind:open title={shown?.title ?? ""} width={440} onclose={() => confirmStore.finish(false)}>
  {#if shown}
    <div class="msg">
      {#if shown.kind === "warning"}<span class="warn"><TriangleAlert size={18} /></span>{/if}
      <p>{shown.message}</p>
    </div>
  {/if}

  {#snippet footer()}
    <button class="btn ghost" type="button" onclick={() => confirmStore.finish(false)}>
      {shown?.cancelLabel ?? "Cancel"}
    </button>
    <button class="btn primary" type="button" onclick={() => confirmStore.finish(true)}>
      {shown?.okLabel ?? "OK"}
    </button>
  {/snippet}
</Modal>

<style>
  .msg {
    display: flex;
    gap: var(--s3);
    align-items: flex-start;
  }
  .warn {
    flex: none;
    display: grid;
    place-items: center;
    width: 32px;
    height: 32px;
    border-radius: 50%;
    background: var(--accent-soft);
    color: var(--accent);
  }
  p {
    margin: 0;
    padding-top: 6px;
    color: var(--text-dim);
    line-height: 1.45;
    /* Instance lists use line breaks; long file names must wrap. */
    white-space: pre-line;
    overflow-wrap: anywhere;
  }
</style>
