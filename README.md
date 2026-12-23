<p align="center">
  <img src="docs/images/natsupak-banner.png" alt="Natsupak: a Minecraft launcher for Linux and Windows" width="830">
</p>

<p align="center">
  <a href="https://github.com/AstralOreo/natsupak/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/AstralOreo/natsupak?style=flat-square&color=f6a1a8&label=release"></a>
  <a href="https://github.com/AstralOreo/natsupak/actions/workflows/build.yml"><img alt="Build" src="https://img.shields.io/github/actions/workflow/status/AstralOreo/natsupak/build.yml?branch=main&style=flat-square&label=build"></a>
  <img alt="Linux and Windows" src="https://img.shields.io/badge/platform-Linux%20%7C%20Windows-3b2420?style=flat-square">
  <img alt="Rust and Tauri" src="https://img.shields.io/badge/made%20with-Rust%20%2B%20Tauri%20%2B%20Svelte-c0283a?style=flat-square">
  <a href="LICENSE"><img alt="License: Unlicense" src="https://img.shields.io/badge/license-Unlicense-f6c6b8?style=flat-square"></a>
</p>

<p align="center">
  <b><a href="#download">Download</a></b> ·
  <a href="#features">Features</a> ·
  <a href="#screenshots">Screenshots</a> ·
  <a href="#development">Development</a>
</p>

Natsupak is a Minecraft launcher made for private use, built in Rust with a
Tauri desktop app. CachyOS/Arch is the main target, and there is a Windows
build too. Its layout follows the CurseForge app, and its colours come from
the Natsupak palette or from your GTK theme.

## Features

- **Instances**: vanilla, Fabric, Quilt, Forge and NeoForge, each with its own
  folder, settings, icon and playtime. Group them into folders and show them as
  tiles or a list.
- **Mods from three sources**: Modrinth, CurseForge (with an API key) and your own
  Gitea server. Search, view project pages, install with dependencies, and get
  update checks. A mods table lets you enable, disable, pin and lock mods.
- **Modpacks**: install Modrinth and CurseForge packs, import `.mrpack` and
  CurseForge `.zip` files, and export to either format or a full zip.
- **Microsoft sign-in**, with tokens kept in the system keyring (Secret Service
  or Windows DPAPI).
- **Launch settings**: global defaults with per-instance overrides for Java,
  memory, wrappers (gamemoderun, …), GPU, environment and window size. Shared
  `options.txt` defaults.
- **Live logs**: a game console, and running games are found again after a
  restart of the launcher.
- **Discord Rich Presence** for the screen you're on and the game you play.
- **Self-updating**: the AppImage and the Windows installer update themselves
  from the Gitea releases, with each download checked against `SHA256SUMS.txt`,
  whose release signature is checked first.
- **Native feel**: no browser menus or shortcuts, plus light/dark or GTK colours
  and window transparency.

## Screenshots

<p align="center">
  <img src="docs/images/instances.png" alt="My Instances: tiles with version and loader, group folders, sort and tile size" width="830">
</p>

## Download

Get the newest version from the [releases](https://github.com/AstralOreo/natsupak/releases/latest)
(also on [Gitea](https://gitea.natsuchan.net/alexys/Natsupak/releases)):

| System | File |
|---|---|
| Any Linux | `Natsupak_<version>_amd64.AppImage` (updates itself) |
| Debian, Ubuntu | `Natsupak_<version>_amd64.deb` |
| Fedora, openSUSE | `Natsupak-<version>-1.x86_64.rpm` |
| Arch, CachyOS | `packaging/arch/PKGBUILD` (`natsupak-git`), or the AppImage |
| Windows 10/11 | `Natsupak_<version>_x64-setup.exe` (updates itself), `.msi`, or the portable `.exe` |

Check downloads against `SHA256SUMS.txt`. From 0.3.5 that file is signed with
[minisign](https://jedisct1.github.io/minisign/) (`SHA256SUMS.txt.minisig`); the
public key is

```
RWS8xBKEX0H3yug0waZZUjPzUgzzCHK92RniDkb4BByUz9obLRN7TZd6
```

so `minisign -Vm SHA256SUMS.txt -P RWS8xBKEX0H3yug0waZZUjPzUgzzCHK92RniDkb4BByUz9obLRN7TZd6`
checks it. The Windows files are not Authenticode-signed, so SmartScreen warns the first time.

More documentation: the design in [docs/SPEC.md](docs/SPEC.md), Microsoft sign-in
setup in [docs/AZURE.md](docs/AZURE.md), and publishing mods on Gitea in [docs/GITEA.md](docs/GITEA.md).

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

Content sources: Modrinth always; CurseForge with an API key, own or built in (browse, project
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
(`cargo install --locked cargo-xwin`; it downloads Microsoft's CRT and SDK) and
rustup's Windows target (`rustup target add x86_64-pc-windows-msvc`):

```sh
cd ui
npm run tauri -- build --runner cargo-xwin --target x86_64-pc-windows-msvc --no-bundle
# → target/x86_64-pc-windows-msvc/release/natsupak.exe (portable; needs WebView2)
```

Drop `--no-bundle` to get the NSIS installer (needs `makensis`, AUR `nsis`). Tests
run under Wine: `cargo xwin test --target x86_64-pc-windows-msvc --workspace`. GitHub Actions (`.github/workflows/build.yml`) also builds
both systems on every push to `main` as a check.

Built-in CurseForge key: set `NATSUPAK_CURSEFORGE_KEY` in the environment when
building and CurseForge works without a key in Settings (a user's own key still
wins). CI takes it from the repository secret of the same name; a GitHub release
build stops if that secret is missing. Anyone can extract the key from a
published build, so use one made for releases only. Without the variable, users add their own key.

Releases: every release must carry `SHA256SUMS.txt` and its signature,
made with the maintainer's secret key (`rsign sign -W -s <key> SHA256SUMS.txt`,
[rsign2](https://github.com/jedisct1/rsign2)); the self-updater refuses a
release without a valid signature (`src-tauri/src/update.rs`, `RELEASE_KEY`).

On Windows the config is `%APPDATA%\natsupak\config.toml` and the suggested data
folder `%APPDATA%\natsupak`. Linux-only features (GTK theme colours, GPU selection,
wrappers such as gamemoderun) do nothing there.

## License

[Unlicense](LICENSE) (public domain). The bundled fonts (Fredoka, Lato,
Montserrat) are under the SIL Open Font License; see
[ui/src/assets/fonts/OFL.txt](ui/src/assets/fonts/OFL.txt). Minecraft is a
trademark of Mojang/Microsoft; Natsupak is not affiliated with them, CurseForge
or Modrinth.
