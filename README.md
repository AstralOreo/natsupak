# NatsuLauncher


Private-use Minecraft launcher for Linux. Design: [docs/SPEC.md](docs/SPEC.md).

## Development

The core is UI-agnostic; `natsu` is a developer CLI over it.

```sh
cargo run -p natsu-cli -- init ~/Games/natsu          # pick the data directory
cargo run -p natsu-cli -- client-id <AZURE_APP_ID>    # see docs/AZURE.md
cargo run -p natsu-cli -- account add                 # Microsoft sign-in (device code)
cargo run -p natsu-cli -- account list | use <name> | remove <name>
cargo run -p natsu-cli -- versions                    # list releases (--all for snapshots)
cargo run -p natsu-cli -- create "My World" release   # or an exact id, e.g. 1.12.2
cargo run -p natsu-cli -- create "Modded" 1.21.1 --loader fabric   # fabric|quilt|forge|neoforge[:version]
cargo run -p natsu-cli -- loaders forge 1.20.1        # list loader builds
cargo run -p natsu-cli -- launch my-world [--account <name>] [--dry-run]
```

Tokens are stored in the Secret Service keyring (GNOME Keyring, KWallet, …);
`accounts.json` in the data directory holds profile metadata only.
`--offline <name>` launches with a development-only offline account.
`--data-dir` / `NATSU_DATA_DIR` override the configured data directory.

Mod loaders are installed on first launch as `versions/<mc>-<loader>-<version>/`
profiles inheriting from the vanilla version. Forge/NeoForge installers are run
headless (their processors) with the Mojang Java runtime. On distributions that
ship zlib-ng (CachyOS, Fedora 40+) Forge's output checksums never match, even
with Forge's own installer; the launcher logs a warning and continues, since the
jars are equivalent.

Desktop app: `cd ui && npm install && npm run tauri dev` (or `npm run tauri build`
for `target/release/natsu-launcher`).
