# Restart

## Current state (2026-11-27)
- Created `memory.md`, `backlog.md` and `restart.md` as CLAUDE.md requires. Committed the updated `CLAUDE.md` workflow rules, which had been left uncommitted.
- The last code commit is `e890444 Build upload`, which added Modrinth browse/install and the content tabs.
- Checks: `cargo test --workspace` → 45 passed, 1 ignored. The UI (`npm run check`) was not run.
- Blocker: the push to origin failed with "could not read Username for https://gitea.natsuchan.net". No HTTPS credentials are configured. To retry, set up a credential helper or token (or switch to SSH), then run `git push origin main`.

## Next action
Check M4 against `docs/SPEC.md` §5: dependency resolution, the update checker and per-mod pinning. Then start M5 (`.mrpack` import/export) in `crates/natsu-mods`.
