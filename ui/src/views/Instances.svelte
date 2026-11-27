<script lang="ts">
  import Select from "../components/Select.svelte";
  import {
    Copy,
    Eye,
    FileArchive,
    FileDown,
    Folder,
    FolderInput,
    Image,
    LayoutGrid,
    List,
    ListChecks,
    Plus,
    Puzzle,
    Search,
    Share2,
    Trash2,
  } from "@lucide/svelte";
  import { save } from "@tauri-apps/plugin-dialog";
  import ExportPackDialog from "../components/ExportPackDialog.svelte";
  import InstanceDialogs from "../components/InstanceDialogs.svelte";
  import { browse } from "../lib/browse.svelte";
  import { api, message } from "../lib/api";
  import ContextMenu, { type MenuItem } from "../components/ContextMenu.svelte";
  import GameHeader from "../components/GameHeader.svelte";
  import InstanceCard from "../components/InstanceCard.svelte";
  import NewInstanceDialog from "../components/NewInstanceDialog.svelte";
  import { deleteInstance, importModpack, openFolder } from "../lib/actions";
  import { app } from "../lib/store.svelte";
  import type { Instance } from "../lib/types";

  type Sort = "name" | "played" | "version";
  const stored = (k: string, d: string) => localStorage.getItem(`instances.${k}`) ?? d;

  let creating = $state(false);
  let query = $state("");
  let sort = $state<Sort>(stored("sort", "played") as Sort);
  let layout = $state<"grid" | "list">(stored("layout", "grid") as "grid" | "list");
  let menu = $state<{ x: number; y: number; items: MenuItem[] } | null>(null);

  $effect(() => {
    localStorage.setItem("instances.sort", sort);
    localStorage.setItem("instances.layout", layout);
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
  let hasGroups = $derived(groups.some(([g]) => g !== ""));
  let total = $derived(groups.reduce((n, [, l]) => n + l.length, 0));

  let dialog = $state<"group" | "clone" | "image" | null>(null);
  let dialogTarget = $state<Instance | null>(null);
  let exportTarget = $state<Instance | null>(null);
  let exporting = $state(false);

  function ask_(kind: "group" | "clone" | "image", inst: Instance) {
    dialogTarget = inst;
    dialog = kind;
  }

  async function logsZip(inst: Instance) {
    const path = await save({
      title: "Save logs",
      defaultPath: `${inst.config.name} logs.zip`.replace(/[/\\]/g, "-"),
      filters: [{ name: "Zip archive", extensions: ["zip"] }],
    });
    if (!path) return;
    try {
      const n = await api.exportLogs(inst.id, path.endsWith(".zip") ? path : `${path}.zip`);
      app.info(`Saved ${n} log file${n === 1 ? "" : "s"}`);
    } catch (e) {
      app.error(message(e));
    }
  }

  function context(e: MouseEvent, inst: Instance) {
    const idle = inst.state === "idle";
    menu = {
      x: e.clientX,
      y: e.clientY,
      items: [
        { label: "Add Content", icon: Puzzle, run: () => browse.openFor(inst.id) },
        { label: "Move to…", icon: FolderInput, divider: true, run: () => ask_("group", inst) },
        { label: "View Instance", icon: Eye, run: () => app.openInstance(inst.id) },
        { label: "Open Folder", icon: Folder, external: true, run: () => openFolder(inst.game_dir) },
        { label: "Create logs.zip", icon: FileArchive, external: true, run: () => logsZip(inst) },
        { label: "Change Image…", icon: Image, run: () => ask_("image", inst) },
        { label: "Instance Options", icon: ListChecks, run: () => app.openInstance(inst.id, "settings") },
        { label: "Clone as…", icon: Copy, disabled: !idle, run: () => ask_("clone", inst) },
        { label: "Share as Modpack…", icon: Share2, divider: true, run: () => (exportTarget = inst, exporting = true) },
        { label: "Delete Instance", icon: Trash2, danger: true, disabled: !idle, run: () => deleteInstance(inst) },
      ],
    };
  }
</script>

<div class="page">
  <GameHeader active="instances">
    {#snippet actions()}
      <button class="btn" onclick={importModpack} title="Import a Modrinth .mrpack"><FileDown size={15} /> Import</button>
      <button class="btn primary" onclick={() => (creating = true)}><Plus size={15} /> Create Instance</button>
    {/snippet}
  </GameHeader>

  <div class="toolbar">
    <label class="search">
      <Search size={15} />
      <input type="search" placeholder="Search instances" bind:value={query} aria-label="Search instances" />
    </label>
    <span class="grow"></span>
    <label class="sort">
      <span class="dim">Sort by</span>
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
    <div class="toggle" role="radiogroup" aria-label="Layout">
      <button
        class="btn icon ghost"
        class:on={layout === "grid"}
        role="radio"
        aria-checked={layout === "grid"}
        aria-label="Grid"
        onclick={() => (layout = "grid")}><LayoutGrid size={16} /></button
      >
      <button
        class="btn icon ghost"
        class:on={layout === "list"}
        role="radio"
        aria-checked={layout === "list"}
        aria-label="List"
        onclick={() => (layout = "list")}><List size={16} /></button
      >
    </div>
  </div>

  <div class="scroll">
    {#if app.instances.length === 0}
      <div class="empty">
        <p>No instances yet. Each instance is a separate Minecraft setup with its own worlds and settings.</p>
        <button class="btn primary" onclick={() => (creating = true)}><Plus size={15} /> Create Instance</button>
      </div>
    {:else if total === 0}
      <div class="empty"><p>No instances match “{query}”.</p></div>
    {:else}
      {#each groups as [group, list] (group)}
        <section>
          {#if hasGroups}
            <h2>{group || "Ungrouped"} <span class="faint num">{list.length}</span></h2>
          {/if}
          {#if layout === "list"}
            <div class="list-head faint" aria-hidden="true">
              <span></span><span>Name</span><span>Playtime</span><span>Last played</span><span></span>
            </div>
          {/if}
          <div class={layout}>
            {#each list as inst (inst.id)}
              <InstanceCard {inst} {layout} oncontext={context} />
            {/each}
          </div>
        </section>
      {/each}
    {/if}
  </div>
</div>

<NewInstanceDialog bind:open={creating} />
<InstanceDialogs target={dialogTarget} bind:mode={dialog} />
{#if exportTarget}<ExportPackDialog bind:open={exporting} instance={exportTarget} />{/if}
{#if menu}
  <ContextMenu {...menu} onclose={() => (menu = null)} />
{/if}

<style>
  .page {
    display: grid;
    grid-template-rows: auto auto 1fr;
    height: 100%;
    min-height: 0;
  }

  .toolbar {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: var(--s2) var(--s3);
    padding: var(--s4) var(--s5);
  }

  .grow {
    flex: 1;
  }

  .search {
    display: flex;
    align-items: center;
    gap: var(--s2);
    width: min(320px, 100%);
    height: 34px;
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

  .sort {
    display: flex;
    align-items: center;
    gap: var(--s2);
  }

  .sort :global(.select) {
    height: 34px;
    border: 0;
    background: var(--surface);
  }

  .toggle {
    display: inline-flex;
    padding: 2px;
    border-radius: var(--radius);
    background: var(--surface);
  }

  .toggle .btn {
    width: 30px;
    height: 30px;
    color: var(--text-dim);
  }

  .toggle .btn.on {
    background: var(--surface-3);
    color: var(--text);
  }

  .scroll {
    overflow: auto;
    padding: 0 var(--s5) var(--s5);
    display: grid;
    align-content: start;
    gap: var(--s5);
  }

  section {
    display: grid;
    gap: var(--s3);
  }

  h2 .faint {
    font-weight: 400;
    margin-left: var(--s1);
  }

  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(168px, 1fr));
    gap: var(--s4);
  }

  .list {
    display: grid;
    gap: 2px;
  }

  .list-head {
    display: grid;
    grid-template-columns: 40px 1fr 150px 120px 30px;
    gap: var(--s3);
    padding: 0 var(--s3);
    font-size: 11px;
    margin-bottom: calc(var(--s2) * -1);
  }

  @media (max-width: 700px) {
    .list-head {
      display: none;
    }
  }
</style>
