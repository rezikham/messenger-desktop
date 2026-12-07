use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::de::DeserializeOwned;
use serde::Serialize;
use tauri::{AppHandle, Manager};

use crate::model::{DownloadRecord, Settings};

pub struct Store {
    settings: Mutex<Settings>,
    settings_path: PathBuf,
    flags: Mutex<HashMap<String, bool>>,
    flags_path: PathBuf,
    downloads: Mutex<Vec<DownloadRecord>>,
    downloads_path: PathBuf,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn read_json<T: DeserializeOwned>(path: &Path) -> Option<T> {
    let bytes = fs::read(path).ok()?;
    serde_json::from_slice(&bytes).ok()
}

/// Write through a temporary file and rename, so a crash cannot leave a
/// half-written settings file behind.
fn write_json<T: Serialize>(path: &Path, value: &T) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(value).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, bytes).map_err(|e| e.to_string())?;
    fs::rename(&tmp, path).map_err(|e| e.to_string())
}

impl Store {
    pub fn load(app: &AppHandle) -> Result<Self, String> {
        let config_dir = app.path().app_config_dir().map_err(|e| e.to_string())?;
        let data_dir = app.path().app_data_dir().map_err(|e| e.to_string())?;
        fs::create_dir_all(&config_dir).map_err(|e| e.to_string())?;
        fs::create_dir_all(&data_dir).map_err(|e| e.to_string())?;

        let settings_path = config_dir.join("settings.json");
        let mut settings: Settings = read_json(&settings_path).unwrap_or_default();
        settings.sanitize();

        Ok(Self {
            settings: Mutex::new(settings),
            settings_path,
            flags: Mutex::new(read_json(&config_dir.join("state.json")).unwrap_or_default()),
            flags_path: config_dir.join("state.json"),
            downloads: Mutex::new(read_json(&data_dir.join("downloads.json")).unwrap_or_default()),
            downloads_path: data_dir.join("downloads.json"),
        })
    }

    pub fn settings(&self) -> Settings {
        lock(&self.settings).clone()
    }

    pub fn update_settings(&self, mut next: Settings) -> Result<Settings, String> {
        next.sanitize();
        write_json(&self.settings_path, &next)?;
        *lock(&self.settings) = next.clone();
        Ok(next)
    }

    pub fn get_flag(&self, key: &str) -> bool {
        lock(&self.flags).get(key).copied().unwrap_or(false)
    }

    pub fn set_flag(&self, key: &str, value: bool) -> Result<(), String> {
        {
            let mut flags = lock(&self.flags);
            flags.insert(key.to_string(), value);
            write_json(&self.flags_path, &*flags)?;
        }
        Ok(())
    }

    pub fn download_history(&self) -> Vec<DownloadRecord> {
        lock(&self.downloads).clone()
    }

    pub fn add_download(&self, record: DownloadRecord) -> Result<(), String> {
        {
            let mut all = lock(&self.downloads);
            all.insert(0, record);
            all.truncate(200);
            write_json(&self.downloads_path, &*all)?;
        }
        Ok(())
    }

    pub fn clear_downloads(&self) -> Result<(), String> {
        {
            let mut all = lock(&self.downloads);
            all.clear();
            write_json(&self.downloads_path, &*all)?;
        }
        Ok(())
    }

    pub fn find_download(&self, id: &str) -> Option<DownloadRecord> {
        lock(&self.downloads).iter().find(|r| r.id == id).cloned()
    }
}
