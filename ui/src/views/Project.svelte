<script lang="ts">
  import {
    BookOpen,
    Bug,
    Check,
    ChevronLeft,
    Code,
    Download,
    ExternalLink,
    Heart,
    LoaderCircle,
    MessageCircle,
    X,
  } from "@lucide/svelte";
  import InstallTargetDialog from "../components/InstallTargetDialog.svelte";
  import Markdown from "../components/Markdown.svelte";
  import { api, message } from "../lib/api";
  import { browse, installable, modLoaders, typeLabels } from "../lib/browse.svelte";
  import { agoIso, bytes, compact, loaderLabel } from "../lib/format";
  import { installModpack } from "../lib/actions";
  import { presence } from "../lib/presence.svelte";
  import { app } from "../lib/store.svelte";
  import { isCurseForge, isGitea, type ModrinthVersion, type Project } from "../lib/types";

  type Tab = "description" | "versions" | "changelog" | "gallery";

  let project = $state<Project | null>(null);
  let versions = $state<ModrinthVersion[] | null>(null);
  let error = $state<string | null>(null);
  let tab = $state<Tab>("description");
  let onlyCompatible = $state(true);
  let lightbox = $state<string | null>(null);
  let pickerOpen = $state(false);

  let target = $derived(browse.target);
  /** The instance whose mod list this page was opened from. */
  let origin = $derived(app.route.from ? app.instance(app.route.from) : undefined);

  $effect(() => {
    const id = app.route.id;
    if (!id) return;
    project = null;
    versions = null;
    error = null;
    tab = "description";
    let stale = false;
    api
      .modrinthProject(id)
      .then((p) => {
        if (stale) return;
        project = p;
        return api.modrinthVersions(p.id).then((v) => !stale && (versions = v));
      })
      .catch((e) => !stale && (error = message(e)));
    return () => {
      stale = true;
    };
  });

  // Discord shows the project being looked at.
  $effect(() => {
    presence.project = project;
    return () => (presence.project = null);
  });

  $effect(() => {
    void browse.targetId;
    browse.refreshInstalled();
  });

  /** Whether a version runs on the target instance. */
  function compatible(v: ModrinthVersion): boolean {
    if (!target || !project) return true;
    if (!v.game_versions.includes(target.config.minecraft_version)) return false;
    if (project.project_type !== "mod") return true;
    const ok = modLoaders(target);
    return v.loaders.some((l) => ok.includes(l));
  }

  let shownVersions = $derived((versions ?? []).filter((v) => !target || !onlyCompatible || compatible(v)));
  let installedHere = $derived(project && target ? browse.installed[project.id] : undefined);
  let busy = $derived(!!project && browse.isInstalling(browse.targetId, project.id));
  let canInstall = $derived(!!project && installable.includes(project.project_type));
  let isPack = $derived(project?.project_type === "modpack");
  let packBusy = $state(false);
  let anyCompatible = $derived(!target || (versions ?? []).some(compatible));

  function install(versionId: string | null = null) {
    if (!project) return;
    if (target) browse.install(target.id, project.id, project.title, versionId);
    else pickerOpen = true;
  }

  async function installPack(v: ModrinthVersion) {
    if (!project || packBusy) return;
    packBusy = true;
    try {
      await installModpack(v.id, project.title);
    } finally {
      packBusy = false;
    }
  }

  /** This exact version is installed (by id, or the same file from another source). */
  function isInstalled(v: ModrinthVersion): boolean {
    if (!installedHere) return false;
    if (installedHere.version_id === v.id) return true;
    const f = v.files.find((x) => x.primary) ?? v.files[0];
    return !!f?.hashes.sha1 && f.hashes.sha1 === installedHere.sha1;
  }

  function link(url: string | null) {
    if (url) api.openUrl(url).catch((e) => app.error(message(e)));
  }

  function short(list: string[], n = 4): string {
    return list.length <= n ? list.join(", ") : `${list.slice(-n).reverse().join(", ")} +${list.length - n}`;
  }

  const pretty = (s: string) => s.replace(/-/g, " ").replace(/^\w/, (c) => c.toUpperCase());

  let siteName = $derived(isCurseForge(project?.id) ? "CurseForge" : isGitea(project?.id) ? "Gitea" : "Modrinth");

  // CurseForge lists versions without changelogs: fetch the ones the
  // Changelog tab shows, once each.
  let asked = new Set<string>();
  $effect(() => {
    if (tab !== "changelog" || !isCurseForge(project?.id)) return;
    for (const v of shownVersions.slice(0, 10)) {
      if (v.changelog != null || asked.has(v.id)) continue;
      asked.add(v.id);
      api
        .modrinthVersion(v.id)
        .then((full) => {
          versions = (versions ?? []).map((x) => (x.id === v.id ? { ...x, changelog: full.changelog ?? "" } : x));
        })
        .catch(() => {});
    }
  });
