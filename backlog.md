# Backlog

Milestones are from `docs/SPEC.md` §7. M1–M5 and M7 are done; M6 is implemented and awaiting review.

- **P1: Review the UI pass** (see `restart.md`): Settings rows and the in-game defaults editor, instance Settings, project page buttons, Mods tab speed, modpack install icon. Pages not yet touched: Home, Instances, Browse, Downloads, Accounts, instance header.
- **P2: Rename the local folder** `~/Projects/NatsuLauncher` → `~/Projects/natsupak` (the remote is already renamed). Do it while no session or dev server is running from the folder, then run `cargo build` again (the `target/` paths change).
- **P1: Check M5 in the running app.** In `npm run tauri dev`: Import on My Instances, Install as instance on a modpack's Browse page, Export as modpack… in the instance menu, and progress and cancel in Downloads. Then launch an imported pack (e.g. Fabulously Optimized) to the main menu.
- **P3: `Natsupak Logo.html`** (2.1 MB design board) sits untracked in the repo root. Decide whether to keep it outside the repo or commit it under `docs/brand/`.
- **P1: Review the global Minecraft settings in the app** (Settings → Minecraft, Game options, and the instance override switches).
- **P1: Review M6 in the app.** Check the Natsupak theme in dark and light, Desktop colors mode, greyed-out wrappers, and Copy buttons. The GPU picker only appears with 2+ GPUs; this machine has one Intel GPU, so it is covered by unit tests and a CLI dry run only.
- **P3: Update a modpack in place** using `[source]` in `instance.toml` (the project and version ids are recorded for packs installed from Modrinth). Not started.
- **P3: Native Wayland for the game** (Minecraft currently runs through XWayland). This needs research into LWJGL/GLFW versions before offering it.
- **P2: CurseForge support — blocked: waiting for a key with search access** (user decision, 2026-11-27).
  - The current key (in the user's config as `curseforge_api_key`) gets 403 "API Key missing or invalid" on `GET /v1/mods/search` for every game. Every other endpoint returns 200: mods/files by id, `/v1/mods/files`, download-url, description, categories, `POST /v1/mods/featured`, `POST /v1/fingerprints/432`. The docs mention no search-specific permission.
  - Once a new key works, test it with `curl -H "x-api-key: …" "https://api.curseforge.com/v1/mods/search?gameId=432&pageSize=1"` (expect 200).
  - Plan: map CurseForge mods/files onto the existing Modrinth-shaped types so Browse, the project page, install and the Mods tab work with either source; identify installed files by fingerprint; check updates; import `manifest.json` modpacks. For files with distribution disabled, open the page and pick the file up from `~/Downloads`; don't build CDN URLs.
- **P3: Mojang approval of the Azure app ID**, needed for Minecraft API access with Microsoft sign-in. This is an external dependency (see `docs/AZURE.md`).
