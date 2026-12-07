use serde::{Deserialize, Serialize};

/// User-facing preferences. Serialized with camelCase keys so the injected
/// scripts and the local preference window share one vocabulary.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub notifications_enabled: bool,
    pub show_details: bool,
    pub badge_enabled: bool,
    pub badge_count_enabled: bool,
    pub startup_notifications: bool,
    /// "respect" keeps muted conversations silent, "ignore" always notifies.
    pub muted_chat_policy: String,
    /// "system", "light" or "dark".
    pub theme: String,
    pub zoom: f64,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            notifications_enabled: true,
            show_details: false,
            badge_enabled: true,
            badge_count_enabled: true,
            startup_notifications: false,
            muted_chat_policy: "respect".into(),
            theme: "system".into(),
            zoom: 1.0,
        }
    }
}

impl Settings {
    /// Clamp and normalize values coming from the webview or disk.
    pub fn sanitize(&mut self) {
        if !matches!(self.theme.as_str(), "system" | "light" | "dark") {
            self.theme = "system".into();
        }
        if !matches!(self.muted_chat_policy.as_str(), "respect" | "ignore") {
            self.muted_chat_policy = "respect".into();
        }
        if !self.zoom.is_finite() {
            self.zoom = 1.0;
        }
        self.zoom = self.zoom.clamp(0.5, 2.5);
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadParams {
    pub url: String,
    pub filename: Option<String>,
    #[serde(default)]
    pub language: Option<String>,
}

/// Payload for `download_file_by_binary`, used for `blob:` and `data:` URLs
/// that cannot be fetched by the native HTTP client.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BinaryDownloadParams {
    /// Base64-encoded bytes (a data-URL body is accepted too).
    pub binary: String,
    pub filename: Option<String>,
    #[serde(default)]
    pub language: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadRecord {
    pub id: String,
    pub filename: String,
    pub path: String,
    pub url: String,
    pub bytes: u64,
    /// Unix milliseconds.
    pub created_at: u64,
}
