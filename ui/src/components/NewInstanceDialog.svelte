<script lang="ts">
  import Select from "./Select.svelte";
  import { api, message } from "../lib/api";
  import { loaderNames } from "../lib/format";
  import { app } from "../lib/store.svelte";
  import type { Loader, VersionList } from "../lib/types";
  import IconPicker from "./IconPicker.svelte";
  import LoaderPicker from "./LoaderPicker.svelte";
  import Modal from "./Modal.svelte";

  let { open = $bindable(false) }: { open?: boolean } = $props();

  let versions = $state<VersionList | null>(null);
  let loadError = $state<string | null>(null);
  let name = $state("");
  let version = $state("");
  let group = $state("");
  let snapshots = $state(false);
  let creating = $state(false);
  let formError = $state<string | null>(null);
  let loader = $state<Loader | null>(null);
  let loaderValid = $state(true);
  let icon = $state<string | null>(null);

  let shown = $derived(
    (versions?.versions ?? []).filter((v) => (snapshots ? true : v.kind === "release")),
  );
  let defaultName = $derived(
    version ? `Minecraft ${version}${loader ? ` ${loaderNames[loader.kind]}` : ""}` : "My world",
  );
  let groups = $derived([...new Set(app.instances.map((i) => i.config.group).filter((g): g is string => !!g))]);

  $effect(() => {
    if (!open) return;
    name = "";
    group = "";
    icon = null;
    loader = null;
    snapshots = false;
    formError = null;
    creating = false;
    if (!versions) {
      api
        .listVersions()
        .then((v) => {
          versions = v;
          version = v.latest_release;
        })
        .catch((e) => (loadError = message(e)));
    } else {
      version = versions.latest_release;
    }
  });

  async function create(e: SubmitEvent) {
    e.preventDefault();
    creating = true;
    formError = null;
    try {
      const inst = await api.createInstance({
        name: name.trim() || defaultName,
        version,
        group: group || null,
        loader,
        icon,
      });
      app.put(inst);
      open = false;
      app.openInstance(inst.id);
    } catch (err) {
      formError = message(err);
    } finally {
      creating = false;
    }
  }
</script>

<Modal bind:open title="Create Instance" width={520}>
  <form id="new-instance" class="form" onsubmit={create}>
    <label>
      <span>Name</span>
      <!-- svelte-ignore a11y_autofocus -->
      <input bind:value={name} placeholder={defaultName} autofocus />
    </label>

    <div class="field">
      <span class="label">Icon</span>
      <IconPicker bind:selected={icon} name={name || defaultName} />
      <p class="help">Imported images are cropped to a centered square and kept in the icon library for reuse.</p>
    </div>

    <label>
      <span>Minecraft version</span>
      {#if loadError}
        <p class="err">Could not load versions: {loadError}</p>
      {:else if !versions}
        <Select disabled value="" placeholder="Loading versions…" options={[]} />
      {:else}
        <Select
          bind:value={version}
          label="Minecraft version"
          options={shown.map((v) => ({
            value: v.id,
            label: `${v.id}${v.id === versions!.latest_release ? " (latest)" : ""}${v.kind !== "release" ? ` — ${v.kind.replace("_", " ")}` : ""}`,
          }))}
        />
      {/if}
    </label>
    <label class="check">
      <input type="checkbox" bind:checked={snapshots} />
      <span>Show snapshots and old versions</span>
    </label>

    <div class="field">
      <span class="label">Mod loader</span>
      {#if version}<LoaderPicker minecraft={version} bind:loader bind:valid={loaderValid} />{/if}
    </div>

    <label>
      <span>Group <span class="faint">(optional)</span></span>
      <input bind:value={group} list="groups" placeholder="None" />
      <datalist id="groups">
        {#each groups as g (g)}<option value={g}></option>{/each}
      </datalist>
    </label>

    {#if formError}<p class="err">{formError}</p>{/if}
  </form>

  {#snippet footer()}
    <button class="btn" type="button" onclick={() => (open = false)}>Cancel</button>
    <button class="btn primary" type="submit" form="new-instance" disabled={creating || !versions || !loaderValid}>
      {creating ? "Creating…" : "Create instance"}
    </button>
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

  label > span,
  .label {
    color: var(--text-dim);
    font-weight: 500;
  }

  .field {
    display: grid;
    gap: var(--s1);
  }

  .help {
    color: var(--text-faint);
    font-size: 11px;
  }

  .check {
    display: flex;
    align-items: center;
    gap: var(--s2);
    margin-top: calc(var(--s1) * -1);
  }

  .check span {
    font-weight: 400;
  }

  .err {
    color: var(--danger);
  }
</style>
