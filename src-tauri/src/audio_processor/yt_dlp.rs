//! Locates yt-dlp and updates it, on user request, without a new RipTune release.
//!
//! The bundled binary is never modified. Updates are stored in the app data directory
//! with their version in the file name, so a running download is never affected and the
//! bundled binary always remains available as a fallback.

use crate::audio_processor::utils::{hide_window, resolve_bin_path};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};

const RELEASES_URL: &str = "https://github.com/yt-dlp/yt-dlp/releases";
const FILE_PREFIX: &str = "yt-dlp-";

#[cfg(all(windows, target_arch = "aarch64"))]
const RELEASE_ASSET: &str = "yt-dlp_arm64.exe";
#[cfg(all(windows, not(target_arch = "aarch64")))]
const RELEASE_ASSET: &str = "yt-dlp.exe";
#[cfg(target_os = "macos")]
const RELEASE_ASSET: &str = "yt-dlp_macos";
#[cfg(all(target_os = "linux", target_arch = "aarch64"))]
const RELEASE_ASSET: &str = "yt-dlp_linux_aarch64";
#[cfg(all(target_os = "linux", not(target_arch = "aarch64")))]
const RELEASE_ASSET: &str = "yt-dlp_linux";

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct YtDlpUpdate {
    current_version: String,
    version: String,
}

/// Parses a date-based version such as "2026.12.12". Rejects anything else, which also
/// makes a parsed version safe to use in a URL or a file name.
fn parse_version(version: &str) -> Option<Vec<u32>> {
    let parts: Option<Vec<u32>> = version
        .split('.')
        .map(|part| {
            let is_number = !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
            is_number.then(|| part.parse().ok()).flatten()
        })
        .collect();
    parts.filter(|p| p.len() >= 3)
}

fn file_name(version: &str) -> String {
    format!("{FILE_PREFIX}{version}{}", std::env::consts::EXE_SUFFIX)
}

fn updates_dir(app_handle: &AppHandle) -> Result<PathBuf, String> {
    let data_dir = app_handle
        .path()
        .app_local_data_dir()
        .map_err(|e| e.to_string())?;
    Ok(data_dir.join("bin"))
}

/// Finds the most recent yt-dlp installed by an update
fn find_installed(dir: &Path) -> Option<(String, PathBuf)> {
    std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            let version = name
                .strip_prefix(FILE_PREFIX)?
                .strip_suffix(std::env::consts::EXE_SUFFIX)?;
            Some((parse_version(version)?, version.to_string(), entry.path()))
        })
        .max_by(|a, b| a.0.cmp(&b.0))
        .map(|(_, version, path)| (version, path))
}

