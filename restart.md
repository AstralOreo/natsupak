# Restart

## Current state (2026-11-27, stopped by the user mid-M7)
- **M7 packaging: started, NOT tested.** The user asked to stop and save.
  - Added `LICENSE` (MIT, matching `Cargo.toml`; holder "alexys", the public git name).
  - Added `packaging/linux/natsupak.desktop` (`StartupWMClass=natsupak`, the window class seen on Hyprland).
  - Added `packaging/arch/PKGBUILD` (`natsupak-git`). It clones the Gitea repo (anonymous clone works), runs `npm ci`, then `npm run tauri -- build --no-bundle -- --frozen`, and installs the binary, desktop file, hicolor icons, LICENSE and the Fredoka OFL.
  - `src-tauri/tauri.conf.json`: bundle active with target `appimage`, category Game, descriptions, `bundleMediaFramework: false`.
  - The AppImage build (`cd ui && npm run tauri -- build --bundles appimage`) was started and **stopped before finishing**; its result is unknown. `makepkg` has not been run.
- **CurseForge paused:** the user's key cannot use search (403 on `/v1/mods/search` only). Waiting for a new key; details in the backlog.
- **Done and pushed earlier today:** M5 (`.mrpack`), the rename to Natsupak, icons, GPU rendering kept on, branding, native-app feel, M6 (brand theme, GPU picker, wrapper checks, copy buttons), and global Minecraft settings (launch defaults + per-instance overrides + options.txt template).
- **Last full checks (before the packaging files):** `cargo test --workspace` 59 passed, 1 ignored; clippy clean; `npm run check` 0/0; `npm run build` OK.
- **Awaiting the user's review in the app:** M6 and the global Minecraft settings.

## Next action
Build the AppImage (`cd ui && npm run tauri -- build --bundles appimage`; it downloads linuxdeploy on the first run) and launch it to check the window opens. Then test the PKGBUILD with `makepkg -f` in a scratch copy of `packaging/arch/`, inspect the package contents, and mark M7 in the spec.
