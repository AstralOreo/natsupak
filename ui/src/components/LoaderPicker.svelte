<script lang="ts" module>
  import type { LoaderVersion } from "../lib/types";

  // Loader builds change rarely; keep them for the session.
  const cache = new Map<string, Promise<LoaderVersion[]>>();
</script>

<script lang="ts">
  import Select from "./Select.svelte";
  import { api, message } from "../lib/api";
  import { loaderNames } from "../lib/format";
  import type { Loader, LoaderKind } from "../lib/types";

  let {
    minecraft,
    loader = $bindable(null),
    valid = $bindable(true),
  }: { minecraft: string; loader?: Loader | null; valid?: boolean } = $props();

  const kinds: (LoaderKind | null)[] = [null, "fabric", "quilt", "forge", "neoforge"];

  let kind = $state<LoaderKind | null>(loader?.kind ?? null);
  /** The value this picker last gave `loader`; anything else came from outside (e.g. Revert). */
  let ours: Loader | null = loader;
  $effect(() => {
    const l = loader;
    if (l !== ours) {
      ours = l;
      kind = l?.kind ?? null;
    }
  });
  let builds = $state<LoaderVersion[] | null>(null);
  let error = $state<string | null>(null);
  let showUnstable = $state(false);

  // Fetch builds whenever the loader or Minecraft version changes, and keep
  // the chosen build if it is still offered, else take the recommended one.
  $effect(() => {
    const k = kind;
    const mc = minecraft;
    builds = null;
    error = null;
    if (!k || !mc) {
      loader = ours = null;
      valid = true;
      return;
    }
    valid = false; // until a build is chosen
    const key = `${k}:${mc}`;
    if (!cache.has(key)) cache.set(key, api.listLoaderVersions(k, mc));
    let stale = false;
    cache
      .get(key)!
      .then((list) => {
        if (stale) return;
        builds = list;
        const keep = loader?.kind === k && list.some((b) => b.version === loader!.version);
        const pick = keep ? loader!.version : (list.find((b) => b.recommended) ?? list[0])?.version;
        loader = ours = pick ? { kind: k, version: pick } : null;
        valid = !!pick;
      })
      .catch((e) => {
        cache.delete(key);
        if (stale) return;
        error = message(e);
        valid = false;
      });
    return () => {
      stale = true;
    };
  });

  let shown = $derived(
    (builds ?? []).filter((b) => showUnstable || b.stable || b.recommended || b.version === loader?.version),
  );
  let hiddenCount = $derived((builds?.length ?? 0) - shown.length);
</script>

<div class="picker">
  <div class="kinds" role="radiogroup" aria-label="Mod loader">
    {#each kinds as k (k ?? "vanilla")}
      <button
        type="button"
        role="radio"
        aria-checked={kind === k}
        class:on={kind === k}
        onclick={() => (kind = k)}>{k ? loaderNames[k] : "Vanilla"}</button
      >
    {/each}
  </div>

  {#if kind}
    {#if error}
      <p class="err">Could not load {loaderNames[kind]} versions: {error}</p>
    {:else if !builds}
      <Select disabled value="" placeholder="Loading {loaderNames[kind]} versions…" options={[]} />
    {:else if builds.length === 0}
      <p class="err">{loaderNames[kind]} is not available for Minecraft {minecraft}.</p>
    {:else}
      <div class="row">
        <Select
          label="{loaderNames[kind]} version"
          value={loader?.version ?? ""}
          onchange={(v) => (loader = ours = { kind: kind!, version: v })}
          options={shown.map((b) => ({
            value: b.version,
            label: `${b.display}${b.recommended ? " (recommended)" : ""}${b.stable ? "" : " — unstable"}`,
          }))}
        />
        {#if hiddenCount > 0 || showUnstable}
          <label class="check">
            <input type="checkbox" bind:checked={showUnstable} /> Show unstable
          </label>
        {/if}
      </div>
    {/if}
  {/if}
</div>

<style>
  .picker {
    display: grid;
    gap: var(--s2);
  }

  .kinds {
    display: flex;
    flex-wrap: wrap;
    gap: 2px;
    padding: 2px;
    border-radius: var(--radius);
    background: var(--surface-2);
    width: fit-content;
    max-width: 100%;
  }

  .kinds button {
    height: 28px;
    padding: 0 var(--s3);
    border: 0;
    border-radius: var(--radius-sm);
    background: transparent;
    color: var(--text-dim);
    font: inherit;
    font-weight: 600;
    cursor: pointer;
  }

  .kinds button:hover {
    color: var(--text);
  }

  .kinds button.on {
    background: var(--accent);
    color: var(--accent-ink);
  }

  .row {
    display: flex;
    align-items: center;
    gap: var(--s3);
  }

  .row :global(.select) {
    flex: 1;
  }

  .check {
    display: flex;
    align-items: center;
    gap: var(--s2);
    white-space: nowrap;
    color: var(--text-dim);
  }

  .err {
    color: var(--danger);
  }
</style>
