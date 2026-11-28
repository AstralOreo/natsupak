# Project memory

## Purpose
Natsupak: a Minecraft launcher for Linux, for private use (CachyOS/Arch is the main target). The full design is in `docs/SPEC.md`, and the Azure app setup is in `docs/AZURE.md`.

## Stack (verified 2026-11-27)
- Rust workspace, edition 2024, resolver 3. Toolchain: rustc/cargo 1.100.0 (Arch).
- Desktop: Tauri 2 (`src-tauri/`, crate `natsupak`, id `dev.natsupak.app`), frontend Svelte 5 + TypeScript + Vite 8 (`ui/`).
- Key crates: reqwest (rustls), tokio, secret-service (keyring), zip, clap, wiremock (tests).

## Layout
- `crates/natsu-core`: launch pipeline, manifests, assets, libraries, natives, Java, config.
- `crates/natsu-auth`: Microsoft → Xbox → XSTS → Minecraft auth, with tokens stored in the Secret Service keyring.
- `crates/natsu-loaders`: Fabric/Quilt/Forge/NeoForge install and profile merge.
- `crates/natsu-mods`: Modrinth client (`modrinth.rs`), instance content handling (`content.rs`) and `.mrpack` import/export (`mrpack.rs`).
- `crates/natsu-download`: parallel download queue, hash checks, cache.
- `crates/natsu-theme`: reads GTK/XDG portal colours.
- `crates/natsu-cli`: developer CLI (`natsu`) built on the core.
- `src-tauri/`: Tauri IPC commands. `modrinth.rs::run_task` is the shared runner for cancellable download tasks (emits `task:progress`/`task:done`), and `modpacks.rs` holds the pack commands. `ui/`: the Svelte frontend.

## Commands
- Tests: `cargo test --workspace` (2026-11-27: 59 passed, 1 ignored). Clippy is clean. Lint: `cargo clippy --workspace --all-targets`.
- CLI against a throwaway data folder: `NATSU_DATA_DIR=<dir> target/debug/natsu …`.
- CLI: `cargo run -p natsu-cli -- <cmd>` (see README).
- Desktop: `cd ui && npm install && npm run tauri dev`. Release build: `npm run tauri build` → `target/release/natsupak`.
- UI type check: `cd ui && npm run check`.

