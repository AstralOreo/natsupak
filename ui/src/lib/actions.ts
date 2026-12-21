// Instance actions shared by the context menu and the detail page.

import { open } from "@tauri-apps/plugin-dialog";
import { api, message } from "./api";
import { app } from "./store.svelte";
import type { ImportReport, Instance } from "./types";

export async function deleteInstance(inst: Instance): Promise<boolean> {
  // A request still open (another instance) is answered "no" first.
  app.deleteRequest?.resolve(false);
  const ok = await new Promise<boolean>((resolve) => (app.deleteRequest = { inst, resolve }));
  if (!ok) return false;
  try {
    await api.deleteInstance(inst.id);
    app.instances = app.instances.filter((i) => i.id !== inst.id);
    if (app.route.view === "instance" && app.route.id === inst.id) app.go({ view: "instances" });
    app.info(`Deleted ${inst.config.name}`);
    return true;
  } catch (e) {
    app.error(message(e));
    return false;
  }
}

export function openFolder(path: string) {
  api.openPath(path).catch((e) => app.error(message(e)));
}

/** Files a pack install could not fetch by itself. */
function leftovers(r: ImportReport) {
  if (r.manual.length > 0) {
    // CurseForge would not hand these out: the user clicks Download on each
    // page and the launcher picks the files up from the downloads folder.
    app.manualFetch = { instanceId: r.instance_id, name: r.name, files: r.manual };
  } else if (r.unavailable.length > 0) {
    app.error(
      `${r.unavailable.length} file(s) must be downloaded by hand into the instance's mods folder:\n` +
        r.unavailable.join("\n"),
    );
  }
}

/** Picks a `.mrpack` or CurseForge `.zip` and creates an instance from it; progress shows in Downloads. */
export async function importModpack() {
  const path = await open({
    title: "Import a modpack",
    filters: [{ name: "Modpack (Modrinth or CurseForge)", extensions: ["mrpack", "zip"] }],
  });
  if (typeof path !== "string") return;
  app.info("Importing modpack… Progress is shown in Downloads.");
  try {
    const r = await api.packImport(path);
    await app.refreshInstances();
    app.info(`Imported ${r.name}`, { label: "Open", run: () => app.openInstance(r.instance_id) });
    leftovers(r);
  } catch (e) {
    const msg = message(e);
    if (msg !== "Cancelled") app.error(`Import failed: ${msg}`);
  }
}

/** Creates an instance from a modpack version on Modrinth; progress shows in Downloads. */
export async function installModpack(versionId: string, title: string) {
  app.info(`Installing ${title}… Progress is shown in Downloads.`);
  try {
    const r = await api.packInstall(versionId, title);
    await app.refreshInstances();
    app.info(`Installed ${r.name}`, { label: "Open", run: () => app.openInstance(r.instance_id) });
    leftovers(r);
  } catch (e) {
    const msg = message(e);
    if (msg !== "Cancelled") app.error(`Install failed: ${msg}`);
  }
}
