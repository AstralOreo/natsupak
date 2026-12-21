<script lang="ts">
  // "Export instance", laid out like CurseForge's Export Profile dialog:
  // name and version, a RAM recommendation, then the game folder as a tree of
  // checkboxes with presets. Three formats: Modrinth .mrpack, CurseForge .zip,
  // and a full .zip that bundles every file (no downloads needed).
  import { save } from "@tauri-apps/plugin-dialog";
  import { ChevronRight, CircleHelp, X } from "@lucide/svelte";
  import { api, message } from "../lib/api";
  import { app } from "../lib/store.svelte";
  import type { ExportEntry, ExportFormat, Instance } from "../lib/types";
  import Modal from "./Modal.svelte";
  import Select from "./Select.svelte";
  import Slider from "./Slider.svelte";

  let { open = $bindable(false), instance }: { open?: boolean; instance: Instance } = $props();

  const FORMATS: { value: ExportFormat; label: string; hint: string }[] = [
    {
      value: "curseforge",
      label: "CurseForge",
      hint: "A .zip for CurseForge. Mods found on CurseForge are linked, the rest is bundled.",
    },
    {
      value: "mrpack",
      label: "Modrinth",
      hint: "A .mrpack for Modrinth. Mods found on Modrinth are linked, the rest is bundled.",
    },
    {
      value: "zip",
      label: "Full .zip",
      hint: "Every selected file inside, mods included. Works offline; CurseForge layout.",
    },
  ];

  const PRESETS = [
    { value: "recommended", label: "Recommended" },
    { value: "mods", label: "Mods and configs" },
    { value: "everything", label: "Everything" },
    { value: "nothing", label: "Nothing" },
    { value: "custom", label: "Custom", disabled: true },
  ];

  let format = $state<ExportFormat>("curseforge");
  let name = $state("");
  let version = $state("1.0.0");
  let ramOn = $state(false);
  let ram = $state(4096);
  let ramMax = $state(16384);
  let preset = $state("recommended");

  /** Children of each loaded folder ("" is the game folder itself). */
  let tree = $state<Record<string, ExportEntry[]>>({});
  let expanded = $state<Set<string>>(new Set());
  /** Paths included as a whole (a folder here includes everything inside). */
  let sel = $state<Set<string>>(new Set());

  let exporting = $state(false);
  let formError = $state<string | null>(null);

  let hint = $derived(FORMATS.find((f) => f.value === format)!.hint);
  let top = $derived(tree[""] ?? null);

  $effect(() => {
    if (!open) return;
    name = instance.config.name;
    version = "1.0.0";
    ram = instance.config.java.max_memory_mb;
    ramOn = false;
    formError = null;
    exporting = false;
    tree = {};
    expanded = new Set();
    let stale = false;
    api
      .systemInfo()
      .then((s) => {
        if (!stale) ramMax = Math.max(s.memory_mb || 16384, ram);
      })
      .catch(() => {});
    api
      .packExportEntries(instance.id)
      .then((entries) => {
        if (stale) return;
        tree = { "": entries };
        applyPreset("recommended");
      })
      .catch((e) => {
        if (!stale) formError = message(e);
      });
    return () => {
      stale = true;
    };
  });

  function applyPreset(p: string) {
    preset = p;
    const names = (tree[""] ?? []).map((e) => e.name);
    const has = (n: string) => names.includes(n);
    if (p === "recommended") sel = new Set((tree[""] ?? []).filter((e) => e.suggested).map((e) => e.path));
    else if (p === "mods") sel = new Set(["mods", "config", "defaultconfigs"].filter(has));
    else if (p === "everything") sel = new Set(names);
    else if (p === "nothing") sel = new Set();
  }

  function parentOf(path: string): string {
    const i = path.lastIndexOf("/");
    return i < 0 ? "" : path.slice(0, i);
  }

  function ancestors(path: string): string[] {
    const out: string[] = [];
    for (let p = parentOf(path); p !== ""; p = parentOf(p)) out.push(p);
    return out;
  }

  function included(path: string): boolean {
    return sel.has(path) || ancestors(path).some((a) => sel.has(a));
  }

  function partial(path: string): boolean {
    if (included(path)) return false;
    const prefix = `${path}/`;
    for (const s of sel) if (s.startsWith(prefix)) return true;
    return false;
  }

  function toggle(entry: ExportEntry) {
    const next = new Set(sel);
    const prefix = `${entry.path}/`;
    if (included(entry.path)) {
      if (next.has(entry.path)) {
        next.delete(entry.path);
      } else {
        // An ancestor includes it: replace that ancestor by its children,
        // level by level down to this entry, leaving this entry out.
        const chain = [entry.path, ...ancestors(entry.path)].reverse();
        const start = chain.findIndex((p) => next.has(p));
        for (let i = start; i < chain.length - 1; i++) {
          next.delete(chain[i]);
          for (const c of tree[chain[i]] ?? []) if (c.path !== chain[i + 1]) next.add(c.path);
        }
      }
    } else {
      for (const s of [...next]) if (s.startsWith(prefix)) next.delete(s);
      next.add(entry.path);
    }
    sel = next;
    preset = "custom";
  }

  async function expand(entry: ExportEntry) {
    const next = new Set(expanded);
    if (next.has(entry.path)) {
      next.delete(entry.path);
    } else {
      next.add(entry.path);
      if (!tree[entry.path]) {
        try {
          tree = { ...tree, [entry.path]: await api.packExportEntries(instance.id, entry.path) };
        } catch (e) {
          formError = message(e);
          return;
        }
      }
    }
    expanded = next;
  }

  /** Sets a checkbox's tri-state look. */
  function indeterminate(on: boolean) {
    return (el: HTMLInputElement) => {
      el.indeterminate = on;
    };
  }

  async function run(e: SubmitEvent) {
    e.preventDefault();
    const packName = name.trim() || instance.config.name;
    const ver = version.trim() || "1.0.0";
    const ext = format === "mrpack" ? "mrpack" : "zip";
    const base = `${packName} ${ver}${format === "zip" ? " (full)" : ""}`.replace(/[/\\]/g, "-");
    const path = await save({
      title: "Export instance",
      defaultPath: `${base}.${ext}`,
      filters: [{ name: format === "mrpack" ? "Modrinth modpack" : "Zip archive", extensions: [ext] }],
    });
    if (!path) return;
    exporting = true;
    formError = null;
    try {
      const r = await api.packExport({
        id: instance.id,
        path: path.endsWith(`.${ext}`) ? path : `${path}.${ext}`,
        format,
        name: packName,
        version: ver,
        recommendedRam: ramOn && format !== "mrpack" ? ram : null,
        include: [...sel],
      });
      open = false;
      const site = format === "mrpack" ? "Modrinth" : "CurseForge";
      app.info(
        format === "zip"
          ? `Exported ${packName}: ${r.overrides} files`
          : `Exported ${packName}: ${r.linked} ${site} downloads, ${r.overrides} bundled files`,
      );
    } catch (err) {
      formError = message(err);
    } finally {
      exporting = false;
    }
  }
