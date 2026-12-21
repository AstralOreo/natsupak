<script lang="ts">
  // The small dialogs behind an instance's context menu: move to a group,
  // clone, change the image. Each opens for `target` when its flag is set.
  import { api, message } from "../lib/api";
  import { app } from "../lib/store.svelte";
  import type { Instance } from "../lib/types";
  import IconGallery from "./IconGallery.svelte";
  import Modal from "./Modal.svelte";

  let {
    target,
    others = [],
    mode = $bindable(null),
  }: {
    target: Instance | null;
    /** More instances moved along with `target` (group mode, multi-selection). */
    others?: Instance[];
    mode: "group" | "clone" | "image" | null;
  } = $props();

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
        const group = text.trim() || null;
        for (const i of [target, ...others]) app.put(await api.setInstanceGroup(i.id, group));
        const what = others.length ? `${others.length + 1} instances` : target.config.name;
        app.info(group ? `Moved ${what} to ${group}` : `${what} ${others.length ? "are" : "is"} no longer grouped`);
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
      // The icon picker has no error line of its own.
      app.error(message(e));
    }
  }
</script>

{#if mode === "image" && target}
  <IconGallery bind:open current={target.config.icon} name={target.config.name} onchoose={setIcon} />
{/if}

{#if mode === "group" || mode === "clone"}
<Modal bind:open title={mode === "group" ? "Move to a group" : "Clone instance"} width={400}>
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

  {#snippet footer()}
    <button class="btn" type="button" onclick={() => (open = false)}>Cancel</button>
    <button class="btn primary" type="submit" form="instance-dialog" disabled={busy}>
      {mode === "group" ? "Move" : busy ? "Cloning…" : "Clone"}
    </button>
  {/snippet}
</Modal>
{/if}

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
