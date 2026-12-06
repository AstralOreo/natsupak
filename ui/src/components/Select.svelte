<script lang="ts" module>
  export interface SelectOption {
    value: string;
    label: string;
    /** Smaller text under the label. */
    hint?: string;
    disabled?: boolean;
  }
</script>

<script lang="ts">
  // A dropdown in the app's style (the webview's own <select> popup is a
  // plain system menu). Keyboard: arrows, Home/End, Enter, Escape, type to jump.
  import { Check, ChevronDown } from "@lucide/svelte";
  import { tick } from "svelte";
  import { scrimHandlers } from "../lib/dismiss";

  let {
    value = $bindable(""),
    options,
    onchange,
    disabled = false,
    placeholder = "Choose…",
    label,
    class: cls = "",
  }: {
    value?: string;
    options: SelectOption[];
    onchange?: (value: string) => void;
    disabled?: boolean;
    placeholder?: string;
    label?: string;
    class?: string;
  } = $props();

  let open = $state(false);
  let trigger = $state<HTMLButtonElement | null>(null);
  let list = $state<HTMLDivElement | null>(null);
  let active = $state(0);
  let pos = $state({ left: 0, top: 0, width: 0, maxHeight: 320, up: false });
  let typed = "";
  let typedAt = 0;

  let current = $derived(options.find((o) => o.value === value));

  async function show() {
    if (disabled || !trigger) return;
    const r = trigger.getBoundingClientRect();
    const below = window.innerHeight - r.bottom - 12;
    const above = r.top - 12;
    const up = below < 180 && above > below;
    pos = {
      left: Math.max(8, Math.min(r.left, window.innerWidth - Math.max(r.width, 200) - 8)),
      top: up ? r.top - 4 : r.bottom + 4,
      width: r.width,
      maxHeight: Math.min(320, up ? above : below),
      up,
    };
    active = Math.max(0, options.findIndex((o) => o.value === value));
    open = true;
    await tick();
    list?.querySelector<HTMLElement>(`[data-i="${active}"]`)?.scrollIntoView({ block: "nearest" });
  }

  function close(refocus = true) {
    open = false;
    if (refocus) trigger?.focus();
  }

  function pick(o: SelectOption) {
    if (o.disabled) return;
    if (o.value !== value) {
      value = o.value;
      onchange?.(o.value);
    }
    close();
  }

  function move(delta: number) {
    if (options.length === 0) return;
    let i = active;
    for (let n = 0; n < options.length; n++) {
      i = (i + delta + options.length) % options.length;
      if (!options[i].disabled) break;
    }
    active = i;
    list?.querySelector<HTMLElement>(`[data-i="${i}"]`)?.scrollIntoView({ block: "nearest" });
  }

  function onkeydown(e: KeyboardEvent) {
    if (!open) {
      if (["ArrowDown", "ArrowUp", "Enter", " "].includes(e.key)) {
        e.preventDefault();
        show();
      }
      return;
    }
    if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      close();
    } else if (e.key === "ArrowDown") {
      e.preventDefault();
      move(1);
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      move(-1);
    } else if (e.key === "Home" || e.key === "End") {
      e.preventDefault();
      active = e.key === "Home" ? 0 : options.length - 1;
      list?.querySelector<HTMLElement>(`[data-i="${active}"]`)?.scrollIntoView({ block: "nearest" });
    } else if (e.key === "Enter" || e.key === " ") {
      e.preventDefault();
      if (options[active]) pick(options[active]);
    } else if (e.key === "Tab") {
      close(false);
    } else if (e.key.length === 1 && !e.ctrlKey && !e.metaKey) {
      // Type to jump to the next option starting with those letters.
      const now = Date.now();
      typed = now - typedAt > 700 ? e.key.toLowerCase() : typed + e.key.toLowerCase();
      typedAt = now;
      const i = options.findIndex((o) => !o.disabled && o.label.toLowerCase().startsWith(typed));
      if (i >= 0) {
        active = i;
        list?.querySelector<HTMLElement>(`[data-i="${i}"]`)?.scrollIntoView({ block: "nearest" });
      }
    }
  }
