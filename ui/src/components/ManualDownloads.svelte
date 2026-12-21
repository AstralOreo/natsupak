<script lang="ts">
  // Files of an imported CurseForge pack whose authors turned off downloads
  // by launchers: each page opens in the browser, and the launcher moves the
  // downloaded file into the instance as soon as it lands in Downloads.
  import { Check, ExternalLink, LoaderCircle } from "@lucide/svelte";
  import { listen } from "@tauri-apps/api/event";
  import { api, message } from "../lib/api";
  import { app } from "../lib/store.svelte";
  import Modal from "./Modal.svelte";

  let open = $state(false);
  let found = $state<Set<string>>(new Set());
  let watching = $state(false);
  let error = $state<string | null>(null);

  let req = $derived(app.manualFetch);
  let left = $derived(req ? req.files.filter((f) => !found.has(f.name)).length : 0);

  $effect(() => {
    const r = req;
    if (!r) return;
    open = true;
    found = new Set();
    error = null;
    watching = true;
    let stopped = false;
    const un = listen<{ instance_id: string; name: string }>("manual:found", (e) => {
      if (e.payload.instance_id === r.instanceId) found = new Set([...found, e.payload.name]);
    });
    api
      .packFetchManual(r.instanceId, r.files)
      .then((placed) => {
        if (stopped) return;
        found = new Set(placed);
        if (placed.length === r.files.length) {
          app.info(`All ${placed.length} file(s) are in ${r.name}`);
          open = false;
        }
      })
      .catch((e) => {
        if (!stopped && message(e) !== "Cancelled") error = message(e);
      })
      .finally(() => {
        if (!stopped) watching = false;
      });
    return () => {
      stopped = true;
      un.then((f) => f());
    };
  });

  function openPage(url: string) {
    api.openUrl(url).catch((e) => app.error(message(e)));
  }

  function openAll() {
    for (const f of req?.files ?? []) if (!found.has(f.name)) openPage(f.page);
  }
</script>

{#if req}
  <Modal bind:open title="Download {req.files.length} file{req.files.length === 1 ? '' : 's'} for {req.name}" width={520} onclose={() => (app.manualFetch = null)}>
    <p class="help">
      These authors only allow downloads from CurseForge's site. Click Download on each page: the launcher picks the
      file up from your Downloads folder and puts it in the instance by itself.
    </p>
    <ul>
      {#each req.files as f (f.name)}
        <li>
          <span class="state">
            {#if found.has(f.name)}<Check size={16} />{:else if watching}<LoaderCircle size={16} class="spin" />{/if}
          </span>
          <span class="what">
            <span class="title">{f.title}</span>
            <span class="file faint">{f.name}</span>
          </span>
          {#if !found.has(f.name)}
            <button class="btn ghost" onclick={() => openPage(f.page)}><ExternalLink size={14} /> Open page</button>
          {/if}
        </li>
      {/each}
    </ul>
    {#if error}<p class="err">{error}</p>{/if}
    {#if !watching && left > 0 && !error}<p class="help">Stopped waiting. Put the files into the mods folder yourself.</p>{/if}
    {#snippet footer()}
      <span class="faint small">{watching ? "Closing keeps waiting (see Downloads)." : ""}</span>
      <button class="btn" onclick={() => (open = false)}>Close</button>
      {#if left > 0}<button class="btn primary" onclick={openAll}>Open all pages</button>{/if}
    {/snippet}
  </Modal>
{/if}

<style>
  ul {
    list-style: none;
    margin: var(--s3) 0 0;
    padding: 0;
    display: grid;
  }
  li {
    display: grid;
    grid-template-columns: 20px minmax(0, 1fr) auto;
    align-items: center;
    gap: var(--s2);
    min-height: 44px;
    border-bottom: var(--sep) solid var(--border);
  }
  .what {
    display: grid;
    min-width: 0;
  }
  .title {
    font-weight: 500;
  }
  .file {
    font-size: 12px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .help {
    color: var(--text-dim);
    font-size: 12px;
  }
  .small {
    font-size: 12px;
    margin-right: auto;
  }
  .err {
    color: var(--danger);
  }
</style>
