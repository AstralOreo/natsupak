<script lang="ts">
  // The small dialogs behind an instance's context menu: move to a group,
  // clone, change the image. Each opens for `target` when its flag is set.
  import { api, message } from "../lib/api";
  import { app } from "../lib/store.svelte";
  import type { Instance } from "../lib/types";
  import IconPicker from "./IconPicker.svelte";
  import Modal from "./Modal.svelte";

  let {
    target,
    mode = $bindable(null),
  }: { target: Instance | null; mode: "group" | "clone" | "image" | null } = $props();

  let open = $state(false);
  let text = $state("");
  let busy = $state(false);
  let error = $state<string | null>(null);

  let groups = $derived([...new Set(app.instances.map((i) => i.config.group).filter((g): g is string => !!g))]);

  $effect(() => {
    if (mode && target) {
      text = mode === "group" ? (target.config.group ?? "") : mode === "clone" ? `${target.config.name} (copy)` : "";
      error = null;
      busy = false;
      open = true;
    }
  });
  $effect(() => {
    if (!open) mode = null;
  });

  async function submit(e: SubmitEvent) {
    e.preventDefault();
    if (!target) return;
    busy = true;
    error = null;
    try {
      if (mode === "group") {
        app.put(await api.setInstanceGroup(target.id, text.trim() || null));
        app.info(text.trim() ? `Moved ${target.config.name} to ${text.trim()}` : `${target.config.name} is no longer grouped`);
      } else if (mode === "clone") {
        const copy = await api.cloneInstance(target.id, text);
        app.put(copy);
        app.info(`Cloned as ${copy.config.name}`, { label: "Open", run: () => app.openInstance(copy.id) });
      }
      open = false;
    } catch (err) {
      error = message(err);
    } finally {
      busy = false;
    }
  }

  async function setIcon(icon: string | null) {
    if (!target) return;
    try {
      app.put(await api.setInstanceIcon(target.id, icon));
    } catch (e) {
      error = message(e);
    }
  }
</script>

<Modal
  bind:open
  title={mode === "group" ? "Move to a group" : mode === "clone" ? "Clone instance" : "Change image"}
  width={mode === "image" ? 520 : 400}
>
  {#if mode === "image" && target}
    <IconPicker selected={target.config.icon} name={target.config.name} onchange={setIcon} />
    {#if error}<p class="err">{error}</p>{/if}
  {:else}
    <form id="instance-dialog" class="form" onsubmit={submit}>
      <label>
        <span>{mode === "group" ? "Group" : "Name of the copy"}</span>
        <!-- svelte-ignore a11y_autofocus -->
        <input
          bind:value={text}
          list={mode === "group" ? "instance-groups" : undefined}
          placeholder={mode === "group" ? "No group" : ""}
          required={mode === "clone"}
          autofocus
        />
      </label>
      {#if mode === "group"}
        <datalist id="instance-groups">{#each groups as g (g)}<option value={g}></option>{/each}</datalist>
        <p class="help">Pick an existing group or type a new one. Leave it empty to ungroup.</p>
      {:else}
        <p class="help">Copies the worlds, mods and settings. Playtime starts again from zero.</p>
      {/if}
      {#if error}<p class="err">{error}</p>{/if}
    </form>
  {/if}

  {#snippet footer()}
    {#if mode === "image"}
      <button class="btn primary" type="button" onclick={() => (open = false)}>Done</button>
    {:else}
      <button class="btn" type="button" onclick={() => (open = false)}>Cancel</button>
      <button class="btn primary" type="submit" form="instance-dialog" disabled={busy}>
        {mode === "group" ? "Move" : busy ? "Cloning…" : "Clone"}
      </button>
    {/if}
  {/snippet}
</Modal>

<style>
  .form {
    display: grid;
    gap: var(--s3);
  }

  label {
    display: grid;
    gap: var(--s1);
  }

  label > span {
    color: var(--text-dim);
    font-weight: 500;
  }

  .help {
    color: var(--text-dim);
    font-size: 12px;
  }

  .err {
    color: var(--danger);
  }
</style>
