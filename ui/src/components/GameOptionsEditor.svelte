<script lang="ts">
  // Default in-game options for new instances (the options.txt template).
  import { ask } from "@tauri-apps/plugin-dialog";
  import { api, message } from "../lib/api";
  import { OPTIONS, otherCount } from "../lib/gameoptions";
  import { app } from "../lib/store.svelte";
  import type { GameOptions } from "../lib/types";

  let {
    form = $bindable(),
    options,
    onreplace,
  }: {
    form: Record<string, string>;
    options: GameOptions | null;
    /** The template changed outside the form (import or reset). */
    onreplace: (o: GameOptions) => void;
  } = $props();

  let source = $state("");
  let busy = $state(false);
  let others = $derived(options ? otherCount(options.values) : 0);

  async function capture() {
    if (!source) return;
    busy = true;
    try {
      const o = await api.captureGameOptions(source);
      onreplace(o);
      const name = app.instance(source)?.config.name ?? source;
      app.info(`Default game options taken from ${name}`);
      source = "";
    } catch (e) {
      app.error(message(e));
    } finally {
      busy = false;
    }
  }

  async function reset() {
    const ok = await ask("New instances will start with Minecraft's own defaults. Existing instances are not changed.", {
      title: "Remove default game options?",
      kind: "warning",
      okLabel: "Remove",
      cancelLabel: "Keep them",
    });
    if (!ok) return;
    try {
      onreplace(await api.clearGameOptions());
    } catch (e) {
      app.error(message(e));
    }
  }
</script>

<section>
  <div class="about">
    <h2>Game options</h2>
    <p class="help">
      Minecraft's own settings, given to every <b>new</b> instance. Empty fields keep Minecraft's default. Instances you
      already have keep their options.
    </p>
  </div>
  <div class="fields">
    <div class="grid">
      {#each OPTIONS as d (d.key)}
        <label class="opt">
          <span>{d.label}</span>
          {#if d.kind === "bool"}
            <select bind:value={form[d.key]}>
              <option value="">Game default</option>
              <option value="true">On</option>
              <option value="false">Off</option>
            </select>
          {:else if d.kind === "select"}
            <select bind:value={form[d.key]}>
              <option value="">Game default</option>
              {#each d.choices ?? [] as [v, l] (v)}<option value={v}>{l}</option>{/each}
            </select>
          {:else if d.kind === "number"}
            <div class="row">
              <input
                type="number"
                min={d.min}
                max={d.max}
                value={form[d.key]}
                oninput={(e) => (form[d.key] = e.currentTarget.value)}
                placeholder="Default"
                class="num small"
              />
              {#if d.unit}<span class="dim unit">{d.unit}</span>{/if}
            </div>
          {:else}
            <input bind:value={form[d.key]} placeholder={d.placeholder} spellcheck="false" />
          {/if}
        </label>
      {/each}
    </div>

    <div class="field">
      <span class="label">Copy from an instance</span>
      <div class="row">
        <select bind:value={source} class="grow">
          <option value="">Choose an instance…</option>
          {#each app.instances as i (i.id)}<option value={i.id}>{i.config.name}</option>{/each}
        </select>
        <button type="button" class="btn" disabled={!source || busy} onclick={capture}>Use its options</button>
      </div>
      <p class="help">Takes all of its options, keybinds included, as the new defaults.</p>
    </div>

    {#if options?.exists}
      <div class="row status">
        <p class="help">
          {others > 0 ? `Also kept: ${others} other option${others === 1 ? "" : "s"} (keybinds, video, …).` : ""}
        </p>
        <span class="grow"></span>
        <button type="button" class="btn ghost danger-text" onclick={reset}>Remove defaults…</button>
      </div>
    {/if}
  </div>
</section>

<style>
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

  .about b {
    color: var(--text);
    font-weight: 600;
  }

  .fields {
    display: grid;
    gap: var(--s4);
    align-content: start;
  }

  .grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: var(--s3) var(--s4);
  }

  .opt,
  .field {
    display: grid;
    gap: var(--s1);
  }

  .opt > span,
  .label {
    color: var(--text-dim);
    font-weight: 500;
  }

  .row {
    display: flex;
    align-items: center;
    gap: var(--s2);
  }

  .grow {
    flex: 1;
  }

  .small {
    width: 90px;
  }

  .unit {
    font-size: 12px;
  }

  .help {
    color: var(--text-dim);
    font-size: 12px;
    max-width: 60ch;
  }

  .danger-text {
    color: var(--danger);
  }

  @media (max-width: 900px) {
    section {
      grid-template-columns: 1fr;
      gap: var(--s3);
    }

    .grid {
      grid-template-columns: 1fr;
    }
  }
</style>
