use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use tauri::menu::{MenuBuilder, MenuItemBuilder, PredefinedMenuItem, SubmenuBuilder};
use tauri::webview::NewWindowResponse;
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};

use crate::config::{is_allowed_navigation, is_app_link_proxy, APP_NAME, MESSENGER_URL};
use crate::model::Settings;

/// Browser opens are deduplicated for a short window. Messenger retries a
/// blocked navigation several times in a row; without this the user gets a tab
/// per retry.
static MAIN_CREATED: OnceLock<Instant> = OnceLock::new();

fn in_startup_grace() -> bool {
    MAIN_CREATED
        .get()
        .map(|created| created.elapsed() < Duration::from_secs(6))
        .unwrap_or(false)
}

pub fn open_external_deduped(url: &str) {
    // Startup redirects (including Messenger's app-link proxy) are noise: do
    // not launch the system browser while the app is still loading.
    if in_startup_grace() {
        eprintln!("[navigation] suppressed startup external open: {url}");
        return;
    }

    static LAST: OnceLock<Mutex<(String, Instant)>> = OnceLock::new();
    let last = LAST.get_or_init(|| Mutex::new((String::new(), Instant::now())));
    if let Ok(mut guard) = last.lock() {
        if guard.0 == url && guard.1.elapsed() < Duration::from_secs(3) {
            return;
        }
        guard.0.clear();
        guard.0.push_str(url);
        guard.1 = Instant::now();
    }
    let _ = tauri_plugin_opener::open_url(url, None::<&str>);
}

/// Create the main remote webview. The window is built in code (not in
/// tauri.conf.json) because navigation and new-window policies can only be
/// attached to programmatically created windows.
pub fn create_main_window(app: &AppHandle, initialization_script: &str) -> tauri::Result<()> {
    let url = MESSENGER_URL
        .parse()
        .expect("MESSENGER_URL is a valid absolute URL");
    let app_handle = app.clone();

    WebviewWindowBuilder::new(app, "main", WebviewUrl::External(url))
        .title(APP_NAME)
        .inner_size(1200.0, 780.0)
        .min_inner_size(480.0, 360.0)
        .resizable(true)
        .initialization_script(initialization_script)
        .on_navigation(move |url| {
            if is_app_link_proxy(url) {
                eprintln!("[navigation] ignored app-link proxy: {url}");
                return false;
            }
            if is_allowed_navigation(url) {
                return true;
            }
            if matches!(url.scheme(), "http" | "https") {
                open_external_deduped(url.as_str());
            }
            false
        })
        .on_new_window(move |url, _features| {
            // Never let the remote page spawn an unmanaged Tauri window: a
            // new window would not have the navigation guard or the injected
            // scripts. Facebook popups (login, 2FA) are folded back into the
            // main window; everything else goes to the system browser.
            if is_app_link_proxy(&url) {
                eprintln!("[navigation] ignored app-link popup: {url}");
                return NewWindowResponse::Deny;
            }
            if is_allowed_navigation(&url) {
                if let Some(window) = app_handle.get_webview_window("main") {
                    let _ = window.navigate(url);
                }
            } else if matches!(url.scheme(), "http" | "https") {
                open_external_deduped(url.as_str());
            }
            NewWindowResponse::Deny
        })
        .build()?;

    MAIN_CREATED.get_or_init(Instant::now);
    Ok(())
}

pub fn open_local(
    app: &AppHandle,
    label: &str,
    title: &str,
    page: &str,
    width: f64,
    height: f64,
) -> tauri::Result<()> {
    if let Some(window) = app.get_webview_window(label) {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
        return Ok(());
    }

    WebviewWindowBuilder::new(app, label, WebviewUrl::App(page.into()))
        .title(title)
        .inner_size(width, height)
        .min_inner_size(340.0, 280.0)
        .resizable(true)
        .center()
        .build()?;

    Ok(())
}

pub fn apply_window_preferences(app: &AppHandle, settings: &Settings) {
    if let Some(window) = app.get_webview_window("main") {
        let theme = match settings.theme.as_str() {
            "light" => Some(tauri::Theme::Light),
            "dark" => Some(tauri::Theme::Dark),
            _ => None,
        };
        let _ = window.set_theme(theme);
        let _ = window.set_zoom(settings.zoom);
    }
}

pub fn install_menu(app: &AppHandle) -> tauri::Result<()> {
    let about = MenuItemBuilder::with_id("about", "About Messenger Desktop").build(app)?;
    let preferences = MenuItemBuilder::with_id("preferences", "Preferences…")
        .accelerator("CmdOrCtrl+,")
        .build(app)?;
    let updates = MenuItemBuilder::with_id("updates", "Check for Updates…").build(app)?;
    let reload = MenuItemBuilder::with_id("reload", "Reload")
        .accelerator("CmdOrCtrl+R")
        .build(app)?;
    let focus = MenuItemBuilder::with_id("focus-composer", "Focus Message Box")
        .accelerator("CmdOrCtrl+Shift+M")
        .build(app)?;
    let devtools = MenuItemBuilder::with_id("devtools", "Toggle Developer Tools")
        .accelerator("CmdOrCtrl+Shift+I")
        .build(app)?;

    let app_menu = SubmenuBuilder::new(app, "Messenger")
        .item(&about)
        .item(&preferences)
        .item(&updates)
        .separator()
        .item(&PredefinedMenuItem::quit(app, None)?)
        .build()?;

    let edit_menu = SubmenuBuilder::new(app, "Edit")
        .item(&PredefinedMenuItem::undo(app, None)?)
        .item(&PredefinedMenuItem::redo(app, None)?)
        .separator()
        .item(&PredefinedMenuItem::cut(app, None)?)
        .item(&PredefinedMenuItem::copy(app, None)?)
        .item(&PredefinedMenuItem::paste(app, None)?)
        .item(&PredefinedMenuItem::select_all(app, None)?)
        .build()?;

    let view_menu = SubmenuBuilder::new(app, "View")
        .item(&reload)
        .item(&focus)
        .separator()
        .item(&devtools)
        .item(&PredefinedMenuItem::fullscreen(app, None)?)
        .build()?;

    let menu = MenuBuilder::new(app)
        .items(&[&app_menu, &edit_menu, &view_menu])
        .build()?;
    app.set_menu(menu)?;

    Ok(())
}
