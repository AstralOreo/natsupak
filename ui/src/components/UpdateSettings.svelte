<script lang="ts">
  // Settings → Updates: this version, the newest release on Gitea, and the
  // update itself (AppImage and Windows installer update in place; other
  // installs get a link to the release page).
  import { Download, ExternalLink, RefreshCw, RotateCw } from "@lucide/svelte";
  import { api, message } from "../lib/api";
  import { app } from "../lib/store.svelte";
  import { bytes } from "../lib/format";
  import Markdown from "./Markdown.svelte";

  let checking = $state(false);
  let u = $derived(app.update);

  async function check() {
    checking = true;
    await app.checkUpdate();
    checking = false;
  }

  async function setAuto(enabled: boolean) {
    try {
      app.config = await api.setCheckUpdates(enabled);
    } catch (e) {
      app.error(message(e));
    }
  }

  async function restart() {
    try {
      await api.restartToUpdate();
    } catch (e) {
      app.error(message(e));
    }
  }

  const openPage = () => u && api.openUrl(u.url).catch((e) => app.error(message(e)));
</script>

<div class="set-row end">
  <span class="name">
    Check for updates at startup
    <span class="sub">Compares this version with the newest release on Gitea and GitHub and announces a new one.</span>
  </span>
  <input
    type="checkbox"
    class="switch"
    checked={app.config?.check_updates ?? true}
    onchange={(e) => setAuto(e.currentTarget.checked)}
    aria-label="Check for updates at startup"
  />
</div>

<div class="set-row">
  <span class="name">
    Natsupak {u?.current ?? ""}
    <span class="sub">
      {#if !u}
        Not checked yet.
      {:else if u.ready}
        Version {u.latest} is downloaded. Restart to use it.
      {:else if u.available}
        Version {u.latest} is available{u.size ? ` (${bytes(u.size)})` : ""}.
        {#if u.method === "manual"}This install can't update itself: download it from the release page.{/if}
      {:else}
        Up to date (newest release: {u.latest}).
      {/if}
    </span>
  </span>
  <span class="actions">
    {#if u?.ready}
      <button type="button" class="btn primary" onclick={restart}><RotateCw size={18} /> Restart now</button>
    {:else if u?.available && u.method !== "manual"}
      <button type="button" class="btn primary" disabled={app.updating} onclick={() => app.installUpdate()}>
        <Download size={18} />
        {app.updating ? "Downloading…" : `Update to ${u.latest}`}
      </button>
    {/if}
    {#if u?.available}
      <button type="button" class="btn" onclick={openPage}><ExternalLink size={18} /> Release page</button>
    {/if}
    <button type="button" class="btn" disabled={checking} onclick={check}>
      <RefreshCw size={18} />
      {checking ? "Checking…" : "Check now"}
    </button>
  </span>
</div>

{#if u?.available && u.notes.trim()}
  <details class="notes">
    <summary>What's new in {u.latest}</summary>
    <Markdown text={u.notes} />
  </details>
{/if}

<style>
  .actions {
    display: flex;
    flex-wrap: wrap;
    justify-content: flex-end;
    gap: var(--s2);
  }

  .notes {
    padding: var(--s3) 0;
  }

  .notes summary {
    color: var(--text-dim);
    cursor: pointer;
  }

  .notes summary:hover {
    color: var(--text);
  }
</style>
