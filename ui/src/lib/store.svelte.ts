// Global app state and backend event wiring.

import { listen } from "@tauri-apps/api/event";
import { api, message } from "./api";
import type {
  AccountsFile,
  Config,
  GameLogEvent,
  GameStateEvent,
  Instance,
  LogEntry,
  ManualFile,
  TaskDone,
  TaskProgress,
  UpdateInfo,
} from "./types";

export type View =
  | "instances"
  | "browse"
  | "project"
  | "downloads"
  | "accounts"
  | "settings"
  | "instance";
export type InstanceTab =
  | "mods"
  | "resourcepacks"
  | "shaders"
  | "worlds"
  | "screenshots"
  | "logs"
  | "configs"
  | "settings";

export interface Route {
  view: View;
  id?: string;
  tab?: InstanceTab;
  /** Instance to return to from a project page opened out of its mod list. */
  from?: string;
}

export interface Task extends TaskProgress {
  started: number;
  /** Smoothed bytes per second. */
  speed: number;
  finished: boolean;
  error: string | null;
  cancelled: boolean;
  lastBytes: number;
  lastTime: number;
}

export interface Toast {
  id: number;
  kind: "info" | "error";
  text: string;
  action?: { label: string; run: () => void };
}

const MAX_LOG_ENTRIES = 5000;
let logSeq = 0;
const MAX_HISTORY = 50;

function sameRoute(a: Route, b: Route): boolean {
  return a.view === b.view && a.id === b.id && a.tab === b.tab && a.from === b.from;
}

class AppStore {
  ready = $state(false);
  /** The newest release on Gitea, once checked (Settings → Updates). */
  update = $state<UpdateInfo | null>(null);
  /** An update download is running. */
  updating = $state(false);
  config = $state<Config | null>(null);
  instances = $state<Instance[]>([]);
  accounts = $state<AccountsFile>({ active: null, accounts: [] });
  route = $state<Route>({ view: "instances" });
  /** Bumped when an instance's content changed outside its Mods tab (refresh, repair). */
  contentChanged = $state<{ id: string; n: number }>({ id: "", n: 0 });
  tasks = $state<Task[]>([]);
  /** Per-instance console, replaced (not mutated) on each batch. */
  logs = $state.raw<Record<string, LogEntry[]>>({});
  toasts = $state<Toast[]>([]);
  /** The instance right-click menu, when open (see InstanceContextMenu). */
  instanceMenu = $state<{ x: number; y: number; inst: Instance } | null>(null);
  /** An instance waiting for the delete confirmation dialog. */
  deleteRequest = $state<{ inst: Instance; resolve: (ok: boolean) => void } | null>(null);
  /** Files of an imported pack the user downloads in the browser (ManualDownloads). */
  manualFetch = $state<{ instanceId: string; name: string; files: ManualFile[] } | null>(null);

  activeAccount = $derived(this.accounts.accounts.find((a) => a.uuid === this.accounts.active) ?? null);
  activeTasks = $derived(this.tasks.filter((t) => !t.finished));

  #toastId = 0;

  async init() {
    await this.#listen();
    try {
      this.config = await api.getConfig();
      if (this.config.data_dir) await this.reload();
    } catch (e) {
      this.error(message(e));
    }
    this.ready = true;
    if (this.config?.check_updates) this.checkUpdate(true);
  }

  /** The startup announcement of a new version (UpdateAnnouncement.svelte). */
  announce = $state(false);

  /** A version the user chose to skip: not announced again. */
  get skippedVersion(): string | null {
    return localStorage.getItem("natsupak.skip-version");
  }

  skipVersion(v: string) {
    localStorage.setItem("natsupak.skip-version", v);
  }

