use std::sync::atomic::{AtomicI64, Ordering};

use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow};
use tauri_plugin_notification::NotificationExt;
use tauri_plugin_opener::OpenerExt;
use url::Url;

use crate::config::{is_facebook_host, UPDATE_REPO};
use crate::downloads;
use crate::model::{BinaryDownloadParams, DownloadParams, DownloadRecord, Settings};
use crate::store::Store;
use crate::windows;

static BADGE: AtomicI64 = AtomicI64::new(0);

/// Settings and other administrative commands are only reachable from the
/// local windows. The remote Messenger page may read preferences and emit
/// notifications, but it must not be able to rewrite local state.
fn local_only(window: &WebviewWindow) -> Result<(), String> {
    if window.label() == "main" {
        return Err("This command is not available to the remote page".into());
    }
    Ok(())
}

fn setting_value(settings: &Settings, key: &str) -> Result<Value, String> {
    Ok(match key {
        "notificationsEnabled" => json!(settings.notifications_enabled),
        "showDetails" => json!(settings.show_details),
        "badgeEnabled" => json!(settings.badge_enabled),
        "badgeCountEnabled" => json!(settings.badge_count_enabled),
        "startupNotifications" => json!(settings.startup_notifications),
        "mutedChatPolicy" => json!(settings.muted_chat_policy),
        "theme" => json!(settings.theme),
        "zoom" => json!(settings.zoom),
        _ => return Err(format!("Unknown setting: {key}")),
    })
}

fn apply_setting(settings: &mut Settings, key: &str, value: &Value) -> Result<(), String> {
    let boolean = |value: &Value| {
        value
            .as_bool()
            .ok_or_else(|| format!("Setting {key} expects a boolean"))
    };
    match key {
        "notificationsEnabled" => settings.notifications_enabled = boolean(value)?,
        "showDetails" => settings.show_details = boolean(value)?,
        "badgeEnabled" => settings.badge_enabled = boolean(value)?,
        "badgeCountEnabled" => settings.badge_count_enabled = boolean(value)?,
        "startupNotifications" => settings.startup_notifications = boolean(value)?,
        "mutedChatPolicy" => {
            settings.muted_chat_policy = value
                .as_str()
                .ok_or_else(|| "mutedChatPolicy expects a string".to_string())?
                .to_string()
        }
        "theme" => {
            settings.theme = value
                .as_str()
                .ok_or_else(|| "theme expects a string".to_string())?
                .to_string()
        }
        "zoom" => {
            settings.zoom = value
                .as_f64()
                .ok_or_else(|| "zoom expects a number".to_string())?
        }
        _ => return Err(format!("Unknown setting: {key}")),
    }
    settings.sanitize();
    Ok(())
}

/// Diagnostic sink for the injected scripts. Messages are bounded and only go
/// to stderr; no message content should be logged.
#[tauri::command]
pub fn client_log(message: String) {
    let message: String = message.chars().take(500).collect();
    eprintln!("[client] {message}");
}

