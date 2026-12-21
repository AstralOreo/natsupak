//! Building the command line and running the game (spec §4 steps 3, 5, 6).

use std::{
    collections::{BTreeMap, HashMap},
    path::{Path, PathBuf},
    process::{ExitStatus, Stdio},
    time::SystemTime,
};

use tokio::{
    io::{AsyncBufReadExt, AsyncRead, BufReader},
    process::{Child, Command},
    sync::mpsc,
};

use crate::{
    Error, Result,
    account::LaunchAccount,
    assets::{game_assets_dir, materialize_legacy_assets},
    error::IoContext,
    install::PreparedVersion,
    instance::Instance,
    natives::extract_natives,
    paths::DataDir,
    system,
    version::{Argument, Features, rules_allow},
};

/// Wrappers the launcher offers as toggles; checked wherever they appear.
pub const KNOWN_WRAPPERS: [&str; 4] = ["gamemoderun", "mangohud", "prime-run", "gamescope"];

pub const LAUNCHER_NAME: &str = "natsupak";
pub const LAUNCHER_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Feature flags implied by an instance's settings.
pub fn instance_features(instance: &Instance) -> Features {
    Features {
        is_demo_user: false,
        has_custom_resolution: instance.config.resolution.is_some(),
    }
}

/// Per-launch filesystem setup: game dir, natives, legacy asset layout.
pub fn stage_instance(data: &DataDir, instance: &Instance, prepared: &PreparedVersion) -> Result<()> {
    let game_dir = instance.game_dir();
    std::fs::create_dir_all(&game_dir).at(&game_dir)?;
    extract_natives(&prepared.libraries.natives, &instance.natives_dir())?;
    if let Some((id, index)) = &prepared.assets {
        materialize_legacy_assets(data, id, index, &game_dir)?;
    }
    Ok(())
}

/// A fully resolved process invocation.
#[derive(Debug, Clone)]
pub struct GameCommand {
    pub program: PathBuf,
    pub args: Vec<String>,
    /// Added on top of the launcher's environment.
    pub env: BTreeMap<String, String>,
    pub cwd: PathBuf,
    /// Settings that could not be applied; the game still starts.
    pub warnings: Vec<String>,
    secrets: Vec<String>,
}

impl GameCommand {
    /// Shell-quoted command line with tokens redacted, for logs and dry runs.
    pub fn display(&self) -> String {
        let redact = |s: &str| {
            let mut s = s.to_owned();
            for secret in self.secrets.iter().filter(|s| s.len() > 1) {
                s = s.replace(secret.as_str(), "<redacted>");
            }
            s
        };
        let mut parts: Vec<String> = self.env.iter().map(|(k, v)| format!("{k}={}", quote(v))).collect();
        parts.push(quote(&self.program.to_string_lossy()));
        parts.extend(self.args.iter().map(|a| quote(&redact(a))));
        parts.join(" ")
    }

    /// Starts the game. Output arrives on the returned receiver, which closes
    /// once the process has closed both pipes.
    pub fn spawn(&self) -> Result<(GameProcess, GameLogs)> {
        let mut cmd = Command::new(&self.program);
        cmd.args(&self.args)
            .envs(&self.env)
            .current_dir(&self.cwd)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        // Its own process group: Ctrl+C in the terminal running Natsupak (or
        // Natsupak exiting) leaves the game running; it is adopted on restart.
        #[cfg(unix)]
        cmd.process_group(0);
        // No console window for java.exe, and not killed with Natsupak's.
        #[cfg(windows)]
        cmd.creation_flags(CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP);
        let mut child = cmd.spawn().at(&self.program)?;

        let (tx, logs) = mpsc::unbounded_channel();
        if let Some(out) = child.stdout.take() {
            tokio::spawn(forward_lines(out, LogStream::Stdout, tx.clone()));
        }
        if let Some(err) = child.stderr.take() {
            tokio::spawn(forward_lines(err, LogStream::Stderr, tx));
        }
        let process = GameProcess {
            child,
            started: SystemTime::now(),
        };
        Ok((process, logs))
    }
}

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
#[cfg(windows)]
const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;

/// What separates classpath entries (`;` on Windows, where `:` is in paths).
pub const CLASSPATH_SEPARATOR: &str = if cfg!(windows) { ";" } else { ":" };