## Decisions and conventions
- The core does not depend on the UI. Tauri commands are thin wrappers around it.
- Tokens live only in the keyring. `accounts.json` holds profile metadata only.
- Loader profiles are stored at `versions/<mc>-<loader>-<ver>/` and inherit from the vanilla version.
- With zlib-ng (CachyOS, Fedora 40+), Forge checksum mismatches are expected. The launcher logs a warning and continues.
- CurseForge support is deferred because it needs an API key.
- Name: the project is **Natsupak** everywhere (config `~/.config/natsupak`, keyring application `natsupak`). The old `natsu-launcher` migration shims were removed on 2026-11-27, at the user's request, after checking that no legacy config or keyring entries were left.
- Branding (2026-11-27, from the user's `Natsupak Logo.html` design board):
  - App/window icon and rail logo: the "N monogram" (`ui/public/logo.svg`, pink colourway), centred on the N itself with the tail ignored. The PNGs in `src-tauri/icons/` are rendered from it with `rsvg-convert`.
  - Mascot + "Natsu**pak**" wordmark lockup on the first-run screen (`ui/src/assets/mascot.webp`, 512px).
  - Font: Fredoka (variable, latin subset, SIL OFL; `ui/src/assets/fonts/`) for h1–h3, `.btn`, tabs and `.brand`. Body text stays on the system font.
  - Brand palette: cream `#fbf1e8`, pink `#f6c6b8`, brown `#3b2420`, red `#c0283a`, light red `#f6a1a8`.
- Theme (user decision, 2026-11-27, "brand by default"):
  - `ThemeMode::Natsupak` is the default (brand palette; light/dark follows the desktop). `System` = live GTK colors. `Dark`/`Light` = the brand palette forced.
  - Dark accent is pink `#f6c6b8` on brown ink; light accent is brown `#3b2420` on cream. Red is reserved for danger and the wordmark.
  - The user's own config was switched from `system` to `natsupak` (backup in the session scratchpad).
- Global Minecraft settings (user decision, 2026-11-27: launch defaults **and** in-game options, live inheritance):
  - `Config.game: GameDefaults` (`[game]` in config.toml): Java path + JVM args, memory, wrapper/GPU/env, window size.
  - `InstanceConfig.overrides` holds per-group flags (java, memory, launch, window). An overridden group replaces the global group as a whole. Files without flags infer them: a group counts as overridden if it differs from the old built-in defaults.
  - `Instance::resolved(&defaults)` gives the effective settings for a launch. It is never saved; playtime is recorded on a freshly loaded instance.
  - In-game options: `<data>/options.txt` template (`natsu_core::options`), copied into new instances by `Instance::create`. Modpack overrides still win because they are extracted afterwards. Settings edits curated keys (`ui/src/lib/gameoptions.ts`) or copies all options from an instance.
  - UI: `GameSettings.svelte` is shared by Settings → Minecraft and the instance Settings tab (override switches + summaries of the global values); `GameOptionsEditor.svelte`.
- CurseForge (paused, 2026-11-27): the key cannot search (403 on `/v1/mods/search` only); the user chose to wait for a new key. The user supplied an API key, stored **only** in `~/.config/natsupak/config.toml` as `curseforge_api_key` (file mode 600; `Config::save()` now re-applies `0o600` on every write, after a 2026-11-28 finding that the file was 644). Never put it in the repo or notes. Files whose authors disabled third-party distribution are not fetched by building CDN URLs; plan to fall back to manual browser download (the Prism approach).
- Launch options: `natsu_core::system` lists GPUs (sysfs + `pci.ids`) and finds programs on PATH. `InstanceConfig.gpu` is a PCI slot, turned into env vars at launch (instance `env` overrides them). `build_command` refuses to start when the first wrapper word or a known wrapper (`KNOWN_WRAPPERS`) is missing, and reports an absent GPU as `GameCommand.warnings`.
- Copying: `CopyButton.svelte` is the way to make text copyable (toasts, download errors, sign-in errors, settings paths). Text selection stays limited to mod names and logs.
- Native feel (user requirement, 2026-11-27): no browser behaviour.
  - Devtools are off in all builds (`devtools: false` in `tauri.conf.json`).
  - `ui/src/lib/native.ts` blocks the webview context menu (except in text fields), browser shortcuts (inspector, reload, print, find, source, zoom, history, select-all outside fields), dragging images and links, and Ctrl+wheel zoom.
  - Text is selectable **only** in mod names (`ModsTab`), the log console and form fields, via the `.selectable` class. Don't add `.selectable` elsewhere; offer a Copy button instead.
- WebKitGTK DMA-BUF rendering is left on (since 2026-11-27); forcing it off made scrolling laggy. `WEBKIT_DISABLE_DMABUF_RENDERER=1` is the documented fallback for a blank window.
- `.mrpack` import refuses index paths that are absolute or contain `..`, and skips override entries that escape the folder or are symlinks. It only uses HTTPS download URLs, verified by SHA-1. Export leaves out disabled files and writes each linked file's `env` from the Modrinth project's client/server sides (omitted when either is unknown). `instance.toml` has `[source]` (`PackSource`: pack name/version, plus Modrinth project/version ids when installed from Modrinth); the settings save keeps it. `mrpack::install_version` downloads a pack version into the content cache and imports it (Project page → Install as instance; CLI `natsu pack install <version-id>`).

- Data layout (2026-11-28, user request: identical to CurseForge's `~/Documents/curseforge/minecraft/`): `Instances/<id>/` is the game folder (`Instance::game_dir()` = `dir`) holding `instance.toml` and `profileImage`; `Install/{versions,libraries,assets,java,natives/<id>}`; `Downloads/` = cache; `icons/` = imported-image library. `DataDir::new` migrates the old layout (`migrate_layout`) and `Instance::load` moves a legacy `minecraft/` subfolder up. `LAUNCHER_ENTRIES` are hidden from the modpack export list. Known difference: CurseForge uses `minecraftinstance.json` and folder names = display names; we keep `instance.toml` and slug ids.
- Icons: choosing a library icon copies it to `<instance>/profileImage` (`icons::apply_icon`); `config.icon` only remembers the library name. Older instances migrate lazily (`migrate_icon`). The `icons/` library is **only** images the user imported to choose from — a Modrinth pack's own icon (`icons::set_icon_from_bytes`, called from `pack_install`) is encoded straight into the instance's `profileImage` and never added to the library (user decision, 2026-11-28: "I just need them installed locally on the modpack").

## Git
- Remote `origin`: https://gitea.natsuchan.net/alexys/Natsupak (renamed from NatsuLauncher on 2026-11-27). Branch: `main` (the remote also has a `develop` branch). The local folder is still `~/Projects/NatsuLauncher`; renaming it is pending.
- Commit and push at the end of every work cycle (see CLAUDE.md).

## Unknown / unverified
- M1–M5 are marked ✅ in the spec; M6 is implemented but awaiting the user's review. The import/export dialogs have not been clicked through in the running desktop app (they type-check and build), and no imported pack has been launched yet.
- Packaging (M7, untested as of 2026-11-27): `packaging/arch/PKGBUILD` (`natsupak-git`, builds with `tauri build --no-bundle` so the frontend is embedded), `packaging/linux/natsupak.desktop`, and the AppImage target in `tauri.conf.json`. Licence: Unlicense (`LICENSE`, switched from MIT on 2026-11-27 to match the GitHub repo); the Fredoka font is OFL.

- UI conventions: settings lists use `.set-head`/`.set-row` (label left, control right) from `app.css`; do not name a component class `.icon` (it collides with `btn icon`). Mod jar metadata is cached in `src-tauri/src/mods.rs` (`JAR_CACHE`, keyed by path, size, mtime).