#[tauri::command]
pub fn get_app_version(app: AppHandle) -> String {
    app.package_info().version.to_string()
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectInfo {
    version: String,
    repo: String,
    repo_url: String,
}

#[tauri::command]
pub fn get_project_info(app: AppHandle) -> ProjectInfo {
    ProjectInfo {
        version: app.package_info().version.to_string(),
        repo: UPDATE_REPO.to_string(),
        repo_url: format!("https://github.com/{UPDATE_REPO}"),
    }
}

#[tauri::command]
pub fn get_runtime_preferences(state: State<'_, Store>) -> Settings {
    eprintln!("[ipc] get_runtime_preferences");
    state.settings()
}

#[tauri::command]
pub fn set_runtime_preferences(
    window: WebviewWindow,
    app: AppHandle,
    state: State<'_, Store>,
    mut preferences: Settings,
) -> Result<Settings, String> {
    local_only(&window)?;
    preferences.sanitize();
    let saved = state.update_settings(preferences)?;
    let _ = app.emit("preferences-changed", &saved);
    windows::apply_window_preferences(&app, &saved);
    Ok(saved)
}

#[tauri::command]
pub fn get_runtime_state_flag(state: State<'_, Store>, key: String) -> bool {
    state.get_flag(&key)
}

#[tauri::command]
pub fn set_runtime_state_flag(
    state: State<'_, Store>,
    key: String,
    value: bool,
) -> Result<(), String> {
    state.set_flag(&key, value)
}

#[tauri::command]
pub fn claim_startup_notification_onboarding_check(
    state: State<'_, Store>,
) -> Result<bool, String> {
    const KEY: &str = "notificationOnboardingClaimed";
    let first_run = !state.get_flag(KEY);
    if first_run {
        state.set_flag(KEY, true)?;
    }
    Ok(first_run)
}

#[tauri::command]
pub fn consume_startup_update_channel_override(app: AppHandle) -> Option<String> {
    let path = app
        .path()
        .app_config_dir()
        .ok()?
        .join("update-channel-override");
    let value = std::fs::read_to_string(&path).ok()?;
    let _ = std::fs::remove_file(&path);
    let value = value.trim().to_string();
    if value.is_empty() {
        None
    } else {
        Some(value)
    }
}

#[tauri::command]
pub fn get_app_setting(state: State<'_, Store>, key: String) -> Result<Value, String> {
    setting_value(&state.settings(), &key)
}

#[tauri::command]
pub fn set_app_setting(
    window: WebviewWindow,
    app: AppHandle,
    state: State<'_, Store>,
    key: String,
    value: Value,
) -> Result<(), String> {
    local_only(&window)?;
    let mut settings = state.settings();
    apply_setting(&mut settings, &key, &value)?;
    let saved = state.update_settings(settings)?;
    let _ = app.emit("preferences-changed", &saved);
    windows::apply_window_preferences(&app, &saved);
    Ok(())
}

#[tauri::command]
pub fn send_notification(
    app: AppHandle,
    title: String,
    body: Option<String>,
    silent: Option<bool>,
) -> Result<(), String> {
    if !app.state::<Store>().settings().notifications_enabled {
        return Ok(());
    }
    let title = title.trim();
    if title.is_empty() {
        return Ok(());
    }
    let mut builder = app.notification().builder().title(title);
    if let Some(body) = body.filter(|b| !b.trim().is_empty()) {
        builder = builder.body(body);
    }
    if silent.unwrap_or(false) {
        builder = builder.silent();
    }
    builder.show().map_err(|e| e.to_string())
}

fn apply_badge(app: &AppHandle, count: i64) {
    BADGE.store(count, Ordering::Relaxed);
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    let settings = app.state::<Store>().settings();
    if !settings.badge_enabled || count <= 0 {
        let _ = window.set_badge_count(None);
        #[cfg(target_os = "macos")]
        let _ = window.set_badge_label(None);
        return;
    }
    let _ = window.set_badge_count(Some(count));
    #[cfg(target_os = "macos")]
    {
        let label = if settings.badge_count_enabled {
            Some(count.to_string())
        } else {
            Some("•".to_string())
        };
        let _ = window.set_badge_label(label);
    }
}

#[tauri::command]
pub fn set_app_badge(app: AppHandle, count: Option<i64>) {
    apply_badge(&app, count.unwrap_or(0).max(0));
}

#[tauri::command]
pub fn clear_app_badge(app: AppHandle) {
    apply_badge(&app, 0);
}

#[tauri::command]
pub fn set_dock_badge(app: AppHandle, count: Option<i64>) {
    apply_badge(&app, count.unwrap_or(0).max(0));
}

#[tauri::command]
pub fn increment_dock_badge(app: AppHandle, delta: Option<i64>) {
    let next = (BADGE.load(Ordering::Relaxed) + delta.unwrap_or(1)).max(0);
    apply_badge(&app, next);
}

#[tauri::command]
pub async fn download_file(
    app: AppHandle,
    state: State<'_, Store>,
    params: DownloadParams,
) -> Result<DownloadRecord, String> {
    eprintln!(
        "[downloads] url request: {} ({:?})",
        params.url, params.filename
    );
    let result = downloads::run(app, &state, params).await;
    if let Err(error) = &result {
        eprintln!("[downloads] url error: {error}");
    }
    result
}

#[tauri::command]
pub async fn download_file_by_binary(
    app: AppHandle,
    state: State<'_, Store>,
    params: BinaryDownloadParams,
) -> Result<DownloadRecord, String> {
    eprintln!(
        "[downloads] binary request: {} base64 chars ({:?})",
        params.binary.len(),
        params.filename
    );
    let result = downloads::run_bytes(app, &state, params).await;
    if let Err(error) = &result {
        eprintln!("[downloads] binary error: {error}");
    }
    result
}

#[tauri::command]
pub fn get_download_history(state: State<'_, Store>) -> Vec<DownloadRecord> {
    state.download_history()
}

#[tauri::command]
pub fn clear_download_history(
    window: WebviewWindow,
    state: State<'_, Store>,
) -> Result<(), String> {
    local_only(&window)?;
    state.clear_downloads()
}

#[tauri::command]
pub fn open_download_history_item(
    window: WebviewWindow,
    app: AppHandle,
    state: State<'_, Store>,
    id: String,
) -> Result<(), String> {
    local_only(&window)?;
    let record = state.find_download(&id).ok_or("Unknown download")?;
    app.opener()
        .open_path(record.path, None::<&str>)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn reveal_download_history_item(
    window: WebviewWindow,
    app: AppHandle,
    state: State<'_, Store>,
    id: String,
) -> Result<(), String> {
    local_only(&window)?;
    let record = state.find_download(&id).ok_or("Unknown download")?;
    app.opener()
        .reveal_item_in_dir(record.path)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn webview_navigate(window: WebviewWindow, action: String) -> Result<(), String> {
    let script = match action.as_str() {
        "back" => "history.back()",
        "forward" => "history.forward()",
        "reload" => "location.reload()",
        _ => return Err(format!("Unknown navigation action: {action}")),
    };
    window.eval(script).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn set_zoom(window: WebviewWindow, scale: f64) -> Result<(), String> {
    if !scale.is_finite() {
        return Err("Invalid zoom".into());
    }
    window
        .set_zoom(scale.clamp(0.5, 2.5))
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn update_theme_mode(window: WebviewWindow, mode: String) -> Result<(), String> {
    let theme = match mode.as_str() {
        "light" => Some(tauri::Theme::Light),
        "dark" => Some(tauri::Theme::Dark),
        _ => None,
    };
    window.set_theme(theme).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn restart_app(window: WebviewWindow, app: AppHandle) -> Result<(), String> {
    local_only(&window)?;
    app.restart();
}

#[tauri::command]
pub fn open_external(app: AppHandle, url: String) -> Result<(), String> {
    let parsed = Url::parse(&url).map_err(|_| "Invalid URL".to_string())?;
    match parsed.scheme() {
        "http" | "https" => {
            if parsed.scheme() == "https"
                && parsed.host_str().map(is_facebook_host).unwrap_or(false)
            {
                // Keep Facebook links inside the app; this command is only for
                // leaving the Facebook origin.
                if let Some(window) = app.get_webview_window("main") {
                    window.navigate(parsed).map_err(|e| e.to_string())?;
                }
                return Ok(());
            }
            windows::open_external_deduped(parsed.as_str());
            Ok(())
        }
        "mailto" => {
            windows::open_external_deduped(parsed.as_str());
            Ok(())
        }
        _ => Err("Only http(s) and mailto links can be opened".into()),
    }
}

#[tauri::command]
pub fn open_privacy_settings() -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg("x-apple.systempreferences:com.apple.preference.security?Privacy")
            .spawn()
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
    #[cfg(not(target_os = "macos"))]
    {
        Err("Opening the OS privacy settings is only implemented on macOS".into())
    }
}

#[tauri::command]
pub fn open_preferences_window(app: AppHandle) -> Result<(), String> {
    windows::open_local(
        &app,
        "preferences",
        "Preferences",
        "preferences.html",
        560.0,
        640.0,
    )
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn open_about_window(app: AppHandle) -> Result<(), String> {
    windows::open_local(
        &app,
        "about",
        "About Messenger Desktop",
        "about.html",
        460.0,
        520.0,
    )
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn open_updates_window(app: AppHandle) -> Result<(), String> {
    windows::open_local(&app, "updates", "Updates", "updates.html", 620.0, 620.0)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn focus_composer(app: AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.set_focus();
        let _ = window.eval("window.__MESSENGER_DESKTOP__?.focusComposer?.()");
    }
}

#[derive(serde::Serialize)]
pub struct ReleaseInfo {
    tag_name: String,
    name: String,
    body: String,
    html_url: String,
    published_at: String,
    prerelease: bool,
}

#[tauri::command]
pub async fn fetch_releases(repo: Option<String>) -> Result<Vec<ReleaseInfo>, String> {
    fetch_releases_inner(repo.unwrap_or_else(|| UPDATE_REPO.to_string())).await
}

async fn fetch_releases_inner(repo: String) -> Result<Vec<ReleaseInfo>, String> {
    if !repo
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '/'))
    {
        return Err("Invalid repository name".into());
    }
    let response = reqwest::Client::new()
        .get(format!(
            "https://api.github.com/repos/{repo}/releases?per_page=10"
        ))
        .header(reqwest::header::ACCEPT, "application/vnd.github+json")
        .header(reqwest::header::USER_AGENT, "Messenger-Desktop")
        .timeout(std::time::Duration::from_secs(20))
        .send()
        .await
        .map_err(|e| format!("Could not reach GitHub: {e}"))?;
    if !response.status().is_success() {
        return Err(format!(
            "GitHub returned HTTP {} for {repo}",
            response.status()
        ));
    }
    let releases: Vec<Value> = response.json().await.map_err(|e| e.to_string())?;
    Ok(releases
        .into_iter()
        .filter(|release| !release["draft"].as_bool().unwrap_or(false))
        .map(|release| ReleaseInfo {
            tag_name: release["tag_name"].as_str().unwrap_or("").to_string(),
            name: release["name"].as_str().unwrap_or("").to_string(),
            body: release["body"].as_str().unwrap_or("").to_string(),
            html_url: release["html_url"].as_str().unwrap_or("").to_string(),
            published_at: release["published_at"].as_str().unwrap_or("").to_string(),
            prerelease: release["prerelease"].as_bool().unwrap_or(false),
        })
        .collect())
}

/// This build intentionally does not self-update. A transparent app should not
/// be able to replace its own code silently; the UI links to the release page
/// and the user installs the package they can inspect.
#[tauri::command]
pub fn install_update(_app: AppHandle, _tag: String) -> Result<(), String> {
    Err(
        "Automatic updates are disabled in this build. Download the release you want from the project page and install it yourself."
            .into(),
    )
}

#[tauri::command]
pub fn open_release_page(app: AppHandle, url: String) -> Result<(), String> {
    open_external(app, url)
}
