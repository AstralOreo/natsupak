// Typed wrappers around Tauri commands. Top-level argument names are
// camelCase on this side; Tauri maps them to the Rust snake_case params.

import { invoke } from "@tauri-apps/api/core";
import type {
  ConfigFile,
  ConfigText,
  Category,
  ManualFile,
  GiteaPublish,
  GiteaPublished,
  GiteaStatus,
  CurseForgeStatus,
  Source,
  GiteaTest,
  GiteaUploadInfo,
  ContentUpdate,
  InstallReport,
  InstallRequest,
  InstalledContent,
  ModrinthVersion,
  Project,
  SearchQuery,
  SearchResults,
  Account,
  AccountsFile,
  Config,
  UpdateInfo,
  Content,
  ExportEntry,
  GameDefaults,
  GameOptions,
  ExportReport,
  IconInfo,
  ImportReport,
  Instance,
  InstanceConfig,
  Loader,
  LoaderKind,
  LoaderVersion,
  LoginCode,
  ModsList,
  SystemInfo,
  PackExport,
  Presence,
  SystemTheme,
  ThemeMode,
  VersionList,
} from "./types";

export const api = {
  getConfig: () => invoke<Config>("get_config"),
  setCheckUpdates: (enabled: boolean) => invoke<Config>("set_check_updates", { enabled }),
  checkUpdate: () => invoke<UpdateInfo>("check_update"),
  installUpdate: () => invoke<void>("install_update"),
  restartToUpdate: () => invoke<void>("restart_to_update"),
  discordSetActivity: (presence: Presence | null) => invoke<void>("discord_set_activity", { presence }),
  setDiscord: (enabled: boolean, appId: string | null) => invoke<Config>("set_discord", { enabled, appId }),
  defaultDataDir: () => invoke<string>("default_data_dir"),
  setDataDir: (path: string) => invoke<Config>("set_data_dir", { path }),
  saveSettings: (s: { azureClientId: string | null; downloadConcurrency: number; devOfflineAccount: string | null }) =>
    invoke<Config>("save_settings", s),
  listVersions: () => invoke<VersionList>("list_versions"),
  openPath: (path: string) => invoke<void>("open_path", { path }),
  openUrl: (url: string) => invoke<void>("open_url", { url }),
  /** Fetches the instance's mod icons and sides again. */
  instanceRefresh: (id: string) => invoke<void>("instance_refresh", { id }),
  /** Restores a modpack's files; `path` for packs imported from a file (error `needs-pack-file`). */
  packRepair: (id: string, path: string | null) =>
    invoke<{ checked: number; restored: string[]; kept_locked: string[] }>("pack_repair", { id, path }),
  /** In-app project id for a Modrinth/CurseForge project link, else the URL for the browser. */
  resolveLink: (url: string) => invoke<{ project: string | null; url: string }>("resolve_link", { url }),

  listInstances: () => invoke<Instance[]>("list_instances"),
  /** Re-attaches to games an earlier Natsupak started; returns their ids. */
  adoptGames: () => invoke<string[]>("adopt_games"),
  getInstance: (id: string) => invoke<Instance>("get_instance", { id }),
  createInstance: (n: { name: string; version: string; group: string | null; loader: Loader | null; icon: string | null }) =>
    invoke<Instance>("create_instance", n),
  updateInstance: (id: string, config: InstanceConfig) => invoke<Instance>("update_instance", { id, config }),
  deleteInstance: (id: string) => invoke<void>("delete_instance", { id }),
  setInstanceGroup: (id: string, group: string | null) => invoke<Instance>("set_instance_group", { id, group }),
  cloneInstance: (id: string, name: string) => invoke<Instance>("clone_instance", { id, name }),
  exportLogs: (id: string, path: string) => invoke<number>("export_logs", { id, path }),
  setInstanceIcon: (id: string, icon: string | null) => invoke<Instance>("set_instance_icon", { id, icon }),
  listIcons: () => invoke<IconInfo[]>("list_icons"),
  importIcon: (source: string) => invoke<IconInfo>("import_icon", { source }),
  deleteIcon: (name: string) => invoke<void>("delete_icon", { name }),
  listLoaderVersions: (kind: LoaderKind, minecraft: string) =>
    invoke<LoaderVersion[]>("list_loader_versions", { kind, minecraft }),
  listContent: (id: string) => invoke<Content>("list_content", { id }),
  listMods: (id: string) => invoke<ModsList>("list_mods", { id }),
  /** Copies .jar files from the computer into the instance's mods folder. */
  addModFiles: (id: string, paths: string[]) =>
    invoke<{ added: string[]; skipped: [string, string][] }>("add_mod_files", { id, paths }),
  configList: (id: string) => invoke<ConfigFile[]>("config_list", { id }),
  configRead: (id: string, path: string) => invoke<ConfigText>("config_read", { id, path }),
  /** `expected`: the modification time it was opened with; null overwrites. Rejects with "changed-on-disk". */
  configWrite: (id: string, path: string, text: string, expected: number | null) =>
    invoke<number>("config_write", { id, path, text, expected }),
  setModEnabled: (id: string, file: string, enabled: boolean) =>
    invoke<string>("set_mod_enabled", { id, file, enabled }),

  launch: (id: string) => invoke<number>("launch_instance", { id }),
  stop: (id: string) => invoke<void>("stop_instance", { id }),
  cancelTask: (id: number) => invoke<void>("cancel_task", { id }),

  getGameDefaults: () => invoke<GameDefaults>("get_game_defaults"),
  setGameDefaults: (game: GameDefaults) => invoke<GameDefaults>("set_game_defaults", { game }),
  getGameOptions: () => invoke<GameOptions>("get_game_options"),
  setGameOptions: (changes: Record<string, string | null>) => invoke<GameOptions>("set_game_options", { changes }),
  captureGameOptions: (id: string) => invoke<GameOptions>("capture_game_options", { id }),
  clearGameOptions: () => invoke<GameOptions>("clear_game_options"),
  systemInfo: () => invoke<SystemInfo>("system_info"),
  getTheme: () => invoke<{ mode: ThemeMode; system: SystemTheme | null }>("get_theme"),
  setThemeMode: (mode: ThemeMode) => invoke<void>("set_theme_mode", { mode }),

  giteaStatus: () => invoke<GiteaStatus>("gitea_status"),
  /** token: null keeps the stored one, "" removes it. */
  giteaSave: (url: string | null, topic: string | null, owner: string | null, token: string | null) =>
    invoke<GiteaStatus>("gitea_save", { url, topic, owner, token }),
  giteaTest: () => invoke<GiteaTest>("gitea_test"),
  curseforgeStatus: () => invoke<CurseForgeStatus>("curseforge_status"),
  curseforgeSave: (key: string) => invoke<CurseForgeStatus>("curseforge_save", { key }),
  curseforgeTest: () => invoke<number>("curseforge_test"),
  giteaUploadInfo: (id: string, file: string) => invoke<GiteaUploadInfo>("gitea_upload_info", { id, file }),
  giteaUpload: (id: string, file: string, publish: GiteaPublish) =>
    invoke<GiteaPublished>("gitea_upload", { id, file, publish }),

  modrinthSearch: (query: SearchQuery) => invoke<SearchResults>("modrinth_search", { query }),
  modrinthProject: (id: string) => invoke<Project>("modrinth_project", { id }),
  modrinthVersions: (id: string, loaders: string[] = [], gameVersions: string[] = []) =>
    invoke<ModrinthVersion[]>("modrinth_versions", { id, loaders, gameVersions }),
  modrinthCategories: (source: Source = "modrinth") => invoke<Category[]>("modrinth_categories", { source }),
  modrinthVersion: (id: string) => invoke<ModrinthVersion>("modrinth_version", { id }),
  contentList: (id: string) => invoke<InstalledContent[]>("content_list", { id }),
  contentUpdates: (id: string) => invoke<ContentUpdate[]>("content_updates", { id }),
  contentInstall: (id: string, requests: InstallRequest[], title: string) =>
    invoke<InstallReport>("content_install", { id, requests, title }),
  contentRemove: (id: string, folder: string, file: string) => invoke<void>("content_remove", { id, folder, file }),
  contentSetPinned: (id: string, folder: string, file: string, pinned: boolean) =>
    invoke<void>("content_set_pinned", { id, folder, file, pinned }),
  contentSetLocked: (id: string, folder: string, file: string, locked: boolean) =>
    invoke<void>("content_set_locked", { id, folder, file, locked }),
  packImport: (path: string, name: string | null = null) => invoke<ImportReport>("pack_import", { path, name }),
  packFetchManual: (id: string, files: ManualFile[]) => invoke<string[]>("pack_fetch_manual", { id, files }),
  packInstall: (versionId: string, title: string) => invoke<ImportReport>("pack_install", { versionId, title }),
  packExportEntries: (id: string, dir: string | null = null) => invoke<ExportEntry[]>("pack_export_entries", { id, dir }),
  packExport: (e: PackExport) => invoke<ExportReport>("pack_export", { ...e }),

  listAccounts: () => invoke<AccountsFile>("list_accounts"),
  loginBrowser: () => invoke<Account>("login_browser"),
  startLogin: () => invoke<LoginCode>("start_login"),
  completeLogin: () => invoke<Account>("complete_login"),
  cancelLogin: () => invoke<void>("cancel_login"),
  setActiveAccount: (uuid: string) => invoke<Account>("set_active_account", { uuid }),
  removeAccount: (uuid: string) => invoke<Account>("remove_account", { uuid }),
};

/** Commands reject with the backend's message string. */
export function message(e: unknown): string {
  return typeof e === "string" ? e : e instanceof Error ? e.message : String(e);
}
