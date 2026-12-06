<script lang="ts">
  // The pop-up announcing a new Natsupak version at startup, laid out like
  // CurseForge's release-notes window: version and date on top, the notes
  // in a scrolling area, the choices in a footer band.
  import { Download, ExternalLink, X } from "@lucide/svelte";
  import { api, message } from "../lib/api";
  import { bytes } from "../lib/format";
  import { app } from "../lib/store.svelte";
  import Markdown from "./Markdown.svelte";

  let dialog: HTMLDialogElement | undefined = $state();
  let u = $derived(app.update);
  let open = $derived(app.announce && !!u?.available);

  $effect(() => {
    if (!dialog) return;
    if (open && !dialog.open) dialog.showModal();
    if (!open && dialog.open) dialog.close();
  });

  let date = $derived(
    u?.published
      ? new Date(u.published).toLocaleDateString(undefined, { day: "numeric", month: "long", year: "numeric" })
      : null,
  );
  let site = $derived(u?.source === "github" ? "GitHub" : "Gitea");

  const close = () => (app.announce = false);

  function update() {
    close();
    // Progress shows in Downloads; a toast offers the restart when it is done.
    app.installUpdate();
  }

  function skip() {
    if (u) app.skipVersion(u.latest);
    close();
  }

  const openPage = () => u && api.openUrl(u.url).catch((e) => app.error(message(e)));
</script>

<dialog bind:this={dialog} class="announce" aria-labelledby="announce-title" onclose={close}>
  {#if open && u}
    <header>
      <div class="titles">
        <span class="eyebrow">New version available</span>
        <h2 id="announce-title">Natsupak {u.latest}</h2>
        <span class="meta">
          You have {u.current}{#if date}<span class="sep"></span>Released {date}{/if}<span class="sep"></span>{site}
        </span>
      </div>
      <button type="button" class="x" aria-label="Close" onclick={close}><X size={20} /></button>
    </header>
    <div class="notes">
      {#if u.notes.trim()}
        <Markdown text={u.notes} />
      {:else}
        <p class="faint">No release notes.</p>
      {/if}
    </div>
    <footer>
      <button class="btn ghost" onclick={skip}>Skip this version</button>
      <span class="grow"></span>
      <button class="btn" onclick={close}>Later</button>
      {#if u.method === "manual"}
        <button class="btn primary" onclick={openPage}><ExternalLink size={15} /> Download from {site}</button>
      {:else}
        <button class="btn primary" disabled={app.updating} onclick={update}>
          <Download size={15} /> Update now{#if u.size}<span class="size">{bytes(u.size)}</span>{/if}
        </button>
      {/if}
    </footer>
  {/if}
</dialog>

<style>
  /* CurseForge .release-notes-modal: 528px wide, notes scroll, footer band. */
  .announce {
    width: 560px;
    max-width: calc(100vw - 48px);
    max-height: min(680px, calc(100vh - 64px));
    padding: 0;
    border: 1px solid var(--border);
    background: var(--surface);
    color: var(--text);
    box-shadow: 0 20px 60px rgb(0 0 0 / 0.45);
  }

  .announce[open] {
    display: flex;
    flex-direction: column;
  }

  .announce::backdrop {
    background: rgb(0 0 0 / 0.55);
  }

  header {
    position: relative;
    display: flex;
    align-items: flex-start;
    gap: var(--s3);
    padding: 28px 32px 20px;
    border-bottom: 1px solid var(--border);
    background: linear-gradient(120deg, var(--accent-soft), transparent 70%);
  }

  .titles {
    flex: 1;
    display: grid;
    gap: 4px;
    min-width: 0;
  }

  .eyebrow {
    color: var(--accent);
    font-family: var(--font-brand);
    font-size: 12px;
    font-weight: 700;
    letter-spacing: 0.06em;
    text-transform: uppercase;
  }

  h2 {
    margin: 0;
    font-family: var(--font-brand);
    font-size: 28px;
    font-weight: 700;
  }

  .meta {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    color: var(--text-faint);
    font-size: 14px;
  }

  .sep {
    width: 1px;
    height: 14px;
    margin: 0 6px;
    background: var(--border);
  }

  .x {
    display: grid;
    place-items: center;
    width: 32px;
    height: 32px;
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--text-dim);
    cursor: pointer;
  }

  .x:hover {
    background: var(--surface-2);
    color: var(--text);
  }

  .notes {
    flex: 1;
    min-height: 120px;
    padding: 20px 32px;
    overflow: auto;
  }

  footer {
    display: flex;
    align-items: center;
    gap: var(--s2);
    padding: 16px 20px;
    background: var(--surface-2);
  }

  .grow {
    flex: 1;
  }

  .size {
    margin-left: 4px;
    opacity: 0.7;
    font-size: 12px;
  }
</style>
