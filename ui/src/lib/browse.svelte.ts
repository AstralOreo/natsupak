// Mod browser state that survives navigating to a project page and back,
// plus the install action shared by the browser, project page and Mods tab.

import { api, message } from "./api";
import { app } from "./store.svelte";
import type {
  Instance,
  InstalledContent,
  ProjectType,
  SearchHit,
  SearchQuery,
  SortIndex,
  Source,
} from "./types";

/** Modrinth loader names whose mods run on an instance (mirrors Target::mod_loaders). */
export function modLoaders(inst: Instance): string[] {
  const l = inst.config.loader?.kind;
  if (!l) return [];
  if (l === "quilt") return ["quilt", "fabric"];
  if (l === "neoforge" && inst.config.minecraft_version === "1.20.1") return ["neoforge", "forge"];
  return [l];
}

/** Content types an instance can take from the browser. */
export const installable: ProjectType[] = ["mod", "resourcepack", "shader"];

export const typeLabels: Record<string, { plural: string; singular: string }> = {
  mod: { plural: "Mods", singular: "mod" },
  modpack: { plural: "Modpacks", singular: "modpack" },
  resourcepack: { plural: "Resource Packs", singular: "resource pack" },
  shader: { plural: "Shaders", singular: "shader" },
};

const PAGE = 20;

class BrowseStore {
  /** Instance results are filtered for and installed into. */
  targetId = $state<string | null>(null);
  /** Where searches run; Gitea and CurseForge only when set up in Settings. */
  source = $state<Source>("modrinth");
  giteaEnabled = $state(false);
  curseforgeEnabled = $state(false);
  type = $state<ProjectType>("mod");
  query = $state("");
  categories = $state<string[]>([]);
  /** Used only without a target instance. */
  loaders = $state<string[]>([]);
  gameVersion = $state<string | null>(null);
  sort = $state<SortIndex>("relevance");

  hits = $state<SearchHit[]>([]);
  total = $state(0);
  loading = $state(false);
  error = $state<string | null>(null);

  /** project id → installed file, for the target instance. */
  installed = $state<Record<string, InstalledContent>>({});
  installing = $state<Record<string, boolean>>({});

  #seq = 0;

  get target(): Instance | undefined {
    return app.instance(this.targetId ?? undefined);
  }

  /** Open the browser aimed at an instance (from its "Add More Content"). */
  openFor(instanceId: string, type: ProjectType = "mod") {
    this.targetId = instanceId;
    this.type = type;
    this.categories = [];
    app.go({ view: "browse" });
  }

  query_(offset: number): SearchQuery {
    const t = this.target;
    return {
      source: this.source,
      query: this.query.trim(),
      project_type: this.type,
      categories: this.categories,
      loaders: t ? (this.type === "mod" ? modLoaders(t) : []) : this.type === "mod" ? this.loaders : [],
      game_version: t ? t.config.minecraft_version : this.gameVersion,
      sort: this.sort,
      offset,
      limit: PAGE,
    };
  }

  /** Set once the user picks a source; until then CurseForge is the default when it has a key. */
  #picked = false;

  /** The user's own choice of source, kept for the session. */
  pickSource(s: Source) {
    this.#picked = true;
    this.source = s;
  }

  /** Shows the source switch when Gitea or CurseForge is configured, and
   *  makes CurseForge the default source (user decision, 2026-12-06). */
  async checkSources() {
    const [gitea, cf] = await Promise.allSettled([api.giteaStatus(), api.curseforgeStatus()]);
    this.giteaEnabled = gitea.status === "fulfilled" && !!gitea.value.url;
    this.curseforgeEnabled = cf.status === "fulfilled" && cf.value.has_key;
    if ((this.source === "gitea" && !this.giteaEnabled) || (this.source === "curseforge" && !this.curseforgeEnabled)) {
      this.source = "modrinth";
    }
    if (!this.#picked && this.curseforgeEnabled && this.source !== "curseforge") {
      this.categories = [];
      this.source = "curseforge";
    }
  }

  /** The query of the shown results, so returning to Browse keeps them. */
  #shown = "";

  /** Searches unless the results already shown are for the same query. */
  searchIfChanged() {
    if (this.hits.length && !this.error && JSON.stringify(this.query_(0)) === this.#shown) return;
    this.search();
  }

  async search(more = false) {
    const seq = ++this.#seq;
    if (!more) this.#shown = JSON.stringify(this.query_(0));
    this.loading = true;
    this.error = null;
    try {
      const r = await api.modrinthSearch(this.query_(more ? this.hits.length : 0));
      if (seq !== this.#seq) return;
      if (more) {
        // Pages can overlap when the order shifts between requests. A page
        // with nothing new ends the list, or infinite scroll would ask for
        // the same offset forever.
        const seen = new Set(this.hits.map((h) => h.project_id));
        const fresh = r.hits.filter((h) => !seen.has(h.project_id));
        this.hits = [...this.hits, ...fresh];
        this.total = fresh.length === 0 ? this.hits.length : r.total_hits;
      } else {
        this.hits = r.hits;
        this.total = r.total_hits;
      }
    } catch (e) {
      if (seq === this.#seq) this.error = message(e);
    } finally {
      if (seq === this.#seq) this.loading = false;
    }
  }

  async refreshInstalled() {
    const id = this.targetId;
    if (!id) {
      this.installed = {};
      return;
    }
    try {
      const list = await api.contentList(id);
      if (id !== this.targetId) return;
      const map: Record<string, InstalledContent> = {};
      for (const c of list) {
        if (c.project_id) map[c.project_id] = c;
        // The same file may be linked to Modrinth but also be on CurseForge.
        if (c.curseforge_id) map[`curseforge:${c.curseforge_id}`] ??= c;
      }
      this.installed = map;
    } catch {
      this.installed = {};
    }
  }

  /** Installs a project (latest compatible, or a given version) into an instance. */
  async install(instanceId: string, projectId: string, title: string, versionId: string | null = null) {
    const inst = app.instance(instanceId);
    if (!inst) return false;
    const key = `${instanceId}:${projectId}`;
    this.installing = { ...this.installing, [key]: true };
    try {
      const report = await api.contentInstall(
        instanceId,
        [{ project_id: projectId, version_id: versionId }],
        `Installing ${title} into ${inst.config.name}`,
      );
      const main = report.installed.filter((i) => !i.dependency);
      const deps = report.installed.filter((i) => i.dependency);
      if (report.installed.length === 0) {
        app.info(report.notes[0] ?? `${title} is already installed`);
      } else {
        const what = main.length ? main.map((i) => `${i.title} ${i.version_number}`).join(", ") : title;
        const extra = deps.length ? ` with ${deps.length} ${deps.length === 1 ? "dependency" : "dependencies"} (${deps.map((d) => d.title).join(", ")})` : "";
        app.info(`${main.some((i) => i.updated) ? "Updated" : "Installed"} ${what}${extra} in ${inst.config.name}`);
      }
      for (const n of report.notes.filter((n) => !n.includes("already installed"))) app.error(n);
      if (instanceId === this.targetId) await this.refreshInstalled();
      return true;
    } catch (e) {
      const msg = message(e);
      if (msg !== "Cancelled") app.error(`${title}: ${msg}`);
      return false;
    } finally {
      const { [key]: _, ...rest } = this.installing;
      this.installing = rest;
    }
  }

  isInstalling(instanceId: string | null, projectId: string) {
    return !!instanceId && !!this.installing[`${instanceId}:${projectId}`];
  }
}

export const browse = new BrowseStore();
