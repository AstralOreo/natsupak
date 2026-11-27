# Backlog

Milestones are from `docs/SPEC.md` §7. M1–M5 are done.

- **P1: Rename the remote to natsupak.** Blocked on the user: rename the repo in Gitea (Settings → Repository name). Then run `git remote set-url origin https://gitea.natsuchan.net/alexys/natsupak` and rename the local folder to `~/Projects/natsupak`.
- **P1: Check M5 in the running app.** In `npm run tauri dev`: Import on My Instances, Export as modpack… in the instance menu, and progress and cancel in Downloads. Then launch an imported pack (e.g. Fabulously Optimized) to the main menu.
- **P2: Produce mockups of the main screens before M6** (open item in the spec).
- **P2: M6 UI polish, live GTK theme sync, Linux GPU/wrapper options** (prime-run, gamemoderun, mangohud, NVIDIA env vars).
- **P2: M7 packaging.** Create `packaging/` with a PKGBUILD and an AppImage config.
- **P3: Fix two clippy warnings in older code:** `crates/natsu-mods/src/content.rs:271` (use `contains`) and `:392` (needless clone).
- **P3: Modpack extras:** record the source pack in `instance.toml` (spec §3 "source modpack") to allow updating a pack in place. Set `env` per file on export from the project's client/server sides.
- **P3: CurseForge support.** Blocked: needs an API key. Includes `manifest.json` import.
- **P3: Mojang approval of the Azure app ID**, needed for Minecraft API access with Microsoft sign-in. This is an external dependency (see `docs/AZURE.md`).
