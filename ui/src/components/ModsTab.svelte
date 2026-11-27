<script lang="ts">
  import { Ellipsis, FolderOpen, Package, Plus, RefreshCw, Search } from "@lucide/svelte";
  import { openFolder } from "../lib/actions";
  import { api, message } from "../lib/api";
  import { bytes, loaderLabel, loaderNames } from "../lib/format";
  import { app } from "../lib/store.svelte";
  import type { Instance, ModEntry, ModsList } from "../lib/types";
  import ContextMenu, { type MenuItem } from "./ContextMenu.svelte";

  let { inst }: { inst: Instance } = $props();

  type Filter = "all" | "enabled" | "disabled";

  let list = $state<ModsList | null>(null);
  let error = $state<string | null>(null);
  let query = $state("");
  let filter = $state<Filter>("all");
  let selected = $state<Set<string>>(new Set());
  let pending = $state<Set<string>>(new Set());
  let menu = $state<{ x: number; y: number; items: MenuItem[] } | null>(null);

  async function load() {
    try {
      list = await api.listMods(inst.id);
      error = null;
      // Drop selections for files that are gone.
      const files = new Set(list.mods.map((m) => m.file));
      selected = new Set([...selected].filter((f) => files.has(f)));
    } catch (e) {
      error = message(e);
    }
  }
  load();

  // Pick up mods added or removed while the game ran.
  let wasActive = false;
  $effect(() => {
    const active = inst.state !== "idle";
    if (wasActive && !active) load();
    wasActive = active;
  });

  let mods = $derived(list?.mods ?? []);
  let enabledCount = $derived(mods.filter((m) => m.enabled).length);
  let shown = $derived.by(() => {
    const q = query.trim().toLowerCase();
    return mods.filter(
      (m) =>
        (filter === "all" || (filter === "enabled") === m.enabled) &&
        (!q ||
          m.name.toLowerCase().includes(q) ||
          m.file.toLowerCase().includes(q) ||
          m.authors.some((a) => a.toLowerCase().includes(q))),
    );
  });
  let allShownSelected = $derived(shown.length > 0 && shown.every((m) => selected.has(m.file)));

  function toggleSelect(file: string) {
    const next = new Set(selected);
    if (next.has(file)) next.delete(file);
    else next.add(file);
    selected = next;
  }

  function toggleAll() {
    selected = allShownSelected ? new Set() : new Set(shown.map((m) => m.file));
  }

  async function setEnabled(targets: ModEntry[], enabled: boolean) {
    const todo = targets.filter((m) => m.enabled !== enabled && !pending.has(m.file));
    if (todo.length === 0) return;
    const files = todo.map((m) => m.file);
    pending = new Set([...pending, ...files]);
    const renamed = new Map<string, string>();
    for (const m of todo) {
      try {
        renamed.set(m.file, await api.setModEnabled(inst.id, m.file, enabled));
      } catch (e) {
        app.error(`${m.name}: ${message(e)}`);
      }
    }
    if (list) {
      for (const m of list.mods) {
        const to = renamed.get(m.file);
        if (to) {
          m.path = m.path.slice(0, m.path.length - m.file.length) + to;
          m.file = to;
          m.enabled = enabled;
        }
      }
    }
    selected = new Set([...selected].map((f) => renamed.get(f) ?? f));
    pending = new Set([...pending].filter((f) => !files.includes(f)));
    if (renamed.size > 0 && inst.state !== "idle") app.info("Mod changes take effect the next time you launch.");
  }

  function selectedMods(): ModEntry[] {
    return mods.filter((m) => selected.has(m.file));
  }

  function more(e: MouseEvent, m: ModEntry) {
    e.stopPropagation();
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    menu = {
      x: r.right - 200,
      y: r.bottom + 4,
      items: [
        { label: m.enabled ? "Disable" : "Enable", run: () => setEnabled([m], !m.enabled) },
        { label: "Show in folder", run: () => list && openFolder(list.dir) },
      ],
    };
  }

</script>

<svelte:window onfocus={load} />

