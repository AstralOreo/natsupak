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
- Tests: `cargo test --workspace` (2026-11-27: 50 passed, 1 ignored). Lint: `cargo clippy --workspace --all-targets`.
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
- `.mrpack` import refuses index paths that are absolute or contain `..`, and skips override entries that escape the folder or are symlinks. It only uses HTTPS download URLs, verified by SHA-1. Export leaves out disabled files.

## Git
- Remote `origin`: https://gitea.natsuchan.net/alexys/NatsuLauncher. Branch: `main` (the remote also has a `develop` branch). Renaming to `natsupak` is pending: the user has to rename the repo in Gitea, then `git remote set-url origin https://gitea.natsuchan.net/alexys/natsupak`.
- Commit and push at the end of every work cycle (see CLAUDE.md).

## Unknown / unverified
- M1–M5 are marked ✅ in the spec. The import/export dialogs have not been clicked through in the running desktop app (they type-check and build), and no imported pack has been launched yet.
- `packaging/` (PKGBUILD, AppImage) does not exist yet.
