<script lang="ts">
  // "Save to Gitea…": uploads an installed mod as a new release of its repo
  // (made when missing). Fields start from the jar and the instance.
  import { api, message } from "../lib/api";
  import { app } from "../lib/store.svelte";
  import type { GiteaPublished, GiteaUploadInfo, Instance } from "../lib/types";
  import Modal from "./Modal.svelte";
  import Select from "./Select.svelte";

  let {
    open = $bindable(false),
    inst,
    file,
    ondone,
  }: { open?: boolean; inst: Instance; file: string; ondone?: (p: GiteaPublished) => void } = $props();

  let info = $state<GiteaUploadInfo | null>(null);
  let error = $state<string | null>(null);
  let busy = $state(false);

  let repo = $state("");
  let title = $state("");
  let description = $state("");
  let version = $state("");
  let channel = $state<"release" | "beta" | "alpha">("release");
  let loaders = $state("");
  let gameVersions = $state("");
  let changelog = $state("");
  let isPrivate = $state(true);

  $effect(() => {
    if (!open) return;
    info = null;
    error = null;
    // A reply for a file or dialog left meanwhile changes nothing.
    let stale = false;
    api
      .giteaUploadInfo(inst.id, file)
      .then((i) => {
        if (stale) return;
        info = i;
        repo = i.repo;
        title = i.title;
        description = i.description;
        version = i.version;
        loaders = i.loaders.join(", ");
        gameVersions = i.game_versions.join(", ");
        changelog = "";
      })
      .catch((e) => {
        if (!stale) error = message(e);
      });
    return () => {
      stale = true;
    };
  });

  const list = (s: string) =>
    s
      .split(/[,\s]+/)
      .map((x) => x.trim())
      .filter(Boolean);

  async function submit(e: SubmitEvent) {
    e.preventDefault();
    busy = true;
    error = null;
    try {
      const done = await api.giteaUpload(inst.id, file, {
        repo: repo.trim(),
        title: title.trim(),
        description: description.trim(),
        private: isPrivate,
        kind: "mod",
        version_number: version.trim(),
        version_type: channel,
        loaders: list(loaders).map((l) => l.toLowerCase()),
        game_versions: list(gameVersions),
        changelog,
        dependencies: [],
      });
      app.info(`Saved ${title || repo} ${done.version_number} to Gitea${done.created_repo ? " (new repository)" : ""}`);
      open = false;
      ondone?.(done);
    } catch (e) {
      error = message(e);
    } finally {
      busy = false;
    }
  }
</script>

<Modal bind:open title="Save to Gitea" width={480}>
  <form id="gitea-upload" class="form" onsubmit={submit}>
    {#if !info && !error}
      <p class="help">Reading {file}…</p>
    {/if}
    {#if info}
      <p class="help">Uploads {file} as a new release on {info.server}/{info.owner}/{repo || "…"}.</p>
      <div class="two">
        <label><span>Repository</span><input bind:value={repo} required spellcheck="false" /></label>
        <label><span>Name</span><input bind:value={title} required /></label>
      </div>
      <div class="two">
        <label><span>Version</span><input bind:value={version} required spellcheck="false" /></label>
        <label>
          <span>Channel</span>
          <Select
            bind:value={channel}
            label="Channel"
            options={[
              { value: "release", label: "Release" },
              { value: "beta", label: "Beta" },
              { value: "alpha", label: "Alpha" },
            ]}
          />
        </label>
      </div>
      <div class="two">
        <label><span>Loaders</span><input bind:value={loaders} placeholder="fabric, quilt" spellcheck="false" /></label>
        <label><span>Minecraft versions</span><input bind:value={gameVersions} placeholder="1.21.1" spellcheck="false" /></label>
      </div>
      <label><span>Description (new repository)</span><input bind:value={description} /></label>
      <label><span>Changelog</span><textarea bind:value={changelog} rows="3" placeholder="Optional, Markdown"></textarea></label>
      <label class="check"><input type="checkbox" bind:checked={isPrivate} /> Private repository (when it is created)</label>
    {/if}
    {#if error}<p class="err">{error}</p>{/if}
  </form>

  {#snippet footer()}
    <button class="btn" type="button" onclick={() => (open = false)}>Cancel</button>
    <button class="btn primary" type="submit" form="gitea-upload" disabled={busy || !info}>
      {busy ? "Uploading…" : "Upload"}
    </button>
  {/snippet}
</Modal>

<style>
  .form {
    display: grid;
    gap: var(--s3);
  }
  .two {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: var(--s3);
  }
  label {
    display: grid;
    gap: var(--s1);
  }
  label > span {
    color: var(--text-dim);
    font-weight: 500;
  }
  label.check {
    display: flex;
    align-items: center;
    gap: var(--s2);
  }
  textarea {
    resize: vertical;
    font: inherit;
  }
  .help {
    color: var(--text-dim);
    font-size: 12px;
  }
  .err {
    color: var(--danger);
  }
</style>