  /** Looks for a newer release on Gitea and GitHub. `quiet` (the startup
   *  check): no error toast, and a new version is announced in a pop-up. */
  async checkUpdate(quiet = false): Promise<UpdateInfo | null> {
    try {
      this.update = await api.checkUpdate();
      if (quiet && this.update.available && !this.update.ready && this.update.latest !== this.skippedVersion) {
        this.announce = true;
      }
      return this.update;
    } catch (e) {
      if (!quiet) this.error(`Update check failed: ${message(e)}`);
      return null;
    }
  }

  async installUpdate() {
    if (this.updating) return;
    this.updating = true;
    try {
      await api.installUpdate();
      if (this.update) this.update = { ...this.update, ready: true };
      this.info("Update downloaded. Restart Natsupak to use it.", {
        label: "Restart",
        run: () => api.restartToUpdate().catch((e) => this.error(message(e))),
      });
    } catch (e) {
      if (message(e) !== "Cancelled") this.error(`Update failed: ${message(e)}`);
    } finally {
      this.updating = false;
    }
  }

  async reload() {
    // Before listing, so games still running from an earlier session show as running.
    await api.adoptGames().catch(() => []);
    const [instances, accounts] = await Promise.all([api.listInstances(), api.listAccounts()]);
    this.instances = instances;
    this.accounts = accounts;
  }

  async refreshInstances() {
    try {
      this.instances = await api.listInstances();
    } catch (e) {
      this.error(message(e));
    }
  }

  async refreshAccounts() {
    try {
      this.accounts = await api.listAccounts();
    } catch (e) {
      this.error(message(e));
    }
  }

  instance(id: string | undefined): Instance | undefined {
    return this.instances.find((i) => i.id === id);
  }

  /** Replaces one instance in the list (after an edit). */
  put(inst: Instance) {
    const i = this.instances.findIndex((x) => x.id === inst.id);
    if (i >= 0) this.instances[i] = inst;
    else this.instances.push(inst);
  }

  taskFor(instanceId: string): Task | undefined {
    return this.tasks.find((t) => t.instance_id === instanceId && !t.finished);
  }

  openInstanceMenu(e: MouseEvent, inst: Instance) {
    this.instanceMenu = { x: e.clientX, y: e.clientY, inst };
  }

  /** Pages behind and ahead of the current one (the top bar's arrows). */
  history = $state<{ back: Route[]; forward: Route[] }>({ back: [], forward: [] });
  /** How the current page was reached; Back and Forward restore its scroll position. */
  nav = $state<"push" | "back" | "forward">("push");

  go(route: Route) {
    if (sameRoute(route, this.route)) return;
    this.nav = "push";
    this.history = { back: [...this.history.back, this.route].slice(-MAX_HISTORY), forward: [] };
    this.route = route;
  }

  openInstance(id: string, tab: InstanceTab = "mods") {
    this.go({ view: "instance", id, tab });
  }

