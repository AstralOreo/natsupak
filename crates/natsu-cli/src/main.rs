//! `natsu`: developer CLI for exercising natsu-core without the UI.

use std::{
    io::Write,
    path::PathBuf,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand};
use natsu_auth::{Authenticator, KeyringStore};
use natsu_core::{
    Downloader,
    account::LaunchAccount,
    config::{Config, GameDefaults},
    install::{Events, TaskEvent, prepare_version, resolve_version_id},
    instance::{Instance, Loader, LoaderKind},
    launch::{LogStream, build_command, find_crash_report, instance_features, stage_instance},
    manifest::fetch_manifest,
    paths::DataDir,
};

#[derive(Parser)]
#[command(name = "natsu", version, about = "Natsupak developer CLI")]
struct Cli {
    /// Data directory (defaults to the one in config.toml)
    #[arg(long, global = true, env = "NATSU_DATA_DIR")]
    data_dir: Option<PathBuf>,
    #[command(subcommand)]
    command: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Set the data directory in ~/.config/natsupak/config.toml
    Init { dir: PathBuf },
    /// List Minecraft versions from the Mojang manifest
    Versions {
        /// Include snapshots and old alpha/beta versions
        #[arg(long)]
        all: bool,
        /// Show at most this many
        #[arg(long, default_value_t = 20)]
        limit: usize,
    },
    /// Create an instance (`release` and `snapshot` are accepted as versions)
    Create {
        name: String,
        version: String,
        /// Mod loader: `fabric`, `quilt`, `forge` or `neoforge`, optionally
        /// with a version (`fabric:0.16.9`); the recommended build otherwise
        #[arg(long)]
        loader: Option<String>,
    },
    /// List builds of a mod loader for a Minecraft version
    Loaders {
        /// `fabric`, `quilt`, `forge` or `neoforge`
        kind: String,
        minecraft: String,
        /// Show at most this many
        #[arg(long, default_value_t = 15)]
        limit: usize,
    },
    /// List instances
    List,
    /// Save the Azure app client ID used for Microsoft sign-in (docs/AZURE.md)
    ClientId { id: String },
    /// Save the CurseForge API key (from console.curseforge.com), kept only in
    /// config.toml (mode 600). Needed to import CurseForge modpacks.
    CurseforgeKey { key: String },
    /// Import or export modpacks (Modrinth .mrpack, CurseForge .zip)
    Pack {
        #[command(subcommand)]
        command: PackCmd,
    },
    /// Search, install and update Modrinth content in an instance
    Mods {
        #[command(subcommand)]
        command: ModsCmd,
    },
    /// Manage Microsoft accounts
    Account {
        #[command(subcommand)]
        command: AccountCmd,
    },
    /// Download everything an instance needs and launch it
    Launch {
        instance: String,
        /// Account name or UUID (default: the instance's account, else the active one)
        #[arg(long, conflicts_with = "offline")]
        account: Option<String>,
        /// Offline development account name (testing only)
        #[arg(long, value_name = "NAME")]
        offline: Option<String>,
        /// Prepare files and print the command without starting the game
        #[arg(long)]
        dry_run: bool,
    },
}

#[derive(Subcommand)]
enum ModsCmd {
    /// Search Modrinth (filtered for the instance when given)
    Search {
        query: String,
        #[arg(long)]
        instance: Option<String>,
        /// mod, resourcepack, shader or modpack
        #[arg(long, default_value = "mod")]
        kind: String,
    },
    /// Install projects (slugs or ids) with their required dependencies
    Install { instance: String, projects: Vec<String> },
    /// List installed content with Modrinth identification
    List { instance: String },
    /// Show available updates
    Updates { instance: String },
    /// Apply all available updates
    Update { instance: String },
}

