<script lang="ts">
  import CopyButton from "../components/CopyButton.svelte";
  import { open } from "@tauri-apps/plugin-dialog";
  import { FolderOpen } from "@lucide/svelte";
  import { openFolder } from "../lib/actions";
  import { api, message } from "../lib/api";
  import { app } from "../lib/store.svelte";
  import { theme } from "../lib/theme.svelte";
  import type { GameDefaults, GameOptions, ThemeMode } from "../lib/types";
  import GameSettings from "../components/GameSettings.svelte";
  import GameOptionsEditor from "../components/GameOptionsEditor.svelte";
  import { fromForm, toForm, type GameForm } from "../lib/gamesettings";
  import { changes, toUi } from "../lib/gameoptions";

  // User override files (gtk-N.0/gtk.css) by short name; the rest are the
  // theme's own file and @imports.
  let overrides = $derived(
    (theme.system?.sources ?? [])
      .filter((p) => /\/gtk-[34]\.0\/gtk\.css$/.test(p) && !p.includes("/themes/"))
      .map((p) => p.split("/").slice(-2).join("/")),
  );
  let imported = $derived(
    (theme.system?.sources ?? []).filter((p) => !p.includes("/themes/") && !/\/gtk-[34]\.0\/gtk\.css$/.test(p))
      .length,
  );
  const modes: { id: ThemeMode; label: string; help: string }[] = [
    { id: "natsupak", label: "Natsupak", help: "Light or dark, like your desktop" },
    { id: "system", label: "Desktop colors", help: "Follows your GTK theme live" },
    { id: "dark", label: "Natsupak dark", help: "Always dark" },
    { id: "light", label: "Natsupak light", help: "Always light" },
  ];
  // Swatches: the GTK colors for "system", the brand palette otherwise.
  const builtIn = {
    dark: ["#221715", "#2c1f1c", "#fbf1e8", "#f6c6b8"],
    light: ["#fbf1e8", "#ffffff", "#3b2420", "#c0283a"],
  };
  let autoScheme = $derived<"dark" | "light">(theme.system?.scheme === "light" ? "light" : "dark");
  let gtkSwatches = $derived(
    [theme.system?.bg, theme.system?.card, theme.system?.fg, theme.system?.accent].filter((c): c is string => !!c),
  );

  async function setMode(m: ThemeMode) {
    try {
      await theme.setMode(m);
    } catch (e) {
      app.error(message(e));
    }
  }

  const initial = () => ({
    clientId: app.config?.azure_client_id ?? "",
    concurrency: app.config?.download_concurrency ?? 16,
    devEnabled: !!app.config?.dev_offline_account,
    devName: app.config?.dev_offline_account ?? "Dev",
  });
  let form = $state(initial());
  let baseline = $state(JSON.stringify(initial()));
  let dirty = $derived(JSON.stringify(form) !== baseline);

  // Minecraft defaults (launch settings) and the in-game options template.
  let game = $state<GameForm | null>(null);
  let gameBase = $state("");
  function loadGame(d: GameDefaults) {
    game = toForm(d);
    gameBase = JSON.stringify(game);
  }
  let gameOptions = $state<GameOptions | null>(null);
  let optForm = $state<Record<string, string>>({});
  let optBase = $state<Record<string, string>>({});
  function loadOptions(o: GameOptions) {
    gameOptions = o;
    optBase = toUi(o.values);
    optForm = { ...optBase };
  }
  api.getGameDefaults().then(loadGame).catch((e) => app.error(message(e)));
  api.getGameOptions().then(loadOptions).catch(() => {});
  let gameDirty = $derived(!!game && JSON.stringify(game) !== gameBase);
  let optDirty = $derived(Object.keys(changes(optForm, optBase)).length > 0);
  let anyDirty = $derived(dirty || gameDirty || optDirty);

  function revert() {
    form = initial();
    if (gameBase) game = JSON.parse(gameBase);
    optForm = { ...optBase };
    error = null;
  }
  let saving = $state(false);
  let error = $state<string | null>(null);

  async function save(e: SubmitEvent) {
    e.preventDefault();
    saving = true;
    error = null;
    try {
      if (dirty) {
        app.config = await api.saveSettings({
          azureClientId: form.clientId || null,
          downloadConcurrency: form.concurrency,
          devOfflineAccount: form.devEnabled ? form.devName || "Dev" : null,
        });
        form = initial();
        baseline = JSON.stringify(form);
      }
      if (gameDirty && game) loadGame(await api.setGameDefaults(fromForm(game)));
      if (optDirty) loadOptions(await api.setGameOptions(changes(optForm, optBase)));
      app.info("Settings saved");
    } catch (err) {
      error = message(err);
    } finally {
      saving = false;
    }
  }

  async function changeDataDir() {
    const picked = await open({
      directory: true,
      title: "Choose a data folder",
      defaultPath: app.config?.data_dir ?? undefined,
    });
    if (typeof picked !== "string" || picked === app.config?.data_dir) return;
    try {
      app.config = await api.setDataDir(picked);
      app.tasks = [];
      app.logs = {};
      await app.reload();
      app.info("Data folder changed. Instances from the new folder are shown.");
    } catch (e) {
      app.error(message(e));
    }
  }
