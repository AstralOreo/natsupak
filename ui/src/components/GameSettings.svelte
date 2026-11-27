<script lang="ts">
  import Select from "./Select.svelte";
  // Launch settings editor: Java and memory, Launch (wrappers, GPU,
  // environment) and Window. On Settings → Minecraft it edits the global
  // defaults. On an instance it gets `overrides` and `globals`: each group
  // either follows the global values (shown as a summary) or is overridden
  // and edited here, starting from the global values.
  import { open } from "@tauri-apps/plugin-dialog";
  import { api } from "../lib/api";
  import { copyGroup, type GameForm, type Group } from "../lib/gamesettings";
  import type { Gpu, Overrides, SystemInfo } from "../lib/types";

  let {
    form = $bindable(),
    overrides = $bindable(),
    globals = null,
  }: { form: GameForm; overrides?: Overrides; globals?: GameForm | null } = $props();

  const own = (g: Group) => !overrides || overrides[g];

  function setOverride(g: Group, on: boolean) {
    if (!overrides) return;
    if (on && globals) copyGroup(globals, form, g);
    overrides[g] = on;
  }

  // Installed wrappers and GPUs; until known, nothing is marked missing.
  let system = $state<SystemInfo | null>(null);
  api.systemInfo().then((s) => (system = s)).catch(() => {});

  const wrappers = [
    { cmd: "gamemoderun", label: "GameMode", help: "Feral GameMode CPU/GPU tuning", pkg: "gamemode" },
    { cmd: "mangohud", label: "MangoHud", help: "FPS and frame-time overlay", pkg: "mangohud" },
    { cmd: "prime-run", label: "prime-run", help: "Run on the discrete NVIDIA GPU", pkg: "nvidia-prime" },
  ];
  const installed = (cmd: string) => system?.wrappers[cmd] ?? true;
  const words = (w: string | null) => (w ?? "").split(/\s+/).filter(Boolean);
  let wrapperWords = $derived(words(form.wrapper));
  let missingWrappers = $derived(wrappers.filter((w) => wrapperWords.includes(w.cmd) && !installed(w.cmd)));
  function toggleWrapper(cmd: string) {
    const next = wrapperWords.includes(cmd) ? wrapperWords.filter((w) => w !== cmd) : [...wrapperWords, cmd];
    form.wrapper = next.join(" ") || null;
  }

  const gpuName = (g: Gpu) => g.name ?? g.vendor;
  const gpuLabel = (slot: string | null) => {
    if (!slot) return "Default GPU";
    const g = system?.gpus.find((x) => x.slot === slot);
    return g ? gpuName(g) : `GPU ${slot} (not present)`;
  };
  let gpuMissing = $derived(!!form.gpu && !!system && !system.gpus.some((g) => g.slot === form.gpu));
  let showGpu = $derived(!!system && (system.gpus.length > 1 || !!form.gpu));

  async function pickJava() {
    const p = await open({ title: "Choose a java executable", defaultPath: form.java.path ?? undefined });
    if (typeof p === "string") form.java.path = p;
  }

  // Summaries of the global values for groups an instance does not override.
  const lines = (t: string) => t.split("\n").filter((l) => l.trim()).length;
  const plural = (n: number, one: string) => `${n} ${one}${n === 1 ? "" : "s"}`;
  function summary(g: Group): string {
    const v = globals;
    if (!v) return "Loading…";
    if (g === "memory") {
      return `Max ${v.java.max_memory_mb} MB${v.java.min_memory_mb ? `, min ${v.java.min_memory_mb} MB` : ""}`;
    }
    if (g === "java") {
      const args = lines(v.jvmArgs);
      return `${v.java.path ? v.java.path : "Automatic Java"} · ${args ? plural(args, "JVM argument") : "no extra JVM arguments"}`;
    }
    if (g === "launch") {
      const w = words(v.wrapper);
      const env = lines(v.env);
      return [
        w.length ? `Wrapper: ${w.join(" ")}` : "No wrapper",
        gpuLabel(v.gpu),
        env ? plural(env, "environment variable") : null,
      ]
        .filter(Boolean)
        .join(" · ");
    }
    return v.customRes ? `${v.resolution.width} × ${v.resolution.height}` : "Minecraft's default size";
  }
