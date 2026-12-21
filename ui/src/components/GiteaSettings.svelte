<script lang="ts">
  import { browse } from "../lib/browse.svelte";
  // Settings → Gitea: a server whose repos tagged with a topic are mods.
  // The token goes to the keyring; it is never shown again once saved.
  import { api, message } from "../lib/api";
  import type { GiteaStatus } from "../lib/types";

  let status = $state<GiteaStatus | null>(null);
  let url = $state("");
  let topic = $state("minecraft-mod");
  let owner = $state("");
  let token = $state("");
  let busy = $state(false);
  let error = $state<string | null>(null);
  let result = $state<string | null>(null);

  function load(s: GiteaStatus) {
    status = s;
    url = s.url ?? "";
    topic = s.topic;
    owner = s.owner ?? "";
    token = "";
  }
  api.giteaStatus().then(load).catch((e) => (error = message(e)));

  let dirty = $derived(
    !!status &&
      (url.trim() !== (status.url ?? "") ||
        topic.trim() !== status.topic ||
        owner.trim() !== (status.owner ?? "") ||
        token.trim() !== ""),
  );

  async function save() {
    busy = true;
    error = null;
    result = null;
    try {
      load(await api.giteaSave(url.trim() || null, topic.trim() || null, owner.trim() || null, token.trim() || null));
      // The browser's list of sites follows the new setting.
      await browse.checkSources();
      if (status?.url) await test();
    } catch (e) {
      error = message(e);
    } finally {
      busy = false;
    }
  }

  async function forgetToken() {
    busy = true;
    error = null;
    try {
      load(await api.giteaSave(status?.url ?? null, status?.topic ?? null, status?.owner ?? null, ""));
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
      const t = await api.giteaTest();
      const n = `${t.mods} ${t.mods === 1 ? "repo" : "repos"} tagged "${status?.topic}"`;
      result = t.user ? `Connected as ${t.user}: ${n}.` : `Connected without a token: ${n} (public only).`;
    } catch (e) {
      error = message(e);
    } finally {
      busy = false;
    }
  }
</script>

<div class="set-row">
  <span class="name">
    Server
    <span class="sub">Your Gitea or Forgejo address. Leave empty to turn the Gitea source off.</span>
  </span>
  <input bind:value={url} placeholder="https://gitea.example.net" spellcheck="false" />
</div>
<div class="set-row">
  <span class="name">
    Topic
    <span class="sub">Repos with this topic show up as mods: one repo per mod, one release per version.</span>
  </span>
  <input bind:value={topic} placeholder="minecraft-mod" spellcheck="false" />
</div>
<div class="set-row">
  <span class="name">
    Owner
    <span class="sub">The user uploads go under. Needed when the token lacks the read:user scope.</span>
  </span>
  <input bind:value={owner} placeholder="your user name" spellcheck="false" />
</div>
<div class="set-row">
  <span class="name">
    Access token
    <span class="sub">
      {#if status?.has_token}
        Saved in the keyring. Type a new one to replace it.
      {:else}
        For private repos and uploads: Gitea → Settings → Applications, scopes write:repository (and write:user to
        create repos).
      {/if}
    </span>
  </span>
  <span class="tok">
    <input type="password" bind:value={token} placeholder={status?.has_token ? "••••••••" : "token"} spellcheck="false" />
    {#if status?.has_token}<button type="button" class="btn" disabled={busy} onclick={forgetToken}>Remove</button>{/if}
  </span>
</div>
<div class="actions">
  {#if result}<span class="ok">{result}</span>{/if}
  {#if error}<span class="err">{error}</span>{/if}
  <button type="button" class="btn" disabled={busy || !status?.url || dirty} onclick={test}>Test</button>
  <button type="button" class="btn primary" disabled={busy || !dirty} onclick={save}>{busy ? "Saving…" : "Save"}</button>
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
