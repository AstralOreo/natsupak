<script lang="ts">
  import { Plus } from "@lucide/svelte";
  import InstanceCard from "../components/InstanceCard.svelte";
  import InstanceIcon from "../components/InstanceIcon.svelte";
  import NewInstanceDialog from "../components/NewInstanceDialog.svelte";
  import PlayButton from "../components/PlayButton.svelte";
  import { ago, hue, loaderLabel, playtime } from "../lib/format";
  import { app } from "../lib/store.svelte";

  let creating = $state(false);

  let recent = $derived(
    app.instances
      .filter((i) => i.config.last_played)
      .sort((a, b) => (b.config.last_played ?? 0) - (a.config.last_played ?? 0)),
  );
  let last = $derived(recent[0] ?? null);
  let others = $derived(recent.slice(1, 9));
  let running = $derived(app.instances.filter((i) => i.state !== "idle"));
</script>

<div class="page">
  {#if app.instances.length === 0}
    <div class="empty">
      <h1>Nothing to play yet</h1>
      <p>Create an instance to pick a Minecraft version. Everything it needs downloads the first time you press Play.</p>
      <button class="btn primary" onclick={() => (creating = true)}><Plus size={15} /> Create Instance</button>
    </div>
  {:else}
    {#if last}
      <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
      <section
        class="hero"
        aria-label="Last played"
        style:--h={hue(last.id)}
        oncontextmenu={(e) => (e.preventDefault(), app.openInstanceMenu(e, last))}
      >
        <InstanceIcon inst={last} size={88} />
        <div class="hero-text">
          <p class="dim">Last played {ago(last.config.last_played).toLowerCase()}</p>
          <h1 title={last.config.name}>{last.config.name}</h1>
          <p class="dim">
            Minecraft {last.config.minecraft_version}{last.config.loader ? ` with ${loaderLabel(last.config)}` : ""}, {playtime(last.config.playtime_secs).toLowerCase()}
          </p>
        </div>
        <div class="hero-actions">
          <PlayButton inst={last} />
          <button class="btn ghost" onclick={() => app.openInstance(last.id)}>Open</button>
        </div>
      </section>
    {/if}

    {#if running.length > 0 && !(running.length === 1 && running[0].id === last?.id)}
      <section>
        <h2>Running now</h2>
        <div class="grid">
          {#each running as inst (inst.id)}<InstanceCard {inst} oncontext={(e, i) => app.openInstanceMenu(e, i)} />{/each}
        </div>
      </section>
    {/if}

    <section>
      <div class="head">
        <h2>{others.length ? "Also played recently" : "Your instances"}</h2>
        <button class="btn ghost" onclick={() => app.go({ view: "instances" })}>
          All instances ({app.instances.length})
        </button>
      </div>
      <div class="grid">
        {#each others.length ? others : app.instances.slice(0, 8) as inst (inst.id)}
          <InstanceCard {inst} oncontext={(e, i) => app.openInstanceMenu(e, i)} />
        {/each}
      </div>
    </section>
  {/if}
</div>

<NewInstanceDialog bind:open={creating} />

<style>
  .page {
    display: grid;
    align-content: start;
    gap: 28px;
    padding: var(--page-top) var(--page-x);
    overflow: auto;
    height: 100%;
  }

  .hero {
    display: grid;
    grid-template-columns: auto 1fr auto;
    align-items: center;
    gap: var(--s5);
    padding: 24px;
    background: linear-gradient(120deg, color-mix(in srgb, hsl(var(--h) 45% 45%) 32%, var(--surface)), var(--surface) 75%);
  }

  .hero-text {
    display: grid;
    gap: var(--s1);
    min-width: 0;
  }

  .hero-text h1 {
    font-size: 28px;
    font-weight: 700;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .hero-actions {
    display: flex;
    gap: var(--s2);
  }

  section {
    display: grid;
    gap: 16px;
  }

  section h2 {
    font-size: 20px;
    line-height: 26px;
  }

  .head {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }

  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(168px, 1fr));
    gap: 32px 20px;
  }

  @media (max-width: 760px) {
    .hero {
      grid-template-columns: auto 1fr;
    }

    .hero-actions {
      grid-column: 1 / -1;
    }
  }
</style>
