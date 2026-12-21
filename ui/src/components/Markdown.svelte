<script lang="ts">
  import DOMPurify from "dompurify";
  import { marked } from "marked";
  import { openLink } from "../lib/links";

  // Project descriptions and changelogs from Modrinth: Markdown with some
  // HTML. Sanitized; project links open in the app, others in the browser.
  let { text }: { text: string } = $props();

  // Video players the descriptions may embed (YouTube, Vimeo); any other
  // iframe is dropped. Its own sanitizer so the hook stays local.
  const purify = DOMPurify(window);
  const VIDEO_HOSTS = ["www.youtube.com", "www.youtube-nocookie.com", "youtube.com", "youtube-nocookie.com", "player.vimeo.com"];
  purify.addHook("uponSanitizeElement", (node, data) => {
    if (data.tagName !== "iframe") return;
    let ok = false;
    try {
      const u = new URL((node as Element).getAttribute("src") ?? "", "https://invalid.invalid");
      ok = u.protocol === "https:" && VIDEO_HOSTS.includes(u.hostname);
    } catch {
      /* not a URL */
    }
    if (!ok) node.parentNode?.removeChild(node);
  });
  purify.addHook("afterSanitizeAttributes", (node) => {
    if (node.nodeName !== "IFRAME") return;
    node.setAttribute("sandbox", "allow-scripts allow-same-origin allow-presentation");
    node.setAttribute("referrerpolicy", "strict-origin-when-cross-origin");
    node.setAttribute("loading", "lazy");
  });

  let html = $derived(
    purify.sanitize(marked.parse(text ?? "", { async: false, gfm: true }) as string, {
      FORBID_TAGS: ["style", "form", "input", "button"],
      FORBID_ATTR: ["style"],
      ADD_TAGS: ["iframe"],
      ADD_ATTR: ["allow", "allowfullscreen", "frameborder"],
    }),
  );

  // Any button: the middle button would otherwise load the page in the app window.
  function click(e: MouseEvent) {
    if (e.type === "auxclick" && e.button !== 1) return;
    const a = (e.target as HTMLElement).closest("a");
    if (!a) return;
    e.preventDefault();
    openLink(a.getAttribute("href") ?? "");
  }
</script>

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
<div class="md" onclick={click} onauxclick={click}>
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

  .md :global(iframe),
  .md :global(video) {
    display: block;
    max-width: 100%;
    height: auto;
    aspect-ratio: 16 / 9;
    border: 0;
    border-radius: var(--radius-sm);
    background: #000;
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
