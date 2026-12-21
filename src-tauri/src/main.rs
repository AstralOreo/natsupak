//! Natsupak desktop app: thin Tauri commands over natsu-core/natsu-auth.

// No console window next to the app on Windows (release builds).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod accounts;
mod configs;
mod curseforge;
mod desktop;
mod discord;
mod discord_ipc;
mod game;
mod gitea;
mod icons;
mod instances;
mod launch;
mod loaders;
mod modrinth;
mod modpacks;
mod mods;
mod settings;
mod state;
mod system;
mod theme;
mod update;

use natsu_core::config::Config;
use tauri::Manager;

use crate::state::AppState;

fn main() {
    // WebKitGTK's DMA-BUF renderer is left on: turning it off made scrolling
    // laggy. Older WebKitGTK showed a blank window with it on some GPU and
    // compositor setups; run with WEBKIT_DISABLE_DMABUF_RENDERER=1 if so.

    let config = Config::load().unwrap_or_else(|e| {
        eprintln!("natsupak: {e}; using default settings");
        Config::default()
    });
    let data_dir = config.data_dir.clone();
    let state = AppState::new(config).expect("failed to create HTTP client");

    tauri::Builder::default()
        // First, so a second start hands over to the running app and quits
        // before setting anything up.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.unminimize();
                let _ = w.show();
                let _ = w.set_focus();
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(desktop::navigation_guard())
        .manage(state)
        .manage(theme::ThemeState::default())
        .setup(move |app| {
            theme::start_watcher(app.handle().clone());
            // Let the webview show instance icons and screenshots from the data folder.
            if let Some(dir) = &data_dir {
                app.asset_protocol_scope().allow_directory(dir, true)?;
            }
            // Read every instance's mods in the background so their lists open instantly.
            if let Some(dir) = &data_dir {
                let data = natsu_core::paths::DataDir::new(dir.clone());
                std::thread::spawn(move || {
                    for inst in natsu_core::instance::Instance::list(&data).unwrap_or_default() {
                        mods::read_mods(&inst.game_dir().join("mods"));
                    }
                });
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            settings::get_config,
            settings::default_data_dir,
            settings::set_data_dir,
            settings::save_settings,
            settings::set_check_updates,
            update::check_update,
            update::install_update,
            update::restart_to_update,
            discord::discord_set_activity,
            discord::set_discord,
            settings::list_versions,
            game::get_game_defaults,
            game::set_game_defaults,
            game::get_game_options,
            game::set_game_options,
            game::capture_game_options,
            game::clear_game_options,
            settings::open_path,
            settings::open_url,
            modrinth::resolve_link,
            instances::list_instances,
            instances::get_instance,
            instances::create_instance,
            instances::update_instance,
            instances::delete_instance,
            instances::set_instance_icon,
            instances::set_instance_group,
            instances::clone_instance,
            instances::export_logs,
            icons::list_icons,
            icons::import_icon,
            icons::delete_icon,
            loaders::list_loader_versions,
            instances::list_content,
            mods::list_mods,
            configs::config_list,
            configs::config_read,
            configs::config_write,
            mods::set_mod_enabled,
            mods::add_mod_files,
            gitea::gitea_status,
            gitea::gitea_save,
            gitea::gitea_test,
            curseforge::curseforge_status,
            curseforge::curseforge_save,
            curseforge::curseforge_test,
            gitea::gitea_upload_info,
            gitea::gitea_upload,
            modpacks::pack_fetch_manual,
            modrinth::modrinth_search,
            modrinth::modrinth_project,
            modrinth::modrinth_versions,
            modrinth::modrinth_categories,
            modrinth::modrinth_version,
            modrinth::content_list,
            modrinth::content_updates,
            modrinth::content_install,
            modrinth::content_remove,
            modrinth::content_set_pinned,
            modrinth::content_set_locked,
            modpacks::pack_import,
            modpacks::pack_install,
            modpacks::pack_repair,
            modpacks::instance_refresh,
            modpacks::pack_export_entries,
            modpacks::pack_export,
            launch::launch_instance,
            launch::adopt_games,
            launch::stop_instance,
            launch::cancel_task,
            accounts::list_accounts,
            accounts::start_login,
            accounts::login_browser,
            accounts::complete_login,
            accounts::cancel_login,
            accounts::set_active_account,
            accounts::remove_account,
            system::system_info,
            theme::get_theme,
            theme::set_theme_mode,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Natsupak");
}
