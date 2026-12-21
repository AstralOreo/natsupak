<script lang="ts" module>
  import type { ConfigFile } from "../lib/types";

  interface Draft {
    /** What the editor shows. */
    text: string;
    /** The file as last read or saved. */
    saved: string;
    /** Its modification time then; a save is refused if the disk differs. */
    modified: number;
  }

  // Per instance for this session: unsaved edits survive leaving the tab,
  // and the tab reopens on the file and folders left open.
  const drafts = new Map<string, Draft>();
  const lastFile = new Map<string, string>();
  const openFolders = new Map<string, Set<string>>();
  const listCache = new Map<string, ConfigFile[]>();
</script>

<script lang="ts">
  import {
    ChevronDown,
    ChevronRight,
    FileText,
    Folder,
    FolderOpen,
    LoaderCircle,
    RefreshCw,
    RotateCcw,
    Save,
    Search,
    TriangleAlert,
  } from "@lucide/svelte";
  import { untrack } from "svelte";
  import { openFolder } from "../lib/actions";
  import { api, message } from "../lib/api";
  import { ask } from "../lib/confirm.svelte";
  import { bytes } from "../lib/format";
  import { app } from "../lib/store.svelte";
  import type { Instance } from "../lib/types";

  let { inst }: { inst: Instance } = $props();

  const key = (path: string) => `${inst.id}\n${path}`;

  let files = $state<ConfigFile[] | null>(untrack(() => listCache.get(inst.id) ?? null));
  let listError = $state<string | null>(null);
  let filter = $state("");
  let open = $state<Set<string>>(untrack(() => openFolders.get(inst.id) ?? new Set(["config"])));
  $effect(() => {
    openFolders.set(inst.id, open);
  });

  let current = $state<string | null>(null);
  let draft = $state<Draft | null>(null);
  let loading = $state(false);
  let fileError = $state<string | null>(null);
  let saving = $state(false);
  let dirty = $derived(!!draft && draft.text !== draft.saved);
  let running = $derived(inst.state !== "idle");

  let editor: HTMLTextAreaElement | undefined = $state();
  let gutter: HTMLDivElement | undefined = $state();
  let findInput: HTMLInputElement | undefined = $state();
  let find = $state("");
  let findMiss = $state(false);

  async function loadList() {
    try {
      files = await api.configList(inst.id);
      listCache.set(inst.id, files);
      listError = null;
    } catch (e) {
      listError = message(e);
    }
  }
  loadList();
  untrack(() => {
    const last = lastFile.get(inst.id);
    if (last) select(last, true);
  });

  // Keeps the edit in the session cache as it is typed.
  $effect(() => {
    if (current && draft) drafts.set(key(current), draft);
  });

  async function select(path: string, quiet = false) {
    if (path === current) return;
    if (!quiet && dirty && current) {
      const ok = await ask(`${current.split("/").pop()} has unsaved changes. Leave them for later?`, {
        title: "Unsaved changes",
        kind: "warning",
        okLabel: "Keep editing later",
        cancelLabel: "Stay",
      });
      if (!ok) return;
    }
    current = path;
    lastFile.set(inst.id, path);
    fileError = null;
    find = "";
    findMiss = false;
    // Folders down to the file open with it.
    const parts = path.split("/");
    const next = new Set(open);
    for (let i = 1; i < parts.length; i++) next.add(parts.slice(0, i).join("/"));
    open = next;

    // Unsaved edits come back as they were; anything else is read again,
    // since the game may have rewritten the file meanwhile.
    const kept = drafts.get(key(path));
    if (kept && kept.text !== kept.saved) {
      draft = kept;
      return;
    }
    draft = null;
    loading = true;
    try {
      const r = await api.configRead(inst.id, path);
      if (current !== path) return;
      draft = { text: r.text, saved: r.text, modified: r.modified };
    } catch (e) {
      if (current === path) fileError = message(e);
    } finally {
      if (current === path) loading = false;
    }
  }

  // The file and its draft are fixed when Save is pressed, so switching
  // files while it runs updates the right one.
  async function save(overwrite = false, path = current, d = draft) {
    if (!path || !d || saving) return;
    const text = d.text;
    saving = true;
    try {
      const modified = await api.configWrite(inst.id, path, text, overwrite ? null : d.modified);
      d.saved = text;
      d.modified = modified;
      app.info(`Saved ${path.split("/").pop()}`);
      loadList();
    } catch (e) {
      if (message(e) === "changed-on-disk") {
        const ok = await ask(
          `${path.split("/").pop()} was changed on disk since it was opened (the game or a mod may have rewritten it). Save your version over it?`,
          { title: "Changed on disk", kind: "warning", okLabel: "Overwrite", cancelLabel: "Cancel" },
        );
        saving = false;
        if (ok) await save(true, path, d);
        return;
      }
      app.error(message(e));
    } finally {
      saving = false;
    }
  }

  async function revert() {
    if (!current) return;
    if (dirty) {
      const ok = await ask("Discard your changes and load the file from disk again?", {
        title: "Revert",
        kind: "warning",
        okLabel: "Revert",
      });
      if (!ok) return;
    }
    drafts.delete(key(current));
    const path = current;
    current = null;
    await select(path, true);
  }

  // Tab indents (with undo) instead of leaving the editor.
  function keydown(e: KeyboardEvent) {
    if (e.key === "Tab" && !e.ctrlKey && !e.altKey && !e.metaKey) {
      e.preventDefault();
      document.execCommand("insertText", false, "\t");
    } else if (e.key === "Escape" && find) {
      find = "";
    }
  }

  function syncGutter() {
    if (gutter && editor) gutter.scrollTop = editor.scrollTop;
  }

  let lineCount = $derived(draft ? draft.text.split("\n").length : 0);

  /** Selects the next (or previous) match of the find text and scrolls to it. */
  function findNext(back = false) {
    if (!editor || !draft || !find) return;
    const hay = draft.text.toLowerCase();
    const needle = find.toLowerCase();
    let at: number;
    if (back) {
      at = hay.lastIndexOf(needle, Math.max(0, editor.selectionStart - 1));
      if (at < 0) at = hay.lastIndexOf(needle);
    } else {
      at = hay.indexOf(needle, editor.selectionEnd);
      if (at < 0) at = hay.indexOf(needle);
    }
    findMiss = at < 0;
    if (at < 0) return;
    editor.focus({ preventScroll: true });
    editor.setSelectionRange(at, at + needle.length);
    // Put the match's line about a third down the view.
    const line = draft.text.slice(0, at).split("\n").length - 1;
    const lh = parseFloat(getComputedStyle(editor).lineHeight) || 19;
    editor.scrollTop = Math.max(0, line * lh - editor.clientHeight / 3);
    findInput?.focus({ preventScroll: true });
  }

  $effect(() => {
    const onSave = () => save();
    const onFind = () => {
      findInput?.focus();
      findInput?.select();
    };
    const onNext = (e: Event) => findNext(!!(e as CustomEvent).detail);
    window.addEventListener("app:save", onSave);
    window.addEventListener("app:find", onFind);
    window.addEventListener("app:find-next", onNext);
    return () => {
      window.removeEventListener("app:save", onSave);
      window.removeEventListener("app:find", onFind);
      window.removeEventListener("app:find-next", onNext);
    };
  });

  // Tree --------------------------------------------------------------------

  interface Node {
    name: string;
    path: string;
    dirs: Node[];
    files: ConfigFile[];
  }

  let tree = $derived.by(() => {
    const roots: Node[] = [];
    const byPath = new Map<string, Node>();
    const dir = (path: string): Node => {
      let n = byPath.get(path);
      if (n) return n;
      const cut = path.lastIndexOf("/");
      n = { name: path.slice(cut + 1), path, dirs: [], files: [] };
      byPath.set(path, n);
      if (cut < 0) roots.push(n);
      else dir(path.slice(0, cut)).dirs.push(n);
      return n;
    };
    for (const f of files ?? []) dir(f.path.slice(0, f.path.lastIndexOf("/"))).files.push(f);
    const order = (n: Node) => {
      n.dirs.sort((a, b) => a.name.localeCompare(b.name, undefined, { sensitivity: "base" }));
      n.dirs.forEach(order);
    };
    roots.forEach(order);
    return roots;
  });

  let matches = $derived.by(() => {
    const q = filter.trim().toLowerCase();
    return q ? (files ?? []).filter((f) => f.path.toLowerCase().includes(q)) : [];
  });

  function toggle(path: string) {
    const next = new Set(open);
    if (next.has(path)) next.delete(path);
    else next.add(path);
    open = next;
  }

  const fileName = (p: string) => p.slice(p.lastIndexOf("/") + 1);
  const unsaved = (p: string) => {
    const d = drafts.get(key(p));
    return !!d && d.text !== d.saved;
  };
