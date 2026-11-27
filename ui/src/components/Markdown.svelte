<script lang="ts">
  import DOMPurify from "dompurify";
  import { marked } from "marked";
  import { api, message } from "../lib/api";
  import { app } from "../lib/store.svelte";

  // Project descriptions and changelogs from Modrinth: Markdown with some
  // HTML. Sanitized; links open in the system browser.
  let { text }: { text: string } = $props();

  let html = $derived(
    DOMPurify.sanitize(marked.parse(text ?? "", { async: false, gfm: true }) as string, {
      FORBID_TAGS: ["style", "form", "input", "button", "iframe"],
      FORBID_ATTR: ["style"],
    }),
  );

  function click(e: MouseEvent) {
    const a = (e.target as HTMLElement).closest("a");
    if (!a) return;
    e.preventDefault();
    const href = a.getAttribute("href") ?? "";
    if (/^https?:\/\//i.test(href)) api.openUrl(href).catch((err) => app.error(message(err)));
  }
</script>

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="md selectable" onclick={click}>
  {@html html}
</div>

<style>
  .md {
    max-width: 860px;
    line-height: 1.6;
    overflow-wrap: anywhere;
  }

  .md :global(h1),
  .md :global(h2),
  .md :global(h3),
  .md :global(h4) {
    margin: 1.2em 0 0.4em;
    line-height: 1.3;
  }

  .md :global(h1) {
    font-size: 20px;
  }

  .md :global(h2) {
    font-size: 17px;
  }

  .md :global(h3) {
    font-size: 15px;
  }

  .md :global(p),
  .md :global(ul),
  .md :global(ol),
  .md :global(blockquote),
  .md :global(pre),
  .md :global(table) {
    margin: 0 0 0.8em;
  }

  .md :global(ul),
  .md :global(ol) {
    padding-left: 1.4em;
  }

  .md :global(a) {
    color: var(--accent);
    text-decoration: none;
    cursor: pointer;
  }

  .md :global(a:hover) {
    text-decoration: underline;
  }

  .md :global(img) {
    max-width: 100%;
    height: auto;
    border-radius: var(--radius-sm);
    vertical-align: middle;
  }

  .md :global(code) {
    padding: 1px 4px;
    border-radius: 3px;
    background: var(--surface-2);
    font-family: var(--mono);
    font-size: 12px;
  }

  .md :global(pre) {
    padding: var(--s3);
    border-radius: var(--radius);
    background: var(--surface-2);
    overflow: auto;
  }

  .md :global(pre code) {
    padding: 0;
    background: none;
  }

  .md :global(blockquote) {
    padding-left: var(--s3);
    border-left: 3px solid var(--surface-3);
    color: var(--text-dim);
  }

  .md :global(hr) {
    border: 0;
    border-top: 1px solid var(--border);
  }

  .md :global(table) {
    border-collapse: collapse;
  }

  .md :global(th),
  .md :global(td) {
    padding: var(--s1) var(--s2);
    border: 1px solid var(--border);
  }

  .md :global(details) {
    margin-bottom: 0.8em;
  }

  .md :global(summary) {
    cursor: pointer;
  }
</style>
