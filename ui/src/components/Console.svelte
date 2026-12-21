<script lang="ts">
  import { ArrowDownToLine, Copy, Eraser, FolderOpen } from "@lucide/svelte";
  import { api } from "../lib/api";
  import { clock } from "../lib/format";
  import { app } from "../lib/store.svelte";
  import type { Instance, LogLevel } from "../lib/types";

  let { inst }: { inst: Instance } = $props();

  type Filter = "all" | "warnings" | "errors";
  let filter = $state<Filter>("all");
  let query = $state("");
  let follow = $state(true);
  let scroller: HTMLDivElement | undefined = $state();

  const rank: Record<LogLevel, number> = { trace: 0, debug: 1, unknown: 2, info: 2, warn: 3, error: 4, fatal: 5 };

  let entries = $derived(app.logs[inst.id] ?? []);
  let shown = $derived.by(() => {
    const min = filter === "errors" ? 4 : filter === "warnings" ? 3 : 0;
    const q = query.trim().toLowerCase();
    return entries.filter((e) => rank[e.level] >= min && (!q || e.text.toLowerCase().includes(q)));
  });
  let counts = $derived({
    warn: entries.filter((e) => e.level === "warn").length,
    error: entries.filter((e) => rank[e.level] >= 4).length,
  });

  // Follow the output while the view is at the bottom; scrolling up pauses.
  // Scrolls we make ourselves are ignored: their scroll event can arrive after
  // the next batch already grew the list, which used to stop following.
  const NEAR = 24;
  let autoTop = -1;
  const atBottom = (el: HTMLDivElement) => el.scrollHeight - el.scrollTop - el.clientHeight < NEAR;

  function stick() {
    if (!scroller) return;
    scroller.scrollTop = scroller.scrollHeight;
    autoTop = scroller.scrollTop;
  }

  // Before new lines render: if the reader sits at the bottom, follow.
  $effect.pre(() => {
    void shown.length;
    if (scroller && !follow && atBottom(scroller)) follow = true;
  });
  $effect(() => {
    void shown.length;
    if (follow) stick();
  });

  /** Lines received since following paused (shown on the button); counted by
   * sequence number, so it keeps counting once old lines are dropped. */
  const lastSeq = () => entries[entries.length - 1]?.seq ?? 0;
  let pausedAt = $state(0);
  let unseen = $derived(follow ? 0 : Math.max(0, lastSeq() - pausedAt));

  function onscroll() {
    if (!scroller) return;
    if (Math.abs(scroller.scrollTop - autoTop) < 2) return;
    autoTop = -1;
    const bottom = atBottom(scroller);
    if (follow && !bottom) pausedAt = lastSeq();
    follow = bottom;
  }

  function jump() {
    follow = true;
    stick();
  }

  async function copy() {
    const text = shown.map((e) => `${clock(e.timestamp)} [${e.level}] ${e.text}`).join("\n");
    try {
      await navigator.clipboard.writeText(text);
      app.info(`Copied ${shown.length} lines`);
    } catch (e) {
      app.error(`Could not copy: ${e}`);
    }
  }
</script>