#[derive(Subcommand)]
enum PackCmd {
    /// Create a new instance from a .mrpack or CurseForge .zip (detected from
    /// the contents; CurseForge packs need `natsu curseforge-key`)
    Import {
        file: PathBuf,
        /// Instance name (default: the pack's name)
        #[arg(long)]
        name: Option<String>,
    },
    /// Create a new instance from a modpack version on Modrinth
    Install {
        /// Modrinth version id
        version_id: String,
        #[arg(long)]
        name: Option<String>,
    },
    /// Write an instance as a modpack
    Export {
        instance: String,
        out: PathBuf,
        /// mrpack (Modrinth), curseforge (CurseForge .zip, needs the API key)
        /// or zip (CurseForge layout with every file bundled, no downloads)
        #[arg(long, default_value = "mrpack")]
        format: String,
        /// Recommended memory in MB (CurseForge formats)
        #[arg(long)]
        ram: Option<u32>,
        /// Pack name (default: the instance's name)
        #[arg(long)]
        name: Option<String>,
        #[arg(long, default_value = "1.0.0")]
        version: String,
        #[arg(long)]
        summary: Option<String>,
        /// Paths in the game folder to export (repeatable; default: mods,
        /// resourcepacks, shaderpacks, config, defaultconfigs, kubejs,
        /// scripts, options.txt, servers.dat)
        #[arg(long = "include", value_name = "PATH")]
        include: Vec<String>,
    },
}

#[derive(Subcommand)]
enum AccountCmd {
    /// Sign in with a Microsoft account (opens the browser)
    Add {
        /// Show a code to enter on another device instead of opening a browser
        #[arg(long)]
        device_code: bool,
    },
    /// List accounts (* marks the active one)
    List,
    /// Make an account the active one
    Use { account: String },
    /// Sign out and delete stored tokens
    Remove { account: String },
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();
    let mut config = Config::load()?;

    match &cli.command {
        Cmd::Init { dir } => {
            let dir = std::path::absolute(dir)?;
            std::fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
            config.data_dir = Some(dir.clone());
            config.save()?;
            println!("Data directory set to {}", dir.display());
            return Ok(());
        }
        Cmd::ClientId { id } => {
            config.azure_client_id = Some(id.trim().to_owned());
            config.save()?;
            println!("Azure client ID saved to {}", Config::path()?.display());
            return Ok(());
        }
        Cmd::CurseforgeKey { key } => {
            config.curseforge_api_key = Some(key.trim().to_owned());
            config.save()?;
            println!("CurseForge API key saved to {}", Config::path()?.display());
            return Ok(());
        }
        _ => {}
    }

    let root = cli.data_dir.clone().or(config.data_dir.clone()).context(
        "no data directory: run `natsu init <dir>` or pass --data-dir",
    )?;
    let data = DataDir::new(root);
    let dl = Downloader::new(config.download_concurrency)?;

    let auth = || {
        Authenticator::new(dl.client().clone(), config.azure_client_id.as_deref(), &data, KeyringStore)
    };

    match cli.command {
        Cmd::Init { .. } | Cmd::ClientId { .. } | Cmd::CurseforgeKey { .. } => unreachable!(),
        Cmd::Account { command } => account(&auth(), command).await?,
        Cmd::Mods { command } => mods(&dl, &data, command).await?,
        Cmd::Pack { command } => pack(&dl, &data, config.curseforge_api_key.as_deref(), command).await?,
        Cmd::Versions { all, limit } => {
            let manifest = fetch_manifest(&dl, &data).await?;
            println!("latest release: {}  snapshot: {}", manifest.latest.release, manifest.latest.snapshot);
            for v in manifest.versions.iter().filter(|v| all || v.kind == "release").take(limit) {
                println!("{:<24} {:<10} {}", v.id, v.kind, v.release_time.get(..10).unwrap_or(&v.release_time));
            }
        }
        Cmd::Create { name, version, loader } => {
            let id = resolve_version_id(&dl, &data, &version).await?;
            let loader = match loader {
                None => None,
                Some(spec) => Some(pick_loader(&dl, &spec, &id).await?),
            };
            let label = loader
                .as_ref()
                .map(|l| format!(" + {} {}", l.kind.display_name(), l.short_version(&id)))
                .unwrap_or_default();
            let inst = Instance::create(&data, &name, &id, loader)?;
            println!("Created instance `{}` ({id}{label}) at {}", inst.id, inst.dir.display());
        }
        Cmd::Loaders { kind, minecraft, limit } => {
            let kind: LoaderKind = kind.parse()?;
            let list = natsu_loaders::list_versions(&dl, kind, &minecraft).await?;
            if list.is_empty() {
                bail!("{} has no builds for Minecraft {minecraft}", kind.display_name());
            }
            for v in list.iter().take(limit) {
                let tag = match (v.recommended, v.stable) {
                    (true, _) => "recommended",
                    (false, false) => "unstable",
                    _ => "",
                };
                println!("{:<20} {:<28} {tag}", v.display, v.version);
            }
        }
        Cmd::List => {
            for i in Instance::list(&data)? {
                let hours = i.config.playtime_secs as f64 / 3600.0;
                println!("{:<24} {:<12} {:>6.1}h  {}", i.id, i.config.minecraft_version, hours, i.config.name);
            }
        }
        Cmd::Launch {
            instance,
            account,
            offline,
            dry_run,
        } => {
            let inst = Instance::load(&data, &instance)?;
            let who = match offline {
                Some(name) => LaunchAccount::offline_dev(&name),
                None => {
                    let query = account.or(inst.config.default_account.clone());
                    auth().launch_account(query.as_deref()).await?
                }
            };
            launch(&dl, &data, inst, &config.game, &who, dry_run).await?;
        }
    }
    Ok(())
}

