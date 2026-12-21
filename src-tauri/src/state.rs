use std::{
    collections::HashMap,
    sync::{
        Mutex, RwLock,
        atomic::{AtomicU64, Ordering},
    },
};

use natsu_auth::{Authenticator, DeviceCode, KeyringStore};
use natsu_core::{Downloader, config::Config, paths::DataDir};
use serde::Serialize;
use tokio::{sync::oneshot, task::AbortHandle};

/// Error type for commands: serialized to the frontend as a plain message.
#[derive(Debug)]
pub struct CmdError(pub String);

impl<E: std::fmt::Display> From<E> for CmdError {
    fn from(e: E) -> Self {
        Self(e.to_string())
    }
}

impl Serialize for CmdError {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.0)
    }
}

pub type CmdResult<T> = Result<T, CmdError>;

pub fn err<T>(msg: impl Into<String>) -> CmdResult<T> {
    Err(CmdError(msg.into()))
}

/// What an instance is doing right now.
pub enum GameSlot {
    Preparing { task: u64 },
    Running { kill: Option<oneshot::Sender<()>> },
    /// Being repaired, cloned or deleted: it cannot be started meanwhile.
    Busy,
}

/// Holds an instance's slot as `Busy` until dropped.
pub struct BusyGuard<'a> {
    state: &'a AppState,
    id: String,
}

impl Drop for BusyGuard<'_> {
    fn drop(&mut self) {
        let mut games = self.state.games.lock().unwrap_or_else(|e| e.into_inner());
        if matches!(games.get(&self.id), Some(GameSlot::Busy)) {
            games.remove(&self.id);
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum RunState {
    Idle,
    Preparing,
    Running,
}

pub struct AppState {
    pub config: RwLock<Config>,
    downloader: RwLock<Downloader>,
    pub games: Mutex<HashMap<String, GameSlot>>,
    pub tasks: Mutex<HashMap<u64, AbortHandle>>,
    next_task: AtomicU64,
    pub pending_login: Mutex<Option<DeviceCode>>,
    pub login_task: Mutex<Option<AbortHandle>>,
    pub discord: crate::discord::Discord,
    /// The Gitea token from the keyring, once read (`None` = not read yet).
    pub gitea_token: tokio::sync::Mutex<Option<(String, Option<String>)>>,
}

impl AppState {
    pub fn new(config: Config) -> Result<Self, natsu_download::Error> {
        let downloader = Downloader::new(config.download_concurrency)?;
        let discord = crate::discord::Discord::start(crate::discord::effective_app_id(&config));
        Ok(Self {
            discord,
            config: RwLock::new(config),
            downloader: RwLock::new(downloader),
            games: Mutex::default(),
            tasks: Mutex::default(),
            next_task: AtomicU64::new(1),
            pending_login: Mutex::default(),
            login_task: Mutex::default(),
            gitea_token: Default::default(),
        })
    }

    pub fn config(&self) -> Config {
        self.config.read().unwrap().clone()
    }

    /// Changes the settings and saves them. The change is made on a copy and
    /// only kept when saving worked, so memory and disk never disagree.
    pub fn update_config<R>(&self, f: impl FnOnce(&mut Config) -> R) -> natsu_core::Result<R> {
        let mut cfg = self.config.write().unwrap_or_else(|e| e.into_inner());
        let mut next = cfg.clone();
        let r = f(&mut next);
        next.save()?;
        *cfg = next;
        Ok(r)
    }

    pub fn dl(&self) -> Downloader {
        self.downloader.read().unwrap().clone()
    }

    pub fn set_downloader(&self, dl: Downloader) {
        *self.downloader.write().unwrap() = dl;
    }

    pub fn data(&self) -> CmdResult<DataDir> {
        match &self.config.read().unwrap().data_dir {
            Some(dir) => Ok(DataDir::new(dir)),
            None => err("No data folder has been chosen yet"),
        }
    }

    pub fn auth(&self) -> CmdResult<Authenticator<KeyringStore>> {
        let cfg = self.config();
        Ok(Authenticator::new(
            self.dl().client().clone(),
            cfg.azure_client_id.as_deref(),
            &self.data()?,
            KeyringStore,
        ))
    }

    /// The CurseForge client, if an API key is configured.
    pub fn curseforge(&self) -> CmdResult<natsu_mods::CurseForge> {
        match self.config().curseforge_api_key.filter(|k| !k.trim().is_empty()) {
            Some(key) => Ok(natsu_mods::CurseForge::new(self.dl(), key.trim())),
            None => err("CurseForge needs an API key: run `natsu curseforge-key <key>` (it is kept in config.toml)"),
        }
    }

    /// Modrinth plus Gitea and CurseForge when they are configured.
    pub async fn catalog(&self) -> natsu_mods::Catalog {
        let modrinth = natsu_mods::Modrinth::new(self.dl());
        let gitea = match self.config().gitea {
            Some(src) => Some(natsu_mods::Gitea::new(
                self.dl(),
                &src.url,
                &src.topic,
                self.gitea_token(&src.url).await,
            )
            .with_owner(src.owner)),
            None => None,
        };
        natsu_mods::Catalog::new(modrinth, gitea).with_curseforge(self.curseforge().ok())
    }

    /// The keyring token for a Gitea URL (read once, then cached).
    pub async fn gitea_token(&self, url: &str) -> Option<String> {
        let key = crate::gitea::token_key(url);
        let mut cached = self.gitea_token.lock().await;
        // Cached per server, so a token is never sent to another one.
        if cached.as_ref().is_none_or(|(k, _)| *k != key) {
            let token = natsu_auth::tokens::load("gitea", &key).await.ok().flatten();
            *cached = Some((key, token));
        }
        cached.as_ref().and_then(|(_, t)| t.clone())
    }

    pub fn next_task_id(&self) -> u64 {
        self.next_task.fetch_add(1, Ordering::Relaxed)
    }

    pub fn run_state(&self, instance: &str) -> RunState {
        match self.games.lock().unwrap().get(instance) {
            None => RunState::Idle,
            Some(GameSlot::Preparing { .. }) => RunState::Preparing,
            Some(GameSlot::Running { .. }) => RunState::Running,
            Some(GameSlot::Busy) => RunState::Preparing,
        }
    }

    /// Reserves an idle instance for a change that must not overlap a
    /// launch; `doing` finishes the refusal ("Stop the instance before …").
    pub fn reserve(&self, id: &str, doing: &str) -> CmdResult<BusyGuard<'_>> {
        let mut games = self.games.lock().unwrap_or_else(|e| e.into_inner());
        if games.contains_key(id) {
            return Err(CmdError(format!("Stop the instance before {doing}")));
        }
        games.insert(id.to_owned(), GameSlot::Busy);
        Ok(BusyGuard {
            state: self,
            id: id.to_owned(),
        })
    }
}
