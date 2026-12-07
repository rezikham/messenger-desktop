mod commands;
mod config;
mod downloads;
mod model;
mod store;
mod windows;

use tauri::Manager;

/// The injected code is concatenated at compile time so the shipped binary and
/// the repository contain byte-for-byte the same scripts.
const INJECT_SCRIPT: &str = concat!(
    include_str!("../inject/00-early.js"),
    "\n",
    include_str!("../inject/20-notifications.js"),
    "\n",
    include_str!("../inject/30-auth-bridge.js"),
    "\n",
    include_str!("../inject/40-links.js"),
    "\n",
    include_str!("../inject/50-downloads.js"),
    "\n",
    include_str!("../inject/60-badge.js"),
    "\n",
    include_str!("../inject/70-shortcuts.js"),
);

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let store = store::Store::load(app.handle())
                .map_err(|error| -> Box<dyn std::error::Error> { error.into() })?;
            app.manage(store);

            windows::create_main_window(app.handle(), INJECT_SCRIPT)?;
            windows::install_menu(app.handle())?;

            let settings = app.state::<store::Store>().settings();
            windows::apply_window_preferences(app.handle(), &settings);

            Ok(())
        })
        .on_menu_event(|app, event| match event.id().0.as_str() {
            "about" => {
                let _ = windows::open_local(
                    app,
                    "about",
                    "About Messenger Desktop",
                    "about.html",
                    460.0,
                    540.0,
                );
            }
            "preferences" => {
                let _ = windows::open_local(
                    app,
                    "preferences",
                    "Preferences",
                    "preferences.html",
                    560.0,
                    660.0,
                );
            }
            "updates" => {
                let _ =
                    windows::open_local(app, "updates", "Updates", "updates.html", 620.0, 640.0);
            }
            "reload" => {
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.eval("location.reload()");
                }
            }
            "focus-composer" => {
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.set_focus();
                    let _ = window.eval("window.__MESSENGER_DESKTOP__?.focusComposer?.()");
                }
            }
            "devtools" => {
                if let Some(window) = app.get_webview_window("main") {
                    #[cfg(debug_assertions)]
                    window.open_devtools();
                    #[cfg(not(debug_assertions))]
                    let _ = window
                        .eval("console.info('Developer tools are disabled in release builds')");
                }
            }
            _ => {}
        })
        .invoke_handler(tauri::generate_handler![
            commands::client_log,
            commands::get_app_version,
            commands::get_project_info,
            commands::get_runtime_preferences,
            commands::set_runtime_preferences,
            commands::get_runtime_state_flag,
            commands::set_runtime_state_flag,
            commands::claim_startup_notification_onboarding_check,
            commands::consume_startup_update_channel_override,
            commands::get_app_setting,
            commands::set_app_setting,
            commands::send_notification,
            commands::set_app_badge,
            commands::clear_app_badge,
            commands::set_dock_badge,
            commands::increment_dock_badge,
            commands::download_file,
            commands::download_file_by_binary,
            commands::get_download_history,
            commands::clear_download_history,
            commands::open_download_history_item,
            commands::reveal_download_history_item,
            commands::webview_navigate,
            commands::set_zoom,
            commands::update_theme_mode,
            commands::restart_app,
            commands::open_external,
            commands::open_privacy_settings,
            commands::open_preferences_window,
            commands::open_about_window,
            commands::open_updates_window,
            commands::focus_composer,
            commands::fetch_releases,
            commands::install_update,
            commands::open_release_page,
        ])
        .run(tauri::generate_context!())
        .expect("failed to run Messenger Desktop");
}
