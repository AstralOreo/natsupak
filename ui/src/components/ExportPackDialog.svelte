<script lang="ts">
  import { save } from "@tauri-apps/plugin-dialog";
  import { File, Folder } from "@lucide/svelte";
  import { api, message } from "../lib/api";
  import { app } from "../lib/store.svelte";
  import type { ExportCandidate, Instance } from "../lib/types";
  import Modal from "./Modal.svelte";

  let { open = $bindable(false), instance }: { open?: boolean; instance: Instance } = $props();

  let name = $state("");
  let version = $state("1.0.0");
  let summary = $state("");
  let candidates = $state<ExportCandidate[] | null>(null);
  let picked = $state<Record<string, boolean>>({});
  let exporting = $state(false);
  let formError = $state<string | null>(null);

  $effect(() => {
    if (!open) return;
    name = instance.config.name;
    formError = null;
    exporting = false;
    candidates = null;
    api
      .packExportCandidates(instance.id)
      .then((c) => {
        candidates = c;
        picked = Object.fromEntries(c.map((x) => [x.path, x.suggested]));
      })
      .catch((e) => (formError = message(e)));
  });

  async function run(e: SubmitEvent) {
    e.preventDefault();
    const packName = name.trim() || instance.config.name;
    const path = await save({
      title: "Export modpack",
      defaultPath: `${packName} ${version.trim()}.mrpack`.replace(/[/\\]/g, "-"),
      filters: [{ name: "Modrinth modpack", extensions: ["mrpack"] }],
    });
    if (!path) return;
    exporting = true;
    formError = null;
    try {
      const r = await api.packExport({
        id: instance.id,
        path: path.endsWith(".mrpack") ? path : `${path}.mrpack`,
        name: packName,
        version: version.trim() || "1.0.0",
        summary: summary.trim() || null,
        include: Object.keys(picked).filter((k) => picked[k]),
      });
      open = false;
      app.info(`Exported ${packName}: ${r.linked} Modrinth downloads, ${r.overrides} bundled files`);
    } catch (err) {
      formError = message(err);
    } finally {
      exporting = false;
    }
  }
</script>

<Modal bind:open title="Export as Modrinth modpack" width={500}>
  <form id="export-pack" class="form" onsubmit={run}>
    <div class="row">
      <label>
        <span>Name</span>
        <input bind:value={name} placeholder={instance.config.name} />
      </label>
      <label class="version">
        <span>Version</span>
        <input bind:value={version} placeholder="1.0.0" />
      </label>
    </div>
    <label>
      <span>Summary <span class="faint">(optional)</span></span>
      <input bind:value={summary} />
    </label>

    <div class="field">
      <span class="label">Include from the game folder</span>
      <p class="help">
        Mods, resource packs and shaders found on Modrinth are linked; others are bundled. Disabled files are left out.
      </p>
      {#if !candidates}
        <p class="faint">Loading…</p>
      {:else if candidates.length === 0}
        <p class="faint">Nothing else to include.</p>
      {:else}
        <div class="list">
          {#each candidates as c (c.path)}
            <label class="check">
              <input type="checkbox" bind:checked={picked[c.path]} />
              {#if c.is_dir}<Folder size={14} />{:else}<File size={14} />{/if}
              <span>{c.path}</span>
            </label>
          {/each}
        </div>
      {/if}
    </div>

    {#if formError}<p class="err">{formError}</p>{/if}
  </form>

  {#snippet footer()}
    <button class="btn" type="button" onclick={() => (open = false)}>Cancel</button>
    <button class="btn primary" type="submit" form="export-pack" disabled={exporting || !candidates}>
      {exporting ? "Exporting…" : "Export…"}
    </button>
  {/snippet}
</Modal>

<style>
  .form {
    display: grid;
    gap: var(--s3);
  }

  .row {
    display: grid;
    grid-template-columns: 1fr 120px;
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

  .list {
    display: grid;
    max-height: 220px;
    overflow-y: auto;
    padding: var(--s1) var(--s2);
    border: 1px solid var(--border);
    border-radius: var(--radius);
  }

  .check {
    display: flex;
    align-items: center;
    gap: var(--s2);
    padding: 3px 0;
    color: var(--text);
  }

  .check span {
    font-weight: 400;
    color: var(--text);
  }

  .err {
    color: var(--danger);
  }
</style>
