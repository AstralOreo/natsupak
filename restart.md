# Restart

## Current state (2026-11-27)
- **M4 checked:** dependency resolution, the channel-safe update check, pins and enable/disable all exist in `crates/natsu-mods/src/content.rs`. Marked ✅ in the spec.
- **M5 done:** `.mrpack` import/export.
  - Core: `crates/natsu-mods/src/mrpack.rs`, with 5 new unit tests (path traversal, loader keys, field names, override round trip, escaping zip entries).
  - CLI: `natsu pack import|export`.
  - Tauri: `src-tauri/src/modpacks.rs`. `content_install` was refactored to use the shared `run_task`.
  - UI: an Import button on My Instances, and `ExportPackDialog.svelte` from the instance ⋯ menu.
- **Rename to natsupak:** the `natsu-launcher` migration shims were removed from `natsu-core/src/config.rs` and `natsu-auth/src/store.rs`. No legacy data was left to migrate.
- **Checks:**
  - `cargo test --workspace`: 50 passed, 1 ignored.
  - `cargo clippy`: 2 warnings, both in older code.
  - `npm run check`: 0 errors, 0 warnings. `npm run build`: OK.
  - End to end: imported Fabulously Optimized 6.5.0 (50 downloads, 63 overrides, Fabric 0.19.3 resolved) into a throwaway data folder and re-exported it. The index was identical (same paths and SHA-512s). A name clash got " (2)" added. A failed download left no instance behind.
- **Not verified:** the GUI was not clicked through, and the imported pack was not launched.
- **Blocker:** renaming the remote repo to natsupak needs the user to do it in Gitea.

## Next action
Once the user renames the repo in Gitea, run `git remote set-url origin https://gitea.natsuchan.net/alexys/natsupak`, push, and rename the local folder to `~/Projects/natsupak`. Then check M5 in `npm run tauri dev` (see backlog P1).
