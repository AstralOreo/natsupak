<script lang="ts">
  import CopyButton from "../components/CopyButton.svelte";
  import { X } from "@lucide/svelte";
  import { api, message } from "../lib/api";
  import { bytes, count, duration, stageLabel } from "../lib/format";
  import { app, type Task } from "../lib/store.svelte";

  let active = $derived(app.tasks.filter((t) => !t.finished));
  let done = $derived(app.tasks.filter((t) => t.finished));

  function pct(t: Task) {
    if (t.total_bytes > 0) return (t.done_bytes / t.total_bytes) * 100;
    if (t.total_files > 0) return (t.done_files / t.total_files) * 100;
    return 0;
  }

  async function cancel(t: Task) {
    try {
      await api.cancelTask(t.id);
    } catch (e) {
      app.error(message(e));
    }
  }
</script>

<div class="page">
  <header>
    <h1>Downloads</h1>
    {#if done.length}
      <button class="btn ghost" onclick={() => (app.tasks = app.tasks.filter((t) => !t.finished))}>Clear finished</button>
    {/if}
  </header>

  {#if app.tasks.length === 0}
    <div class="empty">
      <p>Nothing is downloading. Game files, assets and Java download here the first time you play a version.</p>
    </div>
  {/if}

  {#if active.length}
    <section>
      {#each active as t (t.id)}
        {@const p = pct(t)}
        <article class="task">
          <div class="row">
            <h3>{t.title}</h3>
            <span class="num pct">{Math.round(p)}%</span>
            <button class="btn ghost icon" aria-label="Cancel {t.title}" title="Cancel" onclick={() => cancel(t)}>
              <X size={15} />
            </button>
          </div>
          <div class="bar"><span style:width="{p}%"></span></div>
          <div class="stats num">
            <span>{stageLabel[t.stage] ?? t.stage}</span>
            <span class="dim">{count(t.done_files)} of {count(t.total_files)} files</span>
            {#if t.total_bytes > 0}
              <span class="dim">{bytes(t.done_bytes)} of {bytes(t.total_bytes)}</span>
            {/if}
            {#if t.speed > 0}
              <span class="dim">{bytes(t.speed)}/s</span>
              <span class="dim">{duration((t.total_bytes - t.done_bytes) / t.speed)} left</span>
            {/if}
          </div>
        </article>
      {/each}
    </section>
  {/if}

  {#if done.length}
    <section>
      <h2>Finished</h2>
      <ul class="done">
        {#each done as t (t.id)}
          <li>
            <span class="name">{t.title}</span>
            {#if t.cancelled}
              <span class="faint">Cancelled</span>
            {:else if t.error}
              <span class="err" title={t.error}>Failed: {t.error}</span>
              <CopyButton text={t.error} label="Copy error" size={13} />
            {:else}
              <span class="dim num">{t.total_bytes ? bytes(t.total_bytes) : "Up to date"}</span>
            {/if}
          </li>
        {/each}
      </ul>
    </section>
  {/if}
</div>

<style>
  .page {
    display: grid;
    align-content: start;
    gap: var(--s5);
    height: 100%;
    overflow: auto;
    padding: var(--s5) var(--s6) var(--s6);
  }

  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }

  section {
    display: grid;
    gap: var(--s2);
    max-width: 900px;
  }

  .task {
    display: grid;
    gap: var(--s2);
    padding: var(--s3) var(--s4);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--surface);
  }

  .row {
    display: flex;
    align-items: center;
    gap: var(--s3);
  }

  .row h3 {
    flex: 1;
  }

  .pct {
    font-weight: 600;
  }

  .bar {
    height: 6px;
    border-radius: 3px;
  }

  .stats {
    display: flex;
    flex-wrap: wrap;
    gap: var(--s4);
    font-size: 12px;
  }

  .done {
    margin: 0;
    padding: 0;
    list-style: none;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--surface);
  }

  .done li {
    display: flex;
    justify-content: space-between;
    gap: var(--s4);
    padding: var(--s2) var(--s3);
    border-top: 1px solid var(--border);
  }

  .done li:first-child {
    border-top: 0;
  }

  .err {
    color: var(--danger);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    max-width: 60%;
  }
</style>
