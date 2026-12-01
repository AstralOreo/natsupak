# Natsupak


Private-use Minecraft launcher for Linux, with a Windows build. Design: [docs/SPEC.md](docs/SPEC.md). Publishing mods on Gitea: [docs/GITEA.md](docs/GITEA.md).

## Development

The core is UI-agnostic; `natsu` is a developer CLI over it.

```sh
cargo run -p natsu-cli -- init ~/Games/natsu          # pick the data directory
cargo run -p natsu-cli -- client-id <AZURE_APP_ID>    # see docs/AZURE.md
cargo run -p natsu-cli -- curseforge-key <KEY>       # CurseForge API key (also in Settings → CurseForge)
cargo run -p natsu-cli -- account add                 # Microsoft sign-in (device code)
cargo run -p natsu-cli -- account list | use <name> | remove <name>
cargo run -p natsu-cli -- versions                    # list releases (--all for snapshots)
cargo run -p natsu-cli -- create "My World" release   # or an exact id, e.g. 1.12.2
cargo run -p natsu-cli -- create "Modded" 1.21.1 --loader fabric   # fabric|quilt|forge|neoforge[:version]
cargo run -p natsu-cli -- loaders forge 1.20.1        # list loader builds
cargo run -p natsu-cli -- launch my-world [--account <name>] [--dry-run]
cargo run -p natsu-cli -- pack import pack.mrpack [--name "My Pack"]   # new instance from a Modrinth modpack
cargo run -p natsu-cli -- pack export my-world out.mrpack [--version 1.0.0] [--include config ...]
```

Content sources: Modrinth always; CurseForge with an API key (browse, project
pages, install with dependencies, update checks, modpacks); Gitea when a server is
set. CurseForge files whose authors turned off downloads in other apps are
downloaded from CurseForge's CDN anyway (SHA-1 still checked). Live API tests: `NATSU_CF_KEY=… cargo test -p natsu-mods live -- --ignored`.

Tokens are stored in the Secret Service keyring (GNOME Keyring, KWallet, …) on
Linux, and in DPAPI-encrypted files under `%LOCALAPPDATA%\natsupak\secrets` on Windows;
`accounts.json` in the data directory holds profile metadata only.
`--offline <name>` launches with a development-only offline account.
`--data-dir` / `NATSU_DATA_DIR` override the configured data directory.

Mod loaders are installed on first launch as `versions/<mc>-<loader>-<version>/`
profiles inheriting from the vanilla version. Forge/NeoForge installers are run
headless (their processors) with the Mojang Java runtime. On distributions that
ship zlib-ng (CachyOS, Fedora 40+) Forge's output checksums never match, even
with Forge's own installer; the launcher logs a warning and continues, since the
jars are equivalent.

Modpacks: importing creates a new instance (a name that is taken gets " (2)" added).
Server-only files are skipped, and `overrides/` then `client-overrides/` are copied
into the game folder. Exporting links the enabled mods, resource packs and shaders
that Modrinth knows by hash. Other enabled content, plus `config`, `defaultconfigs`,
`kubejs`, `scripts`, `options.txt` and `servers.dat` (or the `--include` paths), is
bundled. Disabled files are left out. In the app, use **Import** on My Instances and
**Export as modpack…** in an instance's ⋯ menu.

If the desktop window stays blank (seen with older WebKitGTK on some GPU and
compositor setups), start it with `WEBKIT_DISABLE_DMABUF_RENDERER=1`. That
slows scrolling down, so it is not the default.

Desktop app: `cd ui && npm install && npm run tauri dev` (or `npm run tauri build`
for `target/release/natsupak`).

## Packages

```sh
cd ui && npm run tauri build    # Linux: AppImage, .deb, .rpm in target/release/bundle/
```

Windows, cross-compiled on Linux with [cargo-xwin](https://github.com/rust-cross/cargo-xwin)
(`cargo install --locked cargo-xwin`; it downloads Microsoft's CRT and SDK).
Without rustup's Windows target, build the standard library from Rust's
source (`rust-src` of the same rustc version):

```sh
cd ui
RUSTC_BOOTSTRAP=1 CARGO_UNSTABLE_BUILD_STD=std,panic_abort \
__CARGO_TESTS_ONLY_SRC_ROOT=<rust-src>/lib/rustlib/src/rust/library \
npm run tauri -- build --runner cargo-xwin --target x86_64-pc-windows-msvc --no-bundle
# → target/x86_64-pc-windows-msvc/release/natsupak.exe (portable; needs WebView2)
```

Drop `--no-bundle` to get the NSIS installer (needs `makensis`, AUR `nsis`). Tests
run under Wine the same way: `cargo xwin test --target x86_64-pc-windows-msvc --workspace`
with the same variables. GitHub Actions (`.github/workflows/build.yml`) also builds
both systems on every push to `main` as a check.

On Windows the config is `%APPDATA%\natsupak\config.toml` and the suggested data
folder `%APPDATA%\natsupak`. Linux-only features (GTK theme colours, GPU selection,
wrappers such as gamemoderun) do nothing there.