</script>

<form class="page" onsubmit={save}>
  <h1>Settings</h1>

  <section>
    <div class="about">
      <h2>Appearance</h2>
      <p class="help">Applies immediately.</p>
    </div>
    <div class="fields">
      <div class="modes" role="radiogroup" aria-label="Colors">
        {#each modes as m (m.id)}
          {@const swatches =
            m.id === "system" ? gtkSwatches : m.id === "natsupak" ? builtIn[autoScheme] : builtIn[m.id]}
          <button
            type="button"
            class="mode"
            class:on={theme.mode === m.id}
            role="radio"
            aria-checked={theme.mode === m.id}
            onclick={() => setMode(m.id)}
          >
            <span class="swatches" aria-hidden="true">
              {#each swatches as c, i (i)}<span style:background={c}></span>{/each}
              {#if swatches.length === 0}<span class="none"></span>{/if}
            </span>
            <span class="label">{m.label}</span>
            <span class="help">{m.help}</span>
          </button>
        {/each}
      </div>
      {#if theme.mode === "system"}
        {#if theme.followsGtk}
          <p class="help">
            Using {theme.system?.gtk_theme ?? "your GTK theme"}{#if overrides.length > 0}
              with overrides from {overrides.join(", ")}{/if}{#if imported > 0}
              (and {imported} imported file{imported === 1 ? "" : "s"}){/if}. Changes from your theme tool show up within
            a second or two.
          </p>
        {:else}
          <p class="help">
            No GTK theme colors were found, so the launcher palette is used{theme.system?.scheme
              ? ` in ${theme.system.scheme} mode`
              : ""}{theme.system?.accent ? " with your accent color" : ""}. Themes that define
            <code>@define-color</code> values in gtk.css are picked up automatically.
          </p>
        {/if}
      {/if}
    </div>
  </section>

  <section>
    <div class="about">
      <h2>Minecraft</h2>
      <p class="help">Defaults for all instances.</p>
    </div>
    <div class="fields">
      <p class="help">
        Every instance uses the Java, launch and window settings below unless it overrides a group in its own Settings
        tab. Changes apply from the next launch.
      </p>
    </div>
  </section>

  {#if game}<GameSettings bind:form={game} />{/if}
  <GameOptionsEditor bind:form={optForm} options={gameOptions} onreplace={loadOptions} />

  <section>
    <div class="about">
      <h2>Data folder</h2>
      <p class="help">Instances, game versions, Java runtimes and downloads.</p>
    </div>
    <div class="fields">
      <div class="row">
        <code class="path">{app.config?.data_dir}</code>
        {#if app.config?.data_dir}<CopyButton text={app.config.data_dir} label="Copy path" />{/if}
      </div>
      <div class="row">
        <button type="button" class="btn" onclick={changeDataDir}>Change folder…</button>
        <button type="button" class="btn ghost" onclick={() => app.config?.data_dir && openFolder(app.config.data_dir)}>
          <FolderOpen size={14} /> Open
        </button>
      </div>
      <p class="help">Changing it does not move existing files; the launcher starts using the new folder.</p>
    </div>
  </section>

  <section>
    <div class="about">
      <h2>Microsoft sign-in</h2>
      <p class="help">The ID of your own Azure app registration.</p>
    </div>
    <div class="fields">
      <label class="field">
        <span>Azure client ID</span>
        <input
          bind:value={form.clientId}
          placeholder="00000000-0000-0000-0000-000000000000"
          spellcheck="false"
          class="num"
        />
      </label>
      <p class="help">
        Create one at entra.microsoft.com with public client flows allowed, then ask Mojang to approve it for Minecraft.
        Full steps: docs/AZURE.md.
      </p>
    </div>
  </section>

  <section>
    <div class="about">
      <h2>Downloads</h2>
    </div>
    <div class="fields">
      <label class="field">
        <span>Parallel downloads</span>
        <div class="row">
          <input type="range" min="1" max="64" bind:value={form.concurrency} class="range" />
          <span class="num count">{form.concurrency}</span>
        </div>
      </label>
    </div>
  </section>

  <section>
    <div class="about">
      <h2>Development</h2>
      <p class="help">For testing the launcher before Microsoft sign-in is approved.</p>
    </div>
    <div class="fields">
      <label class="check">
        <input type="checkbox" bind:checked={form.devEnabled} />
        Launch with an offline account
      </label>
      {#if form.devEnabled}
        <label class="field">
          <span>Offline player name</span>
          <input bind:value={form.devName} maxlength="16" spellcheck="false" />
        </label>
        <p class="help warn">Offline accounts cannot join online servers, and every launch uses this name.</p>
      {/if}
    </div>
  </section>

  <section>
    <div class="about">
      <h2>About</h2>
    </div>
    <div class="fields">
      <p class="dim">Natsupak 0.1.0</p>
      <p class="help row">
        Settings file: {app.config?.config_path}
        {#if app.config?.config_path}<CopyButton text={app.config.config_path} label="Copy path" size={13} />{/if}
      </p>
    </div>
  </section>

  {#if anyDirty || error}
    <div class="savebar">
      {#if error}<p class="err">{error}</p>{:else}<p class="dim">You have unsaved changes.</p>{/if}
      <button type="button" class="btn ghost" onclick={revert} disabled={!anyDirty}>Revert</button>
      <button type="submit" class="btn primary" disabled={saving || !anyDirty}>{saving ? "Saving…" : "Save changes"}</button>
    </div>
  {/if}
</form>

<style>
  .page {
    display: grid;
    align-content: start;
    gap: var(--s5);
    height: 100%;
    overflow: auto;
    padding: var(--s5) var(--s6) var(--s6);
  }

  section {
    display: grid;
    grid-template-columns: 220px minmax(0, 520px);
    gap: var(--s5);
    padding-top: var(--s5);
    border-top: 1px solid var(--border);
  }

  .about {
    display: grid;
    align-content: start;
    gap: var(--s1);
  }

  .fields {
    display: grid;
    gap: var(--s3);
    align-content: start;
  }

  .field {
    display: grid;
    gap: var(--s1);
  }

  .field > span {
    color: var(--text-dim);
    font-weight: 500;
  }

  .row {
    display: flex;
    align-items: center;
    gap: var(--s2);
  }

  .path {
    padding: var(--s2) var(--s3);
    border-radius: var(--radius-sm);
    background: var(--surface-2);
    font-family: var(--mono);
    font-size: 12px;
    overflow-wrap: anywhere;
  }

  .range {
    flex: 1;
    padding: 0;
    border: 0;
    background: transparent;
    accent-color: var(--accent);
  }

  .count {
    width: 3ch;
    text-align: right;
  }

  .modes {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(150px, 1fr));
    gap: var(--s2);
  }

  .mode {
    display: grid;
    justify-items: start;
    gap: 2px;
    padding: var(--s3);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--surface);
    color: var(--text);
    font: inherit;
    text-align: left;
    cursor: pointer;
  }

  .mode:hover {
    background: var(--surface-2);
  }

  .mode.on {
    border-color: var(--accent);
    box-shadow: inset 0 0 0 1px var(--accent);
  }

  .mode .label {
    font-weight: 600;
  }

  .swatches {
    display: flex;
    margin-bottom: var(--s2);
  }

  .swatches span {
    width: 22px;
    height: 22px;
    border-radius: 50%;
    border: 2px solid var(--surface);
    margin-right: -6px;
  }

  .swatches .none {
    background: repeating-linear-gradient(45deg, var(--surface-3) 0 4px, var(--surface-2) 4px 8px);
  }

  code {
    font-family: var(--mono);
    font-size: 11px;
  }

  .check {
    display: inline-flex;
    align-items: center;
    gap: var(--s2);
  }

  .help {
    color: var(--text-dim);
    font-size: 12px;
    max-width: 60ch;
  }

  .help.warn {
    color: var(--accent);
  }

  .savebar {
    position: sticky;
    bottom: 0;
    display: flex;
    align-items: center;
    gap: var(--s2);
    max-width: 764px;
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

  @media (max-width: 900px) {
    section {
      grid-template-columns: 1fr;
      gap: var(--s3);
    }
  }
</style>
