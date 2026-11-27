<script lang="ts">
  // The right-click menu of an instance (Home, Instances) and the dialogs it
  // opens. Mounted once in App; open it with `app.openInstanceMenu(event, inst)`.
  import {
    Copy,
    Eye,
    FileArchive,
    Folder,
    FolderInput,
    Image,
    ListChecks,
    Puzzle,
    Share2,
    Trash2,
  } from "@lucide/svelte";
  import { save } from "@tauri-apps/plugin-dialog";
  import { api, message } from "../lib/api";
  import { deleteInstance, openFolder } from "../lib/actions";
  import { browse } from "../lib/browse.svelte";
  import { app } from "../lib/store.svelte";
  import type { Instance } from "../lib/types";
  import ContextMenu, { type MenuItem } from "./ContextMenu.svelte";
  import ExportPackDialog from "./ExportPackDialog.svelte";
  import InstanceDialogs from "./InstanceDialogs.svelte";

  let dialog = $state<"group" | "clone" | "image" | null>(null);
  let dialogTarget = $state<Instance | null>(null);
  let exportTarget = $state<Instance | null>(null);
  let exporting = $state(false);

  function ask_(kind: "group" | "clone" | "image", inst: Instance) {
    dialogTarget = inst;
    dialog = kind;
  }

  async function logsZip(inst: Instance) {
    const path = await save({
      title: "Save logs",
      defaultPath: `${inst.config.name} logs.zip`.replace(/[/\\]/g, "-"),
      filters: [{ name: "Zip archive", extensions: ["zip"] }],
    });
    if (!path) return;
    try {
      const n = await api.exportLogs(inst.id, path.endsWith(".zip") ? path : `${path}.zip`);
      app.info(`Saved ${n} log file${n === 1 ? "" : "s"}`);
    } catch (e) {
      app.error(message(e));
    }
  }

  function items(inst: Instance): MenuItem[] {
    const idle = inst.state === "idle";
    return [
      { label: "Add Content", icon: Puzzle, run: () => browse.openFor(inst.id) },
      { label: "Move to…", icon: FolderInput, divider: true, run: () => ask_("group", inst) },
      { label: "View Instance", icon: Eye, run: () => app.openInstance(inst.id) },
      { label: "Open Folder", icon: Folder, external: true, run: () => openFolder(inst.game_dir) },
      { label: "Create logs.zip", icon: FileArchive, external: true, run: () => logsZip(inst) },
      { label: "Change Image…", icon: Image, run: () => ask_("image", inst) },
      { label: "Instance Options", icon: ListChecks, run: () => app.openInstance(inst.id, "settings") },
      { label: "Clone as…", icon: Copy, disabled: !idle, run: () => ask_("clone", inst) },
      {
        label: "Share as Modpack…",
        icon: Share2,
        divider: true,
        run: () => {
          exportTarget = inst;
          exporting = true;
        },
      },
      { label: "Delete Instance", icon: Trash2, danger: true, disabled: !idle, run: () => deleteInstance(inst) },
    ];
  }
</script>

{#if app.instanceMenu}
  <ContextMenu
    x={app.instanceMenu.x}
    y={app.instanceMenu.y}
    items={items(app.instanceMenu.inst)}
    onclose={() => (app.instanceMenu = null)}
  />
{/if}
<InstanceDialogs target={dialogTarget} bind:mode={dialog} />
{#if exportTarget}<ExportPackDialog bind:open={exporting} instance={exportTarget} />{/if}
