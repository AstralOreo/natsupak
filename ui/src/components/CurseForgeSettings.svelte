<script lang="ts">
  // Settings → CurseForge: the API key (kept in config.toml, never shown
  // again once saved) and a test that runs one search.
  import { api, message } from "../lib/api";
  import { browse } from "../lib/browse.svelte";
  import { compact } from "../lib/format";
  import type { CurseForgeStatus } from "../lib/types";

  let status = $state<CurseForgeStatus | null>(null);
  let key = $state("");
  let busy = $state(false);
  let error = $state<string | null>(null);
  let result = $state<string | null>(null);

  api.curseforgeStatus().then((s) => (status = s)).catch((e) => (error = message(e)));

  async function save(value: string) {
    busy = true;
    error = null;
    result = null;
    try {
      status = await api.curseforgeSave(value);
      key = "";
      await browse.checkSources();
      if (status.has_key) await test();
    } catch (e) {
      error = message(e);
    } finally {
      busy = false;
    }
  }

  async function test() {
    busy = true;
    error = null;
    result = null;
    try {
      result = `Connected: ${compact(await api.curseforgeTest())} mods searchable.`;
    } catch (e) {
      error = message(e);
    } finally {
      busy = false;
    }
  }
</script>

<div class="set-row">
  <span class="name">
    API key
    <span class="sub">
      {#if status?.has_key && !status.own_key}
        Optional. Natsupak uses its built-in key unless you save your own from console.curseforge.com.
      {:else if status?.own_key}
        Saved in config.toml. Type a new one to replace it.
      {:else}
        Needed to browse CurseForge and to import its modpacks. Get one at console.curseforge.com.
      {/if}
    </span>
  </span>
  <span class="tok">
    <input type="password" bind:value={key} placeholder={status?.own_key ? "••••••••" : status?.has_key ? "Built-in key" : "API key"} spellcheck="false" />
    {#if status?.own_key}<button type="button" class="btn" disabled={busy} onclick={() => save("")}>Remove</button>{/if}
  </span>
</div>
<div class="actions">
  {#if result}<span class="ok">{result}</span>{/if}
  {#if error}<span class="err">{error}</span>{/if}
  <button type="button" class="btn" disabled={busy || !status?.has_key || !!key.trim()} onclick={test}>Test</button>
  <button type="button" class="btn primary" disabled={busy || !key.trim()} onclick={() => save(key)}>
    {busy ? "Saving…" : "Save"}
  </button>
</div>

<style>
  .tok {
    display: flex;
    gap: var(--s2);
  }
  .tok input {
    flex: 1;
    min-width: 0;
  }
  .actions {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: var(--s2);
    padding-top: var(--s2);
  }
  .actions span {
    margin-right: auto;
    font-size: 12px;
  }
  .ok {
    color: var(--text-faint);
  }
  .err {
    color: var(--danger);
  }
</style>
