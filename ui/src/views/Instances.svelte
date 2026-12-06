<script lang="ts">
  import Select from "../components/Select.svelte";
  import { ChevronDown, ChevronRight, FileDown, Folder, FolderInput, LayoutGrid, List, Plus, Search, Trash2, X } from "@lucide/svelte";
  import { ask } from "../lib/confirm.svelte";
  import ContextMenu, { type MenuItem } from "../components/ContextMenu.svelte";
  import InstanceDialogs from "../components/InstanceDialogs.svelte";
  import { api, message } from "../lib/api";
  import { Selection } from "../lib/selection.svelte";
  import GameHeader from "../components/GameHeader.svelte";
  import InstanceCard from "../components/InstanceCard.svelte";
  import NewInstanceDialog from "../components/NewInstanceDialog.svelte";
  import { importModpack } from "../lib/actions";
  import { app } from "../lib/store.svelte";
  import type { Instance } from "../lib/types";

  type Sort = "name" | "played" | "version";
  const stored = (k: string, d: string) => localStorage.getItem(`instances.${k}`) ?? d;

  let creating = $state(false);
  let query = $state("");
  let sort = $state<Sort>(stored("sort", "played") as Sort);
  let layout = $state<"grid" | "list">(stored("layout", "grid") as "grid" | "list");
  /** Tile sizes from CurseForge (xs … xl), as tile widths in px. */
  const tileSizes = [120, 144, 168, 192, 260];
  let tileSize = $state(Math.min(4, Math.max(0, Number(stored("tile", "2")) || 0)));
  /** The group folder that is open; null shows the folders and ungrouped instances. */
  let openGroup = $state<string | null>(null);
  let groupsExpanded = $state(false);

  $effect(() => {
    localStorage.setItem("instances.sort", sort);
    localStorage.setItem("instances.layout", layout);
    localStorage.setItem("instances.tile", String(tileSize));
  });

  const collator = new Intl.Collator(undefined, { numeric: true, sensitivity: "base" });

  let groups = $derived.by(() => {
    const q = query.trim().toLowerCase();
    const list = app.instances
      .filter(
        (i) =>
          !q ||
          i.config.name.toLowerCase().includes(q) ||
          i.config.minecraft_version.includes(q) ||
          (i.config.group ?? "").toLowerCase().includes(q),
      )
      .sort((a, b) => {
        if (sort === "played") return (b.config.last_played ?? 0) - (a.config.last_played ?? 0);
        if (sort === "version") return collator.compare(b.config.minecraft_version, a.config.minecraft_version);
        return collator.compare(a.config.name, b.config.name);
      });
    const map = new Map<string, Instance[]>();
    for (const i of list) {
      const g = i.config.group ?? "";
      if (!map.has(g)) map.set(g, []);
      map.get(g)!.push(i);
    }
    // Named groups alphabetically, ungrouped last.
    return [...map.entries()].sort(([a], [b]) => (a === "" ? 1 : b === "" ? -1 : collator.compare(a, b)));
  });
  // Like CurseForge's folders: named groups are boxes above the grid and open
  // into their own view. A search looks through every group at once.
  let searching = $derived(query.trim() !== "");
  let folders = $derived(
    searching ? [] : (groups.filter(([g]) => g !== "") as [string, Instance[]][]),
  );
  let shown = $derived.by((): Instance[] => {
    if (searching) return groups.flatMap(([, l]) => l);
    return groups.find(([g]) => g === (openGroup ?? ""))?.[1] ?? [];
  });
  $effect(() => {
    if (openGroup !== null && !app.instances.some((i) => i.config.group === openGroup)) openGroup = null;
  });

  // Multi-selection: Ctrl+click adds/removes, Shift+click selects a range.
  // A plain click still opens the instance.
  const sel = new Selection();
  let order = $derived(shown.map((i) => i.id));
  let chosen = $derived(app.instances.filter((i) => sel.has(i.id)));
  let menu = $state<{ x: number; y: number; items: MenuItem[] } | null>(null);
  let moving = $state<"group" | null>(null);

  $effect(() => sel.retain(new Set(app.instances.map((i) => i.id))));

  function select(e: MouseEvent, inst: Instance): boolean {
    if (!(e.ctrlKey || e.metaKey || e.shiftKey)) {
      sel.clear();
      return false;
    }
    sel.click(e, inst.id, order);
    return true;
  }

  function context(e: MouseEvent, inst: Instance) {
    if (sel.has(inst.id) && sel.size > 1) {
      menu = {
        x: e.clientX,
        y: e.clientY,
        items: [
          { label: `Move ${sel.size} to…`, icon: FolderInput, run: () => (moving = "group") },
          { label: `Delete ${sel.size} instances…`, icon: Trash2, danger: true, run: removeChosen },
        ],
      };
    } else {
      sel.clear();
      app.openInstanceMenu(e, inst);
    }
  }

  async function removeChosen() {
    const busy = chosen.filter((i) => i.state !== "idle");
    const todo = chosen.filter((i) => i.state === "idle");
    if (todo.length === 0) {
      app.error("Running instances can't be deleted.");
      return;
    }
    const names = todo.map((i) => `• ${i.config.name}`).join("\n");
    const ok = await ask(
      `Delete ${todo.length} instance${todo.length === 1 ? "" : "s"}? All their saved games are deleted as well.\n\n${names}${
        busy.length ? `\n\n${busy.length} running instance${busy.length === 1 ? " is" : "s are"} skipped.` : ""
      }`,
      { title: "Delete instances", kind: "warning", okLabel: "Delete", cancelLabel: "Cancel" },
    );
    if (!ok) return;
    let done = 0;
    for (const i of todo) {
      try {
        await api.deleteInstance(i.id);
        app.instances = app.instances.filter((x) => x.id !== i.id);
        done++;
      } catch (e) {
        app.error(`${i.config.name}: ${message(e)}`);
      }
    }
    sel.clear();
    if (done) app.info(`Deleted ${done} instance${done === 1 ? "" : "s"}`);
  }

  function keydown(e: KeyboardEvent) {
    if (e.key === "Escape" && sel.size && !menu && !moving) sel.clear();
  }

  $effect(() => {
    const all = () => sel.set(order);
    window.addEventListener("app:select-all", all);
    return () => window.removeEventListener("app:select-all", all);
  });
  let total = $derived(groups.reduce((n, [, l]) => n + l.length, 0));

  function check(e: MouseEvent, inst: Instance) {
    sel.check(e, inst.id, order);
  }

