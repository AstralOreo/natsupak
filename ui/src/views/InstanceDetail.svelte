<script lang="ts">
  import { convertFileSrc } from "@tauri-apps/api/core";
  import { ChevronLeft, Clock, Ellipsis, FolderOpen, Settings } from "@lucide/svelte";
  import ConfigTab from "../components/ConfigTab.svelte";
  import Console from "../components/Console.svelte";
  import ContentTab from "../components/ContentTab.svelte";
  import ContextMenu, { type MenuItem } from "../components/ContextMenu.svelte";
  import ExportPackDialog from "../components/ExportPackDialog.svelte";
  import InstanceIcon from "../components/InstanceIcon.svelte";
  import ModsTab from "../components/ModsTab.svelte";
  import PlayButton from "../components/PlayButton.svelte";
  import { open as openDialog } from "@tauri-apps/plugin-dialog";
  import { deleteInstance, openFolder } from "../lib/actions";
  import { api, message } from "../lib/api";
  import { ago, hue, loaderLabel, playtime } from "../lib/format";
  import { keepScroll } from "../lib/scroll";
  import { app, type InstanceTab } from "../lib/store.svelte";
  import type { Instance } from "../lib/types";
  import InstanceSettings from "./InstanceSettings.svelte";

  let inst = $derived(app.instance(app.route.id));
  let tab = $derived<InstanceTab>(app.route.tab ?? "mods");
  let menu = $state<{ x: number; y: number; items: MenuItem[] } | null>(null);
  let exporting = $state(false);

  // Settings is reached from the gear button, not the tab strip.
  const tabs: { id: InstanceTab; label: string }[] = [
    { id: "mods", label: "Mods" },
    { id: "resourcepacks", label: "Resource Packs" },
    { id: "shaders", label: "Shaders" },
    { id: "worlds", label: "Worlds" },
    { id: "screenshots", label: "Screenshots" },
    { id: "logs", label: "Logs" },
    { id: "configs", label: "Configs" },
  ];

  let art = $derived(inst?.icon_path ? `${convertFileSrc(inst.icon_path)}?v=${inst.icon_version}` : null);

  function go(t: InstanceTab) {
    if (inst) app.go({ view: "instance", id: inst.id, tab: t });
  }

  const changed = (id: string) => (app.contentChanged = { id, n: app.contentChanged.n + 1 });

  /** Icons and sides of the mods, fetched again. */
  async function refresh(i: Instance) {
    try {
      await api.instanceRefresh(i.id);
      changed(i.id);
      app.info(`Refreshing the mod icons of ${i.config.name}`);
    } catch (e) {
      app.error(message(e));
    }
  }

  /** Restores the modpack's files: from its page, or from the pack file for
   * instances imported from one. */
  async function repair(i: Instance) {
    let path: string | null = null;
    if (!i.config.source?.version_id) {
      const picked = await openDialog({
        title: `The modpack file ${i.config.name} was made from`,
        filters: [{ name: "Modpack", extensions: ["mrpack", "zip"] }],
      });
      if (typeof picked !== "string") return;
      path = picked;
    }
    try {
      const r = await api.packRepair(i.id, path);
      changed(i.id);
      const n = r.restored.length;
      const locked = r.kept_locked.length ? ` ${r.kept_locked.length} locked file${r.kept_locked.length === 1 ? " was" : "s were"} left as they are.` : "";
      app.info(
        (n
          ? `Repaired ${i.config.name}: ${n} file${n === 1 ? "" : "s"} downloaded again.`
          : `${i.config.name} matches its modpack (${r.checked} files checked).`) + locked,
      );
    } catch (e) {
      if (message(e) !== "Cancelled") app.error(message(e));
    }
  }

  function more(e: MouseEvent) {
    if (!inst) return;
    const i = inst;
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    menu = {
      x: r.right - 200,
      y: r.bottom + 4,
      items: [
        { label: "Instance settings", run: () => go("settings") },
        { label: "Open game folder", run: () => openFolder(i.game_dir) },
        { label: "View logs", run: () => go("logs") },
        { label: "Refresh mod icons", run: () => refresh(i) },
        ...(i.config.source
          ? [{ label: i.config.source.version_id ? "Repair modpack" : "Repair modpack…", disabled: i.state !== "idle", run: () => repair(i) }]
          : []),
        { label: "Export as modpack…", run: () => (exporting = true) },
        { label: "Delete instance…", danger: true, disabled: i.state !== "idle", run: () => deleteInstance(i) },
      ],
    };
  }
</script>

