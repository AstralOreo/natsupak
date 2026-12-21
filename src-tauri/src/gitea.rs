//! Gitea as a mod source: settings (URL, topic, keyring token), a
//! connection test, and uploading an installed mod as a new release.

use natsu_core::{config::GiteaSource, instance::Instance};
use natsu_mods::{
    Target, content,
    gitea::{self, Publish, Published},
    modrinth::{ProjectType, SearchQuery, Source},
};
use serde::Serialize;
use tauri::State;

use crate::state::{AppState, CmdResult, err};

/// Keyring key for a server: its host (and port), lowercase.
pub fn token_key(url: &str) -> String {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    rest.split('/').next().unwrap_or(rest).to_ascii_lowercase()
}

#[derive(Serialize)]
pub struct GiteaStatus {
    url: Option<String>,
    topic: String,
    owner: Option<String>,
    has_token: bool,
}

async fn status(state: &AppState) -> GiteaStatus {
    let cfg = state.config().gitea;
    let has_token = match &cfg {
        Some(g) => state.gitea_token(&g.url).await.is_some(),
        None => false,
    };
    GiteaStatus {
        topic: cfg.as_ref().map_or_else(natsu_core::config::default_gitea_topic, |g| g.topic.clone()),
        owner: cfg.as_ref().and_then(|g| g.owner.clone()),
        url: cfg.map(|g| g.url),
        has_token,
    }
}

#[tauri::command]
pub async fn gitea_status(state: State<'_, AppState>) -> CmdResult<GiteaStatus> {
    Ok(status(&state).await)
}

/// Saves the server. `token`: `None` keeps the stored one, `""` removes it.
#[tauri::command]
pub async fn gitea_save(
    state: State<'_, AppState>,
    url: Option<String>,
    topic: Option<String>,
    owner: Option<String>,
    token: Option<String>,
) -> CmdResult<GiteaStatus> {
    let owner = owner.map(|o| o.trim().to_owned()).filter(|o| !o.is_empty());
    let url = url
        .map(|u| u.trim().trim_end_matches('/').to_owned())
        .filter(|u| !u.is_empty());
    if let Some(u) = &url
        && !u.starts_with("https://")
    {
        return err("Use the server's https:// address");
    }
    let topic = topic
        .map(|t| t.trim().to_ascii_lowercase())
        .filter(|t| !t.is_empty())
        .unwrap_or_else(natsu_core::config::default_gitea_topic);
    if let (Some(u), Some(t)) = (&url, token) {
        let key = token_key(u);
        let t = t.trim();
        if t.is_empty() {
            natsu_auth::tokens::delete("gitea", &key).await?;
        } else {
            natsu_auth::tokens::delete("gitea", &key).await?;
            natsu_auth::tokens::save("gitea", &key, &format!("Natsupak: Gitea {key}"), t).await?;
        }
    }
    // Also when saving fails: the keyring may have changed already.
    *state.gitea_token.lock().await = None;
    {
        let mut cfg = state.config.write().unwrap();
        cfg.gitea = url.map(|url| GiteaSource { url, topic, owner });
        cfg.save()?;
    }
    *state.gitea_token.lock().await = None;
    Ok(status(&state).await)
}

#[derive(Serialize)]
pub struct GiteaTest {
    /// The token's user, when a token is set.
    user: Option<String>,
    /// Repos with the topic the launcher can see.
    mods: u32,
}

#[tauri::command]
pub async fn gitea_test(state: State<'_, AppState>) -> CmdResult<GiteaTest> {
    let cat = state.catalog().await;
    let g = cat.gitea()?;
    g.invalidate();
    let user = if g.has_token() { Some(g.whoami().await?) } else { None };
    let q = SearchQuery {
        source: Source::Gitea,
        project_type: None,
        limit: 1,
        ..Default::default()
    };
    let mods = g.search(&q).await?.total_hits;
    Ok(GiteaTest { user, mods })
}

fn mod_path(state: &AppState, id: &str, file: &str) -> CmdResult<(Instance, std::path::PathBuf)> {
    if file.is_empty() || file.starts_with('.') || file.contains(['/', '\\']) {
        return err(format!("not a mod file: {file}"));
    }
    let inst = Instance::load(&state.data()?, id)?;
    let path = inst.game_dir().join("mods").join(file);
    Ok((inst, path))
}

/// Suggested upload fields for an installed mod, from its jar.
#[derive(Serialize)]
pub struct UploadInfo {
    repo: String,
    title: String,
    description: String,
    version: String,
    loaders: Vec<String>,
    game_versions: Vec<String>,
    /// The token's user (owner of new repos).
    owner: String,
    server: String,
}

#[tauri::command]
pub async fn gitea_upload_info(state: State<'_, AppState>, id: String, file: String) -> CmdResult<UploadInfo> {
    let (inst, path) = mod_path(&state, &id, &file)?;
    let cat = state.catalog().await;
    let g = cat.gitea()?;
    if !g.has_token() {
        return err("Add a Gitea access token in Settings → Gitea to upload");
    }
    let owner = g.whoami().await?;
    let jar = tokio::task::spawn_blocking(move || crate::mods::jar_info(&path)).await?;
    let stem = file.strip_suffix(".disabled").unwrap_or(&file);
    let stem = stem.strip_suffix(".jar").unwrap_or(stem);
    let title = jar.as_ref().and_then(|j| j.name.clone()).unwrap_or_else(|| stem.to_owned());
    let mut loaders: Vec<String> = jar.as_ref().and_then(|j| j.loader).map(str::to_owned).into_iter().collect();
    if loaders.is_empty()
        && let Some(l) = &inst.config.loader
    {
        loaders.push(format!("{:?}", l.kind).to_ascii_lowercase());
    }
    Ok(UploadInfo {
        repo: gitea::repo_name_for(jar.as_ref().and_then(|j| j.id.as_deref()).unwrap_or(&title)),
        description: jar.as_ref().and_then(|j| j.description.clone()).unwrap_or_default(),
        version: jar.as_ref().and_then(|j| j.version.clone()).unwrap_or_default(),
        title,
        loaders,
        game_versions: vec![inst.config.minecraft_version.clone()],
        owner,
        server: g.base().to_owned(),
    })
}

/// Uploads an installed mod as a new release and marks the file as coming
/// from Gitea, so it shows as that project and gets its updates.
#[tauri::command]
pub async fn gitea_upload(
    state: State<'_, AppState>,
    id: String,
    file: String,
    publish: Publish,
) -> CmdResult<Published> {
    let (inst, path) = mod_path(&state, &id, &file)?;
    let cat = state.catalog().await;
    let g = cat.gitea()?;
    let p = path.clone();
    let (sha1, icon) = tokio::task::spawn_blocking(move || {
        let sha1 = natsu_download::sha1_file(&p);
        let icon = crate::mods::jar_info(&p).and_then(|j| j.icon_png);
        (sha1, icon)
    })
    .await?;
    let publish = Publish {
        kind: ProjectType::Mod,
        ..publish
    };
    let done = g.publish(&publish, &path, &sha1?, icon.as_deref()).await?;
    content::set_source(
        &Target::of(&inst),
        "mods",
        &file,
        &done.project_id,
        &done.version_id,
        &done.version_number,
    )?;
    Ok(done)
}

#[cfg(test)]
mod tests {
    #[test]
    fn token_key_is_host() {
        assert_eq!(super::token_key("https://Gitea.Example.net/"), "gitea.example.net");
        assert_eq!(super::token_key("https://g.example:3000/sub"), "g.example:3000");
    }
}
