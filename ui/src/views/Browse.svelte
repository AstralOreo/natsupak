<script lang="ts">
  import {
    Axe,
    Blocks,
    BookOpen,
    Cog,
    Compass,
    Gauge,
    Gem,
    Library,
    Mountain,
    PackageSearch,
    PawPrint,
    Search,
    Sofa,
    Sparkles,
    Swords,
    TrainFront,
    Users,
    Utensils,
    Wand,
    Wrench,
  } from "@lucide/svelte";
  import GameHeader from "../components/GameHeader.svelte";

  // Mirrors Modrinth's project types and categories so the layout is final;
  // search itself lands with the Modrinth client (milestone M4).
  const types = ["Mods", "Modpacks", "Resource Packs", "Shaders", "Data Packs"];
  const categories = [
    { label: "Adventure", icon: Compass },
    { label: "Decoration", icon: Sofa },
    { label: "Equipment", icon: Swords },
    { label: "Food", icon: Utensils },
    { label: "Game Mechanics", icon: Cog },
    { label: "Library", icon: Library },
    { label: "Magic", icon: Wand },
    { label: "Mobs", icon: PawPrint },
    { label: "Optimization", icon: Gauge },
    { label: "Social", icon: Users },
    { label: "Storage", icon: Blocks },
    { label: "Technology", icon: Wrench },
    { label: "Transportation", icon: TrainFront },
    { label: "Utility", icon: Axe },
    { label: "Worldgen", icon: Mountain },
    { label: "Economy", icon: Gem },
    { label: "Cursed", icon: Sparkles },
    { label: "Minigame", icon: BookOpen },
  ];
  const loaders = ["Fabric", "Quilt", "Forge", "NeoForge"];
</script>

<div class="page">
  <GameHeader active="browse" />

  <div class="body">
    <aside class="filters" aria-label="Filters">
      <h3>Categories</h3>
      <ul>
        <li><button class="cat on" disabled><Blocks size={15} /> All</button></li>
        {#each categories as c (c.label)}
          <li><button class="cat" disabled><c.icon size={15} /> {c.label}</button></li>
        {/each}
      </ul>
      <h3>Mod loader</h3>
      <ul>
        {#each loaders as l (l)}
          <li><label class="check"><input type="checkbox" disabled /> {l}</label></li>
        {/each}
      </ul>
    </aside>

    <section class="results">
      <div class="types" role="tablist" aria-label="Content type">
        {#each types as t, i (t)}
          <button role="tab" aria-selected={i === 0} class:on={i === 0} disabled>{t}</button>
        {/each}
      </div>

      <div class="toolbar">
        <label class="search">
          <Search size={15} />
          <input disabled placeholder="Search Modrinth" aria-label="Search Modrinth" />
        </label>
        <label class="field">
          <span class="dim">Game version</span>
          <select disabled><option>All versions</option></select>
        </label>
        <label class="field">
          <span class="dim">Sort by</span>
          <select disabled><option>Relevance</option></select>
        </label>
      </div>

      <div class="empty">
        <PackageSearch size={44} strokeWidth={1.3} />
        <h2>Browsing arrives with Modrinth support</h2>
        <p>
          Search, one-click install with dependencies and update checks are the next milestone. Until then, give an
          instance a mod loader and drop .jar files into its mods folder; they show up on its Mods tab.
        </p>
      </div>
    </section>
  </div>
</div>

<style>
  .page {
    display: grid;
    grid-template-rows: auto 1fr;
    height: 100%;
    min-height: 0;
  }

  .body {
    display: grid;
    grid-template-columns: 220px 1fr;
    min-height: 0;
  }

  .filters {
    overflow: auto;
    padding: var(--s4) var(--s3) var(--s5) var(--s5);
    border-right: 1px solid var(--border);
  }

  .filters h3 {
    margin: var(--s2) 0 var(--s2) var(--s2);
    color: var(--text-faint);
    font-size: 12px;
  }

  .filters ul {
    margin: 0 0 var(--s4);
    padding: 0;
    list-style: none;
  }

  .cat {
    display: flex;
    align-items: center;
    gap: var(--s3);
    width: 100%;
    height: 32px;
    padding: 0 var(--s2);
    border: 0;
    border-radius: var(--radius);
    background: transparent;
    color: var(--text-dim);
    font: inherit;
    text-align: left;
  }

  .cat.on {
    background: var(--surface-2);
    color: var(--text);
  }

  .check {
    display: flex;
    align-items: center;
    gap: var(--s2);
    height: 30px;
    padding: 0 var(--s2);
    color: var(--text-dim);
  }

  .results {
    display: grid;
    grid-template-rows: auto auto 1fr;
    min-width: 0;
    min-height: 0;
    overflow: auto;
  }

  .types {
    display: flex;
    gap: var(--s2);
    padding: var(--s4) var(--s5) 0;
    overflow-x: auto;
  }

  .types button {
    flex: none;
    height: 30px;
    padding: 0 var(--s3);
    border: 0;
    border-radius: 15px;
    background: var(--surface);
    color: var(--text-dim);
    font: inherit;
    font-weight: 600;
  }

  .types button.on {
    background: var(--accent);
    color: var(--accent-ink);
  }

  .toolbar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--s2) var(--s4);
    padding: var(--s3) var(--s5);
  }

  .search {
    display: flex;
    align-items: center;
    gap: var(--s2);
    flex: 1 1 260px;
    max-width: 480px;
    height: 34px;
    padding: 0 var(--s3);
    border-radius: var(--radius);
    background: var(--surface);
    color: var(--text-faint);
  }

  .search input {
    flex: 1;
    height: 100%;
    padding: 0;
    border: 0;
    background: transparent;
  }

  .field {
    display: flex;
    align-items: center;
    gap: var(--s2);
  }

  .field select {
    height: 34px;
    border: 0;
    background: var(--surface);
  }

  .empty {
    justify-items: center;
    align-content: center;
    text-align: center;
    max-width: none;
    padding: var(--s6) var(--s5);
  }

  .empty p {
    max-width: 56ch;
  }

  button:disabled,
  select:disabled,
  input:disabled {
    cursor: default;
  }

  @media (max-width: 760px) {
    .body {
      grid-template-columns: 1fr;
    }

    .filters {
      display: none;
    }
  }
</style>
