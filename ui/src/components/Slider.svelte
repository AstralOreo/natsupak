<script lang="ts">
  // A thin slider with its value above the thumb (settings lists).
  let {
    value = $bindable(),
    min,
    max,
    step = 1,
    format = (v: number) => String(v),
    disabled = false,
    label,
    bubble = true,
  }: {
    value: number;
    min: number;
    max: number;
    step?: number;
    format?: (v: number) => string;
    disabled?: boolean;
    label: string;
    /** Show the value above the thumb (off when a number field beside it shows it). */
    bubble?: boolean;
  } = $props();

  let pct = $derived(max > min ? ((value - min) / (max - min)) * 100 : 0);
</script>

<div class="slider" class:disabled class:bare={!bubble} style:--pct="{pct}%"
  style:--frac={pct / 100}>
  {#if bubble}<span class="bubble num">{format(value)}</span>{/if}
  <input type="range" {min} {max} {step} {disabled} bind:value aria-label={label} />
</div>

<style>
  .slider {
    position: relative;
    padding-top: 14px;
    min-width: 0;
  }

  .slider.bare {
    padding-top: 0;
  }

  .bubble {
    position: absolute;
    top: 0;
    /* Follows the thumb: it is 12px wide, so its centre travels 100% - 12px. */
    left: calc(6px + (100% - 12px) * var(--frac));
    transform: translateX(-50%);
    font-size: 11px;
    line-height: 1;
    color: var(--text-dim);
    pointer-events: none;
  }

  input[type="range"] {
    appearance: none;
    display: block;
    width: 100%;
    height: 14px;
    margin: 0;
    padding: 0;
    border: 0;
    background: transparent;
    cursor: pointer;
  }

  input[type="range"]::-webkit-slider-runnable-track {
    height: 3px;
    border-radius: 2px;
    background: linear-gradient(to right, var(--accent) var(--pct), var(--surface-3) var(--pct));
  }

  input[type="range"]::-webkit-slider-thumb {
    appearance: none;
    width: 12px;
    height: 12px;
    margin-top: -4.5px;
    border-radius: 50%;
    border: 0;
    background: var(--accent);
  }

  input[type="range"]:hover::-webkit-slider-thumb {
    background: var(--accent-hover);
  }

  .disabled {
    opacity: 0.5;
  }

  .disabled input {
    cursor: default;
  }
</style>
