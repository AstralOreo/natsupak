import { listen } from "@tauri-apps/api/event";
import { api, message } from "./api";
import { app } from "./store.svelte";

/**
 * Opens a clicked link: Modrinth and CurseForge project pages open as the
 * app's own project page, every other web link in the system browser.
 * The app window itself never navigates away.
 */
export async function openLink(url: string) {
  if (!/^https?:\/\//i.test(url)) return;
  try {
    const t = await api.resolveLink(url);
    if (t.project) {
      // Keep the instance a project page was opened for, so Install still targets it.
      const from = app.route.view === "project" ? app.route.from : undefined;
      app.go({ view: "project", id: t.project, from });
    } else {
      await api.openUrl(t.url);
    }
  } catch (e) {
    app.error(message(e));
  }
}

/** Catches every link click (any button) the page did not handle itself. */
export function installLinkHandler() {
  const handle = (e: MouseEvent) => {
    if (e.defaultPrevented || (e.type === "auxclick" && e.button !== 1)) return;
    const a = (e.target as Element | null)?.closest?.("a[href]");
    if (!(a instanceof HTMLAnchorElement)) return;
    const href = a.getAttribute("href") ?? "";
    if (href.startsWith("#")) return;
    e.preventDefault();
    openLink(a.href);
  };
  document.addEventListener("click", handle);
  document.addEventListener("auxclick", handle);
  // Pages the window refused to load (see `desktop::navigation_guard`).
  listen<string>("open-link", ({ payload }) => openLink(payload)).catch(() => {});
}