fn quote(s: &str) -> String {
    shlex::try_quote(s).map(|c| c.into_owned()).unwrap_or_else(|_| s.to_owned())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum LogStream {
    Stdout,
    Stderr,
}

#[derive(Debug, Clone)]
pub struct LogLine {
    pub stream: LogStream,
    pub text: String,
}

async fn forward_lines(pipe: impl AsyncRead + Unpin, stream: LogStream, tx: mpsc::UnboundedSender<LogLine>) {
    let mut reader = BufReader::new(pipe);
    let mut buf = Vec::new();
    loop {
        buf.clear();
        match reader.read_until(b'\n', &mut buf).await {
            Ok(0) | Err(_) => break,
            Ok(_) => {
                let text = String::from_utf8_lossy(&buf).trim_end_matches(['\n', '\r']).to_owned();
                if tx.send(LogLine { stream, text }).is_err() {
                    break;
                }
            }
        }
    }
}

pub type GameLogs = mpsc::UnboundedReceiver<LogLine>;

/// A running game.
pub struct GameProcess {
    child: Child,
    pub started: SystemTime,
}

impl GameProcess {
    pub fn pid(&self) -> Option<u32> {
        self.child.id()
    }

    pub async fn wait(&mut self) -> Result<ExitStatus> {
        self.child
            .wait()
            .await
            .map_err(|source| Error::Io { path: PathBuf::from("<game process>"), source })
    }

    pub async fn kill(&mut self) -> Result<()> {
        self.child
            .kill()
            .await
            .map_err(|source| Error::Io { path: PathBuf::from("<game process>"), source })
    }
}

/// Newest crash report written since `since`, if any.
pub fn find_crash_report(game_dir: &Path, since: SystemTime) -> Option<PathBuf> {
    std::fs::read_dir(game_dir.join("crash-reports"))
        .ok()?
        .filter_map(|e| e.ok())
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .filter(|(t, _)| *t >= since)
        .max_by_key(|(t, _)| *t)
        .map(|(_, p)| p)
}

/// Builds the full command: wrapper, java, JVM args, main class, game args.
pub fn build_command(
    data: &DataDir,
    instance: &Instance,
    prepared: &PreparedVersion,
    account: &LaunchAccount,
) -> Result<GameCommand> {
    let cfg = &instance.config;
    let version = &prepared.version;
    let features = instance_features(instance);
    let game_dir = instance.game_dir();
    let natives_dir = instance.natives_dir();

    let mut classpath: Vec<String> = prepared
        .libraries
        .classpath
        .iter()
        .map(|p| p.to_string_lossy().into_owned())
        .collect();
    classpath.push(prepared.client_jar.to_string_lossy().into_owned());

    let (asset_id, game_assets) = match &prepared.assets {
        Some((id, index)) => (id.clone(), game_assets_dir(data, id, index, &game_dir)),
        None => ("legacy".to_owned(), data.assets()),
    };
    let (width, height) = cfg
        .resolution
        .map(|r| (r.width.to_string(), r.height.to_string()))
        .unwrap_or_default();
    let path = |p: &Path| p.to_string_lossy().into_owned();

    let vars: HashMap<&str, String> = HashMap::from([
        ("auth_player_name", account.username.clone()),
        ("auth_uuid", account.uuid.clone()),
        ("auth_access_token", account.access_token.clone()),
        ("auth_session", format!("token:{}:{}", account.access_token, account.uuid)),
        ("auth_xuid", account.xuid.clone()),
        ("clientid", String::new()),
        ("user_type", account.user_type.clone()),
        ("user_properties", "{}".to_owned()),
        ("version_name", version.id.clone()),
        ("version_type", version.kind.clone().unwrap_or_else(|| "release".into())),
        ("game_directory", path(&game_dir)),
        ("assets_root", path(&data.assets())),
        ("game_assets", path(&game_assets)),
        ("assets_index_name", asset_id),
        ("natives_directory", path(&natives_dir)),
        ("library_directory", path(&data.libraries())),
        ("classpath", classpath.join(CLASSPATH_SEPARATOR)),
        ("classpath_separator", CLASSPATH_SEPARATOR.to_owned()),
        ("launcher_name", LAUNCHER_NAME.to_owned()),
        ("launcher_version", LAUNCHER_VERSION.to_owned()),
        ("resolution_width", width.clone()),
        ("resolution_height", height.clone()),
    ]);
    let sub = |s: &str| substitute(s, &vars);

    // JVM arguments
    let mut args = Vec::new();
    let jvm: Vec<&str> = match &version.arguments {
        Some(a) => expand(&a.jvm, &features).collect(),
        None => Vec::new(),
    };
    // Pre-1.13 versions carry no JVM arguments, and an old modded profile
    // may add some without the class path: then the vanilla launcher's
    // defaults come first.
    if !jvm.iter().any(|a| a.contains("${classpath}")) {
        for a in [
                "-Djava.library.path=${natives_directory}",
                "-Dminecraft.launcher.brand=${launcher_name}",
                "-Dminecraft.launcher.version=${launcher_version}",
                "-cp",
                "${classpath}",
            ] {
            args.push(sub(a));
        }
    }
    args.extend(jvm.into_iter().map(sub));
    if let (Some(path), Some(client)) = (
        &prepared.log_config,
        version.logging.as_ref().and_then(|l| l.client.as_ref()),
    ) {
        args.push(client.argument.replace("${path}", &path.to_string_lossy()));
    }
    // Belt and braces against Log4Shell on 1.7–1.18.
    args.push("-Dlog4j2.formatMsgNoLookups=true".into());
    if let Some(min) = cfg.java.min_memory_mb {
        args.push(format!("-Xms{min}M"));
    }
    args.push(format!("-Xmx{}M", cfg.java.max_memory_mb));
    args.extend(cfg.java.extra_args.iter().cloned());

    args.push(version.main_class.clone());

    // Game arguments
    if let Some(legacy) = &version.minecraft_arguments {
        args.extend(legacy.split_whitespace().map(sub));
        if features.has_custom_resolution {
            args.extend(["--width".into(), width, "--height".into(), height]);
        }
    } else if let Some(a) = &version.arguments {
        args.extend(expand(&a.game, &features).map(sub));
    }

    // Wrapper: `gamemoderun mangohud` → gamemoderun mangohud java …
    let mut program = prepared.java.clone();
    if let Some(wrapper) = cfg.wrapper.as_deref().filter(|w| !w.trim().is_empty()) {
        // Windows paths use `\` as separator, not as an escape.
        let text = if cfg!(windows) { wrapper.replace('\\', "\\\\") } else { wrapper.to_owned() };
        let mut words = shlex::split(&text)
            .ok_or_else(|| Error::Invalid(format!("cannot parse wrapper command `{wrapper}`")))?;
        // The first word must exist, and so must the well-known wrappers
        // (later words can be arguments, e.g. `gamescope -W 1920 --`).
        if let Some(missing) = words
            .iter()
            .enumerate()
            .filter(|(i, w)| *i == 0 || KNOWN_WRAPPERS.contains(&w.as_str()))
            .map(|(_, w)| w)
            .find(|w| system::find_program(w).is_none())
        {
            return Err(Error::Invalid(format!(
                "The wrapper `{missing}` is not installed. Install it, or remove it in the instance's Launch settings."
            )));
        }
        if !words.is_empty() {
            words.push(prepared.java.to_string_lossy().into_owned());
            words.extend(args);
            program = PathBuf::from(words.remove(0));
            args = words;
        }
    }

    // GPU selection first, so the instance's own variables can override it.
    let mut env = BTreeMap::new();
    let mut warnings = Vec::new();
    if let Some(slot) = &cfg.gpu {
        match system::gpus().into_iter().find(|g| &g.slot == slot) {
            Some(gpu) => env.extend(system::gpu_env(&gpu)),
            None => warnings.push(format!("The GPU chosen for this instance ({slot}) is not present; using the default GPU.")),
        }
    }
    env.extend(cfg.env.clone());

    Ok(GameCommand {
        program,
        args,
        env,
        cwd: game_dir,
        warnings,
        secrets: vec![account.access_token.clone()],
    })
}

fn expand<'a>(args: &'a [Argument], features: &'a Features) -> impl Iterator<Item = &'a str> + 'a {
    args.iter().flat_map(move |a| -> &'a [String] {
        match a {
            Argument::Plain(s) => std::slice::from_ref(s),
            Argument::Conditional { rules, value } if rules_allow(rules, features) => value.as_slice(),
            Argument::Conditional { .. } => &[],
        }
    })
    .map(String::as_str)
}

/// Replaces `${name}` placeholders; unknown ones are left untouched.
pub fn substitute(s: &str, vars: &HashMap<&str, String>) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(start) = rest.find("${") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        match after.find('}') {
            Some(end) => {
                let key = &after[..end];
                match vars.get(key) {
                    Some(v) => out.push_str(v),
                    None => out.push_str(&rest[start..start + 2 + end + 1]),
                }
                rest = &after[end + 1..];
            }
            None => {
                out.push_str(&rest[start..]);
                rest = "";
            }
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn substitution() {
        let vars = HashMap::from([("a", "1".to_owned()), ("natives_directory", "/n".to_owned())]);
        assert_eq!(substitute("x${a}y", &vars), "x1y");
        assert_eq!(substitute("-Dp=${natives_directory}/java", &vars), "-Dp=/n/java");
        assert_eq!(substitute("${unknown}-${a}", &vars), "${unknown}-1");
        assert_eq!(substitute("open ${a", &vars), "open ${a");
    }
}
