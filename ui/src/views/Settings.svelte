<script lang="ts">
  import { getVersion } from "@tauri-apps/api/app";
  // The running build's version (from tauri.conf.json), not a typed-in one.
  let version = $state("");
  getVersion().then((v) => (version = v), () => {});
  import CopyButton from "../components/CopyButton.svelte";
  import { open } from "@tauri-apps/plugin-dialog";
  import { FolderOpen } from "@lucide/svelte";
  import { openFolder } from "../lib/actions";
  import { api, message } from "../lib/api";
  import { app } from "../lib/store.svelte";
  import { theme } from "../lib/theme.svelte";
  import type { GameDefaults, GameOptions, ThemeMode } from "../lib/types";
  import Slider from "../components/Slider.svelte";
  import GameSettings from "../components/GameSettings.svelte";
  import CurseForgeSettings from "../components/CurseForgeSettings.svelte";
  import GiteaSettings from "../components/GiteaSettings.svelte";
  import UpdateSettings from "../components/UpdateSettings.svelte";
  import GameOptionsEditor from "../components/GameOptionsEditor.svelte";
  import { fromForm, toForm, type GameForm } from "../lib/gamesettings";
  import { changes, toUi } from "../lib/gameoptions";
  import { ask } from "../lib/confirm.svelte";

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
    dark: ["#170f0e", "#261a18", "#fbf1e8", "#f6c6b8"],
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
  let optCustom = $state(false);
  function loadOptions(o: GameOptions) {
    gameOptions = o;
    optBase = toUi(o.values);
    optForm = { ...optBase };
    optCustom = o.exists;
  }
  api.getGameDefaults().then(loadGame).catch((e) => app.error(message(e)));
  api.getGameOptions().then(loadOptions).catch(() => {});
  let gameDirty = $derived(!!game && JSON.stringify(game) !== gameBase);
  let optDirty = $derived(
    !!gameOptions && (optCustom !== gameOptions.exists || (optCustom && Object.keys(changes(optForm, optBase)).length > 0)),
  );
  let anyDirty = $derived(dirty || gameDirty || optDirty);

  function revert() {
    form = initial();
    if (gameBase) game = JSON.parse(gameBase);
    optForm = { ...optBase };
    optCustom = gameOptions?.exists ?? false;
    error = null;
  }
  let saving = $state(false);
  let error = $state<string | null>(null);

  // Discord applies at once (not part of the Save form).
  let discordId = $state(app.config?.discord_app_id ?? "");
  let discordError = $state<string | null>(null);
  async function setDiscord(enabled: boolean) {
    discordError = null;
    try {
      app.config = await api.setDiscord(enabled, discordId.trim() || null);
      discordId = app.config.discord_app_id ?? "";
    } catch (e) {
      discordError = message(e);
    }
  }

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
      if (optDirty) {
        if (optCustom) {
          loadOptions(await api.setGameOptions(changes(optForm, optBase)));
        } else if (
          await ask("New instances will start with Minecraft's own defaults. Existing instances are not changed.", {
            title: "Stop customizing the game's settings?",
            kind: "warning",
            okLabel: "Stop customizing",
            cancelLabel: "Keep them",
          })
        ) {
          loadOptions(await api.clearGameOptions());
        } else {
          optCustom = true;
        }
      }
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
    <div class="set-head"><h2>Appearance</h2><span class="hint">Applies immediately.</span></div>
    <div class="modes" role="radiogroup" aria-label="Colors">
      {#each modes as m (m.id)}
        {@const swatches = m.id === "system" ? gtkSwatches : m.id === "natsupak" ? builtIn[autoScheme] : builtIn[m.id]}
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
    <div class="set-row opacity">
      <span class="name">
        Window opacity
        <span class="sub">Lower it to let your desktop show through the background (needs a compositor).</span>
      </span>
      <Slider
        label="Window opacity"
        min={40}
        max={100}
        step={10}
        format={(v) => `${v}%`}
        bind:value={() => theme.opacity, (v) => theme.setOpacity(v)}
      />
    </div>
    {#if theme.mode === "system"}
      {#if theme.followsGtk}
        <p class="help note">
          Using {theme.system?.gtk_theme ?? "your GTK theme"}{#if overrides.length > 0}
            with overrides from {overrides.join(", ")}{/if}{#if imported > 0}
            (and {imported} imported file{imported === 1 ? "" : "s"}){/if}. Changes from your theme tool show up within a
          second or two.
        </p>
      {:else}
        <p class="help note">
          No GTK theme colors were found, so the launcher palette is used{theme.system?.scheme
            ? ` in ${theme.system.scheme} mode`
            : ""}{theme.system?.accent ? " with your accent color" : ""}. Themes that define
          <code>@define-color</code> values in gtk.css are picked up automatically.
        </p>
      {/if}
    {/if}
  </section>

  {#if game}<GameSettings bind:form={game} />{/if}
  <GameOptionsEditor bind:form={optForm} bind:custom={optCustom} options={gameOptions} onreplace={loadOptions} />

  <section>
    <div class="set-head"><h2>Launcher</h2></div>
    <div class="set-row end">
      <span class="name">
        Data folder
        <span class="sub">Instances, game versions, Java runtimes and downloads. Changing it moves nothing.</span>
      </span>
      <div class="actions">
        <button type="button" class="btn" onclick={changeDataDir}>Change…</button>
        <button type="button" class="btn ghost" onclick={() => app.config?.data_dir && openFolder(app.config.data_dir)}>
          <FolderOpen size={14} /> Open
        </button>
      </div>
    </div>
    <div class="set-row path-row">
      <code class="path selectable">{app.config?.data_dir}</code>
      {#if app.config?.data_dir}<CopyButton text={app.config.data_dir} label="Copy path" />{/if}
    </div>
    <div class="set-row">
      <span class="name">
        Parallel downloads
        <span class="sub">How many files download at once.</span>
      </span>
      <div class="range-row">
        <input type="range" min="1" max="64" bind:value={form.concurrency} class="range" aria-label="Parallel downloads" />
        <span class="num count">{form.concurrency}</span>
      </div>
    </div>
  </section>

  <section>
    <div class="set-head"><h2>Updates</h2></div>
    <UpdateSettings />
  </section>

  <section>
    <div class="set-head"><h2>Discord</h2><span class="hint">Applies immediately.</span></div>
    <div class="set-row end">
      <span class="name">
        Show activity in Discord
        <span class="sub">Your friends see the screen you are on, the project you are looking at and the instance you play.</span>
      </span>
      <input
        type="checkbox"
        class="switch"
        checked={app.config?.discord_presence ?? true}
        onchange={(e) => setDiscord(e.currentTarget.checked)}
        aria-label="Show activity in Discord"
      />
    </div>
    <div class="set-row">
      <span class="name">
        Discord application ID
        <span class="sub">
          {#if app.config?.discord_available}
            Optional: use your own app from discord.com/developers.
          {:else}
            Needed until Natsupak has its own: create an app at discord.com/developers and paste its ID.
          {/if}
        </span>
      </span>
      <input
        bind:value={discordId}
        onchange={() => setDiscord(app.config?.discord_presence ?? true)}
        placeholder="000000000000000000"
        spellcheck="false"
        inputmode="numeric"
        class="num"
      />
    </div>
    {#if discordError}<p class="err">{discordError}</p>{/if}
  </section>

  <section>
    <div class="set-head"><h2>CurseForge</h2><span class="hint">Browse and install from CurseForge, shown like Modrinth.</span></div>
    <CurseForgeSettings />
  </section>

  <section>
    <div class="set-head"><h2>Gitea</h2><span class="hint">Your own mod source, shown like Modrinth.</span></div>
    <GiteaSettings />
  </section>

  <section>
    <div class="set-head"><h2>Microsoft sign-in</h2></div>
    <div class="set-row">
      <span class="name">
        Azure client ID
        <span class="sub">Optional. Natsupak signs in with its built-in app unless you use your own (docs/AZURE.md).</span>
      </span>
      <input bind:value={form.clientId} placeholder="00000000-0000-0000-0000-000000000000" spellcheck="false" class="num" />
    </div>
  </section>

  <section>
    <div class="set-head"><h2>Development</h2><span class="hint">For testing before Microsoft sign-in is approved.</span></div>
    <div class="set-row end">
      <span class="name">Launch with an offline account</span>
      <input type="checkbox" class="switch" bind:checked={form.devEnabled} aria-label="Launch with an offline account" />
    </div>
    {#if form.devEnabled}
      <div class="set-row">
        <span class="name">
          Offline player name
          <span class="sub">Offline accounts cannot join online servers.</span>
        </span>
        <input bind:value={form.devName} maxlength="16" spellcheck="false" />
      </div>
    {/if}
  </section>

  <section class="about-sect">
    <div class="set-head"><h2>About</h2><span class="hint">Natsupak {version}</span></div>
    <div class="set-row path-row">
      <span class="sub selectable">Settings file: {app.config?.config_path}</span>
      {#if app.config?.config_path}<CopyButton text={app.config.config_path} label="Copy path" size={13} />{/if}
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

  .page > * {
    max-width: 900px;
  }

  section {
    display: grid;
    gap: 0;
    padding-top: var(--s4);
    border-top: 1px solid var(--border);
  }

  .actions {
    display: flex;
    gap: var(--s1);
  }

  .path-row {
    grid-template-columns: minmax(0, 1fr) auto;
    column-gap: var(--s2);
  }

  .path {
    padding: var(--s2) var(--s3);
    border-radius: var(--radius-sm);
    background: var(--surface-2);
    font-family: var(--mono);
    font-size: 12px;
    overflow-wrap: anywhere;
  }

  .range-row {
    display: flex;
    align-items: center;
    gap: var(--s3);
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

  .help {
    color: var(--text-dim);
    font-size: 12px;
  }

  .opacity {
    margin-top: var(--s3);
  }

  .note {
    margin-top: var(--s3);
    max-width: 70ch;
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
