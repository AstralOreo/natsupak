<script lang="ts">
  import mascot from "../assets/mascot.webp";
  import { open } from "@tauri-apps/plugin-dialog";
  import { api, message } from "../lib/api";
  import { app } from "../lib/store.svelte";

  let path = $state("");
  let saving = $state(false);
  let error = $state<string | null>(null);

  api.defaultDataDir().then((p) => (path ||= p));

  async function browse() {
    const picked = await open({ directory: true, title: "Choose a folder for Natsupak", defaultPath: path || undefined });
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
    <div class="lockup">
      <div class="mascot"><img src={mascot} alt="" draggable="false" /></div>
      <span class="wordmark brand">Natsu<span>pak</span></span>
    </div>
    <h1>Choose where your games live</h1>
    <p class="dim">
      Natsupak keeps instances, Minecraft versions, Java runtimes and downloads in one folder. Plan for a few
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

  .lockup {
    display: flex;
    align-items: center;
    gap: var(--s4);
    margin-bottom: var(--s2);
  }

  /* Placement from the logo board: the artwork is drawn larger than its
     circle and nudged so the face sits in the middle. */
  .mascot {
    position: relative;
    flex: none;
    width: 84px;
    height: 84px;
    overflow: hidden;
    border-radius: 50%;
    background: #f6c6b8;
    box-shadow: 0 0 0 3px #3b2420;
  }

  .mascot img {
    position: absolute;
    left: -10px;
    top: -2px;
    width: 104px;
    height: 104px;
    max-width: none;
  }

  .wordmark {
    font-size: 54px;
    font-weight: 600;
    line-height: 1;
    letter-spacing: -0.01em;
    color: var(--text);
  }

  .wordmark span {
    color: #c0283a;
  }

  :global(:root:not([data-scheme="light"])) .wordmark span {
    color: #f6a1a8;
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
