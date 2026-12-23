// Mirrors of the Rust DTOs (snake_case, as serde emits them).

export type RunState = "idle" | "preparing" | "running";

export interface JavaSettings {
  path: string | null;
  min_memory_mb: number | null;
  max_memory_mb: number;
  extra_args: string[];
}

export interface Resolution {
  width: number;
  height: number;
}

export type LoaderKind = "fabric" | "quilt" | "forge" | "neoforge";

/** Mod loader; `version` is the full Maven version for Forge/NeoForge. */
export interface Loader {
  kind: LoaderKind;
  version: string;
}

export interface LoaderVersion {
  version: string;
  display: string;
  stable: boolean;
  recommended: boolean;
}

export interface IconInfo {
  /** File name in the data folder's icons/; what instance.toml stores. */
  name: string;
  path: string;
  version: number;
}

export interface InstanceConfig {
  name: string;
  icon: string | null;
  group: string | null;
  minecraft_version: string;
  loader: Loader | null;
  default_account: string | null;
  wrapper: string | null;
  playtime_secs: number;
  last_played: number | null;
  java: JavaSettings;
  resolution: Resolution | null;
  env: Record<string, string>;
  /** PCI address of the GPU to render on; the default GPU when unset. */
  gpu?: string | null;
  overrides?: Overrides | null;
  /** The modpack this instance was imported from. */
  source?: { name: string; version: string; project_id?: string; version_id?: string } | null;
}

export interface Gpu {
  slot: string;
  vendor: string;
  name: string | null;
  driver: string | null;
  default: boolean;
}

export interface SystemInfo {
  /** Wrapper command → installed. */
  wrappers: Record<string, boolean>;
  /** Default GPU first. */
  gpus: Gpu[];
  /** Installed memory in MB (0 when unknown). */
  memory_mb: number;
}

/** Setting groups an instance sets itself instead of following the globals. */
export interface Overrides {
  java: boolean;
  memory: boolean;
  launch: boolean;
  window: boolean;
}

/** Global launch settings (Settings → Minecraft). */
export interface GameDefaults {
  java: JavaSettings;
  wrapper?: string | null;
  gpu?: string | null;
  env: Record<string, string>;
  resolution?: Resolution | null;
}

/** The in-game options.txt template for new instances. */
export interface GameOptions {
  exists: boolean;
  values: Record<string, string>;
}

export interface Instance {
  id: string;
  dir: string;
  game_dir: string;
  config: InstanceConfig;
  /** Effective overrides (inferred for instances saved before they existed). */
  overrides: Overrides;
  icon_path: string | null;
  icon_version: number;
  state: RunState;
}

export interface Config {
  data_dir: string | null;
  azure_client_id: string | null;
  download_concurrency: number;
  dev_offline_account: string | null;
  config_path: string;
  /** Discord Rich Presence switched on. */
  discord_presence: boolean;
  /** The user's own Discord application id, if set. */
  discord_app_id: string | null;
  /** Presence can work (an application id is known). */
  discord_available: boolean;
  /** Look for a newer Natsupak release at startup. */
  check_updates: boolean;
}

/** The newest Natsupak release on Gitea (src-tauri/src/update.rs). */
export interface UpdateInfo {
  current: string;
  latest: string;
  available: boolean;
  notes: string;
  url: string;
  published: string | null;
  /** appimage/installer: updates itself; manual: download from the release page. */
  method: "appimage" | "installer" | "manual";
  asset: string | null;
  size: number | null;
  /** Downloaded, waiting for a restart. */
  ready: boolean;
  /** Where the newest release was found. */
  source: "gitea" | "github";
}

/** What Discord shows (see src-tauri/src/discord.rs). */
export interface Presence {
  details: string;
  state?: string | null;
  /** https image (project icon) or asset key; the logo when absent. */
  image?: string | null;
  image_text?: string | null;
  small_image?: string | null;
  small_text?: string | null;
  /** Unix ms; Discord shows the elapsed time. */
  start?: number | null;
  playing?: boolean;
  /** [label, https URL], at most two. */
  buttons?: [string, string][];
}

export interface Account {
  uuid: string;
  username: string;
  skin_url: string | null;
  added_at: number;
  last_used: number | null;
}

export interface AccountsFile {
  active: string | null;
  accounts: Account[];
}

export interface LoginCode {
  user_code: string;
  verification_uri: string;
  message: string;
  expires_in: number;
}

export interface VersionInfo {
  id: string;
  kind: "release" | "snapshot" | "old_beta" | "old_alpha" | string;
  release_time: string;
}