<div class="mods">
  <div class="toolbar">
    <label class="search">
      <Search size={15} />
      <input type="search" placeholder="Search mods" bind:value={query} aria-label="Search mods" />
    </label>
    <select bind:value={filter} aria-label="Show">
      <option value="all">All mods ({mods.length})</option>
      <option value="enabled">Enabled ({enabledCount})</option>
      <option value="disabled">Disabled ({mods.length - enabledCount})</option>
    </select>
    <span class="grow"></span>
    <button class="btn ghost icon" title="Refresh" aria-label="Refresh" onclick={load}><RefreshCw size={15} /></button>
    <button class="btn ghost" onclick={() => list && openFolder(list.dir)}><FolderOpen size={15} /> Open folder</button>
    <button class="btn" disabled title="Update checks arrive with Modrinth support">Check for updates</button>
    <button class="btn primary" onclick={() => app.go({ view: "browse" })}><Plus size={15} /> Add More Content</button>
  </div>

  {#if error}
    <p class="err">{error}</p>
  {:else if list && mods.length === 0}
    <div class="empty">
      <Package size={40} strokeWidth={1.3} />
      <h2>No mods installed</h2>
      {#if inst.config.loader}
        <p>
          Drop {loaderLabel(inst.config, false)} mods (.jar files) into the mods folder and they show up here. Installing
          from Modrinth comes with the mod browser.
        </p>
      {:else}
        <p>This is a vanilla instance. Pick a mod loader such as Fabric or NeoForge in its settings to use mods.</p>
        <button class="btn primary" onclick={() => app.go({ view: "instance", id: inst.id, tab: "settings" })}>
          Choose a mod loader
        </button>
      {/if}
      <button class="btn" onclick={() => list && openFolder(list.dir)}><FolderOpen size={15} /> Open mods folder</button>
    </div>
  {:else if list}
    <div class="table" role="table" aria-label="Installed mods">
      <div class="row head" role="row">
        <span role="columnheader">
          <input
            type="checkbox"
            checked={allShownSelected}
            indeterminate={!allShownSelected && shown.some((m) => selected.has(m.file))}
            onchange={toggleAll}
            aria-label="Select all"
          />
        </span>
        {#if selected.size > 0}
          <span class="bulk" role="columnheader">
            <span class="num">{selected.size} selected</span>
            <button class="btn ghost" onclick={() => setEnabled(selectedMods(), true)}>Enable</button>
            <button class="btn ghost" onclick={() => setEnabled(selectedMods(), false)}>Disable</button>
            <button class="btn ghost" onclick={() => (selected = new Set())}>Clear</button>
          </span>
        {:else}
          <span role="columnheader">Name</span>
          <span role="columnheader" class="c-version">Version</span>
          <span role="columnheader" class="c-size num">Size</span>
          <span role="columnheader"></span>
          <span role="columnheader"></span>
        {/if}
      </div>

      {#each shown as m (m.file)}
        <div class="row" class:off={!m.enabled} class:sel={selected.has(m.file)} role="row">
          <span role="cell">
            <input
              type="checkbox"
              checked={selected.has(m.file)}
              onchange={() => toggleSelect(m.file)}
              aria-label="Select {m.name}"
            />
          </span>
          <span class="mod" role="cell">
            {#if m.icon}
              <img class="icon" src={m.icon} alt="" draggable="false" />
            {:else}
              <span class="icon placeholder"><Package size={20} strokeWidth={1.5} /></span>
            {/if}
            <span class="names">
              <span class="name" title={m.description ?? m.name}>{m.name}</span>
              <span class="by dim">
                {#if m.authors.length}by {m.authors.slice(0, 3).join(", ")}{/if}
                {#if m.loader}<span class="chip">{loaderNames[m.loader]}</span>{/if}
              </span>
              <span class="file faint" title={m.file}>{m.file}</span>
            </span>
          </span>
          <span class="c-version dim" role="cell" title={m.version ?? ""}>{m.version ?? "—"}</span>
          <span class="c-size dim num" role="cell">{bytes(m.size)}</span>
          <span role="cell">
            <input
              type="checkbox"
              class="switch"
              checked={m.enabled}
              disabled={pending.has(m.file)}
              onchange={(e) => {
                const on = e.currentTarget.checked;
                e.currentTarget.checked = m.enabled;
                setEnabled([m], on);
              }}
              aria-label="{m.enabled ? 'Disable' : 'Enable'} {m.name}"
            />
          </span>
          <span role="cell">
            <button class="btn ghost icon" aria-label="More for {m.name}" onclick={(e) => more(e, m)}>
              <Ellipsis size={16} />
            </button>
          </span>
        </div>
      {:else}
        <p class="none dim">No mods match.</p>
      {/each}
    </div>
  {/if}
</div>

{#if menu}
  <ContextMenu {...menu} onclose={() => (menu = null)} />
{/if}

<style>
  .mods {
    display: grid;
    align-content: start;
    gap: var(--s3);
  }

  .toolbar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--s2);
  }

  .grow {
    flex: 1;
  }

  .search {
    display: flex;
    align-items: center;
    gap: var(--s2);
    width: min(280px, 100%);
    height: 32px;
    padding: 0 var(--s3);
    border-radius: var(--radius);
    background: var(--surface);
    color: var(--text-faint);
  }

  .search:focus-within {
    box-shadow: inset 0 0 0 1px var(--accent);
  }

  .search input {
    flex: 1;
    height: 100%;
    padding: 0;
    border: 0;
    background: transparent;
    outline: none;
  }

  .toolbar select {
    height: 32px;
    border: 0;
    background: var(--surface);
  }

  .table {
    border-radius: var(--radius-lg);
    background: var(--surface);
    overflow: hidden;
  }

  .row {
    display: grid;
    grid-template-columns: 36px minmax(0, 1fr) 150px 72px 48px 36px;
    align-items: center;
    gap: var(--s2);
    min-height: 60px;
    padding: var(--s1) var(--s3) var(--s1) var(--s2);
    border-top: 1px solid var(--border);
  }

  .row > span:first-child {
    display: grid;
    place-items: center;
  }

  .row:hover:not(.head) {
    background: var(--surface-2);
  }

  .row.sel {
    background: var(--accent-soft);
  }

  .row.head {
    min-height: 40px;
    border-top: 0;
    color: var(--text-faint);
    font-size: 12px;
    font-weight: 600;
  }

  .bulk {
    grid-column: 2 / -1;
    display: flex;
    align-items: center;
    gap: var(--s1);
    color: var(--text);
  }

  .bulk .btn {
    height: 26px;
  }

  .mod {
    display: flex;
    align-items: center;
    gap: var(--s3);
    min-width: 0;
  }

  .icon {
    flex: none;
    width: 40px;
    height: 40px;
    border-radius: var(--radius);
    image-rendering: pixelated;
    object-fit: cover;
  }

  .icon.placeholder {
    display: grid;
    place-items: center;
    background: var(--surface-3);
    color: var(--text-faint);
  }

  .names {
    display: grid;
    min-width: 0;
  }

  .names > span {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .name {
    font-weight: 600;
    font-size: 13.5px;
  }

  .by {
    display: flex;
    align-items: center;
    gap: var(--s2);
    font-size: 12px;
  }

  .by .chip {
    height: 16px;
    font-size: 10px;
  }

  .file {
    font-size: 11px;
  }

  .c-version {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 12px;
  }

  .c-size {
    font-size: 12px;
    text-align: right;
  }

  .row.off .mod,
  .row.off .c-version,
  .row.off .c-size {
    opacity: 0.5;
  }

  .none {
    padding: var(--s4);
    border-top: 1px solid var(--border);
  }

  .empty {
    justify-items: center;
    text-align: center;
    max-width: none;
    margin: var(--s6) auto;
    color: var(--text-dim);
  }

  .empty p {
    max-width: 52ch;
  }

  .err {
    color: var(--danger);
  }

  @media (max-width: 760px) {
    .row {
      grid-template-columns: 36px minmax(0, 1fr) 48px 36px;
    }

    .c-version,
    .c-size {
      display: none;
    }
  }
</style>