{#if !inst}
  <div class="page missing">
    <div class="empty">
      <p>This instance no longer exists.</p>
      <button class="btn" onclick={() => app.go({ view: "instances" })}>Back to My Instances</button>
    </div>
  </div>
{:else}
  <div class="page">
    <header class="banner" style:--h={hue(inst.id)}>
      <div class="backdrop" style:background-image={art ? `url("${art}")` : null} aria-hidden="true"></div>
      <button class="back" onclick={() => app.go({ view: "instances" })}>
        <ChevronLeft size={16} /> My Instances
      </button>
      <div class="hero">
        <InstanceIcon {inst} size={104} />
        <div class="title">
          <h1 title={inst.config.name}>{inst.config.name}</h1>
          <p class="sub">
            <span>Minecraft {inst.config.minecraft_version}</span>
            <span class="sep">·</span>
            <span>{loaderLabel(inst.config)}</span>
            {#if inst.config.group}<span class="sep">·</span><span>{inst.config.group}</span>{/if}
          </p>
          <p class="stats">
            <Clock size={13} />
            <span class="num">{playtime(inst.config.playtime_secs)}</span>
            <span class="sep">·</span>
            <span>Last played {ago(inst.config.last_played).toLowerCase()}</span>
          </p>
        </div>
        <div class="actions">
          <button
            class="btn icon square"
            class:on={tab === "settings"}
            title="Instance settings"
            aria-label="Instance settings"
            onclick={() => go(tab === "settings" ? "mods" : "settings")}><Settings size={17} /></button
          >
          <button
            class="btn icon square"
            title="Open game folder"
            aria-label="Open game folder"
            onclick={() => openFolder(inst.game_dir)}><FolderOpen size={17} /></button
          >
          <button class="btn icon square" title="More" aria-label="More actions" onclick={more}
            ><Ellipsis size={17} /></button
          >
          <PlayButton {inst} />
        </div>
      </div>
    </header>

    <div class="tabs" role="tablist">
      {#each tabs as t (t.id)}
        <button role="tab" aria-selected={tab === t.id} class:on={tab === t.id} onclick={() => go(t.id)}
          >{t.label}</button
        >
      {/each}
      {#if tab === "settings"}
        <button role="tab" aria-selected="true" class="on">Settings</button>
      {/if}
    </div>

    <!-- Logs and Mods scroll inside themselves, under their own toolbars. -->
    <div class="panel" class:fixed={tab === "logs" || tab === "mods" || tab === "configs"} role="tabpanel" use:keepScroll={`instance:${inst.id}:${tab}`}>
      {#key inst.id}
        {#if tab === "mods"}
          <ModsTab {inst} />
        {:else if tab === "configs"}
          <ConfigTab {inst} />
        {:else if tab === "logs"}
          <Console {inst} />
        {:else if tab === "settings"}
          <InstanceSettings {inst} />
        {:else}
          {#key tab}<ContentTab {inst} kind={tab} />{/key}
        {/if}
      {/key}
    </div>
  </div>
{/if}

{#if menu}
  <ContextMenu {...menu} onclose={() => (menu = null)} />
{/if}

{#if inst}
  <ExportPackDialog bind:open={exporting} instance={inst} />
{/if}

<style>
  .page {
    display: grid;
    grid-template-rows: auto auto 1fr;
    height: 100%;
    min-height: 0;
  }

  .page.missing {
    display: block;
    padding: var(--s6);
  }

  /* Banner --------------------------------------------------------------- */

  .banner {
    position: relative;
    isolation: isolate;
    overflow: hidden;
    padding: var(--s3) var(--s5) var(--s5);
    background: linear-gradient(120deg, color-mix(in srgb, hsl(var(--h) 45% 45%) 30%, var(--bg-fill)), var(--bg-fill) 70%);
  }

  .backdrop {
    position: absolute;
    inset: -40px;
    z-index: -2;
    background-size: cover;
    background-position: center;
    filter: blur(40px) saturate(1.2);
    opacity: 0.45;
  }

  .banner::after {
    content: "";
    position: absolute;
    inset: 0;
    z-index: -1;
    background: linear-gradient(180deg, transparent 0%, var(--bg-fill) 100%);
  }

  .back {
    display: inline-flex;
    align-items: center;
    gap: 2px;
    height: 26px;
    margin-bottom: var(--s3);
    padding: 0 var(--s2) 0 var(--s1);
    border: 0;
    border-radius: var(--radius-sm);
    background: transparent;
    color: var(--text-dim);
    font: inherit;
    cursor: pointer;
  }

  .back:hover {
    background: color-mix(in srgb, var(--text) 7%, transparent);
    color: var(--text);
  }

  .hero {
    display: flex;
    align-items: flex-end;
    gap: var(--s5);
  }

  .hero > :global(.icon) {
    box-shadow: var(--shadow);
  }

  .title {
    flex: 1;
    display: grid;
    gap: var(--s1);
    min-width: 0;
    padding-bottom: var(--s1);
  }

  .title h1 {
    font-size: 28px;
    font-weight: 700;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .sub {
    display: flex;
    flex-wrap: wrap;
    gap: var(--s2);
    font-size: 14px;
    color: var(--text);
  }

  .stats {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--s2);
    color: var(--text-dim);
    font-size: 12px;
  }

  .sep {
    color: var(--text-faint);
  }

  .actions {
    display: flex;
    align-items: center;
    gap: var(--s2);
    padding-bottom: var(--s1);
  }

  .square {
    width: 36px;
    height: 36px;
    border: 0;
    background: color-mix(in srgb, var(--text) 9%, transparent);
  }

  .square:hover:not(:disabled),
  .square.on {
    background: color-mix(in srgb, var(--text) 16%, transparent);
  }

  /* Tabs ----------------------------------------------------------------- */

  .tabs {
    display: flex;
    gap: var(--s5);
    padding: 0 var(--s5);
    border-bottom: 1px solid var(--border);
    overflow-x: auto;
    scrollbar-width: none;
  }

  .tabs button {
    position: relative;
    flex: none;
    height: 44px;
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--text-dim);
    font: inherit;
    font-family: var(--font-brand);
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
    min-height: 0;
    padding: var(--s4) var(--s5) var(--s5);
    overflow: auto;
  }

  .panel.fixed {
    overflow: hidden;
  }

  @media (max-width: 760px) {
    .hero {
      flex-wrap: wrap;
      align-items: center;
    }

    .hero > :global(.icon) {
      width: 72px !important;
      height: 72px !important;
    }

    .title {
      flex-basis: calc(100% - 72px - var(--s5));
    }

    .title h1 {
      font-size: 22px;
    }

    .actions {
      width: 100%;
    }

    .actions :global(.play) {
      flex: 1;
    }
  }
</style>
