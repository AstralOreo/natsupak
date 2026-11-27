# Backlog

Milestones are from `docs/SPEC.md` §7. M1–M5 are done; M6 is implemented and awaiting review. Next is M7 (packaging).

- **P2: Rename the local folder** `~/Projects/NatsuLauncher` → `~/Projects/natsupak` (the remote is already renamed). Do it while no session or dev server is running from the folder, then run `cargo build` again (the `target/` paths change).
- **P1: Check M5 in the running app.** In `npm run tauri dev`: Import on My Instances, Export as modpack… in the instance menu, and progress and cancel in Downloads. Then launch an imported pack (e.g. Fabulously Optimized) to the main menu.
- **P3: `Natsupak Logo.html`** (2.1 MB design board) sits untracked in the repo root. Decide whether to keep it outside the repo or commit it under `docs/brand/`.
- **P1: Review the global Minecraft settings in the app** (Settings → Minecraft, Game options, and the instance override switches).
- **P1: Review M6 in the app.** Check the Natsupak theme in dark and light, Desktop colors mode, greyed-out wrappers, and Copy buttons. The GPU picker only appears with 2+ GPUs; this machine has one Intel GPU, so it is covered by unit tests and a CLI dry run only.
- **P2: M7 packaging.** Create `packaging/` with a PKGBUILD and an AppImage config.
- **P3: Modpack extras:** record the source pack in `instance.toml` (spec §3 "source modpack") to allow updating a pack in place. Set `env` per file on export from the project's client/server sides.
- **P3: Native Wayland for the game** (Minecraft currently runs through XWayland). This needs research into LWJGL/GLFW versions before offering it.
- **P1: CurseForge support** (unblocked: the key is in the user's config as `curseforge_api_key`). Covers search/install alongside Modrinth and CurseForge modpack (`manifest.json`) import. For files with distribution disabled, open the CurseForge page and pick the file up from `~/Downloads`; don't build CDN URLs.
- **P3: Mojang approval of the Azure app ID**, needed for Minecraft API access with Microsoft sign-in. This is an external dependency (see `docs/AZURE.md`).
