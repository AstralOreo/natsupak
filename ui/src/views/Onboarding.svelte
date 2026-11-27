<script lang="ts">
  import { open } from "@tauri-apps/plugin-dialog";
  import { api, message } from "../lib/api";
  import { app } from "../lib/store.svelte";

  let path = $state("");
  let saving = $state(false);
  let error = $state<string | null>(null);

  api.defaultDataDir().then((p) => (path ||= p));

  async function browse() {
    const picked = await open({ directory: true, title: "Choose a folder for NatsuLauncher", defaultPath: path || undefined });
    if (typeof picked === "string") path = picked;
  }

  async function save(e: SubmitEvent) {
    e.preventDefault();
    saving = true;
    error = null;
    try {
      app.config = await api.setDataDir(path);
      await app.reload();
    } catch (err) {
      error = message(err);
    } finally {
      saving = false;
    }
  }
</script>

<main class="onboarding">
  <form class="panel" onsubmit={save}>
    <img src="/icon.png" alt="" width="72" height="72" />
    <h1>Choose where your games live</h1>
    <p class="dim">
      NatsuLauncher keeps instances, Minecraft versions, Java runtimes and downloads in one folder. Plan for a few
      gigabytes. You can change it later in Settings.
    </p>
    <div class="row">
      <input bind:value={path} aria-label="Data folder" spellcheck="false" />
      <button class="btn" type="button" onclick={browse}>Browse…</button>
    </div>
    {#if error}<p class="err">{error}</p>{/if}
    <button class="btn primary go" type="submit" disabled={saving || !path.trim()}>
      {saving ? "Setting up…" : "Use this folder"}
    </button>
  </form>
</main>

<style>
  .onboarding {
    display: grid;
    place-items: center;
    height: 100%;
    padding: var(--s6);
    background: radial-gradient(ellipse 80% 50% at 50% 110%, var(--accent-soft), transparent 70%), var(--bg);
  }

  .panel {
    display: grid;
    gap: var(--s4);
    width: min(520px, 100%);
  }

  .row {
    display: flex;
    gap: var(--s2);
  }

  .row input {
    flex: 1;
  }

  .go {
    justify-self: start;
    height: 34px;
    padding: 0 var(--s4);
  }

  .err {
    color: var(--danger);
  }
</style>
