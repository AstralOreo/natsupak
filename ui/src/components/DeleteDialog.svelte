<script lang="ts">
  // Confirmation for deleting an instance (see actions.deleteInstance).
  import { app } from "../lib/store.svelte";
  import Modal from "./Modal.svelte";

  let open = $state(false);
  let req = $state<NonNullable<typeof app.deleteRequest>>(null as never);

  $effect(() => {
    if (app.deleteRequest) {
      req = app.deleteRequest;
      open = true;
    }
  });

  function finish(ok: boolean) {
    const r = app.deleteRequest;
    if (!r) return;
    app.deleteRequest = null;
    open = false;
    r.resolve(ok);
  }
</script>

<Modal bind:open title="Delete Instance" width={420} onclose={() => finish(false)}>
  {#if req}
    <p class="text">
      Are you sure you want to delete <b>'{req.inst.config.name}'</b>?<br />
      All saved games will be deleted as well.
    </p>
  {/if}

  {#snippet footer()}
    <button class="btn ghost" type="button" onclick={() => finish(false)}>Cancel</button>
    <button class="btn primary" type="button" onclick={() => finish(true)}>Delete</button>
  {/snippet}
</Modal>

<style>
  .text {
    color: var(--text-dim);
    line-height: 1.6;
  }

  .text b {
    color: var(--text);
    font-weight: 600;
  }
</style>
