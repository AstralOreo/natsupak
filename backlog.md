# Backlog

Milestones are from `docs/SPEC.md` §7. M1–M5 are done.

- **P2: Rename the local folder** `~/Projects/NatsuLauncher` → `~/Projects/natsupak` (the remote is already renamed). Do it while no session or dev server is running from the folder, then run `cargo build` again (the `target/` paths change).
- **P1: Check M5 in the running app.** In `npm run tauri dev`: Import on My Instances, Export as modpack… in the instance menu, and progress and cancel in Downloads. Then launch an imported pack (e.g. Fabulously Optimized) to the main menu.
- **P2: Bring the brand palette into the UI theme?** The accent is still the old orange, and the dark/light palettes predate the brand. Needs a decision from the user, since the GTK theme sync also sets colours.
- **P3: `Natsupak Logo.html`** (2.1 MB design board) sits untracked in the repo root. Decide whether to keep it outside the repo or commit it under `docs/brand/`.
- **P2: Produce mockups of the main screens before M6** (open item in the spec).
- **P2: M6 UI polish, live GTK theme sync, Linux GPU/wrapper options** (prime-run, gamemoderun, mangohud, NVIDIA env vars).
- **P2: M7 packaging.** Create `packaging/` with a PKGBUILD and an AppImage config.
- **P3: Fix two clippy warnings in older code:** `crates/natsu-mods/src/content.rs:271` (use `contains`) and `:392` (needless clone).
- **P3: Modpack extras:** record the source pack in `instance.toml` (spec §3 "source modpack") to allow updating a pack in place. Set `env` per file on export from the project's client/server sides.
- **P3: CurseForge support.** Blocked: needs an API key. Includes `manifest.json` import.
- **P3: Mojang approval of the Azure app ID**, needed for Minecraft API access with Microsoft sign-in. This is an external dependency (see `docs/AZURE.md`).
