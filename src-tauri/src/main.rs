//! Natsupak desktop app: thin Tauri commands over natsu-core/natsu-auth.

mod accounts;
mod icons;
mod instances;
mod launch;
mod loaders;
mod modrinth;
mod modpacks;
mod mods;
mod settings;
mod state;
mod theme;

use natsu_core::config::Config;
use tauri::Manager;

use crate::state::AppState;

fn main() {
    // WebKitGTK's DMA-BUF renderer leaves the window blank on some
    // GPU/compositor combinations (seen on Hyprland + Intel). Users can opt
    // back in by setting the variable themselves.
    if std::env::var_os("WEBKIT_DISABLE_DMABUF_RENDERER").is_none() {
        // SAFETY: single-threaded at this point, before Tauri starts any threads.
        unsafe { std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1") };
    }

    let config = Config::load().unwrap_or_else(|e| {
        eprintln!("natsupak: {e}; using default settings");
        Config::default()
    });
    let data_dir = config.data_dir.clone();
    let state = AppState::new(config).expect("failed to create HTTP client");

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .manage(state)
        .manage(theme::ThemeState::default())
        .setup(move |app| {
            theme::start_watcher(app.handle().clone());
            // Let the webview show instance icons and screenshots from the data folder.
            if let Some(dir) = &data_dir {
                app.asset_protocol_scope().allow_directory(dir, true)?;
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            settings::get_config,
            settings::default_data_dir,
            settings::set_data_dir,
            settings::save_settings,
            settings::list_versions,
            settings::open_path,
            settings::open_url,
            instances::list_instances,
            instances::get_instance,
            instances::create_instance,
            instances::update_instance,
            instances::delete_instance,
            instances::set_instance_icon,
            icons::list_icons,
            icons::import_icon,
            icons::delete_icon,
            loaders::list_loader_versions,
            instances::list_content,
            mods::list_mods,
            mods::set_mod_enabled,
            modrinth::modrinth_search,
            modrinth::modrinth_project,
            modrinth::modrinth_versions,
            modrinth::modrinth_categories,
            modrinth::content_list,
            modrinth::content_updates,
            modrinth::content_install,
            modrinth::content_remove,
            modrinth::content_set_pinned,
            modpacks::pack_import,
            modpacks::pack_export_candidates,
            modpacks::pack_export,
            launch::launch_instance,
            launch::stop_instance,
            launch::cancel_task,
            accounts::list_accounts,
            accounts::start_login,
            accounts::complete_login,
            accounts::cancel_login,
            accounts::set_active_account,
            accounts::remove_account,
            theme::get_theme,
            theme::set_theme_mode,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Natsupak");
}
