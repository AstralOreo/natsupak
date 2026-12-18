<script lang="ts">
  import Select from "./Select.svelte";
  // Default in-game options for new instances (the options.txt template):
  // one list of sliders, switches and key bindings, like the game's own menus.
  import { TriangleAlert } from "@lucide/svelte";
  import { api, message } from "../lib/api";
  import { GROUPS, OPTIONS, defaults, otherCount, withDefaults } from "../lib/gameoptions";
  import { app } from "../lib/store.svelte";
  import type { GameOptions } from "../lib/types";
  import KeyBinding from "./KeyBinding.svelte";
  import Slider from "./Slider.svelte";

  let {
    form = $bindable(),
    custom = $bindable(),
    options,
    onreplace,
  }: {
    form: Record<string, string>;
    /** Whether new instances get these options at all. */
    custom: boolean;
    options: GameOptions | null;
    /** The template changed outside the form (copied from an instance). */
    onreplace: (o: GameOptions) => void;
  } = $props();

  let source = $state("");
  let busy = $state(false);
  let others = $derived(options ? otherCount(options.values) : 0);

  function setCustom(on: boolean) {
    custom = on;
    if (on) form = withDefaults(form);
  }

  async function capture() {
    if (!source) return;
    busy = true;
    try {
      onreplace(await api.captureGameOptions(source));
      app.info(`Default game options taken from ${app.instance(source)?.config.name ?? source}`);
      source = "";
    } catch (e) {
      app.error(message(e));
    } finally {
      busy = false;
    }
  }
</script>

<section>
  <div class="set-head">
    <h2>Minecraft in-game defaults</h2>
    <span class="hint">Given to every new instance. Existing instances keep their own options.</span>
  </div>

  <div class="set-row end">
    <span class="name">Customize the game's settings</span>
    <input
      type="checkbox"
      class="switch"
      checked={custom}
      aria-label="Customize the game's settings"
      onchange={(e) => setCustom(e.currentTarget.checked)}
    />
  </div>

  {#if custom}
    {#each GROUPS as g (g)}
      <h3 class="set-group">{g}</h3>
      {#each OPTIONS.filter((d) => d.group === g) as d (d.key)}
        {@const high = d.warnAbove !== undefined && Number(form[d.key]) > d.warnAbove}
        <div class="set-row" class:end={d.kind !== "slider"}>
          <span class="name">
            {d.label}
            {#if high}<span class="warn" title={d.warn}><TriangleAlert size={14} /></span>{/if}
          </span>
          {#if d.kind === "bool"}
            <input
              type="checkbox"
              class="switch"
              aria-label={d.label}
              checked={(form[d.key] || d.def) === "true"}
              onchange={(e) => (form[d.key] = String(e.currentTarget.checked))}
            />
          {:else if d.kind === "slider"}
            <Slider
              label={d.label}
              min={d.min ?? 0}
              max={d.max ?? 100}
              format={d.format}
              bind:value={() => Number(form[d.key] || d.def), (v) => (form[d.key] = String(v))}
            />
          {:else}
            <KeyBinding label={d.label} def={d.def} bind:value={() => form[d.key] || d.def, (v) => (form[d.key] = v)} />
          {/if}
        </div>
      {/each}
    {/each}

    <h3 class="set-group">Copy from an instance</h3>
    <div class="set-row">
      <span class="name sub-wrap">
        Take every option, keybinds included
        {#if others > 0}<span class="sub">{others} other option{others === 1 ? "" : "s"} are kept as they are.</span>{/if}
      </span>
      <div class="copy">
        <Select
          class="grow"
          bind:value={source}
          label="Instance"
          placeholder="Choose an instance…"
          options={app.instances.map((i) => ({ value: i.id, label: i.config.name }))}
        />
        <button type="button" class="btn" disabled={!source || busy} onclick={capture}>Use</button>
      </div>
    </div>

    <div class="foot">
      <button type="button" class="btn" onclick={() => (form = defaults())}>Reset to default</button>
    </div>
  {/if}
</section>

<style>
  section {
    padding-top: var(--s4);
    border-top: 1px solid var(--border);
  }

  .warn {
    display: inline-flex;
    color: var(--danger);
  }

  .sub-wrap {
    flex-direction: column;
    align-items: flex-start;
    gap: 0;
  }

  .copy {
    display: flex;
    gap: var(--s2);
  }

  .copy :global(.grow) {
    flex: 1;
  }

  .foot {
    display: flex;
    justify-content: flex-end;
    margin-top: var(--s4);
  }
</style>
