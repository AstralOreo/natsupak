# Restart

## Test credentials (2026-11-28)
- Azure: the user's own app client ID is now set as `azure_client_id` in `~/.config/natsupak/config.toml` (via `natsu client-id`). Real Minecraft sign-in still needs Mojang to approve that app ID (`aka.ms/AppRegInfo`), or it returns "unapproved app". Not yet tried.
- CurseForge: the value the user gave was a fingerprint (truncated key + SHA-256 prefix), not a usable key, so nothing was set. The full key must go into `curseforge_api_key` in config.toml by the user (kept off the chat transcript).
- Found `config.toml` at mode 644 (world-readable, can hold the CF key); fixed to 600, and `Config::save()` now enforces `0o600` on every write.
- Checks: `cargo test -p natsu-core` pass, clippy clean.

## Modpack icons kept out of the icons library (2026-11-28)
- User decision: the `icons/` library is only for images the user imports to choose from. A modpack's own icon from Modrinth is now written straight into the instance's `profileImage` (`icons::set_icon_from_bytes`), not stored in `icons/`.
- Declined: using API keys/credentials extracted from the PrismLauncher AppImage for CurseForge/Microsoft login testing — that's someone else's credentials, not ours to reuse. CurseForge and Microsoft login stay blocked on our own key/app approval (see `backlog.md`).
- Checks: `cargo test --workspace` pass, clippy clean. Not run in the app.

## CurseForge-style layout + icons (2026-11-28)
- Data dir now mirrors CurseForge: `Instances/`, `Install/{versions,libraries,assets,java,natives}`, `Downloads/`; the instance folder is the game folder; icon is `<instance>/profileImage`, copied from `icons/`. Old data migrates automatically on first start.
- Checks: `cargo test --workspace` pass (new migration tests), clippy clean, `npm run check` 0/0. NOT run in the app: start it once to confirm the migration of the real data dir and that an instance still launches.
- Next: run the app, then decide whether to also switch to `minecraftinstance.json` / display-name folders.

## Browser sign-in (2026-11-27)
Added OAuth code + PKCE with a localhost callback (`natsu-auth/src/browser.rs`), the built-in client ID `DEFAULT_CLIENT_ID`, `login_browser` command, CLI `account add` (browser, `--device-code` fallback), Accounts UI. The chain, keyring and refresh already existed. Tests: mock-server flow incl. state validation (forged state ignored), denial, PKCE vector. NOT tried against real Microsoft; Mojang must approve the app ID (`aka.ms/AppRegInfo`) or Minecraft login returns an "unapproved app" error. Next: user signs in once with a real account.

## Modpack import/export finished (2026-11-27, after the M7 stop below)
- Added: install a modpack version from Modrinth (`mrpack::install_version`, Tauri `pack_install`, `natsu pack install`; Project page button + per-version Install; Browse notice), `[source]` recorded in `instance.toml` (`PackSource`, kept by the settings save), per-file `env` on export (`pack_env`).
- Checks: `cargo test --workspace` 60 passed (1 new), clippy clean, `npm run check` 0/0, `npm run build` OK. CLI run against Modrinth: installed Fabulously Optimized 15.0.0-beta.4, `[source]` written, re-export gave 50 linked files with `env`.
- Not done: UI clicked through in the app (no display session here), launching an imported pack, CurseForge `manifest.json` import (blocked with CurseForge).

