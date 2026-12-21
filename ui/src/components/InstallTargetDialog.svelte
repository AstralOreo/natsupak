<script lang="ts">
  import { browse, modLoaders } from "../lib/browse.svelte";
  import { loaderLabel } from "../lib/format";
  import { app } from "../lib/store.svelte";
  import type { Instance, ProjectType } from "../lib/types";
  import InstanceIcon from "./InstanceIcon.svelte";
  import Modal from "./Modal.svelte";

  // "Install to…" when the browser has no target instance.
  let {
    open = $bindable(false),
    project,
    versionId = null,
  }: {
    open?: boolean;
    project: { id: string; title: string; type: ProjectType; loaders?: string[] } | null;
    /** A specific version to install; the newest compatible one when null. */
    versionId?: string | null;
  } = $props();

  let remember = $state(true);

  /** Why an instance can't take this project, or null when it can. */
  function blocker(inst: Instance): string | null {
    if (!project) return null;
    if (project.type !== "mod") return null;
    const ok = modLoaders(inst);
    if (ok.length === 0) return "Vanilla: needs a mod loader";
    if (project.loaders?.length && !project.loaders.some((l) => ok.includes(l))) {
      return `Not for ${loaderLabel(inst.config, false)}`;
    }
    return null;
  }

  async function pick(inst: Instance) {
    if (!project) return;
    open = false;
    if (remember) {
      browse.targetId = inst.id;
      browse.search();
    }
    await browse.install(inst.id, project.id, project.title, versionId);
  }
</script>

<Modal bind:open title={project ? `Install ${project.title} to…` : "Install to…"} width={460}>
  <ul class="list">
    {#each app.instances as inst (inst.id)}
      {@const why = blocker(inst)}
      <li>
        <button class="row" disabled={!!why} onclick={() => pick(inst)}>
          <InstanceIcon {inst} size={36} />
          <span class="text">
            <span class="name">{inst.config.name}</span>
            <span class="dim meta">{inst.config.minecraft_version} · {loaderLabel(inst.config)}</span>
          </span>
          {#if why}<span class="why faint">{why}</span>{/if}
        </button>
      </li>
    {:else}
      <li class="dim">Create an instance first.</li>
    {/each}
  </ul>
  <label class="check">
    <input type="checkbox" bind:checked={remember} /> Keep browsing for this instance
  </label>
</Modal>

<style>
  .list {
    display: grid;
    gap: 2px;
    max-height: 50vh;
    margin: 0 0 var(--s3);
    padding: 0;
    overflow: auto;
    list-style: none;
  }

  .row {
    display: flex;
    align-items: center;
    gap: var(--s3);
    width: 100%;
    padding: var(--s2);
    border: 0;
    border-radius: var(--radius);
    background: transparent;
    color: var(--text);
    font: inherit;
    text-align: left;
    cursor: pointer;
  }

  .row:hover:not(:disabled) {
    background: var(--surface-2);
  }

  .row:disabled {
    opacity: 0.55;
    cursor: default;
  }

  .text {
    flex: 1;
    display: grid;
    min-width: 0;
  }

  .name {
    font-weight: 600;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .meta,
  .why {
    font-size: 12px;
  }

  .check {
    display: flex;
    align-items: center;
    gap: var(--s2);
    color: var(--text-dim);
  }
</style>