</script>

<div class="page">
  <div class="top">
    {#if origin}
      <button class="back" onclick={() => app.returnTo({ view: "instance", id: origin.id, tab: "mods" })}><ChevronLeft size={16} /> {origin.config.name}</button>
    {:else}
      <button class="back" onclick={() => app.returnTo({ view: "browse" })}><ChevronLeft size={16} /> Browse</button>
    {/if}
  </div>

  {#if error}
    <div class="empty"><p>{error}</p></div>
  {:else if !project}
    <div class="empty faint"><LoaderCircle size={22} class="spin" /></div>
  {:else}
    <header class="head">
      {#if project.icon_url}<img class="pic" src={project.icon_url} alt="" />{:else}<span class="pic"></span>{/if}
      <div class="title">
        <h1>{project.title}</h1>
        <p class="dim">
          {#if project.author}by {project.author} · {/if}{typeLabels[project.project_type]?.singular ?? project.project_type}
          {#if project.license} · {project.license.name || project.license.id}{/if}
        </p>
        <p class="desc">{project.description}</p>
        <div class="stats">
          <span><Download size={14} /> {compact(project.downloads)} downloads</span>
          <span><Heart size={14} /> {compact(project.followers)} followers</span>
          {#if project.updated}<span class="faint">Updated {agoIso(project.updated).toLowerCase()}</span>{/if}
        </div>
        <div class="chips">
          {#each project.categories as c (c)}<span class="chip">{pretty(c)}</span>{/each}
          {#each project.loaders.filter((l) => l !== "minecraft") as l (l)}<span class="chip loader">{pretty(l)}</span>{/each}
        </div>
      </div>
      <div class="side">
        {#if canInstall}
          {#if installedHere}
            <button class="btn big installed" disabled><Check size={16} /> Installed</button>
            <span class="faint small">{installedHere.version_number ?? installedHere.file}</span>
          {:else if busy}
            <button class="btn primary big" disabled><LoaderCircle size={16} class="spin" /> Installing…</button>
          {:else}
            <button class="btn primary big" disabled={!anyCompatible} onclick={() => install()}>
              <Download size={16} /> Install
            </button>
          {/if}
          {#if target}
            <span class="faint small">
              {anyCompatible ? "to" : "No version for"}
              {target.config.name} ({target.config.minecraft_version} · {loaderLabel(target.config, false)})
            </span>
          {/if}
        {:else if isPack}
          <button class="btn primary big" disabled={!versions?.length || packBusy} onclick={() => installPack(versions![0])}>
            {#if packBusy}<LoaderCircle size={16} class="spin" /> Installing…{:else}<Download size={16} /> Install as instance{/if}
          </button>
          {#if versions?.[0]}<span class="faint small">{versions[0].version_number} · creates a new instance</span>{/if}
        {/if}
        <div class="links">
          {#if project.source_url}<button class="btn ghost icon" title="Source code" onclick={() => link(project!.source_url)}><Code size={14} /></button>{/if}
          {#if project.issues_url}<button class="btn ghost icon" title="Issues" onclick={() => link(project!.issues_url)}><Bug size={14} /></button>{/if}
          {#if project.wiki_url}<button class="btn ghost icon" title="Wiki" onclick={() => link(project!.wiki_url)}><BookOpen size={14} /></button>{/if}
          {#if project.discord_url}<button class="btn ghost icon" title="Discord" onclick={() => link(project!.discord_url)}><MessageCircle size={14} /></button>{/if}
          {#if project.web_url}
            <button class="btn ghost icon" title="Open on {siteName}" onclick={() => link(project!.web_url!)}><ExternalLink size={14} /></button>
          {:else}
            <button
              class="btn ghost icon"
              title="Open on Modrinth"
              onclick={() => link(`https://modrinth.com/${project!.project_type}/${project!.slug}`)}><ExternalLink size={14} /></button
            >
          {/if}
        </div>
      </div>
    </header>

    <div class="tabs" role="tablist">
      <button role="tab" class:on={tab === "description"} onclick={() => (tab = "description")}>Description</button>
      <button role="tab" class:on={tab === "versions"} onclick={() => (tab = "versions")}>
        Versions {#if versions}<span class="faint num">{versions.length}</span>{/if}
      </button>
      <button role="tab" class:on={tab === "changelog"} onclick={() => (tab = "changelog")}>Changelog</button>
      {#if project.gallery.length}
        <button role="tab" class:on={tab === "gallery"} onclick={() => (tab = "gallery")}>
          Gallery <span class="faint num">{project.gallery.length}</span>
        </button>
      {/if}
    </div>

    <div class="panel">
      {#if tab === "description"}
        <Markdown text={project.body || project.description} />
      {:else if tab === "gallery"}
        <div class="gallery">
          {#each project.gallery as g (g.url)}
            <button class="shot" onclick={() => (lightbox = g.url)} title={g.title ?? ""}>
              <img src={g.url} alt={g.title ?? ""} loading="lazy" />
              {#if g.title}<span>{g.title}</span>{/if}
            </button>
          {/each}
        </div>
      {:else if !versions}
        <p class="faint">Loading versions…</p>
      {:else}
        {#if target}
          <label class="check">
            <input type="checkbox" bind:checked={onlyCompatible} />
            Only versions for {target.config.minecraft_version}{project.project_type === "mod" ? ` · ${loaderLabel(target.config, false)}` : ""}
          </label>
        {/if}
        {#if shownVersions.length === 0}
          <p class="dim">No versions match.</p>
        {:else if tab === "versions"}
          <div class="table">
            {#each shownVersions as v (v.id)}
              {@const file = v.files.find((f) => f.primary) ?? v.files[0]}
              <div class="vrow">
                <span class="vtype {v.version_type}">{v.version_type.charAt(0).toUpperCase()}</span>
                <span class="vname">
                  <strong>{v.name || v.version_number}</strong>
                  <span class="faint">{v.version_number}</span>
                </span>
                <span class="dim small">{short(v.game_versions)}</span>
                <span class="dim small">{v.loaders.map(pretty).join(", ")}</span>
                <span class="faint small num">{agoIso(v.date_published)}{file ? ` · ${bytes(file.size)}` : ""}</span>
                {#if isPack}
                  <button class="btn" disabled={packBusy} onclick={() => installPack(v)}>Install</button>
                {:else if canInstall}
                  <button
                    class="btn"
                    disabled={!compatible(v) || busy || isInstalled(v)}
                    title={compatible(v) ? "" : "Not for this instance"}
                    onclick={() => install(v.id)}
                  >
                    {isInstalled(v) ? "Installed" : "Install"}
                  </button>
                {/if}
              </div>
            {/each}
          </div>
        {:else}
          <div class="changes">
            {#each shownVersions.slice(0, isCurseForge(project.id) ? 10 : 30) as v (v.id)}
              <article>
                <h3>
                  {v.name || v.version_number}
                  <span class="vtype {v.version_type}">{v.version_type}</span>
                  <span class="faint small">{agoIso(v.date_published)}</span>
                </h3>
                {#if v.changelog?.trim()}<Markdown text={v.changelog} />{:else if v.changelog == null && isCurseForge(v.id)}<p class="faint">Loading…</p>{:else}<p class="faint">No changelog.</p>{/if}
              </article>
            {/each}
          </div>
        {/if}
      {/if}
    </div>
  {/if}
</div>

{#if lightbox}
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div class="lightbox" onclick={() => (lightbox = null)}>
    <img src={lightbox} alt="" />
    <button class="btn icon close" aria-label="Close"><X size={18} /></button>
  </div>
{/if}

<InstallTargetDialog
  bind:open={pickerOpen}
  project={project ? { id: project.id, title: project.title, type: project.project_type, loaders: project.loaders } : null}
/>

<svelte:window onkeydown={(e) => e.key === "Escape" && (lightbox = null)} />

<style>
  .page {
    height: 100%;
    overflow: auto;
    padding-bottom: var(--s6);
  }

  .top {
    padding: var(--s3) var(--s5) 0;
  }

  .back {
    display: inline-flex;
    align-items: center;
    gap: 2px;
    height: 26px;
    padding: 0 var(--s2) 0 var(--s1);
    border: 0;
    border-radius: var(--radius-sm);
    background: transparent;
    color: var(--text-dim);
    font: inherit;
    cursor: pointer;
  }

  .back:hover {
    background: var(--surface);
    color: var(--text);
  }

  .head {
    display: grid;
    grid-template-columns: 96px minmax(0, 1fr) auto;
    gap: var(--s5);
    padding: var(--s3) var(--s5) var(--s4);
  }

  .pic {
    width: 96px;
    height: 96px;
    border-radius: var(--radius-lg);
    background: var(--surface-2);
    object-fit: cover;
  }

  .title {
    display: grid;
    align-content: start;
    gap: var(--s1);
    min-width: 0;
  }

  .title h1 {
    font-size: 26px;
    font-weight: 700;
  }

  .desc {
    max-width: 70ch;
  }

  .stats {
    display: flex;
    flex-wrap: wrap;
    gap: var(--s4);
    color: var(--text-dim);
    font-size: 12px;
  }

  .stats span {
    display: inline-flex;
    align-items: center;
    gap: var(--s1);
  }

  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: var(--s1);
    margin-top: var(--s1);
  }

  .chip.loader {
    background: var(--accent-soft);
    color: var(--text);
  }

  .side {
    display: grid;
    align-content: start;
    justify-items: end;
    gap: var(--s2);
    min-width: 170px;
  }

  .big {
    height: 34px;
    min-width: 140px;
    font-size: 13px;
  }

  .btn.installed {
    border: 0;
    background: var(--ok-soft);
    color: var(--ok);
    opacity: 1;
  }

  .small {
    font-size: 11px;
    text-align: right;
    max-width: 220px;
  }

  .links {
    display: flex;
    gap: 2px;
  }

  .links .btn {
    width: 26px;
    height: 26px;
    border-radius: var(--radius-sm);
    color: var(--text-dim);
  }

  .links .btn:hover {
    color: var(--text);
  }

  .tabs {
    display: flex;
    gap: var(--s5);
    padding: 0 var(--s5);
    border-bottom: 1px solid var(--border);
  }

  .tabs button {
    position: relative;
    height: 42px;
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--text-dim);
    font: inherit;
    font-size: 14px;
    font-weight: 600;
    cursor: pointer;
  }

  .tabs button:hover,
  .tabs button.on {
    color: var(--text);
  }

  .tabs button.on::after {
    content: "";
    position: absolute;
    left: 0;
    right: 0;
    bottom: 0;
    height: 3px;
    border-radius: 3px 3px 0 0;
    background: var(--accent);
  }

  .panel {
    display: grid;
    gap: var(--s3);
    padding: var(--s4) var(--s5);
  }

  .check {
    display: flex;
    align-items: center;
    gap: var(--s2);
    color: var(--text-dim);
  }

  .table {
    border-radius: var(--radius-lg);
    background: var(--surface);
    overflow: hidden;
  }

  .vrow {
    display: grid;
    grid-template-columns: 22px minmax(0, 1.4fr) minmax(0, 1fr) minmax(0, 0.8fr) 130px auto;
    align-items: center;
    gap: var(--s3);
    min-height: 52px;
    padding: var(--s1) var(--s3);
    border-top: 1px solid var(--border);
  }

  .vrow:first-child {
    border-top: 0;
  }

  .vname {
    display: grid;
    min-width: 0;
  }

  .vname > * {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .vtype {
    display: inline-grid;
    place-items: center;
    min-width: 22px;
    height: 20px;
    padding: 0 var(--s1);
    border-radius: var(--radius-sm);
    background: var(--ok-soft);
    color: var(--ok);
    font-size: 11px;
    font-weight: 700;
    text-transform: capitalize;
  }

  .vtype.beta {
    background: rgb(234 179 8 / 0.15);
    color: #d4a40b;
  }

  .vtype.alpha {
    background: var(--danger-soft);
    color: var(--danger);
  }

  .changes {
    display: grid;
    gap: var(--s4);
  }

  .changes article {
    padding: var(--s4);
    border-radius: var(--radius-lg);
    background: var(--surface);
  }

  .changes h3 {
    display: flex;
    align-items: center;
    gap: var(--s2);
    margin-bottom: var(--s2);
    font-size: 14px;
  }

  .gallery {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(240px, 1fr));
    gap: var(--s3);
  }

  .shot {
    display: grid;
    gap: var(--s1);
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--text-dim);
    font: inherit;
    font-size: 12px;
    text-align: left;
    cursor: zoom-in;
  }

  .shot img {
    width: 100%;
    aspect-ratio: 16 / 9;
    object-fit: cover;
    border-radius: var(--radius);
    background: var(--surface-2);
  }

  .lightbox {
    position: fixed;
    inset: 0;
    z-index: 50;
    display: grid;
    place-items: center;
    padding: var(--s6);
    background: rgb(0 0 0 / 0.85);
    cursor: zoom-out;
  }

  .lightbox img {
    max-width: 100%;
    max-height: 100%;
    border-radius: var(--radius);
  }

  .close {
    position: absolute;
    top: var(--s4);
    right: var(--s4);
  }

  .empty {
    justify-items: center;
    max-width: none;
    padding: var(--s6);
  }

  :global(.spin) {
    animation: spin 1s linear infinite;
  }

  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }

  @media (max-width: 900px) {
    .head {
      grid-template-columns: 72px minmax(0, 1fr);
    }

    .pic {
      width: 72px;
      height: 72px;
    }

    .side {
      grid-column: 1 / -1;
      justify-items: start;
    }

    .small {
      text-align: left;
    }

    .vrow {
      grid-template-columns: 22px minmax(0, 1fr) auto;
    }

    .vrow > :nth-child(3),
    .vrow > :nth-child(4),
    .vrow > :nth-child(5) {
      display: none;
    }
  }
</style>