fn read_version(path: &Path) -> Result<String, String> {
    let mut cmd = Command::new(path);
    hide_window(&mut cmd);
    let output = cmd.arg("--version").output().map_err(|e| e.to_string())?;
    let version = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if !output.status.success() || parse_version(&version).is_none() {
        return Err(format!(
            "yt-dlp did not report a valid version: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    Ok(version)
}

/// Version of the bundled yt-dlp, read only once since starting it is slow
fn bundled_version(app_handle: &AppHandle) -> Result<String, String> {
    static VERSION: OnceLock<String> = OnceLock::new();
    if let Some(version) = VERSION.get() {
        return Ok(version.clone());
    }
    let version = read_version(&resolve_bin_path(app_handle, "yt-dlp")?)?;
    Ok(VERSION.get_or_init(|| version).clone())
}

/// Returns the installed update, unless a newer RipTune release bundles a newer yt-dlp
fn active_update(app_handle: &AppHandle) -> Option<(String, PathBuf)> {
    let (version, path) = find_installed(&updates_dir(app_handle).ok()?)?;
    match bundled_version(app_handle) {
        Ok(bundled) if parse_version(&bundled) >= parse_version(&version) => None,
        _ => Some((version, path)),
    }
}

/// Path of the yt-dlp binary to run
pub fn resolve_yt_dlp_path(app_handle: &AppHandle) -> Result<PathBuf, String> {
    match active_update(app_handle) {
        Some((_, path)) => Ok(path),
        None => resolve_bin_path(app_handle, "yt-dlp"),
    }
}

/// Starts a yt-dlp command. If an installed update cannot be started (e.g. blocked by
/// an antivirus), runs the same command with the bundled binary instead.
pub fn run_with_fallback<T>(
    app_handle: &AppHandle,
    cmd: &mut Command,
    run: impl Fn(&mut Command) -> std::io::Result<T>,
) -> Result<T, String> {
    let error = match run(cmd) {
        Ok(result) => return Ok(result),
        Err(error) => error,
    };
    let bundled_path = resolve_bin_path(app_handle, "yt-dlp")?;
    if cmd.get_program() == bundled_path.as_os_str() {
        return Err(error.to_string());
    }

    log::warn!("[RipTune] Updated yt-dlp failed to start, using the bundled one: {error}");
    let mut fallback = Command::new(bundled_path);
    hide_window(&mut fallback);
    fallback.args(cmd.get_args());
    for (key, value) in cmd.get_envs() {
        if let Some(value) = value {
            fallback.env(key, value);
        }
    }
    run(&mut fallback).map_err(|e| e.to_string())
}

/// Reads the latest version from the redirection of the "latest release" page, which
/// unlike the GitHub API is not limited to a few requests per hour
async fn fetch_latest_version() -> Result<String, String> {
    let response = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(10))
        .build()
        .map_err(|e| e.to_string())?
        .get(format!("{RELEASES_URL}/latest"))
        .send()
        .await
        .map_err(|e| e.to_string())?;

    response
        .headers()
        .get(reqwest::header::LOCATION)
        .and_then(|location| location.to_str().ok())
        .and_then(|location| location.rsplit('/').next())
        .filter(|version| parse_version(version).is_some())
        .map(str::to_string)
        .ok_or_else(|| "Could not read the latest yt-dlp version".to_string())
}

fn find_checksum<'a>(checksums: &'a str, asset: &str) -> Option<&'a str> {
    checksums.lines().find_map(|line| {
        let (hash, name) = line.split_once(char::is_whitespace)?;
        (name.trim() == asset).then_some(hash)
    })
}

/// Downloads the official binary and checks it against the published SHA-256
async fn download_verified(version: &str, on_progress: impl Fn(u64)) -> Result<Vec<u8>, String> {
    let client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .read_timeout(Duration::from_secs(30))
        .build()
        .map_err(|e| e.to_string())?;
    let get = |file: &str| {
        let request = client.get(format!("{RELEASES_URL}/download/{version}/{file}"));
        async move {
            request
                .send()
                .await
                .and_then(|response| response.error_for_status())
                .map_err(|e| e.to_string())
        }
    };

    let checksums = get("SHA2-256SUMS")
        .await?
        .text()
        .await
        .map_err(|e| e.to_string())?;
    let expected =
        find_checksum(&checksums, RELEASE_ASSET).ok_or("No published checksum for this system")?;

    let mut response = get(RELEASE_ASSET).await?;
    let total = response.content_length().unwrap_or(0);
    let mut bytes = Vec::new();
    let mut last_percent = 0;
    while let Some(chunk) = response.chunk().await.map_err(|e| e.to_string())? {
        bytes.extend_from_slice(&chunk);
        let percent = (bytes.len() as u64 * 100).checked_div(total).unwrap_or(0);
        if percent != last_percent {
            last_percent = percent;
            on_progress(percent);
        }
    }

    let actual: String = Sha256::digest(&bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    if !actual.eq_ignore_ascii_case(expected) {
        return Err("The downloaded file does not match its published checksum".to_string());
    }
    Ok(bytes)
}

/// Writes the binary, checks that it really starts, then makes it the active one
fn install(dir: &Path, version: &str, bytes: &[u8]) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let pending = dir.join(format!("pending{}", std::env::consts::EXE_SUFFIX));
    let target = dir.join(file_name(version));

    let result = activate(&pending, &target, version, bytes);
    if result.is_err() {
        let _ = std::fs::remove_file(&pending);
        return result;
    }

    // Remove older updates. One still used by a download may be locked: it is then
    // removed by the next update.
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        if entry.path() != target {
            let _ = std::fs::remove_file(entry.path());
        }
    }
    Ok(())
}

