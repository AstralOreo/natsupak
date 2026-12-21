// Discord Rich Presence: turns what is on screen into an activity. App.svelte
// sends it whenever it changes; the backend connects to Discord, limits the
// update rate and stays quiet when presence is off or has no application id.
import { browse, typeLabels } from "./browse.svelte";
import { loaderLabel } from "./format";
import { app } from "./store.svelte";
import { isCurseForge, isGitea, type Instance, type Presence, type Project } from "./types";

class PresenceStore {
  /** The project page on screen (set by Project.svelte). */
  project = $state<Project | null>(null);
}

export const presence = new PresenceStore();

/** When each running instance started (Unix ms). */
const started: Record<string, number> = {};

/** When the launcher opened: one timer for the whole session, as CurseForge
 * does, so "elapsed" keeps counting across screens. */
const SESSION_START = Date.now();

/** Asset keys uploaded to the Discord application (see restart.md). */
const LOADER_ICON: Record<string, string> = { fabric: "fabric", quilt: "quilt", forge: "forge", neoforge: "neoforged" };

function gameLine(inst: Instance): string {
  return `Minecraft ${inst.config.minecraft_version} · ${loaderLabel(inst.config, false)}`;
}

function loaderIcon(inst: Instance): Pick<Presence, "small_image" | "small_text"> {
  const kind = inst.config.loader?.kind;
  return {
    small_image: kind ? LOADER_ICON[kind] : "minecraft",
    small_text: loaderLabel(inst.config),
  };
}

const SITE: Record<string, string> = { modrinth: "Modrinth", curseforge: "CurseForge", gitea: "Gitea" };

const SCREENS: Record<string, [string, string]> = {
  instances: ["In the launcher", "Looking at instances"],
  downloads: ["In the launcher", "Watching downloads"],
  accounts: ["In the launcher", "Managing accounts"],
  settings: ["In the launcher", "Changing settings"],
};

function capitalize(s: string): string {
  return s.charAt(0).toUpperCase() + s.slice(1);
}

/** The activity for the current state of the app, or null for none. */
export function currentPresence(): Presence | null {
  const p = screenPresence();
  return p && { start: SESSION_START, ...p };
}

function screenPresence(): Presence | null {
  if (!app.config?.discord_presence || !app.config.discord_available) return null;
  if (!app.config.data_dir) return { details: "Setting up Natsupak" };

  // A game in progress takes priority over the screen.
  for (const id of Object.keys(started)) {
    if (app.instance(id)?.state !== "running") delete started[id];
  }
  const running = app.instances.find((i) => i.state === "running");
  if (running) {
    started[running.id] ??= Date.now();
    return {
      details: `Playing ${running.config.name}`,
      state: gameLine(running),
      start: started[running.id],
      playing: true,
      ...loaderIcon(running),
    };
  }
  const preparing = app.instances.find((i) => i.state === "preparing");
  if (preparing) {
    return { details: `Starting ${preparing.config.name}`, state: gameLine(preparing), ...loaderIcon(preparing) };
  }

  const route = app.route;
  switch (route.view) {
    case "instance": {
      const inst = route.id ? app.instance(route.id) : undefined;
      if (!inst) break;
      return { details: `Viewing ${inst.config.name}`, state: gameLine(inst), ...loaderIcon(inst) };
    }
    case "browse":
      return {
        details: `Browsing ${typeLabels[browse.type]?.plural ?? "content"}`,
        state: `On ${SITE[browse.source] ?? "Modrinth"}`,
      };
    case "project": {
      const p = presence.project;
      if (!p) return { details: "Browsing mods" };
      const kind = typeLabels[p.project_type]?.singular ?? "project";
      const site = isCurseForge(p.id) ? "CurseForge" : isGitea(p.id) ? "Gitea" : "Modrinth";
      const page = p.web_url ?? (site === "Modrinth" ? `https://modrinth.com/${p.project_type}/${p.slug}` : null);
      return {
        details: `Looking at ${p.title}`,
        state: `${capitalize(kind)} on ${site}`,
        image: p.icon_url?.startsWith("https://") ? p.icon_url : null,
        image_text: p.title,
        small_image: "logo",
        small_text: "Natsupak",
        buttons: page?.startsWith("https://") ? [[`View on ${site}`, page]] : [],
      };
    }
  }
  const [details, state] = SCREENS[route.view] ?? SCREENS.instances;
  return { details, state };
}