<div class="console">
  <div class="toolbar">
    <div class="seg" role="radiogroup" aria-label="Show">
      <button role="radio" aria-checked={filter === "all"} class:on={filter === "all"} onclick={() => (filter = "all")}>
        All
      </button>
      <button
        role="radio"
        aria-checked={filter === "warnings"}
        class:on={filter === "warnings"}
        onclick={() => (filter = "warnings")}
      >
        Warnings <span class="num">{counts.warn + counts.error}</span>
      </button>
      <button
        role="radio"
        aria-checked={filter === "errors"}
        class:on={filter === "errors"}
        onclick={() => (filter = "errors")}
      >
        Errors <span class="num">{counts.error}</span>
      </button>
    </div>
    <input class="search" type="search" placeholder="Search log" bind:value={query} />
    <span class="grow"></span>
    <button class="btn ghost icon" title="Copy visible lines" aria-label="Copy visible lines" onclick={copy}>
      <Copy size={15} />
    </button>
    <button
      class="btn ghost icon"
      title="Clear"
      aria-label="Clear console"
      onclick={() => (app.logs = { ...app.logs, [inst.id]: [] })}
    >
      <Eraser size={15} />
    </button>
    <button
      class="btn ghost icon"
      title="Open logs folder"
      aria-label="Open logs folder"
      onclick={() => api.openPath(`${inst.game_dir}/logs`)}
    >
      <FolderOpen size={15} />
    </button>
  </div>

  <div class="scroll selectable" bind:this={scroller} {onscroll}>
    {#if entries.length === 0}
      <p class="none">
        {inst.state === "idle" ? "Press Play to start the game. Its output shows up here." : "Waiting for output…"}
      </p>
    {:else}
      {#each shown as e, i (e.seq ?? -i - 1)}
        <div class="line {e.level}" class:launcher={e.logger === "launcher"}>
          <span class="time num">{clock(e.timestamp)}</span>
          <span class="text">{e.text}</span>
        </div>
      {/each}
    {/if}
  </div>

  {#if !follow}
    <button class="jump" onclick={jump}>
      <ArrowDownToLine size={15} /> See recent logs
      {#if unseen > 0}<span class="new num">· {unseen > 999 ? "999+" : unseen} new</span>{/if}
    </button>
  {/if}
</div>

<style>
  .console {
    position: relative;
    display: grid;
    grid-template-rows: auto 1fr;
    min-height: 0;
    height: 100%;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--surface);
    overflow: hidden;
  }

  .toolbar {
    display: flex;
    align-items: center;
    gap: var(--s2);
    padding: var(--s2);
    border-bottom: 1px solid var(--border);
  }

  .seg {
    display: inline-flex;
    padding: 2px;
    border-radius: var(--radius-sm);
    background: var(--surface-2);
  }

  .seg button {
    height: 24px;
    padding: 0 var(--s2);
    border: 0;
    border-radius: 4px;
    background: transparent;
    color: var(--text-dim);
    font: inherit;
    font-size: 12px;
    cursor: pointer;
  }

  .seg button.on {
    background: var(--surface);
    color: var(--text);
  }

  .search {
    width: 200px;
    height: 28px;
  }

  .grow {
    flex: 1;
  }

  .scroll {
    overflow: auto;
    padding: var(--s2) 0;
    font-family: var(--mono);
    font-size: 12px;
    line-height: 1.55;
  }

  .line {
    display: grid;
    grid-template-columns: 72px 1fr;
    padding: 0 var(--s3);
    content-visibility: auto;
    contain-intrinsic-size: auto 19px;
  }

  .line:hover {
    background: var(--surface-2);
  }

  .time {
    color: var(--text-faint);
  }

  .text {
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }

  .debug,
  .trace {
    color: var(--text-faint);
  }

  .warn {
    color: var(--accent);
  }

  .error,
  .fatal {
    color: var(--danger);
    background: var(--danger-soft);
  }

  .launcher .text {
    color: var(--text-dim);
    font-style: italic;
  }

  .none {
    padding: var(--s4);
    font-family: var(--font);
    color: var(--text-dim);
  }

  /* Floating at the bottom centre while scrolled away from the newest lines. */
  .jump {
    position: absolute;
    left: 50%;
    bottom: var(--s4);
    transform: translateX(-50%);
    display: inline-flex;
    align-items: center;
    gap: var(--s2);
    height: 34px;
    padding: 0 var(--s4);
    border: 0;
    border-radius: 17px;
    background: var(--accent);
    color: var(--accent-ink);
    font: inherit;
    font-family: var(--font-brand);
    font-weight: 600;
    white-space: nowrap;
    box-shadow: 0 6px 20px rgb(0 0 0 / 0.35);
    cursor: pointer;
    animation: rise 0.15s ease-out;
  }

  .jump:hover {
    filter: brightness(1.06);
  }

  .new {
    font-weight: 500;
    opacity: 0.8;
  }

  @keyframes rise {
    from {
      opacity: 0;
      transform: translate(-50%, 6px);
    }
  }
</style>