async fn account(auth: &Authenticator<KeyringStore>, command: AccountCmd) -> Result<()> {
    match command {
        AccountCmd::Add { device_code } => {
            let info = if device_code {
                let code = auth.start_login().await?;
                println!("{}", code.message);
                println!("Waiting for you to finish signing in…");
                auth.complete_login(&code).await?
            } else {
                let login = auth.begin_browser_login().await?;
                println!("Open this link to sign in (it should open by itself):\n{}", login.url);
                #[cfg(windows)]
                let _ = std::process::Command::new("explorer").arg(&login.url).spawn();
                #[cfg(not(windows))]
                let _ = std::process::Command::new("xdg-open").arg(&login.url).spawn();
                println!("Waiting for you to finish signing in…");
                auth.complete_browser_login(login).await?
            };
            println!("Signed in as {} ({})", info.username, info.uuid);
        }
        AccountCmd::List => {
            let file = auth.accounts()?;
            if file.accounts.is_empty() {
                println!("No accounts. Add one with `natsu account add`.");
            }
            for a in &file.accounts {
                let mark = if file.active.as_deref() == Some(a.uuid.as_str()) { "*" } else { " " };
                println!("{mark} {:<16} {}", a.username, a.uuid);
            }
        }
        AccountCmd::Use { account } => {
            let info = auth.set_active(&account)?;
            println!("Active account: {}", info.username);
        }
        AccountCmd::Remove { account } => {
            let info = auth.remove(&account).await?;
            println!("Removed {} and deleted its tokens from the keyring", info.username);
        }
    }
    Ok(())
}