## UI pass 1 (2026-11-27, after the M7 work; NOT reviewed visually)
- **Done in code, never seen rendered:** no screenshot tooling worked here (a debug hook for driving the UI was refused by the auto-mode classifier), so the layout changes below are checked only by `svelte-check`, `vite build`, `cargo clippy/test` and an 8 s launch of the release binary.
- Modpack install now sets the instance icon from the Modrinth project (`icons::set_icon_from_bytes`, best effort); `[source]` and the pack's overrides (options, configs) were already applied.
- Mods list: parsed jars are cached per file in memory (`mods.rs` `JAR_CACHE`), unknown jars are read on all cores, every instance is warmed in a background thread at startup, and `ModsTab` keeps the last list per instance (shown at once, refreshed behind it).
- Link buttons on the project page were oversized because of a CSS class collision (`.icon` vs `btn icon`); fixed there and in `ModsTab`/`ContentTab` (now `.pic`/`.thumb`) and made 26 px.
- Settings: stacked sections with label-left/control-right rows (`.set-row` in `app.css`), new in-game defaults editor (Video / Controls / Sound / Key bindings with `Slider.svelte`, `KeyBinding.svelte`, master "Customize the game's settings" switch, Reset to default; turning it off clears the template after a confirmation). `GameSettings` and `InstanceSettings` use the same row layout.
- Mods tab: a mod's icon and name open its Modrinth project page when the file is known there (menu item too); Back on that page returns to the instance, and the page's install target is that instance.
- Instances page right-click menu follows the user's screenshot (icons, dividers, external arrows): Add Content, Move to…, View Instance, Open Folder, Create logs.zip, Change Image…, Instance Options, Clone as…, Share as Modpack…, Delete. New Tauri commands `set_instance_group`, `clone_instance`, `export_logs`; dialogs in `InstanceDialogs.svelte`.
- **Dividers: kept (the user liked them).** `--sep` in `app.css` draws lines between settings rows, instance list rows and menu items.
- Delete instance uses an in-app dialog (`DeleteDialog.svelte`, driven by `app.deleteRequest`) instead of the system prompt; every `Modal` now has a close X. No backup checkbox: there is no backup feature.
- Dropdowns: all 11 native `<select>`s are now the themed `Select.svelte` (popup with checkmark on the current option, hover highlight, dividers, flips upwards near the window bottom, arrow/Enter/Escape/type-to-jump). Override its look from a parent with `:global(.select)`.
- Image choosing: `IconPicker` is now a button (current image + "Change image…") opening `IconGallery` (upload tile first, then the library; Back/Choose; "Use the letter"; drag-and-drop; a path field for pasting, since the native file dialog cannot be changed). Added the missing `dialog:allow-save` capability (needed by Create logs.zip).
- Window opacity: Settings → Appearance slider (40–100 % in steps of 10, kept in localStorage `ui.opacity`). The window is `transparent: true`; `--alpha`/`--bg-fill`/`--rail-fill` in `app.css` fade the page background, rail, headers; cards stay opaque. Needs a compositor.
- The instance right-click menu is one global component (`InstanceContextMenu.svelte`, `app.openInstanceMenu(e, inst)`), now also on Home (cards and the last-played banner).
- File pickers: `tauri-plugin-dialog` now uses the XDG portal backend (`xdg-portal` feature, no GTK dialog), so the desktop's chooser opens (the user's portals config sets `FileChooser=kde`, i.e. Dolphin). `xdg-desktop-portal` is now a hard dependency in the PKGBUILD; without a portal running, pickers fail. Not yet confirmed by opening a picker in the app.
- **Next:** the user looks at the pages (Settings, Instance settings, Project, Mods tab, Browse, Home, Downloads, Accounts) and lists what still looks like a web page; fix from there.

## M7 packaging done (2026-11-27)
- AppImage built and launched: the window opens (class `natsupak`, title "Natsupak"). `makepkg -f` on a scratch copy built `natsupak-git` 0.1.0.r15.g1e69998; contents and library links checked. Not tested: installing the package, the AppImage on another distro.
- **CurseForge paused:** the user's key cannot use search (403 on `/v1/mods/search` only); details in the backlog.
- **Earlier today (pushed):** M5, M6, global Minecraft settings, modpack install/source/env.
- **Awaiting the user's review in the app:** M5 (incl. Install as instance), M6 and the global Minecraft settings.

## Next action
The user reviews M5, M6 and the global Minecraft settings in the app (`cd ui && npm run tauri dev`), then pick from the backlog (P2: rename the local folder; CurseForge once a key with search access exists).
