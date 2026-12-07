use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use futures_util::StreamExt;
use serde_json::json;
use tauri::{AppHandle, Emitter, Manager};
use url::Url;

use crate::config::is_allowed_download;
use crate::model::{DownloadParams, DownloadRecord};
use crate::store::Store;

const MAX_DOWNLOAD_BYTES: u64 = 4 * 1024 * 1024 * 1024;
static SEQUENCE: AtomicU64 = AtomicU64::new(0);

fn now_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or("");
            if let Ok(value) = u8::from_str_radix(hex, 16) {
                out.push(value);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn filename_from_disposition(header: Option<&str>) -> Option<String> {
    let value = header?;
    for part in value.split(';') {
        let part = part.trim();
        if let Some(rest) = part.strip_prefix("filename*=") {
            let rest = rest.trim_matches('"');
            let encoded = rest.splitn(3, "''").nth(2).unwrap_or(rest);
            return Some(percent_decode(encoded));
        }
        if let Some(rest) = part.strip_prefix("filename=") {
            return Some(rest.trim_matches('"').to_string());
        }
    }
    None
}

/// Never trust a remote filename: strip directories, control characters and
/// characters that are special on Windows, then bound the length.
pub fn sanitize_filename(input: &str, fallback: &str) -> String {
    let base = input
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(input)
        .trim()
        .trim_matches('.');
    let mut out: String = base
        .chars()
        .filter(|c| {
            !c.is_control() && !matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
        })
        .collect();
    if out.is_empty() {
        out = fallback.to_string();
    }
    if out.chars().count() > 180 {
        let keep = 160;
        let ext = Path::new(&out)
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| format!(".{e}"))
            .filter(|e| e.len() <= 12)
            .unwrap_or_default();
        out = out.chars().take(keep).collect::<String>() + &ext;
    }
    out
}

fn unique_path(dir: &Path, filename: &str) -> PathBuf {
    let candidate = dir.join(filename);
    if !candidate.exists() {
        return candidate;
    }
    let stem = Path::new(filename)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("download");
    let ext = Path::new(filename)
        .extension()
        .and_then(|s| s.to_str())
        .map(|e| format!(".{e}"))
        .unwrap_or_default();
    for n in 2..10_000 {
        let next = dir.join(format!("{stem} ({n}){ext}"));
        if !next.exists() {
            return next;
        }
    }
    dir.join(format!("{stem}-{}{ext}", now_millis()))
}

fn filename_for(url: &Url, requested: Option<&str>) -> String {
    if let Some(name) = requested.filter(|n| !n.trim().is_empty()) {
        return sanitize_filename(name, "download");
    }
    let from_path = url
        .path_segments()
        .and_then(|mut segments| segments.next_back())
        .filter(|segment| !segment.is_empty())
        .map(percent_decode);
    sanitize_filename(from_path.as_deref().unwrap_or("download"), "download")
}

