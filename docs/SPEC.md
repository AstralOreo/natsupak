# Natsupak — Design Spec (draft v0.1)

Private-use Minecraft launcher in Rust. Compatible with Modrinth (v1) and CurseForge (later).

## 1. Decisions (from Q&A)

| Area | Decision |
|---|---|
| Stack | Tauri 2 (Rust backend) + Svelte + TypeScript frontend |
| Platform | Linux (CachyOS/Arch primary); Windows build since 2026-12-01 (built in CI, not yet tried on a Windows PC) |
| Auth | Microsoft → Xbox → XSTS → Minecraft; multiple accounts; tokens in system keyring (libsecret/KWallet). User registers own Azure app; client ID in config |
| Loaders | Fabric, Forge, NeoForge, Quilt |
| MC versions | All releases (legacy natives/assets/log4j handling required) |
| Mod sources | Modrinth in v1; CurseForge deferred (needs API key) |
| v1 features | Instances, mod browser/installer, modpack import/export (.mrpack), Java management |
| Mod behavior | Dependency resolution, update checker + changelogs, hash verification + shared cache, parallel downloads with progress UI |
| Layout | Left icon rail + main content; dense instance cards (CurseForge-like), modern and clean |
| Theme | Natsupak brand palette by default (light/dark follows the desktop); optional mode that follows the system GTK theme live (colors, accent, dark/light) via the XDG settings portal; all exposed as CSS variables |
| Instance page | Mods, Logs & console, Worlds/screenshots/resource+shader packs, Settings |
| Data dir | Chosen by user on first run (stored in `~/.config/natsupak/config.toml`) |
| Packaging | AppImage + PKGBUILD |
| Linux extras | Wayland, NVIDIA/hybrid GPU env vars, wrappers (prime-run, gamemoderun, mangohud) per instance |
| Layout of repo | Cargo workspace |

## 2. Architecture

```
Natsupak/
├─ Cargo.toml                 (workspace)
├─ crates/
│  ├─ natsu-core/             launch pipeline, version manifests, assets, libraries, natives, Java
│  ├─ natsu-auth/             MS device-code/auth-code flow, Xbox/XSTS/MC, keyring
│  ├─ natsu-loaders/          Fabric/Quilt/Forge/NeoForge install + profile merge
│  ├─ natsu-mods/             Modrinth client, dependency resolver, mrpack import/export, update checker
│  ├─ natsu-download/         parallel queue, hash verify, shared cache, progress events
│  └─ natsu-theme/            XDG portal / GTK color reader
├─ src-tauri/                 Tauri app, IPC commands, event bridge
├─ ui/                        Svelte + TS frontend
├─ docs/
└─ packaging/                 PKGBUILD, AppImage config
```

Core is UI-agnostic so a CLI can reuse it for testing. Tauri commands are thin wrappers; long tasks emit events (`task:progress`, `task:done`, `game:log`).

## 3. Data model

- `config.toml`: data dir, Azure client ID, default Java policy, download concurrency, `theme` (`system` = live GTK colors, the default; `dark`/`light` = built-in CurseForge-style palette).
- Data dir, same as CurseForge's `minecraft/` folder: `Instances/<id>/` (the game folder itself: `instance.toml`, `profileImage`, `mods/`, `saves/`, …), `Install/{versions,libraries,assets,java,natives/<id>}`, `Downloads/` (content-addressed by sha1/sha512; `Downloads/installers/` holds Forge/NeoForge installers), `icons/` (images the user imported to choose from, 512×512 PNGs center-cropped on import, pixel art scaled with hard edges; choosing one copies it to the instance's `profileImage`; a modpack's own icon is written straight into its instance and never added here), `accounts.json` (profile metadata only; tokens in keyring). The old layout (`instances/`, `versions/`, `minecraft/` subfolder, …) is migrated automatically.
- `instance.toml`: name, icon (library file name), group, MC version, `[loader] kind/version` (Forge/NeoForge: full Maven version), Java override, memory, JVM args, env vars, wrapper command, resolution, pre/post hooks, default account, mod lock list, source modpack.

## 4. Launch pipeline

1. Resolve version JSON (inherit/merge for loaders).
2. Download client jar, libraries (rule-filtered by OS/arch), assets index + objects, logging config.
3. Extract natives (legacy `natives` classifiers and modern jars).
4. Pick/download Java runtime matching `javaVersion.majorVersion` (Mojang runtime or Adoptium); per-instance override.
5. Build args (JVM + game, placeholders, Forge/NeoForge module args), refresh account token, spawn with env and wrappers.
6. Stream stdout/stderr to the console tab; detect crash reports.

## 5. Mods

- Modrinth API v2: search, project, versions, hash lookup (`/version_files`).
- Resolver: required deps auto-installed, incompatible/embedded flagged, loader and MC-version filter.
- Update check: bulk hash lookup, shows changelog and version diff; per-mod pin.
- Install into instance `mods/` with enable/disable by `.disabled` suffix.
- Shared cache dedupes jars by hash (hard link/reflink into instance).
- `.mrpack` import and export (modrinth.index.json, overrides/).

