<script lang="ts">
  import Select from "../components/Select.svelte";
  import { FileDown, FolderInput, LayoutGrid, List, Plus, Search, Trash2, X } from "@lucide/svelte";
  import { ask } from "@tauri-apps/plugin-dialog";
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

  // Multi-selection: Ctrl+click adds/removes, Shift+click selects a range.
  // A plain click still opens the instance.
  const sel = new Selection();
  let order = $derived(groups.flatMap(([, l]) => l.map((i) => i.id)));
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

</script>

<svelte:window onkeydown={keydown} />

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
    {#if sel.size > 0}
      <span class="bulk">
        <span class="num">{sel.size} selected</span>
        <button class="btn ghost" onclick={() => (moving = "group")}><FolderInput size={14} /> Move to…</button>
        <button class="btn ghost danger" onclick={removeChosen}><Trash2 size={14} /> Delete…</button>
        <button class="btn ghost icon" title="Clear selection" aria-label="Clear selection" onclick={() => sel.clear()}
          ><X size={15} /></button
        >
      </span>
    {/if}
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
              <InstanceCard {inst} {layout} selected={sel.has(inst.id)} onselect={select} oncontext={context} />
            {/each}
          </div>
        </section>
      {/each}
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

  .bulk {
    display: flex;
    align-items: center;
    gap: var(--s1);
    padding-left: var(--s2);
  }

  .bulk .btn {
    height: 30px;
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
