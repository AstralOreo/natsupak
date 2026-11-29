<script lang="ts" module>
  import type { ContentUpdate, ModsList } from "../lib/types";

  // Update results per instance for this session (checked once on open).
  const updateCache = new Map<string, ContentUpdate[]>();
  // The last mod list per instance: shown at once on reopening while a fresh
  // read runs behind it.
  const listCache = new Map<string, ModsList>();
</script>

<script lang="ts">
  import Select from "./Select.svelte";
  import { ArrowUp, Ellipsis, FolderOpen, LoaderCircle, Package, Pin, Plus, RefreshCw, Search } from "@lucide/svelte";
  import { ask } from "@tauri-apps/plugin-dialog";
  import { untrack } from "svelte";
  import { browse } from "../lib/browse.svelte";
  import Markdown from "./Markdown.svelte";
  import Modal from "./Modal.svelte";
  import { openFolder } from "../lib/actions";
  import { api, message } from "../lib/api";
  import { bytes, loaderLabel, loaderNames } from "../lib/format";
  import { app } from "../lib/store.svelte";
  import type { InstalledContent, Instance, ModEntry } from "../lib/types";
  import ContextMenu, { type MenuItem } from "./ContextMenu.svelte";
  import GiteaUploadDialog from "./GiteaUploadDialog.svelte";
  import { isGitea } from "../lib/types";

  let { inst }: { inst: Instance } = $props();

  type Filter = "all" | "enabled" | "disabled";

  let list = $state<ModsList | null>(untrack(() => listCache.get(inst.id) ?? null));
  let error = $state<string | null>(null);
  let query = $state("");
  let filter = $state<Filter>("all");
  let selected = $state<Set<string>>(new Set());
  let pending = $state<Set<string>>(new Set());
  let menu = $state<{ x: number; y: number; items: MenuItem[] } | null>(null);
  /** Modrinth identity and pin per file name. */
  let tracked = $state<Record<string, InstalledContent>>({});
  // The tab is re-created per instance ({#key inst.id}), so reading it once is right.
  let updates = $state<Record<string, ContentUpdate>>(
    untrack(() => Object.fromEntries((updateCache.get(inst.id) ?? []).map((u) => [u.file, u]))),
  );
  let checking = $state(false);
  let updating = $state<Record<string, boolean>>({});
  let changelog = $state<ContentUpdate | null>(null);
  let uploadFile = $state<string | null>(null);
  let uploadOpen = $state(false);
  browse.checkGitea();

  async function loadTracked() {
    try {
      const all = await api.contentList(inst.id);
      tracked = Object.fromEntries(all.filter((c) => c.folder === "mods").map((c) => [c.file, c]));
    } catch {
      /* offline: identities stay unknown */
    }
  }

  async function checkUpdates(quiet = false) {
    checking = true;
    try {
      const found = (await api.contentUpdates(inst.id)).filter((u) => u.folder === "mods");
      updateCache.set(inst.id, found);
      updates = Object.fromEntries(found.map((u) => [u.file, u]));
      if (!quiet) app.info(found.length ? `${found.length} update${found.length === 1 ? "" : "s"} available` : "All mods are up to date");
    } catch (e) {
      if (!quiet) app.error(message(e));
    } finally {
      checking = false;
    }
  }
  untrack(() => {
    if (inst.config.loader && !updateCache.has(inst.id)) checkUpdates(true);
  });

  async function update(list_: ContentUpdate[]) {
    if (list_.length === 0) return;
    const marks = Object.fromEntries(list_.map((u) => [u.file, true]));
    updating = { ...updating, ...marks };
    try {
      const title = list_.length === 1 ? `Updating ${list_[0].title}` : `Updating ${list_.length} mods in ${inst.config.name}`;
      const report = await api.contentInstall(
        inst.id,
        list_.map((u) => ({ project_id: u.project_id, version_id: u.latest.id })),
        title,
      );
      const done = report.installed.filter((i) => !i.dependency);
      app.info(
        done.length === 1
          ? `Updated ${done[0].title} to ${done[0].version_number}`
          : `Updated ${done.length} mods${report.installed.length > done.length ? " and added new dependencies" : ""}`,
      );
      const left = (updateCache.get(inst.id) ?? []).filter((u) => !marks[u.file]);
      updateCache.set(inst.id, left);
      updates = Object.fromEntries(left.map((u) => [u.file, u]));
      await load();
    } catch (e) {
      if (message(e) !== "Cancelled") app.error(message(e));
    } finally {
      updating = Object.fromEntries(Object.entries(updating).filter(([f]) => !marks[f]));
    }
  }

  async function setPinned(m: ModEntry, pinned: boolean) {
    try {
      await api.contentSetPinned(inst.id, "mods", m.file, pinned);
      if (pinned && updates[m.file]) {
        const left = (updateCache.get(inst.id) ?? []).filter((u) => u.file !== m.file);
        updateCache.set(inst.id, left);
        updates = Object.fromEntries(left.map((u) => [u.file, u]));
      }
      await loadTracked();
    } catch (e) {
      app.error(message(e));
    }
  }

  /** The mod's Modrinth page, when the file is known there. */
  function openProject(m: ModEntry) {
    const id = tracked[m.file]?.project_id;
    if (!id) return;
    browse.targetId = inst.id;
    app.go({ view: "project", id, from: inst.id });
  }

  async function remove(m: ModEntry) {
    const ok = await ask(`Delete ${m.file} from ${inst.config.name}? Mods that depend on it may stop working.`, {
      title: `Remove ${m.name}?`,
      kind: "warning",
      okLabel: "Remove",
      cancelLabel: "Keep",
    });
    if (!ok) return;
    try {
      await api.contentRemove(inst.id, "mods", m.file);
      await load();
    } catch (e) {
      app.error(message(e));
    }
  }

  let updateList = $derived(Object.values(updates));

  async function load() {
    loadTracked();
    try {
      list = await api.listMods(inst.id);
      listCache.set(inst.id, list);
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
        ...(updates[m.file]
          ? [
              { label: `Update to ${updates[m.file].latest.version_number}`, run: () => update([updates[m.file]]) },
              { label: "What's new", run: () => (changelog = updates[m.file]) },
            ]
          : []),
        { label: m.enabled ? "Disable" : "Enable", run: () => setEnabled([m], !m.enabled) },
        ...(tracked[m.file]?.project_id
          ? [
              {
                label: tracked[m.file].pinned ? "Allow updates" : "Pin this version",
                run: () => setPinned(m, !tracked[m.file].pinned),
              },
              {
                label: "Open project page",
                run: () => openProject(m),
              },
            ]
          : []),
        // Own builds go to Gitea; files Modrinth knows stay linked there.
        ...(browse.giteaEnabled && (!tracked[m.file]?.project_id || isGitea(tracked[m.file]?.project_id))
          ? [{ label: "Save to Gitea…", run: () => ((uploadFile = m.file), (uploadOpen = true)) }]
          : []),
        { label: "Show in folder", run: () => list && openFolder(list.dir) },
        { label: "Remove…", danger: true, run: () => remove(m) },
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
    <Select
      bind:value={filter}
      label="Show"
      options={[
        { value: "all", label: `All mods (${mods.length})` },
        { value: "enabled", label: `Enabled (${enabledCount})` },
        { value: "disabled", label: `Disabled (${mods.length - enabledCount})` },
      ]}
    />
    <span class="grow"></span>
    <button class="btn ghost icon" title="Refresh" aria-label="Refresh" onclick={load}><RefreshCw size={15} /></button>
    <button class="btn ghost" onclick={() => list && openFolder(list.dir)}><FolderOpen size={15} /> Open folder</button>
    {#if updateList.length > 0}
      <button class="btn update" disabled={checking || Object.keys(updating).length > 0} onclick={() => update(updateList)}>
        <ArrowUp size={15} /> Update all ({updateList.length})
      </button>
    {:else}
      <button class="btn" disabled={checking || !inst.config.loader} onclick={() => checkUpdates()}>
        {#if checking}<LoaderCircle size={15} class="spin" /> Checking…{:else}Check for updates{/if}
      </button>
    {/if}
    <button class="btn primary" onclick={() => browse.openFor(inst.id, "mod")}><Plus size={15} /> Add More Content</button>
  </div>

  {#if error}
    <p class="err">{error}</p>
  {:else if list && mods.length === 0}
    <div class="empty">
      <Package size={40} strokeWidth={1.3} />
      <h2>No mods installed</h2>
      {#if inst.config.loader}
        <p>
          Find {loaderLabel(inst.config, false)} mods on Modrinth with Add More Content, or drop .jar files into the
          mods folder.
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
            {#snippet pic()}
              {#if m.icon}
                <img class="thumb" src={m.icon} alt="" draggable="false" />
              {:else}
                <span class="thumb placeholder"><Package size={20} strokeWidth={1.5} /></span>
              {/if}
            {/snippet}
            {#if tracked[m.file]?.project_id}
              <button type="button" class="pic-btn" tabindex="-1" aria-hidden="true" onclick={() => openProject(m)}>
                {@render pic()}
              </button>
            {:else}
              {@render pic()}
            {/if}
            <span class="names">
              {#if tracked[m.file]?.project_id}
                <button
                  type="button"
                  class="name name-btn"
                  title="Open the {isGitea(tracked[m.file]?.project_id) ? 'Gitea' : 'Modrinth'} page of {m.name}"
                  onclick={() => openProject(m)}>{m.name}</button
                >
              {:else}
                <span class="name selectable" title={m.description ?? m.name}>{m.name}</span>
              {/if}
              <span class="by dim">
                {#if m.authors.length}by {m.authors.slice(0, 3).join(", ")}{/if}
                {#if m.loader}<span class="chip">{loaderNames[m.loader]}</span>{/if}
              </span>
              <span class="file faint" title={m.file}>{m.file}</span>
            </span>
          </span>
          <span class="c-version dim" role="cell" title={m.version ?? ""}>
            <span class="vtext">{m.version ?? tracked[m.file]?.version_number ?? "—"}</span>
            {#if updates[m.file]}
              {@const u = updates[m.file]}
              <button
                class="upd"
                disabled={updating[m.file]}
                title="Update to {u.latest.version_number}"
                onclick={() => update([u])}
              >
                {#if updating[m.file]}<LoaderCircle size={12} class="spin" />{:else}<ArrowUp size={12} />{/if}
                {u.latest.version_number}
              </button>
            {:else if tracked[m.file]?.pinned}
              <span class="pinned" title="Pinned: excluded from updates"><Pin size={11} /> pinned</span>
            {/if}
          </span>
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

{#if uploadFile}
  <GiteaUploadDialog bind:open={uploadOpen} {inst} file={uploadFile} ondone={() => loadTracked()} />
{/if}

{#if menu}
  <ContextMenu {...menu} onclose={() => (menu = null)} />
{/if}

<Modal open={!!changelog} onclose={() => (changelog = null)} title={changelog ? `${changelog.title} ${changelog.latest.version_number}` : ""} width={640}>
  {#if changelog}
    <p class="dim">Installed: {changelog.current ?? "unknown"}</p>
    {#if changelog.latest.changelog?.trim()}
      <div class="log"><Markdown text={changelog.latest.changelog} /></div>
    {:else}
      <p class="faint">No changelog for this version.</p>
    {/if}
  {/if}
  {#snippet footer()}
    <button class="btn" onclick={() => (changelog = null)}>Close</button>
    {#if changelog}
      {@const u = changelog}
      <button class="btn primary" onclick={() => ((changelog = null), update([u]))}><ArrowUp size={15} /> Update</button>
    {/if}
  {/snippet}
</Modal>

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

  .toolbar :global(.select) {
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

  .thumb {
    flex: none;
    width: 40px;
    height: 40px;
    border-radius: var(--radius);
    object-fit: cover;
  }

  .thumb.placeholder {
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

  .pic-btn,
  .name-btn {
    padding: 0;
    border: 0;
    background: transparent;
    color: inherit;
    font: inherit;
    cursor: pointer;
  }

  .pic-btn {
    display: flex;
    flex: none;
    border-radius: var(--radius);
  }

  .name-btn {
    justify-self: start;
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-weight: 600;
    font-size: 13.5px;
    text-align: left;
  }

  .name-btn:hover {
    text-decoration: underline;
    text-underline-offset: 3px;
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
    display: grid;
    justify-items: start;
    gap: 2px;
    min-width: 0;
    font-size: 12px;
  }

  .vtext {
    max-width: 100%;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .upd {
    display: inline-flex;
    align-items: center;
    gap: 2px;
    max-width: 100%;
    height: 20px;
    padding: 0 var(--s2);
    border: 0;
    border-radius: 10px;
    background: var(--accent);
    color: var(--accent-ink);
    font: inherit;
    font-size: 11px;
    font-weight: 600;
    white-space: nowrap;
    overflow: hidden;
    cursor: pointer;
  }

  .pinned {
    display: inline-flex;
    align-items: center;
    gap: 2px;
    color: var(--text-faint);
    font-size: 11px;
  }

  .btn.update {
    border: 0;
    background: var(--accent-soft);
    color: var(--text);
  }

  .log {
    max-height: 55vh;
    overflow: auto;
  }

  .mods :global(.spin) {
    animation: spin 1s linear infinite;
  }

  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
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
