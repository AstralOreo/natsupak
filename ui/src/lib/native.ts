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

export function installNativeFeel() {
  document.addEventListener("contextmenu", (e) => {
    if (!editable(e.target)) e.preventDefault();
  });
  window.addEventListener(
    "keydown",
    (e) => {
      if (browserShortcut(e)) {
        e.preventDefault();
        e.stopPropagation();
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
