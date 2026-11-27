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
}

export interface Instance {
  id: string;
  dir: string;
  game_dir: string;
  config: InstanceConfig;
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
  size: number;
  modified: number;
}

export interface ModsList {
  dir: string;
  mods: ModEntry[];
}

export type ThemeMode = "system" | "dark" | "light";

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
