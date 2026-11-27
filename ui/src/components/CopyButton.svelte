<script lang="ts">
  // Text in the app is not selectable (it is an app, not a page), so anything
  // worth copying gets one of these.
  import { Check, Copy } from "@lucide/svelte";

  let { text, label = "Copy", size = 14 }: { text: string; label?: string; size?: number } = $props();
  let copied = $state(false);

  async function copy() {
    await navigator.clipboard.writeText(text);
    copied = true;
    setTimeout(() => (copied = false), 1500);
  }
</script>

<button type="button" class="btn ghost icon" title={copied ? "Copied" : label} aria-label={label} onclick={copy}>
  {#if copied}<Check {size} />{:else}<Copy {size} />{/if}
</button>