  /** A page can be returned to unless its instance was deleted meanwhile. */
  #reachable(r: Route): boolean {
    return r.view !== "instance" || this.instances.some((i) => i.id === r.id);
  }

  /** Returns to a page: through history when it is the previous one, so
   *  it comes back where it was left; otherwise opens it. */
  returnTo(route: Route) {
    const prev = this.history.back.at(-1);
    if (prev && prev.view === route.view && prev.id === route.id) this.goBack();
    else this.go(route);
  }

  canGoBack = $derived(this.history.back.some((r) => this.#reachable(r)));
  canGoForward = $derived(this.history.forward.some((r) => this.#reachable(r)));

  goBack() {
    const back = [...this.history.back];
    while (back.length) {
      const r = back.pop()!;
      if (!this.#reachable(r) || sameRoute(r, this.route)) continue;
      this.history = { back, forward: [this.route, ...this.history.forward] };
      this.nav = "back";
      this.route = r;
      return;
    }
  }

  goForward() {
    const forward = [...this.history.forward];
    while (forward.length) {
      const r = forward.shift()!;
      if (!this.#reachable(r) || sameRoute(r, this.route)) continue;
      this.history = { back: [...this.history.back, this.route], forward };
      this.nav = "forward";
      this.route = r;
      return;
    }
  }

  async play(id: string) {
    this.logs = { ...this.logs, [id]: [] };
    const inst = this.instance(id);
    if (inst) inst.state = "preparing";
    try {
      await api.launch(id);
    } catch (e) {
      if (inst) inst.state = "idle";
      this.error(message(e));
    }
  }

  async stop(id: string) {
    try {
      await api.stop(id);
    } catch (e) {
      this.error(message(e));
    }
  }

  info(text: string, action?: Toast["action"]) {
    const id = ++this.#toastId;
    this.toasts.push({ id, kind: "info", text, action });
    setTimeout(() => this.dismiss(id), 6000);
  }

  error(text: string, action?: Toast["action"]) {
    const id = ++this.#toastId;
    this.toasts.push({ id, kind: "error", text, action });
    setTimeout(() => this.dismiss(id), 6000);
  }

  dismiss(id: number) {
    this.toasts = this.toasts.filter((t) => t.id !== id);
  }

  async #listen() {
    await listen<TaskProgress>("task:progress", ({ payload: p }) => {
      const now = performance.now();
      const t = this.tasks.find((x) => x.id === p.id);
      if (!t) {
        this.tasks.unshift({
          ...p,
          started: Date.now(),
          speed: 0,
          finished: false,
          error: null,
          cancelled: false,
          lastBytes: p.done_bytes,
          lastTime: now,
        });
        return;
      }
      const stageChanged = t.stage !== p.stage;
      const dt = (now - t.lastTime) / 1000;
      if (stageChanged) {
        t.speed = 0;
        t.lastBytes = p.done_bytes;
        t.lastTime = now;
      } else if (dt >= 0.5) {
        const instant = Math.max(0, p.done_bytes - t.lastBytes) / dt;
        t.speed = t.speed === 0 ? instant : t.speed * 0.7 + instant * 0.3;
        t.lastBytes = p.done_bytes;
        t.lastTime = now;
      }
      Object.assign(t, p);
    });

    await listen<TaskDone>("task:done", ({ payload: d }) => {
      const t = this.tasks.find((x) => x.id === d.id);
      if (t) {
        t.finished = true;
        t.error = d.error;
        t.cancelled = d.cancelled;
        t.speed = 0;
      }
    });

    await listen<GameStateEvent>("game:state", async ({ payload: s }) => {
      const inst = this.instance(s.instance_id);
      if (inst) inst.state = s.state;
      if (s.state !== "idle") return;
      const name = inst?.config.name ?? s.instance_id;
      if (s.crash_report) {
        const report = s.crash_report;
        this.error(`${name} crashed. A crash report was saved.`, {
          label: "Open report",
          run: () => api.openPath(report),
        });
      } else if (s.error) {
        this.error(`${name}: ${s.error}`, {
          label: "View log",
          run: () => this.openInstance(s.instance_id, "logs"),
        });
      } else if (s.exit_code != null && s.exit_code !== 0) {
        this.error(`${name} exited with code ${s.exit_code}.`, {
          label: "View log",
          run: () => this.openInstance(s.instance_id, "logs"),
        });
      }
      // Playtime and last-played changed on disk.
      try {
        this.put(await api.getInstance(s.instance_id));
      } catch {
        /* instance deleted meanwhile */
      }
    });

    await listen<GameLogEvent>("game:log", ({ payload }) => {
      const prev = this.logs[payload.instance_id] ?? [];
      for (const e of payload.entries) e.seq = ++logSeq;
      let next = prev.concat(payload.entries);
      if (next.length > MAX_LOG_ENTRIES) next = next.slice(next.length - MAX_LOG_ENTRIES);
      this.logs = { ...this.logs, [payload.instance_id]: next };
    });
  }
}

export const app = new AppStore();
