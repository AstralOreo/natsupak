# Restart

## Modpack import/export finished (2026-11-27, after the M7 stop below)
- Added: install a modpack version from Modrinth (`mrpack::install_version`, Tauri `pack_install`, `natsu pack install`; Project page button + per-version Install; Browse notice), `[source]` recorded in `instance.toml` (`PackSource`, kept by the settings save), per-file `env` on export (`pack_env`).
- Checks: `cargo test --workspace` 60 passed (1 new), clippy clean, `npm run check` 0/0, `npm run build` OK. CLI run against Modrinth: installed Fabulously Optimized 15.0.0-beta.4, `[source]` written, re-export gave 50 linked files with `env`.
- Not done: UI clicked through in the app (no display session here), launching an imported pack, CurseForge `manifest.json` import (blocked with CurseForge).

## M7 packaging done (2026-11-27)
- AppImage built and launched: the window opens (class `natsupak`, title "Natsupak"). `makepkg -f` on a scratch copy built `natsupak-git` 0.1.0.r15.g1e69998; contents and library links checked. Not tested: installing the package, the AppImage on another distro.
- **CurseForge paused:** the user's key cannot use search (403 on `/v1/mods/search` only); details in the backlog.
- **Earlier today (pushed):** M5, M6, global Minecraft settings, modpack install/source/env.
- **Awaiting the user's review in the app:** M5 (incl. Install as instance), M6 and the global Minecraft settings.

## Next action
The user reviews M5, M6 and the global Minecraft settings in the app (`cd ui && npm run tauri dev`), then pick from the backlog (P2: rename the local folder; CurseForge once a key with search access exists).