</script>

<svelte:window onresize={() => open && close(false)} onblur={() => open && close(false)} />

<button
  bind:this={trigger}
  type="button"
  class="select {cls}"
  class:open
  {disabled}
  aria-haspopup="listbox"
  aria-expanded={open}
  aria-label={label}
  onclick={() => (open ? close() : show())}
  {onkeydown}
>
  <span class="text" class:placeholder={!current}>{current?.label ?? placeholder}</span>
  <ChevronDown size={14} />
</button>

{#if open}
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div class="scrim" {...scrimHandlers(() => close(false))}></div>
  <div
    bind:this={list}
    class="popup"
    class:up={pos.up}
    role="listbox"
    style:left="{pos.left}px"
    style:top={pos.up ? undefined : `${pos.top}px`}
    style:bottom={pos.up ? `${window.innerHeight - pos.top}px` : undefined}
    style:min-width="{pos.width}px"
    style:max-height="{pos.maxHeight}px"
  >
    {#each options as o, i (o.value)}
      <button
        type="button"
        role="option"
        data-i={i}
        class:active={i === active}
        class:selected={o.value === value}
        aria-selected={o.value === value}
        disabled={o.disabled}
        onmouseenter={() => (active = i)}
        onpointerup={(e) => e.button === 0 && pick(o)}
        onclick={() => open && pick(o)}
      >
        <span class="check">{#if o.value === value}<Check size={14} />{/if}</span>
        <span class="label">
          {o.label}
          {#if o.hint}<span class="hint">{o.hint}</span>{/if}
        </span>
      </button>
    {/each}
  </div>
{/if}

<style>
  .select {
    display: inline-flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--s2);
    min-width: 0;
    height: 30px;
    padding: 0 var(--s2) 0 var(--s3);
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    background: var(--surface-2);
    color: var(--text);
    font: inherit;
    text-align: left;
    cursor: pointer;
  }

  .select:hover:not(:disabled) {
    background: var(--surface-3);
  }

  .select.open,
  .select:focus-visible {
    border-color: var(--accent);
    outline: none;
    box-shadow: inset 0 0 0 1px var(--accent);
  }

  .select:disabled {
    opacity: 0.5;
    cursor: default;
  }

  .text {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .placeholder {
    color: var(--text-faint);
  }

  .select :global(svg) {
    flex: none;
    color: var(--text-dim);
    transition: transform 0.12s;
  }

  .select.open :global(svg) {
    transform: rotate(180deg);
  }

  .scrim {
    position: fixed;
    inset: 0;
    z-index: 60;
  }

  .popup {
    position: fixed;
    z-index: 61;
    display: grid;
    align-content: start;
    max-width: calc(100vw - 16px);
    padding: var(--s1);
    overflow-y: auto;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--surface);
    box-shadow: var(--shadow);
  }

  .popup button {
    display: flex;
    align-items: center;
    gap: var(--s2);
    min-height: 32px;
    padding: 0 var(--s3) 0 var(--s2);
    border: 0;
    border-radius: var(--radius-sm);
    background: transparent;
    color: var(--text);
    font: inherit;
    text-align: left;
    cursor: pointer;
  }

  .popup button + button {
    border-top: var(--sep) solid var(--border);
    border-radius: 0;
  }

  .popup button.active {
    background: var(--surface-2);
  }

  .popup button.selected {
    font-weight: 600;
  }

  .popup button:disabled {
    opacity: 0.45;
    cursor: default;
  }

  .check {
    display: inline-flex;
    flex: none;
    width: 14px;
    color: var(--accent);
  }

  .label {
    display: grid;
    min-width: 0;
    white-space: nowrap;
  }

  .hint {
    color: var(--text-faint);
    font-size: 11px;
    font-weight: 400;
  }
</style>