</script>

{#snippet rows(dir: string, depth: number)}
  {#each tree[dir] ?? [] as entry (entry.path)}
    {@const on = included(entry.path)}
    {@const half = partial(entry.path)}
    <div class="node" style:--depth={depth}>
      {#if entry.is_dir && entry.has_children}
        <button
          type="button"
          class="chev"
          class:open={expanded.has(entry.path)}
          aria-label={expanded.has(entry.path) ? "Collapse" : "Expand"}
          onclick={() => expand(entry)}
        >
          <ChevronRight size={15} />
        </button>
      {:else}
        <span class="chev"></span>
      {/if}
      <label class="check">
        <input type="checkbox" checked={on} {@attach indeterminate(half)} onchange={() => toggle(entry)} />
        <span>{entry.name}</span>
      </label>
    </div>
    {#if entry.is_dir && expanded.has(entry.path)}
      {@render rows(entry.path, depth + 1)}
    {/if}
  {/each}
{/snippet}

<Modal bind:open title="Export instance" width={520}>
  <form id="export-pack" class="form" onsubmit={run}>
    <div class="field">
      <span class="label">Format</span>
      <div class="seg" role="radiogroup" aria-label="Format">
        {#each FORMATS as f (f.value)}
          <button
            type="button"
            role="radio"
            aria-checked={format === f.value}
            class:on={format === f.value}
            onclick={() => (format = f.value)}>{f.label}</button
          >
        {/each}
      </div>
      <p class="help">{hint}</p>
    </div>

    <label class="field">
      <span class="label">Profile name</span>
      <span class="clear-wrap">
        <input bind:value={name} placeholder={instance.config.name} />
        {#if name}
          <button type="button" class="clear" aria-label="Clear" onclick={() => (name = "")}><X size={16} /></button>
        {/if}
      </span>
    </label>

    <label class="field">
      <span class="label">Package version</span>
      <span class="clear-wrap">
        <input bind:value={version} placeholder="1.0.0" />
        {#if version}
          <button type="button" class="clear" aria-label="Clear" onclick={() => (version = "")}><X size={16} /></button>
        {/if}
      </span>
    </label>

    <div class="field" class:muted={format === "mrpack"}>
      <label class="ram-head">
        <input type="checkbox" class="switch" bind:checked={ramOn} disabled={format === "mrpack"} />
        <span>Set RAM recommendation</span>
        <span
          class="q"
          title={format === "mrpack"
            ? "The Modrinth format has no field for it."
            : "Saved in the pack; CurseForge and Natsupak use it as the instance's memory on import."}
          ><CircleHelp size={15} /></span
        >
      </label>
      <div class="ram">
        <div class="ram-slider">
          <Slider bind:value={ram} min={512} max={ramMax} step={512} disabled={!ramOn || format === "mrpack"} label="Recommended memory" />
          <div class="ends"><span>512</span><span>{ramMax}</span></div>
        </div>
        <span class="ram-box num">{ram}MB</span>
      </div>
    </div>

    <hr />

    <div class="field">
      <span class="title">Files included</span>
      <span class="label">Folder selection presets</span>
      <div class="preset">
        <Select value={preset} options={PRESETS} onchange={applyPreset} label="Folder selection presets" />
      </div>
      {#if !top}
        <p class="faint">Loading…</p>
      {:else if top.length === 0}
        <p class="faint">This instance folder is empty.</p>
      {:else}
        <div class="tree">{@render rows("", 0)}</div>
      {/if}
      <p class="help">Disabled mods are left out.</p>
    </div>

    {#if formError}<p class="err">{formError}</p>{/if}
  </form>

  {#snippet footer()}
    <button class="btn" type="button" onclick={() => (open = false)}>Cancel</button>
    <button class="btn primary" type="submit" form="export-pack" disabled={exporting || !top || sel.size === 0}>
      {exporting ? "Exporting…" : "Export"}
    </button>
  {/snippet}
</Modal>

<style>
  .form {
    display: grid;
    gap: var(--s4);
  }

  .field {
    display: grid;
    gap: var(--s2);
  }

  .field.muted {
    opacity: 0.6;
  }

  .label {
    color: var(--text);
    font-weight: 500;
  }

  .title {
    font-weight: 500;
    color: var(--text);
    margin-bottom: var(--s1);
  }

  .help {
    color: var(--text-faint);
    font-size: 11px;
  }

  .seg {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: 2px;
    padding: 2px;
    border-radius: var(--radius);
    background: var(--surface-2);
  }

  .seg button {
    padding: 6px 8px;
    border: 0;
    border-radius: calc(var(--radius) - 2px);
    background: transparent;
    color: var(--text-dim);
    font: inherit;
    cursor: pointer;
  }

  .seg button.on {
    background: var(--accent);
    color: var(--accent-ink, var(--bg));
    font-weight: 500;
  }

  .clear-wrap {
    position: relative;
    display: block;
  }

  .clear-wrap input {
    width: 100%;
    padding-right: 34px;
  }

  .clear {
    position: absolute;
    top: 50%;
    right: 6px;
    transform: translateY(-50%);
    display: grid;
    place-items: center;
    width: 24px;
    height: 24px;
    border: 0;
    border-radius: 50%;
    background: transparent;
    color: var(--text-dim);
    cursor: pointer;
  }

  .clear:hover {
    color: var(--text);
    background: var(--surface-3);
  }

  .ram-head {
    display: flex;
    align-items: center;
    gap: var(--s2);
    color: var(--text);
  }

  .q {
    display: inline-grid;
    color: var(--text-dim);
    cursor: help;
  }

  .ram {
    display: grid;
    grid-template-columns: 1fr auto;
    align-items: end;
    gap: var(--s3);
  }

  .ends {
    display: flex;
    justify-content: space-between;
    color: var(--text-faint);
    font-size: 11px;
  }

  .ram-box {
    min-width: 88px;
    padding: 8px 10px;
    border-radius: var(--radius);
    background: var(--surface-2);
    color: var(--text-dim);
    text-align: right;
  }

  hr {
    border: 0;
    border-top: 1px solid var(--sep, var(--border));
    margin: 0;
  }

  .preset {
    width: 260px;
  }

  .tree {
    display: grid;
    max-height: 340px;
    overflow-y: auto;
    padding: var(--s1) 0;
  }

  .node {
    display: flex;
    align-items: center;
    gap: var(--s1);
    padding: 3px 0 3px calc(var(--depth) * 22px);
  }

  .chev {
    display: grid;
    place-items: center;
    flex: none;
    width: 22px;
    height: 22px;
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--text-dim);
    cursor: pointer;
  }

  .chev :global(svg) {
    transition: transform 0.12s;
  }

  .chev.open :global(svg) {
    transform: rotate(90deg);
  }

  .check {
    display: flex;
    align-items: center;
    gap: var(--s2);
    min-width: 0;
    color: var(--text);
    cursor: pointer;
  }

  .check input {
    width: 18px;
    height: 18px;
    flex: none;
  }

  .check span {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .err {
    color: var(--danger);
  }
</style>