</script>

{#snippet head(g: Group, title: string)}
  {#if overrides}
    <label class="override">
      <input type="checkbox" class="switch" checked={overrides[g]} onchange={(e) => setOverride(g, e.currentTarget.checked)} />
      <span>{title}: <b>{overrides[g] ? "set for this instance" : "global"}</b></span>
    </label>
    {#if !overrides[g]}<p class="inherited">{summary(g)}</p>{/if}
  {/if}
{/snippet}

<section>
  <div class="about">
    <h2>Java and memory</h2>
    <p class="help">The right Java version downloads automatically unless you pick one.</p>
  </div>
  <div class="fields">
    <div class="group">
      {@render head("memory", "Memory")}
      {#if own("memory")}
        <div class="field">
          <label for="mem">Maximum memory</label>
          <div class="row">
            <input id="mem" type="range" min="1024" max="16384" step="512" bind:value={form.java.max_memory_mb} class="range" />
            <input
              type="number"
              min="512"
              step="256"
              bind:value={form.java.max_memory_mb}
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
              value={form.java.min_memory_mb ?? ""}
              oninput={(e) => (form.java.min_memory_mb = e.currentTarget.valueAsNumber || null)}
              placeholder="Java default"
              class="mb num"
            />
            <span class="dim">MB</span>
          </div>
        </label>
      {/if}
    </div>

    <div class="group">
      {@render head("java", "Java")}
      {#if own("java")}
        <div class="field">
          <label for="java">Java executable</label>
          <div class="row">
            <input
              id="java"
              value={form.java.path ?? ""}
              oninput={(e) => (form.java.path = e.currentTarget.value || null)}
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
      {/if}
    </div>
  </div>
</section>

<section>
  <div class="about">
    <h2>Launch</h2>
    <p class="help">Wrapper commands run before Java, in the order listed.</p>
  </div>
  <div class="fields">
    <div class="group">
      {@render head("launch", "Launch options")}
      {#if own("launch")}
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
            value={form.wrapper ?? ""}
            oninput={(e) => (form.wrapper = e.currentTarget.value || null)}
            placeholder="No wrapper"
            spellcheck="false"
            aria-label="Wrapper command"
          />
        </div>
        {#if showGpu && system}
          <label class="field">
            <span>Graphics card</span>
            <Select
              value={form.gpu ?? ""}
              onchange={(v) => (form.gpu = v || null)}
              label="Graphics card"
              options={[
                { value: "", label: `Default${system.gpus[0] ? ` (${gpuName(system.gpus[0])})` : ""}` },
                ...system.gpus.filter((g) => !g.default).map((g) => ({ value: g.slot, label: gpuName(g) })),
                ...(gpuMissing && form.gpu ? [{ value: form.gpu, label: `Not present (${form.gpu})` }] : []),
              ]}
            />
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
      {/if}
    </div>
  </div>
</section>

<section>
  <div class="about">
    <h2>Window</h2>
  </div>
  <div class="fields">
    <div class="group">
      {@render head("window", "Window size")}
      {#if own("window")}
        <div class="field">
          <label class="check"><input type="checkbox" bind:checked={form.customRes} /> Custom window size</label>
          {#if form.customRes}
            <div class="row">
              <input type="number" min="320" bind:value={form.resolution.width} class="mb num" aria-label="Width" />
              <span class="dim">×</span>
              <input type="number" min="240" bind:value={form.resolution.height} class="mb num" aria-label="Height" />
            </div>
          {/if}
        </div>
      {/if}
    </div>
  </div>
</section>

<style>
  section {
    display: grid;
    padding-top: var(--s4);
    border-top: 1px solid var(--border);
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

  .about .help {
    color: var(--text-faint);
  }

  .fields,
  .group {
    display: grid;
    gap: var(--s1);
  }

  .override {
    display: flex;
    align-items: center;
    gap: var(--s2);
    color: var(--text-dim);
  }

  .override b {
    color: var(--text);
    font-weight: 500;
  }

  .inherited {
    margin-top: calc(var(--s2) * -1);
    padding-left: 42px;
    color: var(--text-faint);
    font-size: 12px;
  }

  /* A label on the left, its control on the right; anything after that
     (help, warnings, extra inputs) takes a full row below. */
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

</style>
