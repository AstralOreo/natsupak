// Keeps the webview from acting like a web page: no browser context menu, no
// inspector/reload/print/find shortcuts, no dragging images or links out, no
// zoom. Text selection is handled in CSS (only `.selectable`: mod names and
// logs) and in form fields.

/** Text fields keep their own menu (cut/copy/paste) and shortcuts. */
function editable(t: EventTarget | null): boolean {
  if (!(t instanceof HTMLElement)) return false;
  if (t.isContentEditable || t instanceof HTMLTextAreaElement) return true;
  return t instanceof HTMLInputElement && !["checkbox", "radio", "range", "button", "submit", "color", "file"].includes(t.type);
}

/** Shortcuts a browser handles that make no sense in the launcher. */
function browserShortcut(e: KeyboardEvent): boolean {
  const k = e.key.toLowerCase();
  if (["f3", "f5", "f7", "f12"].includes(k)) return true; // find next, reload, caret browsing, inspector
  if (e.altKey && (k === "arrowleft" || k === "arrowright")) return true; // history
  if (!(e.ctrlKey || e.metaKey)) return false;
  if (e.shiftKey && ["i", "j", "c", "k", "r", "delete"].includes(k)) return true; // inspector, console, hard reload
  if (["r", "u", "p", "s", "f", "g", "o", "=", "+", "-", "0"].includes(k)) return true; // reload, source, print, save, find, open, zoom
  return k === "a" && !editable(e.target); // select-all outside text fields
}

/** Tab only moves between fields and inside dialogs; elsewhere it would just
 *  highlight whatever happens to be next in the page. */
function tabAllowed(t: EventTarget | null): boolean {
  return editable(t) || (t instanceof HTMLElement && !!t.closest("dialog[open]"));
}

/** Where text may be selected: fields and `.selectable` areas (mod names, logs). */
function selectableNode(n: Node | null): boolean {
  const el = n instanceof Element ? n : n?.parentElement;
  return !!el && (editable(el) || el instanceof HTMLInputElement || !!el.closest(".selectable, input, textarea"));
}

export function installNativeFeel() {
  // CSS user-select does not stop every path (a modifier key such as Super, caret
  // browsing, shift+arrows); refuse and clear any selection outside those areas.
  document.addEventListener("selectstart", (e) => {
    if (!selectableNode(e.target as Node)) e.preventDefault();
  });
  document.addEventListener("selectionchange", () => {
    const sel = window.getSelection();
    if (sel && !sel.isCollapsed && !selectableNode(sel.anchorNode)) sel.removeAllRanges();
  });
  // Tabbing into a text field selects all of its text; put the caret at the end instead.
  let tabbed = false;
  document.addEventListener("focusin", (e) => {
    if (!tabbed) return;
    tabbed = false;
    const t = e.target;
    if (t instanceof HTMLInputElement || t instanceof HTMLTextAreaElement) {
      try {
        const end = t.value.length;
        t.setSelectionRange(end, end);
      } catch {
        /* number inputs and the like have no selection */
      }
    }
  });
  window.addEventListener(
    "keydown",
    (e) => {
      if (e.key !== "Tab" || bindingKey(e)) return;
      if (tabAllowed(e.target)) {
        tabbed = true;
        setTimeout(() => (tabbed = false), 100);
      } else {
        e.preventDefault();
      }
    },
    { capture: true },
  );
  document.addEventListener("contextmenu", (e) => {
    if (!editable(e.target)) e.preventDefault();
  });
  window.addEventListener(
    "keydown",
    (e) => {
      if (bindingKey(e)) return; // a key binding field records it (F3, Ctrl+F…)
      if (browserShortcut(e)) {
        e.preventDefault();
        e.stopPropagation();
        // Alt+arrows move through the launcher's own page history.
        if (e.altKey && e.key === "ArrowLeft") window.dispatchEvent(new Event("app:back"));
        if (e.altKey && e.key === "ArrowRight") window.dispatchEvent(new Event("app:forward"));
        // Lists (mods, instances) select all their items instead.
        if (e.key.toLowerCase() === "a" && (e.ctrlKey || e.metaKey)) window.dispatchEvent(new Event("app:select-all"));
        // The config editor saves and searches with the usual keys.
        const k = e.key.toLowerCase();
        if (k === "s" && (e.ctrlKey || e.metaKey) && !e.shiftKey) window.dispatchEvent(new Event("app:save"));
        if (k === "f" && (e.ctrlKey || e.metaKey) && !e.shiftKey) window.dispatchEvent(new Event("app:find"));
        if (k === "f3" || (k === "g" && (e.ctrlKey || e.metaKey))) window.dispatchEvent(new CustomEvent("app:find-next", { detail: e.shiftKey }));
      }
    },
    { capture: true },
  );
  document.addEventListener("dragstart", (e) => {
    const t = e.target;
    if (!(t instanceof HTMLElement && t.closest('[draggable="true"]'))) e.preventDefault();
  });
  window.addEventListener("wheel", (e) => e.ctrlKey && e.preventDefault(), { passive: false });
}

/** A key binding field waiting for a key: it handles every key itself. */
function bindingKey(e: KeyboardEvent): boolean {
  const t = e.target;
  return t instanceof HTMLElement && t.dataset.listening !== undefined;
}