export interface VersionList {
  latest_release: string;
  latest_snapshot: string;
  versions: VersionInfo[];
}

export type LogLevel = "trace" | "debug" | "info" | "warn" | "error" | "fatal" | "unknown";

export interface LogEntry {
  level: LogLevel;
  timestamp: number | null;
  thread: string | null;
  logger: string | null;
  text: string;
  stream: "stdout" | "stderr";
  /** Numbered by the launcher as lines arrive (stable list key, counts new lines). */
  seq?: number;
}

export interface TaskProgress {
  id: number;
  instance_id: string;
  title: string;
  stage: string;
  done_files: number;
  total_files: number;
  done_bytes: number;
  total_bytes: number;
}

export interface TaskDone {
  id: number;
  instance_id: string;
  error: string | null;
  cancelled: boolean;
}

export interface GameStateEvent {
  instance_id: string;
  state: RunState;
  exit_code: number | null;
  crash_report: string | null;
  error: string | null;
}

export interface GameLogEvent {
  instance_id: string;
  entries: LogEntry[];
}

export interface FileEntry {
  name: string;
  path: string;
  modified: number;
  size: number;
}

export interface Content {
  worlds: FileEntry[];
  screenshots: FileEntry[];
  resource_packs: FileEntry[];
  shader_packs: FileEntry[];
  dirs: { worlds: string; screenshots: string; resource_packs: string; shader_packs: string };
}

export type ModLoader = LoaderKind;

export interface ModEntry {
  file: string;
  path: string;
  enabled: boolean;
  name: string;
  version: string | null;
  authors: string[];
  description: string | null;
  loader: ModLoader | null;
  /** PNG data URL. */
  icon: string | null;
  /** From the jar (Fabric/Quilt). */
  env: ModEnv | null;
  /** The mod's id (and ids it provides), and the ids of mods it requires. */
  ids: string[];
  requires: string[];
  size: number;
  modified: number;
}

export type ModEnv = "client" | "server" | "both";

/** A file under the instance's `config/` or `defaultconfigs/` (src-tauri/src/configs.rs). */
export interface ConfigFile {
  /** Relative to the game folder, `/`-separated. */
  path: string;
  size: number;
  /** Milliseconds since the epoch. */
  modified: number;
}

export interface ConfigText {
  text: string;
  modified: number;
}

export interface ModsList {
  dir: string;
  mods: ModEntry[];
}

export type ThemeMode = "natsupak" | "system" | "dark" | "light";

/** Desktop GTK theme colors (CSS strings); missing fields keep built-ins. */
export interface SystemTheme {
  scheme: "dark" | "light" | null;
  bg: string | null;
  fg: string | null;
  card: string | null;
  sidebar: string | null;
  accent: string | null;
  accent_fg: string | null;
  danger: string | null;
  success: string | null;
  gtk_theme: string | null;
  sources: string[];
}

// Modrinth ------------------------------------------------------------------

export type ProjectType = "mod" | "modpack" | "resourcepack" | "shader" | "datapack" | "plugin" | "other";
export type SortIndex = "relevance" | "popularity" | "downloads" | "follows" | "newest" | "updated";

export type Source = "modrinth" | "curseforge" | "gitea";

export interface SearchQuery {
  source?: Source;
  query: string;
  project_type: ProjectType | null;
  categories: string[];
  loaders: string[];
  game_version: string | null;
  sort: SortIndex;
  offset: number;
  limit: number;
}

export interface SearchHit {
  project_id: string;
  slug: string | null;
  title: string;
  description: string;
  author: string;
  icon_url: string | null;
  downloads: number;
  follows: number;
  project_type: ProjectType;
  categories: string[];
  display_categories: string[];
  versions: string[];
  date_modified: string | null;
  featured_gallery: string | null;
}

export interface SearchResults {
  hits: SearchHit[];
  offset: number;
  limit: number;
  total_hits: number;
}

export interface GalleryImage {
  url: string;
  featured: boolean;
  title: string | null;
  description: string | null;
}

export interface Project {
  id: string;
  slug: string;
  title: string;
  description: string;
  body: string;
  icon_url: string | null;
  project_type: ProjectType;
  downloads: number;
  followers: number;
  categories: string[];
  loaders: string[];
  game_versions: string[];
  gallery: GalleryImage[];
  source_url: string | null;
  issues_url: string | null;
  wiki_url: string | null;
  discord_url: string | null;
  license: { id: string; name: string; url: string | null } | null;
  updated: string | null;
  published: string | null;
  author: string | null;
  /** Page for "open in browser" when not on modrinth.com (Gitea). */
  web_url?: string | null;
}