</script>

<div class="configs">
  <aside class="files">
    <div class="files-head">
      <label class="filter">
        <Search size={15} />
        <input type="search" placeholder="Filter files" bind:value={filter} aria-label="Filter config files" />
      </label>
      <button class="btn ghost icon" title="Refresh" aria-label="Refresh the file list" onclick={loadList}>
        <RefreshCw size={15} />
      </button>
    </div>
    <div class="tree" role="tree" aria-label="Config files">
      {#if listError}
        <p class="err pad">{listError}</p>
      {:else if files && files.length === 0}
        <p class="faint pad">No config files yet. Most mods write theirs the first time the game starts.</p>
      {:else if filter.trim()}
        {#each matches as f (f.path)}
          <button
            class="item file"
            class:on={f.path === current}
            role="treeitem"
            aria-selected={f.path === current}
            title={f.path}
            onclick={() => select(f.path)}
          >
            <FileText size={15} />
            <span class="label">{f.path}</span>
            {#if unsaved(f.path) || (f.path === current && dirty)}<span class="dot" aria-label="Unsaved"></span>{/if}
          </button>
        {:else}
          <p class="faint pad">No files match.</p>
        {/each}
      {:else}
        {#snippet branch(n: Node, depth: number)}
          <button
            class="item"
            style:--depth={depth}
            role="treeitem"
            aria-selected="false"
            aria-expanded={open.has(n.path)}
            onclick={() => toggle(n.path)}
          >
            {#if open.has(n.path)}<ChevronDown size={14} /><FolderOpen size={15} />{:else}<ChevronRight
                size={14}
              /><Folder size={15} />{/if}
            <span class="label">{n.name}</span>
          </button>
          {#if open.has(n.path)}
            {#each n.dirs as d (d.path)}
              {@render branch(d, depth + 1)}
            {/each}
            {#each n.files as f (f.path)}
              <button
                class="item file"
                class:on={f.path === current}
                style:--depth={depth + 1}
                role="treeitem"
                aria-selected={f.path === current}
                title="{f.path} · {bytes(f.size)}"
                onclick={() => select(f.path)}
              >
                <FileText size={15} />
                <span class="label">{fileName(f.path)}</span>
                {#if unsaved(f.path) || (f.path === current && dirty)}<span class="dot" aria-label="Unsaved"></span>{/if}
              </button>
            {/each}
          {/if}
        {/snippet}
        {#each tree as n (n.path)}
          {@render branch(n, 0)}
        {/each}
      {/if}
    </div>
  </aside>

  <section class="edit">
    {#if !current}
      <div class="empty">
        <FileText size={40} strokeWidth={1.3} />
        <h2>Mod settings</h2>
        <p>Pick a file on the left to edit it. Changes are saved straight into the instance's config folder.</p>
        <button class="btn" onclick={() => openFolder(`${inst.game_dir}/config`)}><FolderOpen size={15} /> Open config folder</button>
      </div>
    {:else}
      <div class="toolbar">
        <span class="path" title={current}>
          {current}{#if dirty}<span class="dot" aria-label="Unsaved changes"></span>{/if}
        </span>
        <label class="find" class:miss={findMiss}>
          <Search size={14} />
          <input
            bind:this={findInput}
            bind:value={find}
            placeholder="Find"
            aria-label="Find in file"
            oninput={() => (findMiss = false)}
            onkeydown={(e) => {
              if (e.key === "Enter") {
                e.preventDefault();
                findNext(e.shiftKey);
              } else if (e.key === "Escape") {
                find = "";
                editor?.focus();
              }
            }}
          />
        </label>
        <button class="btn ghost" disabled={!draft || saving} onclick={revert} title="Load the file from disk again">
          <RotateCcw size={15} /> Revert
        </button>
        <button class="btn primary" disabled={!dirty || saving} onclick={() => save()} title="Save (Ctrl+S)">
          {#if saving}<LoaderCircle size={15} class="spin" />{:else}<Save size={15} />{/if} Save
        </button>
      </div>
      {#if running}
        <p class="note">
          <TriangleAlert size={15} /> The game is running. Many mods read their config only at start and may write it again
          on exit.
        </p>
      {/if}
      {#if fileError}
        <p class="err pad">{fileError}</p>
      {:else if loading || !draft}
        <p class="faint pad">Loading…</p>
      {:else}
        <div class="text">
          <div class="gutter" bind:this={gutter} aria-hidden="true">
            {#each { length: lineCount } as _, i (i)}<span>{i + 1}</span>{/each}
          </div>
          <textarea
            bind:this={editor}
            bind:value={draft.text}
            onscroll={syncGutter}
            onkeydown={keydown}
            spellcheck="false"
            autocomplete="off"
            wrap="off"
            aria-label="Contents of {current}"
          ></textarea>
        </div>
      {/if}
    {/if}
  </section>
</div>

<style>
  /* Fills the panel: file list on the left, the editor on the right. */
  .configs {
    display: grid;
    grid-template-columns: minmax(220px, 300px) minmax(0, 1fr);
    gap: var(--s3);
    height: 100%;
    min-height: 0;
  }

  .files,
  .edit {
    display: grid;
    min-height: 0;
    background: var(--surface);
  }

  .files {
    grid-template-rows: auto minmax(0, 1fr);
  }

  .files-head {
    display: flex;
    gap: var(--s1);
    padding: var(--s2);
    border-bottom: 1px solid var(--bg);
  }

  .filter,
  .find {
    display: flex;
    align-items: center;
    gap: var(--s2);
    min-width: 0;
    height: 36px;
    padding: 0 var(--s3);
    background: var(--surface-2);
    color: var(--text-faint);
  }

  .filter {
    flex: 1;
  }

  .filter:focus-within,
  .find:focus-within {
    box-shadow: inset 0 0 0 1px var(--accent);
  }

  .find.miss {
    box-shadow: inset 0 0 0 1px var(--danger);
  }

  .filter input,
  .find input {
    flex: 1;
    min-width: 0;
    height: 100%;
    padding: 0;
    border: 0;
    background: transparent;
    outline: none;
  }

  .tree {
    overflow: auto;
    padding: var(--s1) 0;
  }

  .item {
    display: flex;
    align-items: center;
    gap: 6px;
    width: 100%;
    height: 30px;
    padding: 0 var(--s3) 0 calc(8px + var(--depth, 0) * 16px);
    border: 0;
    background: transparent;
    color: var(--text-dim);
    font: inherit;
    font-size: 13px;
    text-align: left;
    cursor: pointer;
  }

  .item.file {
    padding-left: calc(28px + var(--depth, 0) * 16px);
  }

  .item:hover {
    background: var(--surface-2);
    color: var(--text);
  }

  .item.on {
    background: color-mix(in srgb, var(--accent) 16%, var(--surface));
    color: var(--text);
  }

  .item :global(svg) {
    flex: none;
  }

  .label {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .dot {
    flex: none;
    display: inline-block;
    width: 8px;
    height: 8px;
    margin-left: 6px;
    border-radius: 50%;
    background: var(--accent);
  }

  /* Bar, optional note, then the editor taking the rest. */
  .edit {
    display: flex;
    flex-direction: column;
  }

  .edit > :global(*) {
    flex: none;
  }

  .edit > .text,
  .edit > .empty {
    flex: 1;
  }

  .toolbar {
    display: flex;
    align-items: center;
    gap: var(--s2);
    padding: var(--s2);
    border-bottom: 1px solid var(--bg);
  }

  .path {
    flex: 1;
    display: flex;
    align-items: center;
    min-width: 0;
    padding-left: var(--s1);
    overflow: hidden;
    color: var(--text);
    font-weight: 700;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .find {
    width: 220px;
  }

  .note {
    display: flex;
    align-items: center;
    gap: var(--s2);
    margin: 0;
    padding: var(--s2) var(--s3);
    background: color-mix(in srgb, #fabc3c 14%, var(--surface));
    color: var(--text);
    font-size: 13px;
  }

  /* The editor: line numbers beside a plain textarea, same font and line
     height so they stay aligned; the gutter follows the textarea's scroll. */
  .text {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr);
    min-height: 0;
    font-family: var(--mono);
    font-size: 13px;
    line-height: 19px;
  }

  .gutter {
    display: grid;
    align-content: start;
    min-width: 48px;
    padding: var(--s2) var(--s2) var(--s2) var(--s3);
    overflow: hidden;
    background: var(--surface-2);
    color: var(--text-faint);
    text-align: right;
    user-select: none;
  }

  textarea {
    width: 100%;
    height: 100%;
    margin: 0;
    padding: var(--s2) var(--s3);
    border: 0;
    border-radius: 0;
    background: transparent;
    color: var(--text);
    font: inherit;
    line-height: inherit;
    tab-size: 4;
    white-space: pre;
    resize: none;
    outline: none;
    overflow: auto;
  }

  .empty {
    display: grid;
    align-content: center;
    justify-items: center;
    max-width: none;
    margin: 0;
    gap: var(--s2);
    padding: var(--s6);
    color: var(--text-dim);
    text-align: center;
  }

  .empty p {
    max-width: 46ch;
  }

  .pad {
    padding: var(--s3);
  }

  .err {
    color: var(--danger);
  }

  .configs :global(.spin) {
    animation: spin 1s linear infinite;
  }

  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
</style>
