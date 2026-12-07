use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use base64::engine::general_purpose::{STANDARD, URL_SAFE};
use base64::Engine as _;
use futures_util::StreamExt;
use serde_json::json;
use tauri::{AppHandle, Emitter, Manager};
use tokio::io::AsyncReadExt;
use url::Url;

use crate::config::is_allowed_download;
use crate::model::{BinaryDownloadParams, DownloadParams, DownloadRecord};
use crate::store::Store;

const MAX_DOWNLOAD_BYTES: u64 = 4 * 1024 * 1024 * 1024;
const MAX_BINARY_BYTES: usize = 64 * 1024 * 1024;
const MAX_BINARY_ENCODED_BYTES: usize = 90 * 1024 * 1024;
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

/// `blob:` and `data:` URLs cannot be fetched by reqwest, so the injected
/// script reads the bytes in the page and sends them as base64.
fn decode_binary(input: &str) -> Result<Vec<u8>, String> {
    let encoded = input.trim();
    // Accept either a bare base64 body or a complete data: URL.
    let encoded = encoded.rsplit(',').next().unwrap_or(encoded).trim();
    if encoded.is_empty() {
        return Err("Empty binary download".into());
    }
    if encoded.len() > MAX_BINARY_ENCODED_BYTES {
        return Err("Binary download is larger than 64 MiB".into());
    }
    let bytes = STANDARD
        .decode(encoded)
        .or_else(|_| URL_SAFE.decode(encoded))
        .map_err(|_| "Invalid base64 payload".to_string())?;
    if bytes.len() > MAX_BINARY_BYTES {
        return Err("Binary download is larger than 64 MiB".into());
    }
    Ok(bytes)
}

/// A data: URL often has no filename. Use the magic bytes rather than trusting
/// the MIME type claimed by the page.
fn extension_for(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
        Some("png")
    } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("jpg")
    } else if bytes.starts_with(b"GIF8") {
        Some("gif")
    } else if bytes.len() > 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        Some("webp")
    } else if bytes.len() > 8 && &bytes[4..8] == b"ftyp" {
        Some("mp4")
    } else if bytes.starts_with(b"%PDF") {
        Some("pdf")
    } else {
        None
    }
}

fn download_directory(app: &AppHandle) -> Result<PathBuf, String> {
    let directory = app
        .path()
        .download_dir()
        .or_else(|_| app.path().home_dir())
        .map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&directory).map_err(|e| e.to_string())?;
    Ok(directory)
}

fn is_generic_name(name: &str) -> bool {
    matches!(
        name.trim().to_ascii_lowercase().as_str(),
        "open photo"
            | "open image"
            | "photo"
            | "image"
            | "picture"
            | "profile picture"
            | "cover photo"
            | "attachment"
            | "download"
    )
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
    let disposition_name = filename_from_disposition(disposition);
    let requested_name = params.filename.as_deref();
    let candidate = match (disposition_name.as_deref(), requested_name) {
        (Some(disposition_name), Some(requested))
            if is_generic_name(disposition_name)
                || (Path::new(disposition_name).extension().is_none()
                    && Path::new(requested).extension().is_some()) =>
        {
            Some(requested)
        }
        (Some(disposition_name), _) => Some(disposition_name),
        (None, Some(requested)) => Some(requested),
        _ => None,
    };
    let mut filename = filename_for(&url, candidate);

    let download_dir = download_directory(&app)?;
    let mut destination = unique_path(&download_dir, &filename);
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

    // Some CDNs send no useful filename (or no extension). Infer it from the
    // bytes we just wrote instead of leaving the user with "Open photo".
    if destination.extension().is_none() {
        let mut head = [0u8; 16];
        let head_len = match tokio::fs::File::open(&temp).await {
            Ok(mut probe) => probe.read(&mut head).await.unwrap_or(0),
            Err(_) => 0,
        };
        if let Some(extension) = extension_for(&head[..head_len]) {
            filename.push('.');
            filename.push_str(extension);
            destination = unique_path(&download_dir, &filename);
        }
    }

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
    eprintln!("[downloads] saved {} ({} bytes)", record.path, record.bytes);
    let _ = app.emit("download-complete", &record);
    Ok(record)
}

/// Save bytes supplied by the page (images, blob/data downloads). The payload
/// is bounded, the filename is sanitized and the file lands in Downloads, so
/// this grants no more filesystem reach than the URL downloader.
pub async fn run_bytes(
    app: AppHandle,
    store: &Store,
    params: BinaryDownloadParams,
) -> Result<DownloadRecord, String> {
    let bytes = decode_binary(&params.binary)?;
    let mut filename =
        sanitize_filename(params.filename.as_deref().unwrap_or("download"), "download");
    if Path::new(&filename).extension().is_none() {
        if let Some(extension) = extension_for(&bytes) {
            filename.push('.');
            filename.push_str(extension);
        }
    }

    let download_dir = download_directory(&app)?;
    let destination = unique_path(&download_dir, &filename);
    tokio::fs::write(&destination, &bytes)
        .await
        .map_err(|e| format!("Cannot write download file: {e}"))?;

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
        url: "binary://page".to_string(),
        bytes: bytes.len() as u64,
        created_at: now_millis(),
    };

    store.add_download(record.clone())?;
    eprintln!("[downloads] saved {} ({} bytes)", record.path, record.bytes);
    let _ = app.emit("download-complete", &record);
    Ok(record)
}

#[cfg(test)]
mod tests {
    use super::{decode_binary, extension_for, sanitize_filename};

    #[test]
    fn decodes_bare_and_data_url_base64() {
        assert_eq!(decode_binary("aGVsbG8=").unwrap(), b"hello");
        assert_eq!(
            decode_binary("data:image/png;base64,aGVsbG8=").unwrap(),
            b"hello"
        );
    }

    #[test]
    fn rejects_invalid_base64() {
        assert!(decode_binary("not base64!").is_err());
        assert!(decode_binary("").is_err());
    }

    #[test]
    fn infers_extension_from_magic_bytes() {
        assert_eq!(
            extension_for(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A]),
            Some("png")
        );
        assert_eq!(extension_for(&[0xFF, 0xD8, 0xFF, 0xE0]), Some("jpg"));
        assert_eq!(extension_for(b"%PDF-1.7"), Some("pdf"));
        assert_eq!(extension_for(b"plain text"), None);
    }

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