async fn mods(dl: &Downloader, data: &DataDir, cmd: ModsCmd) -> Result<()> {
    use natsu_mods::{Modrinth, Request, Target, content, modrinth::SearchQuery};
    let mr = Modrinth::new(dl.clone());
    let target = |id: &str| -> Result<Target> { Ok(Target::of(&Instance::load(data, id)?)) };
    match cmd {
        ModsCmd::Search { query, instance, kind } => {
            let mut q = SearchQuery {
                query,
                project_type: serde_json::from_value(serde_json::Value::String(kind))?,
                limit: 10,
                ..Default::default()
            };
            if let Some(i) = instance {
                let t = target(&i)?;
                q.game_version = Some(t.minecraft.clone());
                if q.project_type == Some(natsu_mods::modrinth::ProjectType::Mod) {
                    q.loaders = t.mod_loaders();
                }
            }
            let r = mr.search(&q).await?;
            println!("{} results", r.total_hits);
            for h in r.hits {
                println!("{:<28} {:>11} downloads  {}", h.slug.unwrap_or(h.project_id), h.downloads, h.title);
            }
        }
        ModsCmd::Install { instance, projects } => {
            let t = target(&instance)?;
            let reqs: Vec<Request> = projects
                .into_iter()
                .map(|p| Request {
                    project_id: p,
                    version_id: None,
                })
                .collect();
            let report = content::install(&natsu_mods::Catalog::from(&mr), data, &t, &reqs, None).await?;
            for i in report.installed {
                let tag = if i.dependency { " (dependency)" } else if i.updated { " (updated)" } else { "" };
                println!("installed {} {} -> {}{tag}", i.title, i.version_number, i.file);
            }
            for n in report.notes {
                println!("note: {n}");
            }
        }
        ModsCmd::List { instance } => {
            for i in content::scan(&natsu_mods::Catalog::from(&mr), &target(&instance)?).await? {
                println!(
                    "{:<13} {:<44} {:<10} {}{}",
                    i.folder,
                    i.file,
                    i.project_id.as_deref().unwrap_or("-"),
                    i.version_number.as_deref().unwrap_or("-"),
                    if i.pinned { "  [pinned]" } else { "" }
                );
            }
        }
        ModsCmd::Updates { instance } => {
            for u in content::check_updates(&natsu_mods::Catalog::from(&mr), &target(&instance)?).await? {
                println!("{:<30} {} -> {}", u.title, u.current.unwrap_or_default(), u.latest.version_number);
            }
        }
        ModsCmd::Update { instance } => {
            let t = target(&instance)?;
            let reqs: Vec<Request> = content::check_updates(&natsu_mods::Catalog::from(&mr), &t)
                .await?
                .into_iter()
                .map(|u| Request {
                    project_id: u.project_id,
                    version_id: Some(u.latest.id),
                })
                .collect();
            if reqs.is_empty() {
                println!("everything is up to date");
                return Ok(());
            }
            let report = content::install(&natsu_mods::Catalog::from(&mr), data, &t, &reqs, None).await?;
            for i in report.installed {
                println!("updated {} to {}", i.title, i.version_number);
            }
        }
    }
    Ok(())
}

async fn pack(dl: &Downloader, data: &DataDir, cf_key: Option<&str>, cmd: PackCmd) -> Result<()> {
    use natsu_mods::{CurseForge, Modrinth, curseforge, mrpack};
    let mr = Modrinth::new(dl.clone());
    let cf = || -> Result<CurseForge> {
        let key = cf_key.context("CurseForge needs an API key: run `natsu curseforge-key <key>`")?;
        Ok(CurseForge::new(dl.clone(), key))
    };
    match cmd {
        PackCmd::Import { .. } | PackCmd::Install { .. } => {
            let progress: natsu_download::ProgressFn = std::sync::Arc::new(|p| {
                eprint!("\r    {}/{} files   ", p.done_files, p.total_files);
                if p.done_files == p.total_files {
                    eprintln!();
                }
            });
            let r = match cmd {
                PackCmd::Import { file, name } => match curseforge::detect(&file)? {
                    curseforge::PackKind::Modrinth => {
                        mrpack::import(&mr, data, &file, name.as_deref(), None, Some(progress)).await?
                    }
                    curseforge::PackKind::CurseForge => {
                        curseforge::import(&cf()?, &mr, data, &file, name.as_deref(), Some(progress)).await?
                    }
                },
                PackCmd::Install { version_id, name } => {
                    mrpack::install_version(&mr, data, &version_id, name.as_deref(), Some(progress)).await?
                }
                PackCmd::Export { .. } => unreachable!(),
            };
            let loader = r
                .loader
                .as_ref()
                .map(|l| format!(" + {} {}", l.kind.display_name(), l.short_version(&r.minecraft)))
                .unwrap_or_default();
            println!(
                "Imported `{}` as instance `{}` ({}{loader}): {} downloads, {} override files",
                r.name, r.instance_id, r.minecraft, r.downloaded, r.overrides
            );
            for s in r.skipped {
                println!("skipped server-only {s}");
            }
            for s in r.unavailable {
                println!("download by hand (distribution disabled): {s}");
            }
        }
        PackCmd::Export {
            instance,
            out,
            format,
            ram,
            name,
            version,
            summary,
            include,
        } => {
            let inst = Instance::load(data, &instance)?;
            let include = if include.is_empty() { mrpack::default_selection() } else { include };
            let opts = mrpack::ExportOptions {
                name: name.unwrap_or_else(|| inst.config.name.clone()),
                version,
                summary,
                include,
                recommended_ram: ram,
                author: None,
            };
            let (r, site) = match format.as_str() {
                "mrpack" => (mrpack::export(&mr, &inst, &out, &opts).await?, "Modrinth"),
                "curseforge" => (curseforge::export(Some(&cf()?), &inst, &out, &opts).await?, "CurseForge"),
                "zip" => (curseforge::export(None, &inst, &out, &opts).await?, "no"),
                other => anyhow::bail!("unknown format `{other}` (mrpack, curseforge or zip)"),
            };
            println!(
                "Wrote {}: {} {site} downloads, {} bundled files",
                out.display(),
                r.linked,
                r.overrides
            );
        }
    }
    Ok(())
}

