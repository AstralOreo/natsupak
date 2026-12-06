<script lang="ts" module>
  import type { ContentUpdate, InstalledContent, ModsList } from "../lib/types";

  // Update results per instance for this session (checked once on open).
  const updateCache = new Map<string, ContentUpdate[]>();
  // The last mod list per instance: shown at once on reopening while a fresh
  // read runs behind it.
  const listCache = new Map<string, ModsList>();
  // Where each mod comes from, per instance: shown at once on reopening (no
  // blank Source/Env columns) while the scan confirms it.
  const trackedCache = new Map<string, Record<string, InstalledContent>>();

  export type SortKey = "name" | "author" | "source" | "env" | "active";
  // The column order chosen in the Mods table, kept for the session.
  let lastSort: { key: SortKey; desc: boolean } | null = null;
</script>

<script lang="ts">
  import Select from "./Select.svelte";
  import {
    ArrowUp,
    ChevronDown,
    ChevronUp,
    Ellipsis,
    FolderOpen,
    LoaderCircle,
    Lock,
    LockOpen,
    Monitor,
    Package,
    Pin,
    Plus,
    RefreshCw,
    Search,
    Server,
    Trash2,
  } from "@lucide/svelte";
  import { ask } from "../lib/confirm.svelte";
  import { untrack } from "svelte";
  import { browse } from "../lib/browse.svelte";
  import Markdown from "./Markdown.svelte";
  import Modal from "./Modal.svelte";
  import { openFolder } from "../lib/actions";
  import { api, message } from "../lib/api";
  import { loaderLabel } from "../lib/format";
  import { Selection } from "../lib/selection.svelte";
  import { app } from "../lib/store.svelte";
  import type { Instance, ModEntry, ModEnv } from "../lib/types";
  import ContextMenu, { type MenuItem } from "./ContextMenu.svelte";
  import GiteaUploadDialog from "./GiteaUploadDialog.svelte";
  import { isCurseForge, isGitea } from "../lib/types";

  let { inst }: { inst: Instance } = $props();

  type Filter = "all" | "enabled" | "disabled" | "updates" | "locked";

  let list = $state<ModsList | null>(untrack(() => listCache.get(inst.id) ?? null));
  let error = $state<string | null>(null);
  let query = $state("");
  let filter = $state<Filter>("all");
  let sort = $state<{ key: SortKey; desc: boolean } | null>(lastSort);
  const sel = new Selection();
  let pending = $state<Set<string>>(new Set());
  let menu = $state<{ x: number; y: number; items: MenuItem[] } | null>(null);
  /** Catalog identity, pin and lock per file name. */
  let tracked = $state<Record<string, InstalledContent>>(untrack(() => trackedCache.get(inst.id) ?? {}));
  let trackedLoaded = $state(untrack(() => trackedCache.has(inst.id)));
  // The tab is re-created per instance ({#key inst.id}), so reading it once is right.
  let updates = $state<Record<string, ContentUpdate>>(
    untrack(() => Object.fromEntries((updateCache.get(inst.id) ?? []).map((u) => [u.file, u]))),
  );
  let checked = $state(untrack(() => updateCache.has(inst.id)));
  let checking = $state(false);
  let updating = $state<Record<string, boolean>>({});
  let changelog = $state<ContentUpdate | null>(null);
  // CurseForge updates come without a changelog: fetch it when opened.
  $effect(() => {
    const u = changelog;
    if (!u || u.latest.changelog != null || !isCurseForge(u.latest.id)) return;
    api
      .modrinthVersion(u.latest.id)
      .then((v) => {
        if (changelog === u) changelog = { ...u, latest: { ...u.latest, changelog: v.changelog ?? "" } };
      })
      .catch(() => {
        if (changelog === u) changelog = { ...u, latest: { ...u.latest, changelog: "" } };
      });
  });
  let uploadFile = $state<string | null>(null);
  let uploadOpen = $state(false);
  browse.checkSources();

  async function loadTracked() {
    try {
      const all = await api.contentList(inst.id);
      const mods = Object.fromEntries(all.filter((c) => c.folder === "mods").map((c) => [c.file, c]));
      trackedCache.set(inst.id, mods);
      tracked = mods;
      trackedLoaded = true;
    } catch {
      /* offline: identities stay unknown */
    }
  }

  const isLocked = (m: ModEntry) => !!tracked[m.file]?.locked;

  async function checkUpdates(quiet = false) {
    checking = true;
    try {
      const found = (await api.contentUpdates(inst.id)).filter((u) => u.folder === "mods");
      updateCache.set(inst.id, found);
      updates = Object.fromEntries(found.map((u) => [u.file, u]));
      checked = true;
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

  function forget(files: Iterable<string>) {
    const gone = new Set(files);
    const left = (updateCache.get(inst.id) ?? []).filter((u) => !gone.has(u.file));
    updateCache.set(inst.id, left);
    updates = Object.fromEntries(left.map((u) => [u.file, u]));
  }

  async function update(list_: ContentUpdate[]) {
    list_ = list_.filter((u) => !tracked[u.file]?.locked);
    if (list_.length === 0) return;
    if (inst.state !== "idle") {
      const ok = await ask(
        "Updating mods while the game is running can crash it, and the old files may stay in use until it closes.",
        { title: "The game is running", kind: "warning", okLabel: "Update anyway", cancelLabel: "Cancel" },
      );
      if (!ok) return;
    }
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
      forget(Object.keys(marks));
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
      if (pinned) forget([m.file]);
      await loadTracked();
    } catch (e) {
      app.error(message(e));
    }
  }

  async function setLocked(targets: ModEntry[], locked: boolean) {
    const todo = targets.filter((m) => isLocked(m) !== locked);
    for (const m of todo) {
      try {
        await api.contentSetLocked(inst.id, "mods", m.file, locked);
      } catch (e) {
        app.error(`${m.name}: ${message(e)}`);
      }
    }
    if (locked) forget(todo.map((m) => m.file));
    await loadTracked();
    // Unlocked mods may have updates the last check skipped.
    if (!locked && todo.length && checked) checkUpdates(true);
  }

  /** The mod's Modrinth page, when the file is known there. */
  function openProject(m: ModEntry) {
    const id = tracked[m.file]?.project_id;
    if (!id) return;
    browse.targetId = inst.id;
    app.go({ view: "project", id, from: inst.id });
  }

  async function remove(targets: ModEntry[]) {
    const todo = targets.filter((m) => !isLocked(m));
    if (todo.length === 0) return;
    const one = todo.length === 1;
    const running = inst.state !== "idle" ? " The game is running: removing mods now may crash it." : "";
    const ok = await ask(
      one
        ? `Delete ${todo[0].file} from ${inst.config.name}? Mods that depend on it may stop working.${running}`
        : `Delete ${todo.length} mods from ${inst.config.name}? Mods that depend on them may stop working.${running}`,
      {
        title: one ? `Remove ${todo[0].name}?` : `Remove ${todo.length} mods?`,
        kind: "warning",
        okLabel: "Remove",
        cancelLabel: "Keep",
      },
    );
    if (!ok) return;
    for (const m of todo) {
      try {
        await api.contentRemove(inst.id, "mods", m.file);
      } catch (e) {
        app.error(`${m.name}: ${message(e)}`);
      }
    }
    await load();
  }

  let updateList = $derived(Object.values(updates).filter((u) => !tracked[u.file]?.locked));

  async function load() {
    loadTracked();
    try {
      list = await api.listMods(inst.id);
      listCache.set(inst.id, list);
      error = null;
      sel.retain(new Set(list.mods.map((m) => m.file)));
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
  let lockedCount = $derived(mods.filter((m) => tracked[m.file]?.locked).length);
  let shown = $derived.by(() => {
    const q = query.trim().toLowerCase();
    return mods.filter(
      (m) =>
        (filter === "all" ||
          (filter === "enabled" && m.enabled) ||
          (filter === "disabled" && !m.enabled) ||
          (filter === "updates" && !!updates[m.file] && !tracked[m.file]?.locked) ||
          (filter === "locked" && !!tracked[m.file]?.locked)) &&
        (!q ||
          m.name.toLowerCase().includes(q) ||
          m.file.toLowerCase().includes(q) ||
          m.authors.some((a) => a.toLowerCase().includes(q))),
    );
  });
  // Header click: ascending, then descending, then the folder order again.
  function sortBy(key: SortKey) {
    sort = sort?.key !== key ? { key, desc: false } : sort.desc ? null : { key, desc: true };
    lastSort = sort;
  }

  const envRank: Record<ModEnv, number> = { client: 0, server: 1, both: 2 };
  const text = new Intl.Collator(undefined, { sensitivity: "base", numeric: true });

  /** The sort value of a mod; null (nothing known) always goes last. */
  function sortValue(m: ModEntry, key: SortKey): string | number | null {
    const t = tracked[m.file];
    switch (key) {
      case "name":
        return m.name;
      case "author":
        return m.authors[0] ?? null;
      case "source": {
        const s = sourceOf(t);
        return s ? sourceLabel[s] : null;
      }
      case "env": {
        const e = t?.env ?? m.env;
        return e ? envRank[e] : null;
      }
      case "active":
        return m.enabled ? 0 : 1;
    }
  }

  let ordered = $derived.by(() => {
    if (!sort) return shown;
    const { key, desc } = sort;
    return [...shown].sort((a, b) => {
      const x = sortValue(a, key);
      const y = sortValue(b, key);
      if (x === null || y === null) return x === y ? text.compare(a.name, b.name) : x === null ? 1 : -1;
      const c = typeof x === "number" && typeof y === "number" ? x - y : text.compare(String(x), String(y));
      return (desc ? -c : c) || text.compare(a.name, b.name);
    });
  });
  // Mods with an update (not locked) always come first, in the chosen order.
  let sorted = $derived.by(() => {
    const hasUpdate = (m: ModEntry) => !!updates[m.file] && !tracked[m.file]?.locked;
    return [...ordered.filter(hasUpdate), ...ordered.filter((m) => !hasUpdate(m))];
  });
  let order = $derived(sorted.map((m) => m.file));
  let allShownSelected = $derived(shown.length > 0 && shown.every((m) => sel.has(m.file)));
  let selectedMods = $derived(mods.filter((m) => sel.has(m.file)));
  let selectedUpdates = $derived(selectedMods.map((m) => updates[m.file]).filter((u) => u && !tracked[u.file]?.locked));

  function toggleAll() {
    if (allShownSelected) sel.clear();
    else sel.set(order);
  }

  async function setEnabled(targets: ModEntry[], enabled: boolean) {
    const todo = targets.filter((m) => m.enabled !== enabled && !pending.has(m.file) && !isLocked(m));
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
      sel.retain(new Set(list.mods.map((m) => m.file)), renamed);
    }
    pending = new Set([...pending].filter((f) => !files.includes(f)));
    loadTracked();
    if (renamed.size > 0 && inst.state !== "idle") app.info("Mod changes take effect the next time you launch.");
  }

  function menuFor(m: ModEntry): MenuItem[] {
    // Right-click on a selected row acts on the whole selection.
    if (sel.has(m.file) && sel.size > 1) return bulkMenu();
    const t = tracked[m.file];
    const locked = !!t?.locked;
    const u = locked ? undefined : updates[m.file];
    return [
      ...(u
        ? [
            { label: `Update to ${u.latest.version_number}`, run: () => update([u]) },
            { label: "What's new", run: () => (changelog = u) },
          ]
        : []),
      { label: m.enabled ? "Disable" : "Enable", disabled: locked, run: () => setEnabled([m], !m.enabled) },
      { label: locked ? "Unlock" : "Lock", icon: locked ? LockOpen : Lock, run: () => setLocked([m], !locked) },
      ...(t?.project_id
        ? [
            {
              label: t.pinned ? "Allow updates" : "Pin this version",
              disabled: locked,
              run: () => setPinned(m, !t.pinned),
            },
            { label: "Open project page", run: () => openProject(m) },
          ]
        : []),
      // Own builds go to Gitea; files Modrinth knows stay linked there.
      ...(browse.giteaEnabled && (!t?.project_id || isGitea(t?.project_id))
        ? [{ label: "Save to Gitea…", run: () => ((uploadFile = m.file), (uploadOpen = true)) }]
        : []),
      { label: "Show in folder", run: () => list && openFolder(list.dir) },
      { label: "Remove…", danger: true, disabled: locked, run: () => remove([m]) },
    ];
  }

  function bulkMenu(): MenuItem[] {
    const s = selectedMods;
    const free = s.filter((m) => !isLocked(m));
    return [
      ...(selectedUpdates.length
        ? [{ label: `Update ${selectedUpdates.length}`, run: () => update(selectedUpdates) }]
        : []),
      { label: "Enable", disabled: !free.some((m) => !m.enabled), run: () => setEnabled(s, true) },
      { label: "Disable", disabled: !free.some((m) => m.enabled), run: () => setEnabled(s, false) },
      { label: "Lock", icon: Lock, disabled: free.length === 0, run: () => setLocked(s, true) },
      { label: "Unlock", icon: LockOpen, disabled: free.length === s.length, run: () => setLocked(s, false) },
      { label: `Remove ${free.length}…`, danger: true, disabled: free.length === 0, run: () => remove(s) },
    ];
  }

  function more(e: MouseEvent, m: ModEntry) {
    e.stopPropagation();
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    menu = { x: r.right - 200, y: r.bottom + 4, items: menuFor(m) };
  }

  function context(e: MouseEvent, m: ModEntry) {
    e.preventDefault();
    menu = { x: e.clientX, y: e.clientY, items: menuFor(m) };
  }

  function keydown(e: KeyboardEvent) {
    if (e.key === "Escape" && sel.size && !menu && !changelog) sel.clear();
  }

  $effect(() => {
    const all = () => sel.set(order);
    window.addEventListener("app:select-all", all);
    return () => window.removeEventListener("app:select-all", all);
  });

  type Source = "modrinth" | "curseforge" | "gitea";
  const sourceLabel: Record<Source, string> = { modrinth: "Modrinth", curseforge: "CurseForge", gitea: "Gitea" };

  function sourceOf(t: InstalledContent | undefined): Source | null {
    if (t?.project_id) return isGitea(t.project_id) ? "gitea" : isCurseForge(t.project_id) ? "curseforge" : "modrinth";
    return t?.curseforge_id ? "curseforge" : null;
  }

  const envLabel: Record<ModEnv, string> = {
    client: "Client only",
    server: "Server only",
    both: "Client and server",
  };
</script>

<svelte:window onfocus={load} onkeydown={keydown} />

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
        ...(updateList.length ? [{ value: "updates" as const, label: `Updates (${updateList.length})` }] : []),
        ...(lockedCount ? [{ value: "locked" as const, label: `Locked (${lockedCount})` }] : []),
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
    <div class="table" role="grid" aria-label="Installed mods" aria-multiselectable="true">
      <div class="row head" role="row">
        <span role="columnheader">
          <input
            type="checkbox"
            checked={allShownSelected}
            indeterminate={!allShownSelected && shown.some((m) => sel.has(m.file))}
            onchange={toggleAll}
            aria-label="Select all"
          />
        </span>
        {#if sel.size > 0}
          <span class="bulk" role="columnheader">
            <span class="num">{sel.size} selected</span>
            {#if selectedUpdates.length}
              <button class="btn ghost" onclick={() => update(selectedUpdates)}><ArrowUp size={14} /> Update ({selectedUpdates.length})</button>
            {/if}
            <button class="btn ghost" onclick={() => setEnabled(selectedMods, true)}>Enable</button>
            <button class="btn ghost" onclick={() => setEnabled(selectedMods, false)}>Disable</button>
            <button class="btn ghost" onclick={() => setLocked(selectedMods, true)}><Lock size={14} /> Lock</button>
            <button class="btn ghost" onclick={() => setLocked(selectedMods, false)}><LockOpen size={14} /> Unlock</button>
            <button class="btn ghost danger" onclick={() => remove(selectedMods)}><Trash2 size={14} /> Remove</button>
            <span class="grow"></span>
            <button class="btn ghost" onclick={() => sel.clear()}>Clear</button>
          </span>
        {:else}
          {#snippet sortHead(key: SortKey, label: string)}
            <span
              role="columnheader"
              class="c-{key}"
              aria-sort={sort?.key === key ? (sort.desc ? "descending" : "ascending") : "none"}
            >
              <button type="button" class="sort" class:on={sort?.key === key} onclick={() => sortBy(key)}>
                {label}
                {#if sort?.key === key}
                  {#if sort.desc}<ChevronDown size={14} />{:else}<ChevronUp size={14} />{/if}
                {/if}
              </button>
            </span>
          {/snippet}
          {@render sortHead("name", "Name")}
          <span role="columnheader" class="c-action">Action</span>
          {@render sortHead("author", "Author")}
          {@render sortHead("source", "Source")}
          {@render sortHead("env", "Env")}
          {@render sortHead("active", "Active")}
          <span role="columnheader"></span>
          <span role="columnheader"></span>
        {/if}
      </div>

      {#each sorted as m (m.file)}
        {@const t = tracked[m.file]}
        {@const locked = !!t?.locked}
        {@const u = locked ? undefined : updates[m.file]}
        {@const icon = m.icon ?? t?.icon_url}
        {@const env = t?.env ?? m.env}
        {@const source = sourceOf(t)}
        <!-- Selection is only through the checkbox; the row itself does nothing on click. -->
        <div
          class="row"
          class:off={!m.enabled}
          class:locked
          class:sel={sel.has(m.file)}
          role="row"
          tabindex="-1"
          aria-selected={sel.has(m.file)}
          onmousedown={(e) => e.shiftKey && e.preventDefault()}
          oncontextmenu={(e) => context(e, m)}
        >
          <span role="gridcell" class="c-check">
            {#if locked}
              <button class="lock" title="Locked: click to unlock" aria-label="Unlock {m.name}" onclick={() => setLocked([m], false)}>
                <Lock size={18} />
              </button>
            {:else}
              <input
                type="checkbox"
                checked={sel.has(m.file)}
                onclick={(e) => {
                  // No preventDefault: the browser would undo the tick after
                  // Svelte set it. Mirror the selection instead.
                  sel.check(e, m.file, order);
                  e.currentTarget.checked = sel.has(m.file);
                }}
                aria-label="Select {m.name}"
              />
            {/if}
          </span>
          <span class="mod" role="gridcell">
            {#snippet pic()}
              {#if icon}
                <img class="thumb" src={icon} alt="" draggable="false" />
              {:else}
                <span class="thumb placeholder"><Package size={20} strokeWidth={1.5} /></span>
              {/if}
            {/snippet}
            {#if t?.project_id}
              <button type="button" class="pic-btn" tabindex="-1" aria-hidden="true" onclick={() => openProject(m)}>
                {@render pic()}
              </button>
            {:else}
              {@render pic()}
            {/if}
            <span class="names">
              {#if t?.project_id}
                <button
                  type="button"
                  class="name name-btn"
                  title="Open the {sourceLabel[sourceOf(t) ?? 'modrinth']} page of {m.name}"
                  onclick={() => openProject(m)}>{m.name}</button
                >
              {:else}
                <span class="name selectable" title={m.description ?? m.name}>{m.name}</span>
              {/if}
              <span class="file faint" title="{m.file}{m.version ? ` · version ${m.version}` : ''}">{m.file}</span>
            </span>
          </span>
          <span class="c-action" role="gridcell">
            {#if updating[m.file]}
              <span class="status"><LoaderCircle size={13} class="spin" /> Updating…</span>
            {:else if locked}
              <span class="status dim" title="Locked: not updated, enabled, disabled or removed">Locked</span>
            {:else if u}
              <button class="upd" title="Update to {u.latest.version_number}" onclick={() => update([u])}>
                <ArrowUp size={12} /> Update
              </button>
              <button class="whatsnew faint" title="What's new in {u.latest.version_number}" onclick={() => (changelog = u)}>
                {u.latest.version_number}
              </button>
            {:else if t?.pinned}
              <span class="status dim" title="Pinned: excluded from updates"><Pin size={11} /> Pinned</span>
            {:else if t?.curseforge_id && !t.project_id}
              <span class="status faint" title="Found on CurseForge; set an API key in Settings to check it for updates">
                No update checks
              </span>
            {:else if !t?.project_id}
              <span class="status faint" title={trackedLoaded ? "Not found on Modrinth, Gitea or CurseForge: no update checks" : ""}>
                {trackedLoaded ? "Not tracked" : ""}
              </span>
            {:else if checking}
              <span class="status faint">Checking…</span>
            {:else if checked}
              <span class="status dim">Up to date</span>
            {/if}
          </span>
          <span class="c-author dim" role="gridcell" title={m.authors.join(", ")}>
            {#if m.authors.length}
              {m.authors[0]}{#if m.authors.length > 1}<span class="faint"> +{m.authors.length - 1}</span>{/if}
            {/if}
          </span>
          <span class="c-source" role="gridcell">
            {#if source}
              <span class="source {source}">{sourceLabel[source]}</span>
            {/if}
          </span>
          <span class="c-env dim" role="gridcell">
            {#if env}
              <span class="env" title={envLabel[env]} aria-label={envLabel[env]}>
                {#if env === "client"}<Monitor size={18} />{:else if env === "server"}<Server size={18} />{:else}<Monitor
                    size={16}
                  /><Server size={16} />{/if}
              </span>
            {/if}
          </span>
          <span class="c-active" role="gridcell">
            <input
              type="checkbox"
              class="switch"
              checked={m.enabled}
              disabled={pending.has(m.file) || locked}
              title={locked ? "Locked" : ""}
              onchange={(e) => {
                const on = e.currentTarget.checked;
                e.currentTarget.checked = m.enabled;
                setEnabled([m], on);
              }}
              aria-label="{m.enabled ? 'Disable' : 'Enable'} {m.name}"
            />
          </span>
          <span role="gridcell">
            <button
              class="btn ghost icon"
              disabled={locked}
              title={locked ? "Locked" : `Remove ${m.name}`}
              aria-label="Remove {m.name}"
              onclick={() => remove([m])}
            >
              <Trash2 size={18} />
            </button>
          </span>
          <span role="gridcell">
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
    {:else if changelog.latest.changelog == null && isCurseForge(changelog.latest.id)}
      <p class="faint">Loading…</p>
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
    /* Proportions of the reference layout: name ≈ half, then action,
       author, env and active at about 1 : 3.5 : 2.5 : 2.5. */
    grid-template-columns:
      40px minmax(0, 9fr) minmax(104px, 1fr) minmax(0, 2.5fr) minmax(96px, 1.5fr) minmax(44px, 1.8fr)
      minmax(56px, 2fr) 40px 36px;
    align-items: center;
    gap: var(--s3);
    min-height: 76px;
    cursor: default;
    padding: var(--s2) var(--s3) var(--s2) var(--s2);
  }

  .row > span:first-child {
    display: grid;
    place-items: center;
  }

  .lock {
    display: grid;
    place-items: center;
    width: 28px;
    height: 28px;
    padding: 0;
    border: 0;
    border-radius: var(--radius-sm);
    background: transparent;
    color: var(--text-dim);
    cursor: pointer;
  }

  .lock:hover {
    background: var(--surface-3);
    color: var(--text);
  }

  .c-active {
    display: grid;
    justify-items: start;
  }

  .c-author {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 13px;
  }

  .c-env,
  .c-source {
    display: grid;
    justify-items: start;
  }

  /* Source badge: the catalog's own colour, dark text on all three. */
  .source {
    display: inline-flex;
    align-items: center;
    height: 22px;
    padding: 0 8px;
    border-radius: 6px;
    color: #1a0f0d;
    font-size: 12px;
    font-weight: 600;
    white-space: nowrap;
  }

  .source.modrinth {
    background: #1bd96a;
  }

  .source.curseforge {
    background: #f16436;
  }

  .source.gitea {
    background: #f6c6b8;
  }

  .row.off .c-source {
    opacity: 0.5;
  }

  .env {
    display: inline-flex;
    align-items: center;
    gap: 1px;
  }

  .c-action {
    display: grid;
    justify-items: start;
    gap: 2px;
    min-width: 0;
    font-size: 13px;
  }

  .status {
    display: inline-flex;
    align-items: center;
    gap: 4px;
  }

  .whatsnew {
    max-width: 100%;
    padding: 0;
    border: 0;
    background: transparent;
    font: inherit;
    font-size: 11px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    cursor: pointer;
  }

  .whatsnew:hover {
    color: var(--text);
    text-decoration: underline;
  }

  .bulk .grow {
    flex: 1;
  }

  .bulk .danger {
    color: var(--danger);
  }

  .row:hover:not(.head) {
    background: var(--surface-2);
  }

  .row.sel,
  .row.sel:hover:not(.head) {
    background: var(--accent-soft);
  }

  .row.head {
    min-height: 36px;
    padding-block: 0;
    background: var(--surface-2);
    color: var(--text);
    font-size: 13px;
    font-weight: 600;
  }

  .sort {
    display: inline-flex;
    align-items: center;
    gap: 2px;
    padding: 0;
    border: 0;
    background: none;
    color: inherit;
    font: inherit;
    cursor: pointer;
  }

  .sort:hover,
  .sort.on {
    color: var(--accent);
  }

  .row.head:has(.bulk) {
    background: var(--accent-soft);
  }

  .bulk {
    grid-column: 2 / -1;
    display: flex;
    align-items: center;
    gap: var(--s1);
    color: var(--text);
  }

  .bulk .btn {
    height: 28px;
  }

  .mod {
    display: flex;
    align-items: center;
    gap: var(--s4);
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
    gap: 4px;
    min-width: 0;
  }

  .names > span {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .name {
    font-weight: 600;
    font-size: 13px;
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
    font-size: 13px;
    text-align: left;
  }

  .name-btn:hover {
    text-decoration: underline;
    text-underline-offset: 3px;
  }



  .file {
    font-size: 13px;
  }

  /* Drawn here: WebKitGTK's native box grows but its tick does not. */
  .row input[type="checkbox"]:not(.switch) {
    appearance: none;
    position: relative;
    display: block;
    width: 20px;
    height: 20px;
    margin: 0;
    border: 0;
    border-radius: 3px;
    background: var(--surface-3);
    cursor: pointer;
  }

  .row input[type="checkbox"]:not(.switch):hover {
    background: color-mix(in srgb, var(--text) 18%, var(--surface-3));
  }

  .row input[type="checkbox"]:not(.switch):checked,
  .row input[type="checkbox"]:not(.switch):indeterminate {
    background: var(--accent);
  }

  .row input[type="checkbox"]:not(.switch):checked::after,
  .row input[type="checkbox"]:not(.switch):indeterminate::after {
    content: "";
    position: absolute;
    inset: 0;
    background: var(--accent-ink);
    mask: url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 16 16'%3E%3Cpath d='M4 8.5l2.7 2.7L12 5.3' fill='none' stroke='black' stroke-width='2.2' stroke-linecap='round' stroke-linejoin='round'/%3E%3C/svg%3E")
      center / 100% no-repeat;
  }

  .row input[type="checkbox"]:not(.switch):indeterminate::after {
    mask: url("data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 16 16'%3E%3Cpath d='M4 8h8' stroke='black' stroke-width='2.2' stroke-linecap='round'/%3E%3C/svg%3E")
      center / 100% no-repeat;
  }

  .c-active .switch {
    width: 40px;
    height: 24px;
    border-radius: 12px;
  }

  .c-active .switch::after {
    width: 18px;
    height: 18px;
    top: 3px;
    left: 3px;
  }

  .c-active .switch:checked::after {
    transform: translateX(16px);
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


  .row.off .mod,
  .row.off .c-action,
  .row.off .c-author,
  .row.off .c-env {
    opacity: 0.5;
  }

  .row.locked .c-active,
  .row.locked .btn:disabled {
    opacity: 0.45;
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
      grid-template-columns: 40px minmax(0, 1fr) 104px 56px 40px 36px;
    }

    .c-author,
    .c-source,
    .c-env {
      display: none;
    }
  }
</style>
