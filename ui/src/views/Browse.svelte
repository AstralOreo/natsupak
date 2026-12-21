<script lang="ts" module>
  import type { Category, Source } from "../lib/types";

  const categoryCache = new Map<Source, Promise<Category[]>>();
</script>

<script lang="ts">
  import Select from "../components/Select.svelte";
  import {
    Axe,
    Blocks,
    Check,
    Cog,
    Compass,
    Download,
    Gauge,
    Gem,
    Heart,
    Library,
    LoaderCircle,
    Mountain,
    PackageSearch,
    PawPrint,
    Search,
    Sofa,
    Sparkles,
    Swords,
    Tag,
    TrainFront,
    Users,
    Utensils,
    Wand,
    Wrench,
    X,
  } from "@lucide/svelte";
  import { untrack } from "svelte";
  import GameHeader from "../components/GameHeader.svelte";
  import InstallTargetDialog from "../components/InstallTargetDialog.svelte";
  import { api } from "../lib/api";
  import { browse, installable, typeLabels } from "../lib/browse.svelte";
  import { agoIso, compact, loaderLabel } from "../lib/format";
  import { keepScroll } from "../lib/scroll";
  import { app } from "../lib/store.svelte";
  import { isCurseForge, isGitea, type ProjectType, type SearchHit, type SortIndex } from "../lib/types";

  const types: ProjectType[] = ["mod", "resourcepack", "shader", "modpack"];
  const sorts: { id: SortIndex; label: string }[] = [
    // Popularity takes the place of Follows: on Modrinth and Gitea it is the
    // follower count, on CurseForge (which has no follows) its own ranking.
    { id: "relevance", label: "Relevance" },
    { id: "popularity", label: "Popularity" },
    { id: "downloads", label: "Downloads" },
    { id: "newest", label: "Newest" },
    { id: "updated", label: "Recently updated" },
  ];
  const icons: Record<string, typeof Tag> = {
    adventure: Compass,
    decoration: Sofa,
    equipment: Swords,
    food: Utensils,
    "game-mechanics": Cog,
    library: Library,
    magic: Wand,
    mobs: PawPrint,
    optimization: Gauge,
    social: Users,
    storage: Blocks,
    technology: Wrench,
    transportation: TrainFront,
    utility: Axe,
    worldgen: Mountain,
    economy: Gem,
    cursed: Sparkles,
  };
  const pretty = (s: string) => s.replace(/-/g, " ").replace(/^\w/, (c) => c.toUpperCase());

  // Each source has its own categories (CurseForge's are ids with labels).
  let categories = $state<Category[]>([]);
  $effect(() => {
    const source = browse.source;
    let list = categoryCache.get(source);
    if (!list) {
      list = api.modrinthCategories(source).catch(() => {
        categoryCache.delete(source);
        return [];
      });
      categoryCache.set(source, list);
    }
    list.then((c) => browse.source === source && (categories = c));
  });

  let releases = $state<string[]>([]);
  api
    .listVersions()
    .then((v) => (releases = v.versions.filter((x) => x.kind === "release").map((x) => x.id)))
    .catch(() => {});

  // Sidebar groups for the current type: Modrinth's own headers.
  let groups = $derived.by(() => {
    const wanted = categories.filter((c) => c.project_type === browse.type);
    const order = ["categories", "features", "resolutions", "performance impact"];
    const map = new Map<string, Category[]>();
    for (const c of wanted) {
      if (!map.has(c.header)) map.set(c.header, []);
      map.get(c.header)!.push(c);
    }
    return [...map.entries()].sort(([a], [b]) => order.indexOf(a) - order.indexOf(b));
  });

  let target = $derived(browse.target);
  const sourceNames: Record<Source, string> = { modrinth: "Modrinth", curseforge: "CurseForge", gitea: "Gitea" };
  let sourceName = $derived(sourceNames[browse.source]);
  browse.checkSources();

  function setSource(s: Source) {
    if (browse.source === s) return;
    // Category names differ between sources.
    browse.categories = [];
    browse.pickSource(s);
  }
  let canInstall = $derived(installable.includes(browse.type));

  // Search as filters change; typing is debounced.
  let timer: ReturnType<typeof setTimeout> | undefined;
  // A search still waiting when the page closes is dropped.
  $effect(() => () => clearTimeout(timer));
  $effect(() => {
    void [browse.source, browse.type, browse.categories.length, browse.sort, browse.targetId, browse.loaders.length, browse.gameVersion];
    void browse.categories.join();
    untrack(() => browse.searchIfChanged());
  });
  $effect(() => {
    void browse.targetId;
    untrack(() => browse.refreshInstalled());
  });
  // Infinite scroll: the next page loads when the "Show more" row comes
  // near the bottom of the results. The button stays as a fallback.
  let moreVisible = $state(false);
  function watchMore(node: HTMLElement) {
    const io = new IntersectionObserver(([e]) => (moreVisible = e.isIntersecting), {
      root: node.closest(".scroll"),
      rootMargin: "0px 0px 600px 0px",
    });
    io.observe(node);
    return () => {
      io.disconnect();
      moreVisible = false;
    };
  }
  $effect(() => {
    // Re-checked after each page, so a short page keeps loading until the
    // list fills the view.
    if (moreVisible && !browse.loading && !browse.error && browse.hits.length < browse.total) {
      untrack(() => browse.search(true));
    }
  });

  // The search box has the cursor as soon as the page opens, so typing
  // searches right away (CurseForge does the same).
  function focusOnOpen(node: HTMLInputElement) {
    node.focus({ preventScroll: true });
  }

  function typed(v: string) {
    browse.query = v;
    clearTimeout(timer);
    timer = setTimeout(() => browse.search(), 300);
  }

  function toggleCategory(name: string) {
    browse.categories = browse.categories.includes(name)
      ? browse.categories.filter((c) => c !== name)
      : [...browse.categories, name];
  }

  function toggleLoader(name: string) {
    browse.loaders = browse.loaders.includes(name) ? browse.loaders.filter((c) => c !== name) : [...browse.loaders, name];
  }

  function setType(t: ProjectType) {
    if (browse.type === t) return;
    browse.type = t;
    browse.categories = [];
  }

  let picking = $state<{ id: string; title: string; type: ProjectType; loaders: string[] } | null>(null);
  let pickerOpen = $state(false);

  function install(e: MouseEvent, hit: SearchHit) {
    e.stopPropagation();
    if (target) {
      browse.install(target.id, hit.project_id, hit.title);
    } else {
      picking = {
        id: hit.project_id,
        title: hit.title,
        type: hit.project_type,
        loaders: hit.categories.filter((c) => ["fabric", "quilt", "forge", "neoforge"].includes(c)),
      };
      pickerOpen = true;
    }
  }

  function open(hit: SearchHit) {
    const own = isGitea(hit.project_id) || isCurseForge(hit.project_id);
    app.go({ view: "project", id: own ? hit.project_id : (hit.slug ?? hit.project_id) });
  }