/// `kind[:version]` → a loader build for `minecraft` (recommended if no
/// version is given; the version may be the short or the full form).
async fn pick_loader(dl: &Downloader, spec: &str, minecraft: &str) -> Result<Loader> {
    let (kind, wanted) = spec.split_once(':').map_or((spec, None), |(k, v)| (k, Some(v)));
    let kind: LoaderKind = kind.parse()?;
    let list = natsu_loaders::list_versions(dl, kind, minecraft).await?;
    let found = match wanted {
        Some(w) => list.iter().find(|v| v.version == w || v.display == w),
        None => list.iter().find(|v| v.recommended),
    };
    let Some(v) = found else {
        bail!(
            "{} has no build {} for Minecraft {minecraft}",
            kind.display_name(),
            wanted.unwrap_or("at all")
        );
    };
    Ok(Loader {
        kind,
        version: v.version.clone(),
    })
}

async fn launch(
    dl: &Downloader,
    data: &DataDir,
    mut inst: Instance,
    defaults: &GameDefaults,
    account: &LaunchAccount,
    dry_run: bool,
) -> Result<()> {
    // What the launch uses; `inst` itself stays as saved (playtime is recorded on it).
    let run = inst.resolved(defaults);
    let features = instance_features(&run);
    let events = Events::new(|ev| match ev {
        TaskEvent::Stage(s) => eprintln!("==> {s}"),
        TaskEvent::Warning(w) => eprintln!("\nwarning: {w}"),
        TaskEvent::Progress(_, p) => {
            let mb = |b: u64| b as f64 / 1_048_576.0;
            eprint!(
                "\r    {}/{} files  {:.1}/{:.1} MiB   ",
                p.done_files,
                p.total_files,
                mb(p.done_bytes),
                mb(p.total_bytes)
            );
            if p.done_files == p.total_files {
                eprintln!();
            }
            let _ = std::io::stderr().flush();
        }
    });

    let version_id = natsu_loaders::launch_version(dl, data, &run, &events).await?;
    let prepared = prepare_version(
        dl,
        data,
        &version_id,
        &features,
        run.config.java.path.clone(),
        &events,
    )
    .await?;
    stage_instance(data, &run, &prepared)?;

    let cmd = build_command(data, &run, &prepared, account)?;
    for w in &cmd.warnings {
        eprintln!("warning: {w}");
    }
    if dry_run {
        println!("{}", cmd.display());
        return Ok(());
    }

    eprintln!("==> launching {} ({})", inst.config.name, prepared.version.id);
    let (mut game, mut logs) = cmd.spawn()?;
    eprintln!("    pid {}", game.pid().unwrap_or_default());
    while let Some(line) = logs.recv().await {
        match line.stream {
            LogStream::Stdout => println!("{}", line.text),
            LogStream::Stderr => eprintln!("{}", line.text),
        }
    }
    let status = game.wait().await?;

    let now = SystemTime::now();
    let played = now.duration_since(game.started).unwrap_or(Duration::ZERO).as_secs();
    let ended = now.duration_since(UNIX_EPOCH).unwrap_or(Duration::ZERO).as_secs();
    inst.record_session(ended, played)?;

    eprintln!("==> game exited with {status} after {played}s");
    if !status.success() {
        if let Some(report) = find_crash_report(&inst.game_dir(), game.started) {
            eprintln!("    crash report: {}", report.display());
        }
        bail!("game exited with {status}");
    }
    Ok(())
}