fn activate(pending: &Path, target: &Path, version: &str, bytes: &[u8]) -> Result<(), String> {
    std::fs::write(pending, bytes).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(pending, std::fs::Permissions::from_mode(0o755))
            .map_err(|e| e.to_string())?;
    }

    let reported = read_version(pending)?;
    if reported != version {
        return Err(format!("Expected yt-dlp {version}, got {reported}"));
    }

    // An antivirus may briefly lock a file that has just been executed
    let mut attempts = 0;
    while let Err(error) = std::fs::rename(pending, target) {
        attempts += 1;
        if attempts == 10 {
            return Err(error.to_string());
        }
        std::thread::sleep(Duration::from_millis(300));
    }
    Ok(())
}

/// Returns the available yt-dlp update, if any. Never downloads it.
#[tauri::command]
pub async fn check_yt_dlp_update(app_handle: AppHandle) -> Result<Option<YtDlpUpdate>, String> {
    let version = fetch_latest_version().await?;
    let current_version =
        tauri::async_runtime::spawn_blocking(move || match active_update(&app_handle) {
            Some((version, _)) => Ok(version),
            None => bundled_version(&app_handle),
        })
        .await
        .map_err(|e| e.to_string())??;

    let is_newer = parse_version(&version) > parse_version(&current_version);
    Ok(is_newer.then_some(YtDlpUpdate {
        current_version,
        version,
    }))
}

/// Installs the latest yt-dlp. Only called after the user accepted the update.
#[tauri::command]
pub async fn install_yt_dlp_update(app_handle: AppHandle) -> Result<(), String> {
    let dir = updates_dir(&app_handle)?;
    let version = fetch_latest_version().await?;
    let bytes = download_verified(&version, |percent| {
        let _ = app_handle.emit("yt-dlp-update-progress", percent);
    })
    .await?;
    tauri::async_runtime::spawn_blocking(move || install(&dir, &version, &bytes))
        .await
        .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_versions() {
        assert!(parse_version("2026.12.12") > parse_version("2026.9.30"));
        assert!(parse_version("2026.12.12.1") > parse_version("2026.12.12"));
        assert_eq!(parse_version("2026.03.17"), parse_version("2026.3.17"));
        for invalid in ["", "latest", "2026.12", "2026.12.+1", "2026.12.12/../x"] {
            assert_eq!(parse_version(invalid), None, "{invalid}");
        }
    }

    #[test]
    fn finds_exact_checksum() {
        let checksums = "aaa  yt-dlp\nbbb  yt-dlp.exe\nccc  yt-dlp_macos\n";
        assert_eq!(find_checksum(checksums, "yt-dlp.exe"), Some("bbb"));
        assert_eq!(find_checksum(checksums, "yt-dlp_linux"), None);
    }

    #[test]
    fn rejects_binary_that_does_not_start() {
        let dir = std::env::temp_dir().join(format!("riptune_bad_{}", std::process::id()));
        assert!(install(&dir, "2026.12.12", b"not a program").is_err());
        assert!(find_installed(&dir).is_none());
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Run with `cargo test -- --ignored`
    #[test]
    #[ignore = "downloads the real yt-dlp"]
    fn installs_latest_release() {
        let dir = std::env::temp_dir().join(format!("riptune_real_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(file_name("2020.1.1")), b"old").unwrap();

        let version = tauri::async_runtime::block_on(async {
            let version = fetch_latest_version().await.unwrap();
            let bytes = download_verified(&version, |_| {}).await.unwrap();
            install(&dir, &version, &bytes).unwrap();
            version
        });

        assert_eq!(find_installed(&dir).unwrap().0, version);
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
