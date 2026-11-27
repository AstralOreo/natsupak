# Restart

## Current state (2026-11-27)
- **M5 done:** `.mrpack` import/export. Core in `natsu-mods/src/mrpack.rs`, the `natsu pack` CLI, Tauri `modpacks.rs`, and the UI (Import button, Export dialog). Tested end to end against Fabulously Optimized 6.5.0.
- **Rename:** the remote is now `https://gitea.natsuchan.net/alexys/Natsupak`. The legacy `natsu-launcher` shims are removed. The local folder is still `~/Projects/NatsuLauncher` (see backlog).
- **Icons:** stored at 512px and pinned edge to edge (the user reported pixellated icons that didn't fill their tile).
- **Scroll lag:** the forced `WEBKIT_DISABLE_DMABUF_RENDERER=1` was removed. The user confirmed scrolling is smoother and the window renders on Hyprland + Intel.
- **Branding** from the user's design board:
  - The N monogram is the app icon and rail logo, centred on the N (not the tail), as the user asked.
  - The mascot + wordmark lockup is on the first-run screen.
  - Fredoka is used for headings, buttons and tabs.
- **Native feel:** removed the inspector, the browser context menu and browser shortcuts, plus dragging and selection everywhere except mod names and logs (`lib/native.ts`, `app.css`, `tauri.conf.json`).
- **Checks:** `cargo test --workspace` 50 passed + the icon tests; `npm run check` 0/0; `npm run build` OK; dev app logs clean.
- **Not seen by the user yet:** the first-run lockup appears only before a data folder is chosen. To preview it, run with a temporary `XDG_CONFIG_HOME`.

## Next action
Get the user's feedback on the new branding in the running dev app. Then decide whether to bring the brand palette into the UI theme (backlog P2).