export interface VersionFile {
  url: string;
  filename: string;
  hashes: { sha1: string; sha512: string | null };
  primary: boolean;
  size: number;
}

export interface ModrinthVersion {
  id: string;
  project_id: string;
  name: string;
  version_number: string;
  changelog: string | null;
  dependencies: { version_id: string | null; project_id: string | null; dependency_type: string }[];
  game_versions: string[];
  version_type: "release" | "beta" | "alpha" | string;
  loaders: string[];
  date_published: string;
  downloads: number;
  files: VersionFile[];
}

export interface Category {
  name: string;
  project_type: string;
  header: string;
  /** Display name when `name` is an id (CurseForge). */
  label?: string;
}

export interface InstalledContent {
  file: string;
  folder: "mods" | "resourcepacks" | "shaderpacks";
  kind: ProjectType;
  enabled: boolean;
  sha1: string;
  project_id: string | null;
  version_id: string | null;
  version_number: string | null;
  pinned: boolean;
  /** No updates, enabling/disabling or removal until unlocked. */
  locked: boolean;
  env: ModEnv | null;
  /** Project icon from Modrinth/Gitea/CurseForge, for jars without one. */
  icon_url: string | null;
  /** CurseForge project id, when only CurseForge knows the file. */
  curseforge_id: number | null;
}

export interface ContentUpdate {
  file: string;
  folder: "mods" | "resourcepacks" | "shaderpacks";
  project_id: string;
  title: string;
  icon_url: string | null;
  current: string | null;
  latest: ModrinthVersion;
}

export interface InstallRequest {
  project_id: string;
  version_id: string | null;
}

export interface InstallReport {
  installed: {
    project_id: string;
    title: string;
    version_number: string;
    file: string;
    dependency: boolean;
    updated: boolean;
  }[];
  notes: string[];
}

// Modpacks (.mrpack, CurseForge .zip)

export interface ImportReport {
  instance_id: string;
  name: string;
  minecraft: string;
  loader: Loader | null;
  downloaded: number;
  overrides: number;
  /** Server-only files left out. */
  skipped: string[];
  /** CurseForge files whose authors disabled third-party downloads: "name — page URL". */
  unavailable: string[];
  /** The same files, to pick up from the browser's downloads. */
  manual: ManualFile[];
}

export interface ManualFile {
  name: string;
  title: string;
  page: string;
  sha1: string | null;
  size: number;
  folder: string;
}

/** One entry of the game folder in the export tree. */
export interface ExportEntry {
  /** Relative to the game folder, "/"-separated. */
  path: string;
  name: string;
  is_dir: boolean;
  has_children: boolean;
  /** Ticked by the recommended preset (top level only). */
  suggested: boolean;
}

export type ExportFormat = "mrpack" | "curseforge" | "zip";

export interface ExportReport {
  linked: number;
  overrides: number;
}

export interface PackExport {
  id: string;
  path: string;
  format: ExportFormat;
  name: string;
  version: string;
  /** MB; CurseForge formats only. */
  recommendedRam: number | null;
  include: string[];
}

export interface CurseForgeStatus {
  /** A key is available: the user's own or the built-in one. */
  has_key: boolean;
  /** The user saved a key of their own. */
  own_key: boolean;
}

export interface GiteaStatus {
  url: string | null;
  topic: string;
  owner: string | null;
  has_token: boolean;
}

export interface GiteaTest {
  user: string | null;
  mods: number;
}

export interface GiteaUploadInfo {
  repo: string;
  title: string;
  description: string;
  version: string;
  loaders: string[];
  game_versions: string[];
  owner: string;
  server: string;
}

export interface GiteaPublish {
  repo: string;
  title: string;
  description: string;
  private: boolean;
  kind: ProjectType;
  version_number: string;
  version_type: "release" | "beta" | "alpha";
  loaders: string[];
  game_versions: string[];
  changelog: string;
  dependencies: { project_id: string; version_id: string | null; dependency_type: string }[];
}

export interface GiteaPublished {
  project_id: string;
  version_id: string;
  version_number: string;
  html_url: string;
  created_repo: boolean;
}

/** Ids of projects that live on the Gitea source. */
export const isGitea = (id: string | null | undefined) => !!id && id.startsWith("gitea:");
export const isCurseForge = (id: string | null | undefined) => !!id && id.startsWith("curseforge:");
