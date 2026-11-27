<script lang="ts">
  import { open } from "@tauri-apps/plugin-dialog";
  import IconPicker from "../components/IconPicker.svelte";
  import LoaderPicker from "../components/LoaderPicker.svelte";
  import { deleteInstance } from "../lib/actions";
  import { api, message } from "../lib/api";
  import { app } from "../lib/store.svelte";
  import type { Gpu, Instance, InstanceConfig, SystemInfo, VersionList } from "../lib/types";

  let { inst }: { inst: Instance } = $props();

  // Editable copy; text areas are parsed back on save.
  const initial = () => ({
    config: $state.snapshot(inst.config) as InstanceConfig,
    jvmArgs: inst.config.java.extra_args.join("\n"),
    env: Object.entries(inst.config.env)
      .map(([k, v]) => `${k}=${v}`)
      .join("\n"),
    customRes: inst.config.resolution !== null,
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

  const wrappers = [
    { cmd: "gamemoderun", label: "GameMode", help: "Feral GameMode CPU/GPU tuning", pkg: "gamemode" },
    { cmd: "mangohud", label: "MangoHud", help: "FPS and frame-time overlay", pkg: "mangohud" },
    { cmd: "prime-run", label: "prime-run", help: "Run on the discrete NVIDIA GPU", pkg: "nvidia-prime" },
  ];
  // Installed wrappers and GPUs; until known, nothing is marked missing.
  let system = $state<SystemInfo | null>(null);
  api.systemInfo().then((s) => (system = s)).catch(() => {});
  const installed = (cmd: string) => system?.wrappers[cmd] ?? true;
  let missingWrappers = $derived(wrappers.filter((w) => wrapperWords.includes(w.cmd) && !installed(w.cmd)));
  const gpuLabel = (g: Gpu) => `${g.name ?? g.vendor}${g.default ? " (default)" : ""}`;
  let gpuMissing = $derived(!!form.config.gpu && !!system && !system.gpus.some((g) => g.slot === form.config.gpu));
  let wrapperWords = $derived((form.config.wrapper ?? "").split(/\s+/).filter(Boolean));
  function toggleWrapper(cmd: string) {
    const words = wrapperWords.includes(cmd) ? wrapperWords.filter((w) => w !== cmd) : [...wrapperWords, cmd];
    form.config.wrapper = words.join(" ") || null;
  }

  async function pickJava() {
    const p = await open({ title: "Choose a java executable", defaultPath: form.config.java.path ?? undefined });
    if (typeof p === "string") form.config.java.path = p;
  }

  async function setIcon(icon: string | null) {
    try {
      app.put(await api.setInstanceIcon(inst.id, icon));
    } catch (e) {
      app.error(message(e));
    }
  }

  function parseEnv(text: string): Record<string, string> {
    const env: Record<string, string> = {};
    for (const [n, raw] of text.split("\n").entries()) {
      const line = raw.trim();
      if (!line || line.startsWith("#")) continue;
      const eq = line.indexOf("=");
      if (eq <= 0) throw new Error(`Environment line ${n + 1} needs the form NAME=value`);
      env[line.slice(0, eq).trim()] = line.slice(eq + 1);
    }
    return env;
  }

  async function save(e: SubmitEvent) {
    e.preventDefault();
    error = null;
    saving = true;
    try {
      const c = form.config;
      const config: InstanceConfig = {
        ...c,
        java: {
          ...c.java,
          path: c.java.path?.trim() || null,
          min_memory_mb: c.java.min_memory_mb || null,
          extra_args: form.jvmArgs
            .split("\n")
            .map((s) => s.trim())
            .filter(Boolean),
        },
        env: parseEnv(form.env),
        resolution: form.customRes ? (c.resolution ?? { width: 1280, height: 720 }) : null,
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

  $effect(() => {
    if (form.customRes && !form.config.resolution) form.config.resolution = { width: 1280, height: 720 };
  });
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
          <select id="version" bind:value={form.config.minecraft_version}>
            {#each versionOptions as v (v)}<option value={v}>{v}</option>{/each}
          </select>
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
        <select
          value={form.config.default_account ?? ""}
          onchange={(e) => (form.config.default_account = e.currentTarget.value || null)}
        >
          <option value="">Active account{app.activeAccount ? ` (${app.activeAccount.username})` : ""}</option>
          {#each app.accounts.accounts as a (a.uuid)}<option value={a.uuid}>{a.username}</option>{/each}
        </select>
      </label>
    </div>
  </section>

  <section>
    <div class="about">
      <h2>Java and memory</h2>
      <p class="help">The right Java version downloads automatically unless you pick one.</p>
    </div>
    <div class="fields">
      <div class="field">
        <label for="mem">Maximum memory</label>
        <div class="row">
          <input
            id="mem"
            type="range"
            min="1024"
            max="16384"
            step="512"
            bind:value={form.config.java.max_memory_mb}
            class="range"
          />
          <input
            type="number"
            min="512"
            step="256"
            bind:value={form.config.java.max_memory_mb}
            class="mb num"
            aria-label="Maximum memory in MB"
          />
          <span class="dim">MB</span>
        </div>
      </div>
      <label class="field">
        <span>Minimum memory</span>
        <div class="row">
          <input
            type="number"
            min="0"
            step="256"
            value={form.config.java.min_memory_mb ?? ""}
            oninput={(e) => (form.config.java.min_memory_mb = e.currentTarget.valueAsNumber || null)}
            placeholder="Java default"
            class="mb num"
          />
          <span class="dim">MB</span>
        </div>
      </label>
      <div class="field">
        <label for="java">Java executable</label>
        <div class="row">
          <input
            id="java"
            value={form.config.java.path ?? ""}
            oninput={(e) => (form.config.java.path = e.currentTarget.value || null)}
            placeholder="Automatic"
            spellcheck="false"
            class="grow"
          />
          <button type="button" class="btn" onclick={pickJava}>Browse…</button>
        </div>
      </div>
      <label class="field">
        <span>Extra JVM arguments</span>
        <textarea rows="3" bind:value={form.jvmArgs} placeholder="One per line, e.g. -XX:+UseZGC" spellcheck="false"></textarea>
      </label>
    </div>
  </section>

  <section>
    <div class="about">
      <h2>Launch</h2>
      <p class="help">Wrapper commands run before Java, in the order listed.</p>
    </div>
    <div class="fields">
      <div class="field">
        <span class="label">Wrappers</span>
        <div class="row wrap">
          {#each wrappers as w (w.cmd)}
            {@const on = wrapperWords.includes(w.cmd)}
            <button
              type="button"
              class="btn toggle"
              class:on
              class:missing={!installed(w.cmd)}
              aria-pressed={on}
              disabled={!installed(w.cmd) && !on}
              title={installed(w.cmd) ? w.help : `${w.help}. Not installed (package: ${w.pkg}).`}
              onclick={() => toggleWrapper(w.cmd)}>{w.label}</button
            >
          {/each}
        </div>
        {#if missingWrappers.length > 0}
          <p class="warn">
            {missingWrappers.map((w) => w.label).join(" and ")}
            {missingWrappers.length === 1 ? "is" : "are"} not installed, so the game will not start. Install
            {missingWrappers.map((w) => w.pkg).join(", ")} or turn {missingWrappers.length === 1 ? "it" : "them"} off.
          </p>
        {:else if system && wrappers.some((w) => !installed(w.cmd))}
          <p class="help">Greyed-out wrappers are not installed on this system.</p>
        {/if}
        <input
          value={form.config.wrapper ?? ""}
          oninput={(e) => (form.config.wrapper = e.currentTarget.value || null)}
          placeholder="No wrapper"
          spellcheck="false"
          aria-label="Wrapper command"
        />
      </div>
      {#if system && (system.gpus.length > 1 || form.config.gpu)}
        <label class="field">
          <span>Graphics card</span>
          <select
            value={form.config.gpu ?? ""}
            onchange={(e) => (form.config.gpu = e.currentTarget.value || null)}
          >
            <option value="">Default{system.gpus[0] ? ` (${system.gpus[0].name ?? system.gpus[0].vendor})` : ""}</option>
            {#each system.gpus.filter((g) => !g.default) as g (g.slot)}
              <option value={g.slot}>{gpuLabel(g)}</option>
            {/each}
            {#if gpuMissing}<option value={form.config.gpu}>Not present ({form.config.gpu})</option>{/if}
          </select>
          {#if gpuMissing}
            <p class="warn">That graphics card is not connected; the default one is used until it is.</p>
          {:else}
            <p class="help">Render on another GPU, e.g. the discrete card in a hybrid laptop.</p>
          {/if}
        </label>
      {/if}
      <label class="field">
        <span>Environment variables</span>
        <textarea rows="3" bind:value={form.env} placeholder="NAME=value, one per line" spellcheck="false"></textarea>
      </label>
      <div class="field">
        <label class="check"><input type="checkbox" bind:checked={form.customRes} /> Custom window size</label>
        {#if form.customRes && form.config.resolution}
          <div class="row">
            <input type="number" min="320" bind:value={form.config.resolution.width} class="mb num" aria-label="Width" />
            <span class="dim">×</span>
            <input type="number" min="240" bind:value={form.config.resolution.height} class="mb num" aria-label="Height" />
          </div>
        {/if}
      </div>
    </div>
  </section>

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
    grid-template-columns: 220px 1fr;
    gap: var(--s5);
    padding-top: var(--s5);
    border-top: 1px solid var(--border);
  }

  section:first-child {
    border-top: 0;
    padding-top: 0;
  }

  .about {
    display: grid;
    align-content: start;
    gap: var(--s1);
  }

  .fields {
    display: grid;
    gap: var(--s4);
    max-width: 520px;
  }

  .field {
    display: grid;
    gap: var(--s1);
  }

  .field > span,
  .field > label:first-child,
  .label {
    color: var(--text-dim);
    font-weight: 500;
  }

  .row {
    display: flex;
    align-items: center;
    gap: var(--s2);
  }

  .row.wrap {
    flex-wrap: wrap;
  }


  .grow {
    flex: 1;
  }

  .range {
    flex: 1;
    accent-color: var(--accent);
    padding: 0;
    border: 0;
    background: transparent;
  }

  .mb {
    width: 90px;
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

  .toggle.on {
    background: var(--accent-soft);
    border-color: var(--accent);
    color: var(--text);
  }

  .toggle.missing {
    border-style: dashed;
  }

  .toggle.on.missing {
    background: var(--danger-soft);
    border-color: var(--danger);
  }

  .warn {
    color: var(--danger);
    font-size: 12px;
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

  @media (max-width: 900px) {
    section {
      grid-template-columns: 1fr;
      gap: var(--s3);
    }
  }
</style>
