# Backlog

Milestones are taken from `docs/SPEC.md` §7. The status of items marked `Unknown` has not been verified yet.

- **P1: Confirm M4 status (Modrinth browse/install/deps/updates).** Code exists in `crates/natsu-mods` and `ui/src/components/ModsTab.svelte`. Done when dependency resolution, the update checker (bulk hash lookup, changelog, per-mod pin) and enable/disable work, and the spec is marked ✅.
- **P1: M5 modpacks: `.mrpack` import/export.** No implementation found yet. Done when the launcher can import and export `modrinth.index.json` + `overrides/`.
- **P2: Produce mockups of the main screens before M6** (open item in the spec).
- **P2: M6 UI polish, live GTK theme sync, Linux GPU/wrapper options** (prime-run, gamemoderun, mangohud, NVIDIA env vars).
- **P2: M7 packaging.** Create `packaging/` with a PKGBUILD and an AppImage config.
- **P3: CurseForge support.** Blocked: needs an API key. Includes `manifest.json` import.
- **P3: Mojang approval of the Azure app ID**, needed for Minecraft API access with Microsoft sign-in. This is an external dependency (see `docs/AZURE.md`).