</script>

<svelte:window onkeydown={keydown} />

<div class="page">
  <GameHeader active="instances">
    {#snippet actions()}
      <button class="btn primary" onclick={() => (creating = true)}><Plus size={20} /> Create Instance</button>
      <button class="btn" onclick={importModpack} title="Import a modpack file (.mrpack or CurseForge .zip)"
        ><FileDown size={20} /> Import</button
      >
    {/snippet}
  </GameHeader>

  <div class="toolbar">
    <label class="search">
      <Search size={20} />
      <input type="search" placeholder="Search instances" bind:value={query} aria-label="Search instances" />
      {#if query}
        <button class="clear" aria-label="Clear search" onclick={() => (query = "")}><X size={18} /></button>
      {/if}
    </label>
    {#if sel.size > 0}
      <span class="bulk">
        <span class="num">{sel.size} selected</span>
        <button class="btn ghost" onclick={() => (moving = "group")}><FolderInput size={18} /> Move to…</button>
        <button class="btn ghost danger" onclick={removeChosen}><Trash2 size={18} /> Delete…</button>
        <button class="btn ghost icon" title="Clear selection" aria-label="Clear selection" onclick={() => sel.clear()}
          ><X size={18} /></button
        >
      </span>
    {/if}
    <span class="grow"></span>
    <label class="sort">
      <span>Sort by</span>
      <Select
        bind:value={sort}
        label="Sort by"
        options={[
          { value: "played", label: "Last played" },
          { value: "name", label: "Name" },
          { value: "version", label: "Game version" },
        ]}
      />
    </label>
    {#if layout === "grid"}
      <label class="size" title="Tile size">
        <span class="sr">Tile size</span>
        <input
          type="range"
          min="0"
          max="4"
          step="1"
          bind:value={tileSize}
          style:--pct="{tileSize * 25}%"
          aria-label="Tile size"
        />
      </label>
    {/if}
    <div class="toggle" role="radiogroup" aria-label="Layout">
      <button
        class="btn icon ghost"
        class:on={layout === "grid"}
        role="radio"
        aria-checked={layout === "grid"}
        aria-label="Tiles"
        title="Tiles"
        onclick={() => (layout = "grid")}><LayoutGrid size={20} /></button
      >
      <button
        class="btn icon ghost"
        class:on={layout === "list"}
        role="radio"
        aria-checked={layout === "list"}
        aria-label="List"
        title="List"
        onclick={() => (layout = "list")}><List size={20} /></button
      >
    </div>
  </div>

  <div class="scroll" style:--tile="{tileSizes[tileSize]}px">
    {#if app.instances.length === 0}
      <div class="empty">
        <p>No instances yet. Each instance is a separate Minecraft setup with its own worlds and settings.</p>
        <button class="btn primary" onclick={() => (creating = true)}><Plus size={18} /> Create Instance</button>
      </div>
    {:else if total === 0}
      <div class="empty"><p>No instances match “{query}”.</p></div>
    {:else}
      {#if openGroup !== null}
        <nav class="crumbs" aria-label="Folder">
          <button onclick={() => (openGroup = null)}>My Instances</button>
          <ChevronRight size={16} />
          <span class="here">{openGroup}</span>
        </nav>
      {:else if folders.length > 0}
        <div class="folders" class:expanded={groupsExpanded}>
          {#each folders as [name, list] (name)}
            <button class="folder" onclick={() => (openGroup = name)} title={name}>
              <Folder size={20} />
              <span class="fname">{name}</span>
              <span class="count num">{list.length}</span>
            </button>
          {/each}
        </div>
        {#if folders.length > 6}
          <button class="show-all" onclick={() => (groupsExpanded = !groupsExpanded)}>
            {groupsExpanded ? "Show less" : "Show all"}
            <ChevronDown size={20} style={groupsExpanded ? "transform: rotate(180deg)" : ""} />
          </button>
        {/if}
      {/if}

      {#if layout === "list" && shown.length}
        <div class="list-head" aria-hidden="true">
          <span></span><span>Name</span><span>Playtime</span><span>Last played</span><span></span>
        </div>
      {/if}
      <div class={layout}>
        {#each shown as inst (inst.id)}
          <InstanceCard
            {inst}
            {layout}
            selected={sel.has(inst.id)}
            onselect={select}
            oncheck={check}
            oncontext={context}
          />
        {/each}
      </div>
    {/if}
  </div>
</div>

<NewInstanceDialog bind:open={creating} />

{#if menu}
  <ContextMenu {...menu} onclose={() => (menu = null)} />
{/if}

<InstanceDialogs target={chosen[0] ?? null} others={chosen.slice(1)} bind:mode={moving} />


<style>
  .page {
    display: grid;
    grid-template-rows: auto auto 1fr;
    height: 100%;
    min-height: 0;
  }

  /* CurseForge's "My Modpacks" header row: search on the left, sort, tile
     size and layout on the right. */
  .toolbar {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: var(--s2) 20px;
    padding: 12px var(--page-x);
  }

  .grow {
    flex: 1;
  }

  .bulk {
    display: flex;
    align-items: center;
    gap: var(--s1);
  }

  .search {
    position: relative;
    display: flex;
    align-items: center;
    width: min(360px, 100%);
    color: var(--text-dim);
  }

  .search :global(svg:first-child) {
    position: absolute;
    left: 8px;
    pointer-events: none;
  }

  .search input {
    width: 100%;
    padding: 0 36px;
  }

  .search input::-webkit-search-cancel-button {
    display: none;
  }

  .clear {
    position: absolute;
    right: 4px;
    display: grid;
    place-items: center;
    width: 28px;
    height: 28px;
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--text-dim);
    cursor: pointer;
  }

  .clear:hover {
    color: var(--text);
  }

  .sort {
    display: flex;
    align-items: center;
    gap: 12px;
    color: var(--text-dim);
  }

  .sort :global(.select) {
    min-width: 170px;
    height: 36px;
  }

  .size {
    display: flex;
    align-items: center;
    width: 120px;
    height: 36px;
  }

  .sr {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
  }

  /* CurseForge's range slider: a 4px track, accent fill, a 12px round thumb. */
  .size input {
    appearance: none;
    width: 100%;
    height: 4px;
    padding: 0;
    border: 0;
    border-radius: 2px;
    background: linear-gradient(90deg, var(--accent) var(--pct), var(--surface-3) var(--pct));
    cursor: pointer;
  }

  .size input::-webkit-slider-thumb {
    appearance: none;
    width: 12px;
    height: 12px;
    border-radius: 50%;
    background: var(--accent);
    transition: box-shadow 0.15s ease-in-out;
  }

  .size input:hover::-webkit-slider-thumb {
    box-shadow: 0 0 0 2px var(--accent-hover);
  }

  .toggle {
    display: inline-flex;
  }

  .toggle .btn.on {
    background: var(--surface-3);
    color: var(--text);
  }

  .scroll {
    overflow: auto;
    padding: 0 var(--page-x) var(--page-top);
    display: grid;
    align-content: start;
    gap: 12px;
  }

  /* Group folders: 280×52 boxes that wrap, three rows unless expanded. */
  .folders {
    display: flex;
    flex-wrap: wrap;
    gap: 12px;
    max-height: 180px;
    overflow: hidden;
  }

  .folders.expanded {
    max-height: none;
  }

  .folder {
    display: flex;
    align-items: center;
    gap: 16px;
    width: 280px;
    height: 52px;
    padding: 0 12px;
    border: 1px solid transparent;
    background: var(--rail);
    color: var(--text-faint);
    font: inherit;
    text-align: left;
    cursor: pointer;
    transition: background 0.1s ease-in;
  }

  .folder:hover {
    background: var(--surface-2);
  }

  .fname {
    flex: 1;
    min-width: 0;
    color: var(--text);
    font-size: 16px;
    font-weight: 500;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .count {
    color: var(--text-faint);
  }

  .show-all {
    display: flex;
    align-items: center;
    justify-self: end;
    gap: 8px;
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--text-dim);
    font: inherit;
    cursor: pointer;
  }

  .show-all:hover {
    color: var(--text);
  }

  .crumbs {
    display: flex;
    align-items: center;
    gap: 4px;
    padding: 8px 0;
    color: var(--text-faint);
    font-family: var(--font-brand);
    font-weight: 500;
  }

  .crumbs button {
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--text-dim);
    font: inherit;
    cursor: pointer;
  }

  .crumbs button:hover {
    text-decoration: underline;
  }

  .crumbs .here {
    opacity: 0.5;
  }

  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(var(--tile), 1fr));
    gap: 12px 10px;
  }

  .list {
    display: grid;
    gap: 2px;
  }

  .list-head {
    display: grid;
    grid-template-columns: 40px 1fr 150px 120px 36px;
    gap: var(--s3);
    height: 36px;
    align-items: center;
    padding: 0 var(--s3);
    background: var(--surface-3);
    color: var(--text-dim);
    margin-bottom: -10px;
  }

  @media (max-width: 700px) {
    .list-head {
      display: none;
    }
  }
</style>
