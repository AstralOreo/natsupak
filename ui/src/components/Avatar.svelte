<script lang="ts">
  import type { Account } from "../lib/types";

  // Draws the face (and hat layer) straight from the 64×64 skin texture.
  let { account, size = 28 }: { account: Account | null; size?: number } = $props();

  let url = $derived(account?.skin_url?.replace(/^http:/, "https:") ?? null);
</script>

<span class="avatar" style:width="{size}px" style:height="{size}px" style:--s="{size}px" aria-hidden="true">
  {#if url}
    <span class="layer face" style:background-image="url({url})"></span>
    <span class="layer hat" style:background-image="url({url})"></span>
  {:else}
    <span class="initial">{account?.username.charAt(0).toUpperCase() ?? "?"}</span>
  {/if}
</span>

<style>
  .avatar {
    position: relative;
    flex: none;
    display: inline-grid;
    place-items: center;
    border-radius: 4px;
    overflow: hidden;
    background: var(--surface-3);
  }

  .layer {
    position: absolute;
    inset: 0;
    background-repeat: no-repeat;
    background-size: calc(var(--s) * 8) auto;
    image-rendering: pixelated;
  }

  .face {
    background-position: calc(var(--s) * -1) calc(var(--s) * -1);
  }

  .hat {
    background-position: calc(var(--s) * -5) calc(var(--s) * -1);
  }

  .initial {
    font-weight: 600;
    color: var(--text-dim);
  }
</style>