</script>

<div class="page">
  <GameHeader active="browse">
    {#snippet actions()}
      <label class="target">
        <span class="dim">Install to</span>
        <Select
          value={browse.targetId ?? ""}
          onchange={(v) => (browse.targetId = v || null)}
          label="Target instance"
          options={[
            { value: "", label: "Choose when installing" },
            ...app.instances.map((i) => ({
              value: i.id,
              label: `${i.config.name} (${i.config.minecraft_version} · ${loaderLabel(i.config, false)})`,
            })),
          ]}
        />
      </label>
    {/snippet}
  </GameHeader>

  <div class="body">
    <aside class="filters" aria-label="Filters">
      {#if !target}
        <h3>Game version</h3>
        <Select
          class="version"
          value={browse.gameVersion ?? ""}
          onchange={(v) => (browse.gameVersion = v || null)}
          label="Game version"
          options={[{ value: "", label: "All versions" }, ...releases.map((v) => ({ value: v, label: v }))]}
        />
        {#if browse.type === "mod"}
          <h3>Mod loader</h3>
          <ul>
            {#each ["fabric", "quilt", "forge", "neoforge"] as l (l)}
              <li>
                <label class="check">
                  <input type="checkbox" checked={browse.loaders.includes(l)} onchange={() => toggleLoader(l)} />
                  {pretty(l === "neoforge" ? "NeoForge" : l)}
                </label>
              </li>
            {/each}
          </ul>
        {/if}
      {:else}
        <div class="for">
          <span class="faint">Showing {typeLabels[browse.type]?.plural.toLowerCase() ?? "content"} for</span>
          <strong>{target.config.name}</strong>
          <span class="dim">Minecraft {target.config.minecraft_version} · {loaderLabel(target.config)}</span>
          <button class="btn ghost" onclick={() => (browse.targetId = null)}><X size={14} /> Show everything</button>
        </div>
      {/if}

      {#each groups as [header, list] (header)}
        <h3>{pretty(header)}</h3>
        <ul>
          {#each list as c (c.name)}
            {@const Icon = icons[c.name] ?? Tag}
            <li>
              <button class="cat" class:on={browse.categories.includes(c.name)} onclick={() => toggleCategory(c.name)}>
                <Icon size={15} />
                {c.label ?? pretty(c.name)}
              </button>
            </li>
          {/each}
        </ul>
      {/each}
    </aside>

    <section class="results">
      <div class="types" role="tablist" aria-label="Content type">
        {#each types as t (t)}
          <button role="tab" aria-selected={browse.type === t} class:on={browse.type === t} onclick={() => setType(t)}>
            {typeLabels[t].plural}
          </button>
        {/each}
      </div>

      <div class="toolbar">
        {#if browse.giteaEnabled || browse.curseforgeEnabled}
          <Select
            value={browse.source}
            onchange={(v) => setSource(v as Source)}
            label="Source"
            options={[
              ...(browse.curseforgeEnabled ? [{ value: "curseforge", label: "CurseForge" }] : []),
              { value: "modrinth", label: "Modrinth" },
              ...(browse.giteaEnabled ? [{ value: "gitea", label: "Gitea" }] : []),
            ]}
          />
        {/if}
        <label class="search">
          <Search size={15} />
          <input
            value={browse.query}
            use:focusOnOpen
            oninput={(e) => typed(e.currentTarget.value)}
            placeholder="Search {typeLabels[browse.type]?.plural.toLowerCase() ?? ''} on {sourceName}"
            aria-label="Search {sourceName}"
          />
        </label>
        <label class="field">
          <span class="dim">Sort by</span>
          <Select
            bind:value={browse.sort}
            label="Sort by"
            options={sorts.map((s) => ({ value: s.id, label: s.label }))}
          />
        </label>
        <span class="faint num count">{compact(browse.total)} results</span>
      </div>
      {#if browse.type === "modpack"}
        <p class="notice">Installing a modpack creates a new instance. Open one to pick a version.</p>
      {:else if target && browse.type === "mod" && !target.config.loader}
        <p class="notice">
          {target.config.name} is vanilla. Pick a mod loader in its settings to install mods.
        </p>
      {/if}

      <!-- Only the results scroll; the type tabs and toolbar stay put. -->
      <div class="scroll" use:keepScroll={"browse"}>
      {#if browse.error}
        <div class="empty">
          <PackageSearch size={40} strokeWidth={1.3} />
          <h2>{sourceName} did not answer</h2>
          <p>{browse.error}</p>
          <button class="btn" onclick={() => browse.search()}>Try again</button>
        </div>
      {:else if !browse.loading && browse.hits.length === 0}
        <div class="empty">
          <PackageSearch size={40} strokeWidth={1.3} />
          <h2>Nothing found</h2>
          <p>Try other words or fewer filters.</p>
        </div>
      {:else}
        <ul class="list" aria-busy={browse.loading}>
          {#each browse.hits as hit (hit.project_id)}
            {@const inst = target ? browse.installed[hit.project_id] : undefined}
            {@const busy = browse.isInstalling(browse.targetId, hit.project_id)}
            <li>
              <!-- svelte-ignore a11y_click_events_have_key_events -->
              <div class="hit" role="link" tabindex="0" onclick={() => open(hit)} onkeydown={(e) => e.key === "Enter" && open(hit)}>
                {#if hit.icon_url}
                  <img class="icon" src={hit.icon_url} alt="" loading="lazy" />
                {:else}
                  <span class="icon blank"><Blocks size={39} strokeWidth={1.4} /></span>
                {/if}
                <div class="main">
                  <div class="title">
                    <h3>{hit.title}</h3>
                    <span class="dim">by {hit.author}</span>
                  </div>
                  <p class="desc">{hit.description}</p>
                  <div class="meta">
                    <span class="stat"><Download size={13} /> {compact(hit.downloads)}</span>
                    <span class="stat"><Heart size={13} /> {compact(hit.follows)}</span>
                    {#if hit.date_modified}<span class="stat faint">Updated {agoIso(hit.date_modified).toLowerCase()}</span>{/if}
                    {#each hit.display_categories.slice(0, 4) as c (c)}<span class="chip">{pretty(c)}</span>{/each}
                  </div>
                </div>
                {#if canInstall}
                  <div class="action">
                    {#if inst}
                      <button class="btn installed" disabled><Check size={15} /> Installed</button>
                    {:else if busy}
                      <button class="btn primary" disabled><LoaderCircle size={15} class="spin" /> Installing…</button>
                    {:else}
                      <button
                        class="btn primary"
                        disabled={!!target && hit.project_type === "mod" && !target.config.loader}
                        onclick={(e) => install(e, hit)}><Download size={15} /> Install</button
                      >
                    {/if}
                  </div>
                {/if}
              </div>
            </li>
          {/each}
        </ul>
        {#if browse.hits.length < browse.total}
          <div class="more" {@attach watchMore}>
            <button class="btn" disabled={browse.loading} onclick={() => browse.search(true)}>
              {browse.loading ? "Loading…" : "Show more"}
            </button>
          </div>
        {:else if browse.loading}
          <div class="more faint">Loading…</div>
        {/if}
      {/if}
      </div>
    </section>
  </div>
</div>

<InstallTargetDialog bind:open={pickerOpen} project={picking} />

<style>
  .page {
    display: grid;
    grid-template-rows: auto 1fr;
    height: 100%;
    min-height: 0;
  }

  .target {
    display: flex;
    align-items: center;
    gap: var(--s2);
  }

  .target :global(.select) {
    max-width: 280px;
    height: 32px;
    border: 0;
    background: var(--surface);
  }

  .body {
    display: grid;
    grid-template-columns: 230px 1fr;
    min-height: 0;
  }

  .filters {
    overflow: auto;
    padding: var(--s4) var(--s3) var(--s5) var(--s5);
    border-right: 1px solid var(--border);
  }

  .filters h3 {
    margin: var(--s3) 0 var(--s2) var(--s2);
    color: var(--text-faint);
    font-size: 12px;
  }

  .filters ul {
    margin: 0 0 var(--s2);
    padding: 0;
    list-style: none;
  }

  .filters :global(.version) {
    width: 100%;
    border: 0;
    background: var(--surface);
  }

  .for {
    display: grid;
    gap: 2px;
    padding: var(--s3);
    border-radius: var(--radius);
    background: var(--surface);
    font-size: 12px;
  }

  .for strong {
    font-size: 13px;
  }

  .for .btn {
    justify-self: start;
    height: 26px;
    margin-top: var(--s1);
    padding: 0 var(--s2);
  }

  .cat {
    display: flex;
    align-items: center;
    gap: var(--s3);
    width: 100%;
    height: 30px;
    padding: 0 var(--s2);
    border: 0;
    border-radius: var(--radius);
    background: transparent;
    color: var(--text-dim);
    font: inherit;
    text-align: left;
    cursor: pointer;
  }

  .cat:hover {
    background: var(--surface);
    color: var(--text);
  }

  .cat.on {
    background: var(--accent-soft);
    color: var(--text);
    box-shadow: inset 2px 0 var(--accent);
  }

  .check {
    display: flex;
    align-items: center;
    gap: var(--s2);
    height: 28px;
    padding: 0 var(--s2);
    color: var(--text-dim);
  }

  .results {
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    overflow: hidden;
  }
  .types,
  .toolbar,
  .notice {
    flex: none;
  }
  .scroll {
    flex: 1;
    min-height: 0;
    overflow: auto;
    padding-bottom: var(--s5);
  }

  .types {
    display: flex;
    flex-wrap: wrap;
    gap: var(--s2);
    padding: var(--s4) var(--s5) 0;
  }

  .types button {
    height: 30px;
    padding: 0 var(--s3);
    border: 0;
    border-radius: 15px;
    background: var(--surface);
    color: var(--text-dim);
    font: inherit;
    font-weight: 600;
    cursor: pointer;
  }

  .types button:hover {
    color: var(--text);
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
    max-width: 520px;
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

  .field {
    display: flex;
    align-items: center;
    gap: var(--s2);
  }

  .field :global(.select) {
    height: 34px;
    border: 0;
    background: var(--surface);
  }

  .count {
    margin-left: auto;
    font-size: 12px;
  }

  .notice {
    margin: 0 var(--s5) var(--s3);
    padding: var(--s2) var(--s3);
    border-radius: var(--radius);
    background: var(--accent-soft);
    font-size: 12px;
  }

  .list {
    display: grid;
    gap: var(--s2);
    margin: 0;
    padding: 0 var(--s5);
    list-style: none;
  }

  .list[aria-busy="true"] {
    opacity: 0.6;
  }

  .hit {
    display: grid;
    grid-template-columns: 96px minmax(0, 1fr) auto;
    align-items: center;
    gap: var(--s4);
    padding: var(--s3);
    border-radius: var(--radius-lg);
    background: var(--surface);
    cursor: pointer;
  }

  .hit:hover {
    background: var(--surface-2);
  }

  .icon {
    width: 96px;
    height: 96px;
    border-radius: var(--radius-lg);
    object-fit: cover;
    background: var(--surface-3);
  }

  .icon.blank {
    display: grid;
    place-items: center;
    color: var(--text-faint);
  }

  .main {
    display: grid;
    gap: 2px;
    min-width: 0;
  }

  .title {
    display: flex;
    align-items: baseline;
    gap: var(--s2);
    min-width: 0;
  }

  .title h3 {
    font-size: 15px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .title span {
    flex: none;
    font-size: 12px;
  }

  .desc {
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
    color: var(--text-dim);
  }

  .meta {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--s1) var(--s3);
    margin-top: var(--s1);
    font-size: 12px;
  }

  .stat {
    display: inline-flex;
    align-items: center;
    gap: var(--s1);
    color: var(--text-dim);
  }

  .btn.installed {
    border: 0;
    background: var(--ok-soft);
    color: var(--ok);
    opacity: 1;
  }

  .action :global(.spin) {
    animation: spin 1s linear infinite;
  }

  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }

  .more {
    display: flex;
    justify-content: center;
    padding: var(--s4);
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

  @media (max-width: 820px) {
    .body {
      grid-template-columns: 1fr;
    }

    .filters {
      display: none;
    }

    .target span {
      display: none;
    }
  }

  @media (max-width: 560px) {
    .hit {
      grid-template-columns: 72px minmax(0, 1fr);
    }

    .icon {
      width: 72px;
      height: 72px;
    }

    .action {
      grid-column: 1 / -1;
    }
  }
</style>