pub async fn run(
    app: AppHandle,
    store: &Store,
    params: DownloadParams,
) -> Result<DownloadRecord, String> {
    let url = Url::parse(&params.url).map_err(|_| "Invalid download URL".to_string())?;
    if !is_allowed_download(&url) {
        return Err("Refusing to download from an untrusted host".into());
    }

    let client = reqwest::Client::builder()
        .user_agent("Messenger-Desktop/0.1 (+https://github.com/messenger-desktop)")
        .redirect(reqwest::redirect::Policy::limited(5))
        .connect_timeout(Duration::from_secs(20))
        .build()
        .map_err(|e| e.to_string())?;

    let response = client
        .get(url.clone())
        .header(reqwest::header::ACCEPT, "*/*")
        .send()
        .await
        .map_err(|e| format!("Download request failed: {e}"))?;

    if !response.status().is_success() {
        return Err(format!("Server returned HTTP {}", response.status()));
    }

    let total = response.content_length();
    if let Some(size) = total {
        if size > MAX_DOWNLOAD_BYTES {
            return Err("File is larger than the 4 GiB download limit".into());
        }
    }

    let disposition = response
        .headers()
        .get(reqwest::header::CONTENT_DISPOSITION)
        .and_then(|v| v.to_str().ok());
    let filename = filename_for(
        &url,
        filename_from_disposition(disposition)
            .as_deref()
            .or(params.filename.as_deref()),
    );

    let download_dir = app
        .path()
        .download_dir()
        .or_else(|_| app.path().home_dir())
        .map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&download_dir).map_err(|e| e.to_string())?;
    let destination = unique_path(&download_dir, &filename);
    let temp = download_dir.join(format!(
        ".{}.part-{}",
        destination
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("download"),
        SEQUENCE.fetch_add(1, Ordering::Relaxed)
    ));

    let mut file = tokio::fs::File::create(&temp)
        .await
        .map_err(|e| format!("Cannot create download file: {e}"))?;
    let mut stream = response.bytes_stream();
    let mut received: u64 = 0;
    let mut last_emit = std::time::Instant::now();

    while let Some(chunk) = stream.next().await {
        let chunk = match chunk {
            Ok(chunk) => chunk,
            Err(error) => {
                let _ = tokio::fs::remove_file(&temp).await;
                return Err(format!("Download interrupted: {error}"));
            }
        };
        received += chunk.len() as u64;
        if received > MAX_DOWNLOAD_BYTES {
            let _ = tokio::fs::remove_file(&temp).await;
            return Err("File exceeded the 4 GiB download limit".into());
        }
        tokio::io::AsyncWriteExt::write_all(&mut file, &chunk)
            .await
            .map_err(|e| format!("Cannot write download file: {e}"))?;

        if last_emit.elapsed() >= Duration::from_millis(200) {
            last_emit = std::time::Instant::now();
            let _ = app.emit(
                "download-progress",
                json!({ "filename": filename, "received": received, "total": total }),
            );
        }
    }

    tokio::io::AsyncWriteExt::flush(&mut file)
        .await
        .map_err(|e| e.to_string())?;
    drop(file);

    std::fs::rename(&temp, &destination).map_err(|e| {
        let _ = std::fs::remove_file(&temp);
        format!("Cannot finish download: {e}")
    })?;

    let record = DownloadRecord {
        id: format!(
            "{}-{}",
            now_millis(),
            SEQUENCE.fetch_add(1, Ordering::Relaxed)
        ),
        filename: destination
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(&filename)
            .to_string(),
        path: destination.to_string_lossy().into_owned(),
        url: url.to_string(),
        bytes: received,
        created_at: now_millis(),
    };

    store.add_download(record.clone())?;
    let _ = app.emit("download-complete", &record);
    Ok(record)
}

#[cfg(test)]
mod tests {
    use super::sanitize_filename;

    #[test]
    fn strips_path_components_and_control_characters() {
        assert_eq!(sanitize_filename("../../etc/passwd", "fallback"), "passwd");
        assert_eq!(
            sanitize_filename("..\\..\\boot.ini", "fallback"),
            "boot.ini"
        );
        assert_eq!(sanitize_filename("a\u{0}b\nc.pdf", "fallback"), "abc.pdf");
    }

    #[test]
    fn removes_windows_special_characters() {
        assert_eq!(sanitize_filename("re:port?.pdf", "fallback"), "report.pdf");
    }

    #[test]
    fn falls_back_when_empty() {
        assert_eq!(sanitize_filename("", "download"), "download");
        assert_eq!(sanitize_filename("...", "download"), "download");
    }

    #[test]
    fn keeps_extension_when_truncating() {
        let long = format!("{}.pdf", "a".repeat(300));
        let result = sanitize_filename(&long, "download");
        assert!(result.ends_with(".pdf"));
        assert!(result.chars().count() <= 180);
    }
}
