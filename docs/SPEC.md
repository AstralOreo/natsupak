# NatsuLauncher — Design Spec (draft v0.1)

Private-use Minecraft launcher in Rust. Compatible with Modrinth (v1) and CurseForge (later).

## 1. Decisions (from Q&A)

| Area | Decision |
|---|---|
| Stack | Tauri 2 (Rust backend) + Svelte + TypeScript frontend |
| Platform | Linux only (CachyOS/Arch primary) |
| Auth | Microsoft → Xbox → XSTS → Minecraft; multiple accounts; tokens in system keyring (libsecret/KWallet). User registers own Azure app; client ID in config |
| Loaders | Fabric, Forge, NeoForge, Quilt |
| MC versions | All releases (legacy natives/assets/log4j handling required) |
| Mod sources | Modrinth in v1; CurseForge deferred (needs API key) |
| v1 features | Instances, mod browser/installer, modpack import/export (.mrpack), Java management |
| Mod behavior | Dependency resolution, update checker + changelogs, hash verification + shared cache, parallel downloads with progress UI |
| Layout | Left icon rail + main content; dense instance cards (CurseForge-like), modern and clean |
| Theme | Follows system GTK theme live (colors, accent, dark/light) via XDG settings portal, exposed as CSS variables |
| Instance page | Mods, Logs & console, Worlds/screenshots/resource+shader packs, Settings |
| Data dir | Chosen by user on first run (stored in `~/.config/natsu-launcher/config.toml`) |
| Packaging | AppImage + PKGBUILD |
| Linux extras | Wayland, NVIDIA/hybrid GPU env vars, wrappers (prime-run, gamemoderun, mangohud) per instance |
| Layout of repo | Cargo workspace |

## 2. Architecture

```
NatsuLauncher/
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

- `config.toml`: data dir, Azure client ID, default Java policy, download concurrency, theme overrides.
- Data dir: `instances/<id>/{instance.toml,minecraft/}`, `versions/`, `libraries/`, `assets/`, `runtimes/`, `cache/` (content-addressed by sha1/sha512), `accounts.json` (profile metadata only; tokens in keyring).
- `instance.toml`: name, icon, group, MC version, loader + version, Java override, memory, JVM args, env vars, wrapper command, resolution, pre/post hooks, default account, mod lock list, source modpack.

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
- Theming via CSS variables (`--surface`, `--accent`, …) fed from portal; live update on change. Dense spacing scale, 13px base. No command palette or keyboard-shortcut system in v1.

## 6a. Confirmed details

- Instance icons: user-uploaded images (PNG/JPG/WebP), stored in the instance folder and resized to a thumbnail.
- Launcher stays open while the game runs; the console tab shows live output.
- Playtime and last-played tracked per instance (in `instance.toml`) and shown on cards and the detail header.
- Mockups of the main screens (Home, Instances, Instance detail, Browse, Downloads, Accounts, Settings) are produced before M6.

## 7. Milestones

1. M1 core: manifests, download queue, launch vanilla with offline dev account.
2. M2 auth: MS login, keyring, multi-account.
3. M3 loaders: Fabric/Quilt then Forge/NeoForge.
4. M4 mods: Modrinth browse/install/deps/updates.
5. M5 modpacks: mrpack import/export.
6. M6 UI polish, GTK theme sync, Linux GPU/wrapper options.
7. M7 packaging: PKGBUILD, AppImage.

## 8. Open items

- Azure app registration walkthrough (you register; Minecraft API access may need Microsoft approval).
- CurseForge: API key and `manifest.json` import deferred.
- Mockups to be produced before M6.
- Offline dev account exists only for testing; not a user-facing mode.
