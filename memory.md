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
- `crates/natsu-mods`: Modrinth client (`modrinth.rs`) and instance content handling (`content.rs`).
- `crates/natsu-download`: parallel download queue, hash checks, cache.
- `crates/natsu-theme`: reads GTK/XDG portal colours.
- `crates/natsu-cli`: developer CLI (`natsu`) built on the core.
- `src-tauri/`: Tauri IPC commands. `ui/`: the Svelte frontend.

## Commands
- Tests: `cargo test --workspace` (2026-11-27: 45 passed, 1 ignored).
- CLI: `cargo run -p natsu-cli -- <cmd>` (see README).
- Desktop: `cd ui && npm install && npm run tauri dev`. Release build: `npm run tauri build` → `target/release/natsupak`.
- UI type check: `cd ui && npm run check`.

## Decisions and conventions
- The core does not depend on the UI. Tauri commands are thin wrappers around it.
- Tokens live only in the keyring. `accounts.json` holds profile metadata only.
- Loader profiles are stored at `versions/<mc>-<loader>-<ver>/` and inherit from the vanilla version.
- With zlib-ng (CachyOS, Fedora 40+), Forge checksum mismatches are expected. The launcher logs a warning and continues.
- CurseForge support is deferred because it needs an API key.

## Git
- Remote `origin`: https://gitea.natsuchan.net/alexys/NatsuLauncher (exists). Branch: `main`.
- Commit and push at the end of every work cycle (see CLAUDE.md).

## Unknown / unverified
- Milestone status after M3 (the spec only marks M3 ✅). `natsu-mods` has Modrinth browse/install code, but M4/M5 are not confirmed complete.
- `.mrpack` import/export: no code found that mentions `mrpack` (as of 2026-11-27).
- `packaging/` (PKGBUILD, AppImage) does not exist yet.
