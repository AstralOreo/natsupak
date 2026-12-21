<script lang="ts">
  // A key binding field: click it, press a key or mouse button. The value is
  // Minecraft's own name (`key.keyboard.left.shift`, `key.mouse.left`).
  import { RotateCcw } from "@lucide/svelte";
  import { keyFromEvent, keyLabel, mouseKey } from "../lib/gameoptions";

  let {
    value = $bindable(),
    def,
    label,
    disabled = false,
  }: { value: string; def: string; label: string; disabled?: boolean } = $props();

  let listening = $state(false);
  let el = $state<HTMLButtonElement | null>(null);

  function onkey(e: KeyboardEvent) {
    if (!listening) return;
    e.preventDefault();
    e.stopPropagation();
    if (e.key === "Escape") {
      listening = false;
      return;
    }
    const k = keyFromEvent(e);
    if (k) value = k;
    listening = false;
  }

  /** The click that follows a captured mouse button must not start listening again. */
  let captured = false;

  function onmouse(e: MouseEvent) {
    if (!listening) return;
    e.preventDefault();
    value = mouseKey(e.button);
    listening = false;
    captured = true;
  }

  function onclick() {
    if (captured) {
      captured = false;
      return;
    }
    listening = true;
  }
</script>

<div class="bind" class:disabled>
  <button
    bind:this={el}
    type="button"
    class="key"
    class:listening
    {disabled}
    aria-label={label}
    data-listening={listening || undefined}
    {onclick}
    onblur={() => (listening = false)}
    onkeydown={onkey}
    onmousedown={onmouse}
  >
    {listening ? "Press a key…" : keyLabel(value || def)}
  </button>
  <button type="button" class="reset" {disabled} title="Reset to default" aria-label="Reset {label}" onclick={() => (value = def)}>
    <RotateCcw size={13} />
  </button>
</div>

<style>
  .bind {
    display: flex;
    width: 220px;
    height: 30px;
  }

  .key {
    flex: 1;
    min-width: 0;
    padding: 0 var(--s3);
    border: 1px solid var(--border);
    border-right: 0;
    border-radius: var(--radius-sm) 0 0 var(--radius-sm);
    background: var(--surface-2);
    color: var(--text-dim);
    font: inherit;
    text-align: left;
    cursor: pointer;
  }

  .key:hover:not(:disabled) {
    background: var(--surface-3);
  }

  .key.listening {
    color: var(--text);
    border-color: var(--accent);
    box-shadow: inset 0 0 0 1px var(--accent);
  }

  .reset {
    display: grid;
    place-items: center;
    width: 30px;
    border: 1px solid var(--border);
    border-radius: 0 var(--radius-sm) var(--radius-sm) 0;
    background: var(--surface-2);
    color: var(--text-faint);
    cursor: pointer;
  }

  .reset:hover:not(:disabled) {
    color: var(--text);
    background: var(--surface-3);
  }

  .disabled {
    opacity: 0.5;
  }
</style>