## 6. UI

Left rail: Home, Instances, Browse, Downloads, Accounts, Settings.
- **Home**: recent instances, quick play, last played, no news feed.
- **Instances**: dense card grid / list toggle, groups, search, sort, context menu.
- **Instance detail**: header (icon, version, loader, play/stop, playtime) + tabs Mods | Logs | Content (worlds, screenshots, resource/shader packs) | Settings.
- **Browse**: Modrinth search with facets (loader, version, category, env), result cards, project page with versions/changelogs/gallery; "install to…" instance picker.
- **Downloads**: global queue with speed, ETA, pause/cancel.
- **Accounts**: multi-account list, active account, add/remove.
- Layout modeled on the CurseForge app: icon rail, My Instances / Browse Mods header tabs, square instance tiles with hover Play, instance page with banner + Mods | Resource Packs | Shaders | Worlds | Screenshots | Logs tabs and a mod table with enable switches.
- Theming via CSS variables (`--surface`, `--accent`, …) derived from the GTK theme's `@define-color`s (theme CSS + user `gtk-3.0`/`gtk-4.0` overrides such as Noctalia/Matugen) and the portal's color scheme/accent; live update on change. Dense spacing scale, 13px base. No command palette or keyboard-shortcut system in v1.

## 6a. Confirmed details

- Instance icons: user-uploaded images (PNG/JPG/WebP), stored in the instance folder and resized to a thumbnail.
- Launcher stays open while the game runs; the console tab shows live output.
- Playtime and last-played tracked per instance (in `instance.toml`) and shown on cards and the detail header.
- Mockups of the main screens (Home, Instances, Instance detail, Browse, Downloads, Accounts, Settings) are produced before M6.

## 7. Milestones

1. M1 core: manifests, download queue, launch vanilla with offline dev account.
2. M2 auth: MS login, keyring, multi-account.
3. M3 loaders: Fabric/Quilt then Forge/NeoForge. ✅ Profiles `versions/<mc>-<kind>-<ver>/` inherit from vanilla (merged like the vanilla launcher, child libraries replacing parent ones by group:artifact:classifier); Forge/NeoForge installers (legacy `versionInfo`, spec 0/1 with processors) run headless. Verified to the main menu: Fabric/Quilt/NeoForge 1.21.1, Forge 1.20.1, 1.12.2, 1.7.10.
4. M4 mods: Modrinth browse/install/deps/updates. ✅ Required dependencies are installed and incompatible ones refused. Updates come from a bulk hash lookup and never move a file to a less stable channel. Per-file pins, `.disabled` toggling, and a shared cache of hard links by SHA-1.
5. M5 modpacks: mrpack import/export. ✅ `natsu-mods::mrpack`. Import resolves the loader to its full build and refuses paths that escape the game folder, skips server-only files, and removes the half-made instance on failure. Export links content Modrinth knows by hash and bundles the rest plus the chosen folders. Round-trip checked against Fabulously Optimized 6.5.0 (identical index). Completed 2026-11-27: modpacks install straight from Browse/Project (versions list, "Install as instance"), the source pack is recorded in `instance.toml`, and export writes per-file `env`. CurseForge `manifest.json` import stays deferred with CurseForge.
6. M6 UI polish, GTK theme sync, Linux GPU/wrapper options. Implemented 2026-11-27; awaiting the user's review in the app. Theme modes: **Natsupak** (default; brand palette, light/dark following the desktop), Desktop colors (live GTK), and the brand palette forced dark or light. Per-instance GPU choice from `/sys/class/drm` (NVIDIA PRIME offload variables or Mesa `DRI_PRIME=pci-…`). Missing wrappers are greyed out and block the launch with a clear error. Copy buttons replace text selection for errors and paths. Mockups were skipped by the user's choice; polish is done directly in the app.
7. M7 packaging: PKGBUILD, AppImage. ✅ 2026-11-27. `cd ui && npm run tauri -- build --bundles appimage` gives a 113 MiB AppImage that opens a window (Hyprland class `natsupak`). `makepkg -f` on a scratch copy of `packaging/arch/` builds `natsupak-git` (7.3 MB; binary, desktop file, hicolor icons, Unlicense and Fredoka OFL licenses; no missing libraries). Not tested: installing the package, running the AppImage on another distro.

## 8. Open items

- ~~Azure app registration walkthrough~~ → [AZURE.md](AZURE.md). Minecraft API access still needs Mojang approval of your app ID.
- CurseForge: API key and `manifest.json` import deferred.
- ~~Mockups to be produced before M6~~ skipped (user decision, 2026-11-27): the screens already existed and polish happens in the app.
- Offline dev account exists only for testing; not a user-facing mode.
