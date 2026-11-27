<script lang="ts">
  import Select from "../components/Select.svelte";
  import IconPicker from "../components/IconPicker.svelte";
  import LoaderPicker from "../components/LoaderPicker.svelte";
  import { deleteInstance } from "../lib/actions";
  import { api, message } from "../lib/api";
  import { app } from "../lib/store.svelte";
  import type { Instance, InstanceConfig, VersionList } from "../lib/types";
  import GameSettings from "../components/GameSettings.svelte";
  import { fromForm, toForm, type GameForm } from "../lib/gamesettings";

  let { inst }: { inst: Instance } = $props();

  // Editable copy. Launch settings live in `game` (see GameSettings); groups
  // the instance does not override keep their stored values untouched.
  const initial = () => ({
    config: $state.snapshot(inst.config) as InstanceConfig,
    game: toForm(inst.config),
    overrides: { ...inst.overrides },
  });
  let form = $state(initial());
  let baseline = $state(JSON.stringify(initial()));
  let dirty = $derived(JSON.stringify(form) !== baseline);
  let saving = $state(false);
  let loaderValid = $state(true);
  let error = $state<string | null>(null);

  let versions = $state<VersionList | null>(null);
  let allVersions = $state(false);
  api.listVersions().then((v) => (versions = v)).catch(() => {});
  let versionOptions = $derived.by(() => {
    const list = (versions?.versions ?? []).filter((v) => allVersions || v.kind === "release").map((v) => v.id);
    const current = form.config.minecraft_version;
    return list.includes(current) ? list : [current, ...list];
  });

  // Global defaults, shown for groups the instance follows.
  let globals = $state<GameForm | null>(null);
  api.getGameDefaults().then((d) => (globals = toForm(d))).catch(() => {});

  async function setIcon(icon: string | null) {
    try {
      app.put(await api.setInstanceIcon(inst.id, icon));
    } catch (e) {
      app.error(message(e));
    }
  }

  async function save(e: SubmitEvent) {
    e.preventDefault();
    error = null;
    saving = true;
    try {
      const g = fromForm(form.game);
      const config: InstanceConfig = {
        ...form.config,
        java: g.java,
        wrapper: g.wrapper,
        gpu: g.gpu,
        env: g.env,
        resolution: g.resolution,
        overrides: form.overrides,
      };
      const saved = await api.updateInstance(inst.id, config);
      app.put(saved);
      form = initial();
      baseline = JSON.stringify(form);
      app.info("Settings saved");
    } catch (err) {
      error = message(err);
    } finally {
      saving = false;
    }
  }

  function revert() {
    form = initial();
    error = null;
  }

</script>

<form class="settings" onsubmit={save}>
  <section>
    <div class="about">
      <h2>General</h2>
    </div>
    <div class="fields">
      <div class="field">
        <span>Icon</span>
        <IconPicker selected={inst.config.icon} name={inst.config.name} onchange={setIcon} />
        <p class="help">Applies immediately. Imported images are cropped to a centered square.</p>
      </div>
      <label class="field">
        <span>Name</span>
        <input bind:value={form.config.name} required />
      </label>
      <label class="field">
        <span>Group</span>
        <input
          value={form.config.group ?? ""}
          oninput={(e) => (form.config.group = e.currentTarget.value || null)}
          placeholder="None"
        />
      </label>
      <div class="field">
        <label for="version">Minecraft version</label>
        <div class="row">
          <Select
            bind:value={form.config.minecraft_version}
            label="Minecraft version"
            options={versionOptions.map((v) => ({ value: v, label: v }))}
          />
          <label class="check"><input type="checkbox" bind:checked={allVersions} /> Include snapshots</label>
        </div>
        <p class="help">Changing versions keeps your worlds, but opening a world in an older version can damage it.</p>
      </div>
      <div class="field">
        <span>Mod loader</span>
        <LoaderPicker minecraft={form.config.minecraft_version} bind:loader={form.config.loader} bind:valid={loaderValid} />
        <p class="help">Installed the next time you press Play. Mods made for another loader will not load.</p>
      </div>
      <label class="field">
        <span>Account</span>
        <Select
          value={form.config.default_account ?? ""}
          onchange={(v) => (form.config.default_account = v || null)}
          label="Account"
          options={[
            { value: "", label: `Active account${app.activeAccount ? ` (${app.activeAccount.username})` : ""}` },
            ...app.accounts.accounts.map((a) => ({ value: a.uuid, label: a.username })),
          ]}
        />
      </label>
    </div>
  </section>

  <GameSettings bind:form={form.game} bind:overrides={form.overrides} {globals} />

  <section>
    <div class="about">
      <h2>Delete</h2>
    </div>
    <div class="fields">
      <div class="field">
        <p class="help">Removes the instance folder, including worlds and screenshots.</p>
        <div>
          <button type="button" class="btn danger" disabled={inst.state !== "idle"} onclick={() => deleteInstance(inst)}>
            Delete instance…
          </button>
        </div>
      </div>
    </div>
  </section>

  {#if dirty || error}
    <div class="savebar">
      {#if error}<p class="err">{error}</p>{:else}<p class="dim">You have unsaved changes.</p>{/if}
      <button type="button" class="btn ghost" onclick={revert} disabled={!dirty}>Revert</button>
      <button type="submit" class="btn primary" disabled={saving || !dirty || !loaderValid}>{saving ? "Saving…" : "Save changes"}</button>
    </div>
  {/if}
</form>

<style>
  .settings {
    display: grid;
    gap: var(--s5);
    max-width: 880px;
    padding-bottom: 72px;
  }

  section {
    display: grid;
    padding-top: var(--s4);
    border-top: 1px solid var(--border);
  }

  section:first-child {
    border-top: 0;
    padding-top: 0;
  }

  .about {
    display: flex;
    align-items: baseline;
    gap: var(--s3);
    margin-bottom: var(--s2);
  }

  .about h2 {
    font-size: 16px;
  }

  .fields {
    display: grid;
    gap: var(--s1);
  }

  /* A label on the left, its control on the right; help text and anything
     after it takes a full row below. */
  .field {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
    align-items: center;
    column-gap: var(--s5);
    row-gap: var(--s1);
    min-height: 36px;
    padding: 2px 0;
    border-bottom: var(--sep) solid var(--border);
  }

  .field > :nth-child(n + 3) {
    grid-column: 1 / -1;
  }

  .field > span,
  .field > label:first-child {
    color: var(--text-dim);
    font-weight: 500;
  }

  .row {
    display: flex;
    align-items: center;
    gap: var(--s2);
  }

  .check {
    display: inline-flex;
    align-items: center;
    gap: var(--s2);
    color: var(--text);
    font-weight: 400;
    white-space: nowrap;
  }

  .help {
    color: var(--text-dim);
    font-size: 12px;
    max-width: 60ch;
  }

  .savebar {
    position: sticky;
    bottom: 0;
    display: flex;
    align-items: center;
    gap: var(--s2);
    padding: var(--s3) var(--s4);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--surface);
    box-shadow: 0 -6px 24px rgb(0 0 0 / 0.2);
  }

  .savebar p {
    flex: 1;
  }

  .err {
    color: var(--danger);
  }

</style>
