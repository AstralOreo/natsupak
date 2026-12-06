<script lang="ts">
  import Rail from "./components/Rail.svelte";
  import DeleteDialog from "./components/DeleteDialog.svelte";
  import ManualDownloads from "./components/ManualDownloads.svelte";
  import InstanceContextMenu from "./components/InstanceContextMenu.svelte";
  import Toasts from "./components/Toasts.svelte";
  import UpdateAnnouncement from "./components/UpdateAnnouncement.svelte";
  import ConfirmDialog from "./components/ConfirmDialog.svelte";
  import TopBar from "./components/TopBar.svelte";
  import { api } from "./lib/api";
  import { currentPresence } from "./lib/presence.svelte";
  import { app } from "./lib/store.svelte";
  import Accounts from "./views/Accounts.svelte";
  import Browse from "./views/Browse.svelte";
  import Downloads from "./views/Downloads.svelte";
  import Home from "./views/Home.svelte";
  import InstanceDetail from "./views/InstanceDetail.svelte";
  import Instances from "./views/Instances.svelte";
  import Onboarding from "./views/Onboarding.svelte";
  import Project from "./views/Project.svelte";
  import Settings from "./views/Settings.svelte";

  app.init();

  // Discord Rich Presence follows the screen, the opened project and the game.
  $effect(() => {
    const p = currentPresence();
    api.discordSetActivity(p).catch(() => {});
  });
</script>

{#if !app.ready}
  <div class="boot" aria-busy="true"></div>
{:else if !app.config?.data_dir}
  <Onboarding />
{:else}
  <div class="shell">
    <TopBar />
    <Rail />
    <main>
      <div class="view">
      {#if app.route.view === "home"}
        <Home />
      {:else if app.route.view === "instances"}
        <Instances />
      {:else if app.route.view === "instance"}
        <InstanceDetail />
      {:else if app.route.view === "browse"}
        <Browse />
      {:else if app.route.view === "project"}
        <Project />
      {:else if app.route.view === "downloads"}
        <Downloads />
      {:else if app.route.view === "accounts"}
        <Accounts />
      {:else if app.route.view === "settings"}
        <Settings />
      {/if}
      </div>
    </main>
  </div>
{/if}
<InstanceContextMenu />
<DeleteDialog />
<ConfirmDialog />
<ManualDownloads />
<UpdateAnnouncement />
<Toasts />

<style>
  /* CurseForge's frame: a 30px title bar over a 64px side rail and the page. */
  .shell {
    display: grid;
    grid-template:
      "title title" 30px
      "rail main" 1fr
      / 64px 1fr;
    height: 100%;
  }

  main {
    grid-area: main;
    display: grid;
    min-width: 0;
    min-height: 0;
    overflow: hidden;
  }

  .view {
    min-width: 0;
    min-height: 0;
    overflow: hidden;
  }

  .boot {
    height: 100%;
    background: var(--bg-fill);
  }
</style>
