//! GitHub Release checker and self-updater for Grimlite Ri (Desktop, Headless, and Android).

use parking_lot::Mutex;
use serde::Deserialize;
use std::path::Path;
#[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux"))]
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

pub const GITHUB_RELEASES_API: &str =
    "https://api.github.com/repos/Froztt13/Grimlite-Ri/releases/latest";
pub const GITHUB_RELEASES_PAGE: &str =
    "https://github.com/Froztt13/Grimlite-Ri/releases/latest";
const SKIPPED_VERSION_FILE: &str = "skipped-update.txt";
const LAST_CHECK_FILE: &str = "last-update-check.txt";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AppFlavor {
    Desktop,
    Headless,
}

impl AppFlavor {
    pub fn asset_prefix(self) -> &'static str {
        match self {
            Self::Desktop => "grimlite-ri-",
            Self::Headless => "grimlite-headless-",
        }
    }

    pub fn app_bundle_name(self) -> &'static str {
        match self {
            Self::Desktop => "Grimlite Ri.app",
            Self::Headless => "Grimlite Ri Headless.app",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReleaseInfo {
    pub version: String,
    pub tag_name: String,
    pub body: String,
    pub html_url: String,
    pub asset_name: Option<String>,
    pub asset_url: Option<String>,
    pub asset_size: u64,
    pub checksums_url: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum UpdateStatus {
    Idle,
    Checking,
    UpToDate {
        latest: String,
    },
    Available(ReleaseInfo),
    Downloading {
        progress: f32,
        downloaded: u64,
        total: u64,
    },
    Installing,
    /// Android system package installer sheet was launched in-app; keep the app alive while the
    /// user confirms the OS prompt.
    InstallerLaunched,
    ReadyToRestart,
    Failed {
        message: String,
        interactive: bool,
    },
}

#[derive(Deserialize)]
struct GitHubRelease {
    tag_name: String,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    html_url: Option<String>,
    #[serde(default)]
    assets: Vec<GitHubAsset>,
}

#[derive(Deserialize)]
struct GitHubAsset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    size: u64,
}

#[derive(Clone)]
pub struct AppUpdater {
    flavor: AppFlavor,
    status: Arc<Mutex<UpdateStatus>>,
    busy: Arc<AtomicBool>,
}

impl AppUpdater {
    pub fn new(flavor: AppFlavor) -> Self {
        Self {
            flavor,
            status: Arc::new(Mutex::new(UpdateStatus::Idle)),
            busy: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn flavor(&self) -> AppFlavor {
        self.flavor
    }

    pub fn current_version(&self) -> &'static str {
        env!("CARGO_PKG_VERSION")
    }

    pub fn status(&self) -> UpdateStatus {
        self.status.lock().clone()
    }

    pub fn has_modal_open(&self) -> bool {
        matches!(
            *self.status.lock(),
            UpdateStatus::Available(_)
                | UpdateStatus::Downloading { .. }
                | UpdateStatus::Installing
                | UpdateStatus::InstallerLaunched
                | UpdateStatus::ReadyToRestart
                | UpdateStatus::Failed {
                    interactive: true,
                    ..
                }
        )
    }

    pub fn dismiss(&self) {
        if !self.busy.load(Ordering::Acquire) {
            *self.status.lock() = UpdateStatus::Idle;
        }
    }

    pub fn skip_version(&self, version: &str) {
        let path = crate::options::app_data_dir().join(SKIPPED_VERSION_FILE);
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(path, version.trim());
        self.dismiss();
    }

    /// Queries GitHub Releases in a background thread. When `interactive` is `false` (startup
    /// auto-check), it runs at most once per calendar day and stays quiet on errors or up-to-date.
    pub fn check_now(&self, interactive: bool) {
        if !interactive && !should_auto_check_today() {
            return;
        }
        if self.busy.swap(true, Ordering::AcqRel) {
            return;
        }
        if interactive {
            *self.status.lock() = UpdateStatus::Checking;
        }
        let flavor = self.flavor;
        let status = Arc::clone(&self.status);
        let busy = Arc::clone(&self.busy);
        let _ = std::thread::Builder::new()
            .name("grimlite-update-check".into())
            .spawn(move || {
                let result =
                    fetch_latest_release(flavor, current_target_os(), std::env::consts::ARCH);
                match result {
                    Ok(release) => {
                        record_auto_check_today();
                        let current = env!("CARGO_PKG_VERSION");
                        if is_newer_version(&release.version, current) {
                            let skipped = !interactive
                                && read_skipped_version()
                                    .is_some_and(|s| s == release.version);
                            *status.lock() = if skipped {
                                UpdateStatus::Idle
                            } else {
                                UpdateStatus::Available(release)
                            };
                        } else if interactive {
                            *status.lock() = UpdateStatus::UpToDate {
                                latest: release.version,
                            };
                        } else {
                            *status.lock() = UpdateStatus::Idle;
                        }
                    }
                    Err(err) => {
                        *status.lock() = if interactive {
                            UpdateStatus::Failed {
                                message: err,
                                interactive: true,
                            }
                        } else {
                            UpdateStatus::Idle
                        };
                    }
                }
                busy.store(false, Ordering::Release);
            });
    }

    /// Downloads and installs the given release artifact (in-place on Desktop, via system
    /// `PackageInstaller` in-app on Android).
    pub fn install_update(&self, release: ReleaseInfo) {
        let Some(asset_url) = release.asset_url.clone() else {
            *self.status.lock() = UpdateStatus::Failed {
                message: "No downloadable package found for this platform.".into(),
                interactive: true,
            };
            return;
        };
        if self.busy.swap(true, Ordering::AcqRel) {
            return;
        }
        *self.status.lock() = UpdateStatus::Downloading {
            progress: 0.0,
            downloaded: 0,
            total: release.asset_size,
        };
        *active_install_status().lock() = Some(Arc::clone(&self.status));

        let flavor = self.flavor;
        let status = Arc::clone(&self.status);
        let busy = Arc::clone(&self.busy);
        let asset_name = release.asset_name.clone();
        let checksums_url = release.checksums_url.clone();
        let _ = std::thread::Builder::new()
            .name("grimlite-update-install".into())
            .spawn(move || {
                match download_and_install(
                    flavor,
                    &asset_url,
                    asset_name.as_deref(),
                    checksums_url.as_deref(),
                    release.asset_size,
                    &status,
                ) {
                    Ok(InstallOutcome::ReadyToRestart) => {
                        *status.lock() = UpdateStatus::ReadyToRestart;
                    }
                    Ok(InstallOutcome::InstallerLaunched) => {
                        *status.lock() = UpdateStatus::InstallerLaunched;
                    }
                    Err(err) => {
                        *status.lock() = UpdateStatus::Failed {
                            message: err,
                            interactive: true,
                        };
                    }
                }
                busy.store(false, Ordering::Release);
            });
    }
}

type ApkInstallHook = Arc<dyn Fn(&Path) -> Result<(), String> + Send + Sync>;

static APK_INSTALL_HOOK: OnceLock<Mutex<Option<ApkInstallHook>>> = OnceLock::new();
static ACTIVE_INSTALL_STATUS: OnceLock<Mutex<Option<Arc<Mutex<UpdateStatus>>>>> = OnceLock::new();

fn active_install_status() -> &'static Mutex<Option<Arc<Mutex<UpdateStatus>>>> {
    ACTIVE_INSTALL_STATUS.get_or_init(|| Mutex::new(None))
}

/// Registers the platform callback that hands a downloaded `.apk` to Android's `PackageInstaller`.
pub fn set_apk_install_hook(
    hook: impl Fn(&Path) -> Result<(), String> + Send + Sync + 'static,
) {
    *APK_INSTALL_HOOK.get_or_init(|| Mutex::new(None)).lock() = Some(Arc::new(hook));
}

/// Reports the asynchronous result of an Android `PackageInstaller` session back to the updater UI.
/// Passing `success = false` with an empty/missing message treats the action as user-cancelled and
/// dismisses the modal cleanly.
pub fn report_external_install_result(success: bool, error_message: Option<String>) {
    let Some(status) = active_install_status().lock().clone() else {
        return;
    };
    let mut guard = status.lock();
    if success {
        *guard = UpdateStatus::Idle;
    } else if let Some(msg) = error_message.map(|m| m.trim().to_string()).filter(|m| !m.is_empty()) {
        *guard = UpdateStatus::Failed {
            message: msg,
            interactive: true,
        };
    } else {
        *guard = UpdateStatus::Idle;
    }
}

#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum InstallOutcome {
    ReadyToRestart,
    InstallerLaunched,
}

fn current_target_os() -> &'static str {
    if cfg!(target_os = "windows") {
        "windows"
    } else if cfg!(target_os = "macos") {
        "macos"
    } else if cfg!(target_os = "android") {
        "android"
    } else {
        "linux"
    }
}

fn today_date_str() -> String {
    chrono::Local::now().format("%Y-%m-%d").to_string()
}

fn should_auto_check_on_date(last_checked: Option<&str>, today: &str) -> bool {
    last_checked.is_none_or(|d| d.trim() != today)
}

fn should_auto_check_today() -> bool {
    let path = crate::options::app_data_dir().join(LAST_CHECK_FILE);
    let last = std::fs::read_to_string(path).ok();
    should_auto_check_on_date(last.as_deref(), &today_date_str())
}

fn record_auto_check_today() {
    let path = crate::options::app_data_dir().join(LAST_CHECK_FILE);
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(path, today_date_str());
}

fn read_skipped_version() -> Option<String> {
    let path = crate::options::app_data_dir().join(SKIPPED_VERSION_FILE);
    let text = std::fs::read_to_string(path).ok()?;
    let trimmed = text.trim().to_string();
    (!trimmed.is_empty()).then_some(trimmed)
}

fn build_http_client(timeout_secs: u64) -> Result<reqwest::blocking::Client, String> {
    reqwest::blocking::Client::builder()
        .user_agent(concat!("Grimlite-Ri/", env!("CARGO_PKG_VERSION")))
        .timeout(Duration::from_secs(timeout_secs))
        .build()
        .map_err(|e| format!("HTTP client error: {e}"))
}

fn fetch_latest_release(
    flavor: AppFlavor,
    target_os: &str,
    target_arch: &str,
) -> Result<ReleaseInfo, String> {
    let client = build_http_client(15)?;
    let resp = client
        .get(GITHUB_RELEASES_API)
        .header("Accept", "application/vnd.github+json")
        .send()
        .map_err(|e| format!("Request failed: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("GitHub API returned HTTP {}", resp.status()));
    }
    let body = resp
        .text()
        .map_err(|e| format!("Failed to read GitHub response: {e}"))?;
    let rel: GitHubRelease =
        serde_json::from_str(&body).map_err(|e| format!("Invalid GitHub release JSON: {e}"))?;

    let version = rel.tag_name.trim().trim_start_matches(['v', 'V']).to_string();
    let html_url = rel
        .html_url
        .filter(|u| !u.is_empty())
        .unwrap_or_else(|| GITHUB_RELEASES_PAGE.to_string());
    let matched = select_asset(&rel.assets, flavor, target_os, target_arch);
    let checksums_url = rel
        .assets
        .iter()
        .find(|a| a.name.eq_ignore_ascii_case("SHA256SUMS.txt"))
        .map(|a| a.browser_download_url.clone());

    Ok(ReleaseInfo {
        version,
        tag_name: rel.tag_name,
        body: rel.body.unwrap_or_default(),
        html_url,
        asset_name: matched.map(|a| a.name.clone()),
        asset_url: matched.map(|a| a.browser_download_url.clone()),
        asset_size: matched.map_or(0, |a| a.size),
        checksums_url,
    })
}

fn select_asset<'a>(
    assets: &'a [GitHubAsset],
    flavor: AppFlavor,
    target_os: &str,
    target_arch: &str,
) -> Option<&'a GitHubAsset> {
    let prefix = flavor.asset_prefix();
    let suffix = match (flavor, target_os, target_arch) {
        (_, "windows", _) => "-windows-x64.zip",
        (_, "macos", _) => "-macos-arm64.zip",
        (_, "linux", "x86_64") => "-linux-x64.tar.gz",
        (_, "linux", "aarch64") => "-linux-arm64.tar.gz",
        (AppFlavor::Desktop, "android", _) => "-android-arm64-v8a.apk",
        _ => return None,
    };
    assets
        .iter()
        .find(|a| a.name.starts_with(prefix) && a.name.ends_with(suffix))
}

fn archive_filename_for_url(asset_url: &str) -> &'static str {
    let path = asset_url.split('?').next().unwrap_or(asset_url);
    if path.ends_with(".apk") {
        "update.apk"
    } else if path.ends_with(".tar.gz") || path.ends_with(".tgz") {
        "update.tar.gz"
    } else {
        "update.zip"
    }
}

/// Parses `MAJOR.MINOR.PATCH` (ignoring any `v` prefix or `-prerelease`/`+build` suffix).
pub fn parse_semver(raw: &str) -> Option<(u64, u64, u64)> {
    let core = raw
        .trim()
        .trim_start_matches(['v', 'V'])
        .split(['-', '+'])
        .next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    let patch = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    Some((major, minor, patch))
}

pub fn is_newer_version(latest: &str, current: &str) -> bool {
    match (parse_semver(latest), parse_semver(current)) {
        (Some(l), Some(c)) => l > c,
        _ => false,
    }
}

fn download_and_install(
    flavor: AppFlavor,
    asset_url: &str,
    asset_name: Option<&str>,
    checksums_url: Option<&str>,
    expected_size: u64,
    status: &Mutex<UpdateStatus>,
) -> Result<InstallOutcome, String> {
    use sha2::{Digest, Sha256};
    use std::io::{Read, Write};

    let stage_dir = if cfg!(target_os = "android") {
        crate::options::app_data_dir().join("updates")
    } else {
        std::env::temp_dir().join(format!("grimlite-update-{}", std::process::id()))
    };
    let _ = std::fs::remove_dir_all(&stage_dir);
    std::fs::create_dir_all(&stage_dir).map_err(|e| format!("Create temp dir failed: {e}"))?;

    let archive_path = stage_dir.join(archive_filename_for_url(asset_url));
    let client = build_http_client(300)?;
    let mut resp = client
        .get(asset_url)
        .send()
        .map_err(|e| format!("Download failed: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!("Download returned HTTP {}", resp.status()));
    }

    let total = resp.content_length().unwrap_or(expected_size);
    let mut file = std::fs::File::create(&archive_path)
        .map_err(|e| format!("Create archive file failed: {e}"))?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    let mut downloaded = 0u64;
    loop {
        let n = resp.read(&mut buf).map_err(|e| format!("Read error: {e}"))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        file.write_all(&buf[..n])
            .map_err(|e| format!("Write error: {e}"))?;
        downloaded += n as u64;
        let progress = if total > 0 {
            (downloaded as f32 / total as f32).clamp(0.0, 1.0)
        } else {
            0.0
        };
        *status.lock() = UpdateStatus::Downloading {
            progress,
            downloaded,
            total,
        };
    }
    drop(file);

    if let (Some(sums_url), Some(name)) = (checksums_url, asset_name) {
        let actual_hex = encode_hex_lower(&hasher.finalize());
        verify_downloaded_sha256(&client, sums_url, name, &actual_hex).inspect_err(|_| {
            let _ = std::fs::remove_file(&archive_path);
        })?;
    }

    *status.lock() = UpdateStatus::Installing;
    let extract_dir = stage_dir.join("extracted");
    std::fs::create_dir_all(&extract_dir).map_err(|e| format!("Create extract dir failed: {e}"))?;

    install_extracted_platform(flavor, &archive_path, &extract_dir, &stage_dir)
}

fn encode_hex_lower(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0F) as usize] as char);
    }
    out
}

/// Parses a standard `sha256sum` manifest (`<64-hex>  <filename>` or `<64-hex> *<filename>`)
/// and returns the expected lowercase SHA-256 hex digest for `asset_name`.
pub fn parse_sha256_for_asset(manifest: &str, asset_name: &str) -> Option<String> {
    for line in manifest.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut parts = line.split_whitespace();
        let hash = parts.next()?;
        let raw_name = parts.next()?;
        let normalized_name = raw_name.trim_start_matches('*').trim_start_matches("./");
        if normalized_name == asset_name
            && hash.len() == 64
            && hash.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

fn verify_downloaded_sha256(
    client: &reqwest::blocking::Client,
    checksums_url: &str,
    asset_name: &str,
    actual_hex: &str,
) -> Result<(), String> {
    let resp = client
        .get(checksums_url)
        .send()
        .map_err(|e| format!("Failed to fetch SHA256SUMS.txt: {e}"))?;
    if !resp.status().is_success() {
        return Err(format!(
            "Failed to fetch SHA256SUMS.txt (HTTP {})",
            resp.status()
        ));
    }
    let text = resp
        .text()
        .map_err(|e| format!("Failed to read SHA256SUMS.txt: {e}"))?;
    let Some(expected) = parse_sha256_for_asset(&text, asset_name) else {
        return Err(format!(
            "SHA256SUMS.txt does not contain an entry for {asset_name}"
        ));
    };
    if actual_hex != expected {
        return Err(format!(
            "Integrity check failed for {asset_name}: SHA-256 mismatch (expected {expected}, got {actual_hex})"
        ));
    }
    Ok(())
}

#[cfg(target_os = "windows")]
fn install_extracted_platform(
    flavor: AppFlavor,
    archive_path: &Path,
    extract_dir: &Path,
    stage_dir: &Path,
) -> Result<InstallOutcome, String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let file = std::fs::File::open(archive_path).map_err(|e| format!("Open zip failed: {e}"))?;
    let mut archive =
        zip::ZipArchive::new(file).map_err(|e| format!("Invalid zip archive: {e}"))?;
    archive
        .extract(extract_dir)
        .map_err(|e| format!("Extract zip failed: {e}"))?;

    let exe_name = match flavor {
        AppFlavor::Desktop => "grimlite-ri.exe",
        AppFlavor::Headless => "grimlite-headless.exe",
    };
    let current_exe =
        std::env::current_exe().map_err(|e| format!("Cannot resolve current_exe: {e}"))?;
    let target_dir = current_exe
        .parent()
        .ok_or_else(|| "Invalid executable directory".to_string())?;
    let new_exe = find_entry_named(extract_dir, exe_name)
        .ok_or_else(|| format!("Updated binary `{exe_name}` not found in archive"))?;

    let script_path = stage_dir.join("apply_update.cmd");
    let pid = std::process::id();
    let bots_src = extract_dir.join("bots");
    let script = build_windows_update_script(
        pid,
        &new_exe,
        &current_exe,
        stage_dir,
        bots_src.is_dir().then_some(bots_src.as_path()),
        &target_dir.join("bots"),
    );
    std::fs::write(&script_path, script)
        .map_err(|e| format!("Write updater script failed: {e}"))?;

    std::process::Command::new("cmd")
        .args(["/C", &script_path.to_string_lossy()])
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|e| format!("Failed to launch updater script: {e}"))?;

    Ok(InstallOutcome::ReadyToRestart)
}

#[cfg(any(target_os = "windows", test))]
fn build_windows_update_script(
    pid: u32,
    new_exe: &Path,
    current_exe: &Path,
    stage_dir: &Path,
    bots_src: Option<&Path>,
    bots_dst: &Path,
) -> String {
    let bots_copy = match bots_src {
        Some(src) => format!(
            "xcopy /E /I /Y \"{}\" \"{}\"\r\n",
            src.display(),
            bots_dst.display()
        ),
        None => String::new(),
    };
    format!(
        "@echo off\r\n\
         :wait\r\n\
         tasklist /FI \"PID eq {pid}\" /FO CSV /NH 2>NUL | find \"\\\"{pid}\\\"\" >NUL\r\n\
         if not errorlevel 1 (\r\n\
           ping -n 2 127.0.0.1 >NUL\r\n\
           goto wait\r\n\
         )\r\n\
         set RETRIES=10\r\n\
         :copy_loop\r\n\
         copy /Y \"{src}\" \"{dst}\" >NUL\r\n\
         if errorlevel 1 (\r\n\
           set /a RETRIES-=1\r\n\
           if not \"%RETRIES%\"==\"0\" (\r\n\
             ping -n 2 127.0.0.1 >NUL\r\n\
             goto copy_loop\r\n\
           )\r\n\
         )\r\n\
         {bots_copy}\
         start \"\" \"{dst}\"\r\n\
         rmdir /S /Q \"{stage}\"\r\n",
        src = new_exe.display(),
        dst = current_exe.display(),
        stage = stage_dir.display(),
    )
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn spawn_delayed_relaunch(command: &str, target: &Path) {
    let _ = std::process::Command::new("sh")
        .arg("-c")
        .arg(command)
        .arg("_")
        .arg(target)
        .spawn();
}

#[cfg(target_os = "macos")]
fn format_macos_bundle_err(action: &str, err: &std::io::Error) -> String {
    if err.kind() == std::io::ErrorKind::PermissionDenied {
        format!(
            "{action}: {err}. Check System Settings > Privacy & Security > App Management, or update manually from Releases."
        )
    } else {
        format!("{action}: {err}")
    }
}

#[cfg(target_os = "macos")]
fn install_extracted_platform(
    flavor: AppFlavor,
    archive_path: &Path,
    extract_dir: &Path,
    stage_dir: &Path,
) -> Result<InstallOutcome, String> {
    let out = std::process::Command::new("ditto")
        .arg("-xk")
        .arg(archive_path)
        .arg(extract_dir)
        .output()
        .map_err(|e| format!("Failed to run ditto: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "ditto extract failed: {}",
            String::from_utf8_lossy(&out.stderr)
        ));
    }

    let bundle_name = flavor.app_bundle_name();
    let new_bundle = find_entry_named(extract_dir, bundle_name)
        .ok_or_else(|| format!("Updated `{bundle_name}` not found in archive"))?;

    let current_exe =
        std::env::current_exe().map_err(|e| format!("Cannot resolve current_exe: {e}"))?;
    let current_bundle = current_exe
        .ancestors()
        .find(|p| p.extension().is_some_and(|e| e == "app"))
        .map(Path::to_path_buf);

    if let Some(bundle_dst) = current_bundle {
        let name = bundle_dst
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let incoming = bundle_dst.with_file_name(format!(".{name}.update"));
        let backup = bundle_dst.with_file_name(format!(".{name}.old"));
        for leftover in [&incoming, &backup] {
            if leftover.exists() {
                std::fs::remove_dir_all(leftover).map_err(|e| {
                    format_macos_bundle_err("Failed to clean previous update staging", &e)
                })?;
            }
        }

        // Copy the extracted bundle beside the installed app first so the swap is atomic
        // and the existing app stays intact if staging fails or is denied by macOS TCC.
        let stage_out = std::process::Command::new("ditto")
            .arg(&new_bundle)
            .arg(&incoming)
            .output()
            .map_err(|e| format!("Failed to run ditto: {e}"))?;
        if !stage_out.status.success() {
            let _ = std::fs::remove_dir_all(&incoming);
            let stderr = String::from_utf8_lossy(&stage_out.stderr);
            let hint = if stderr.contains("Operation not permitted")
                || stderr.contains("Permission denied")
            {
                " (Check System Settings > Privacy & Security > App Management, or install manually from Releases.)"
            } else {
                ""
            };
            return Err(format!(
                "Failed to stage updated app bundle: {}{hint}",
                stderr.trim()
            ));
        }

        // Clear quarantine attribute on the freshly downloaded bundle so Gatekeeper
        // does not block relaunch.
        let _ = std::process::Command::new("xattr")
            .args(["-dr", "com.apple.quarantine"])
            .arg(&incoming)
            .status();

        if let Err(e) = std::fs::rename(&bundle_dst, &backup) {
            let _ = std::fs::remove_dir_all(&incoming);
            return Err(format_macos_bundle_err(
                "Failed to stage old app bundle",
                &e,
            ));
        }
        if let Err(e) = std::fs::rename(&incoming, &bundle_dst) {
            let _ = std::fs::rename(&backup, &bundle_dst);
            let _ = std::fs::remove_dir_all(&incoming);
            return Err(format_macos_bundle_err(
                "Failed to install updated app bundle",
                &e,
            ));
        }

        let _ = std::fs::remove_dir_all(&backup);
        let _ = std::fs::remove_dir_all(stage_dir);
        spawn_delayed_relaunch("sleep 1; open -n \"$1\"", &bundle_dst);
        Ok(InstallOutcome::ReadyToRestart)
    } else {
        let bin_name = match flavor {
            AppFlavor::Desktop => "grimlite-ri",
            AppFlavor::Headless => "grimlite-headless",
        };
        let new_bin = new_bundle.join("Contents/MacOS").join(bin_name);
        if !new_bin.is_file() {
            return Err(format!("Binary `{bin_name}` missing inside bundle"));
        }
        let backup = current_exe.with_extension("bak");
        let _ = std::fs::remove_file(&backup);
        std::fs::rename(&current_exe, &backup)
            .map_err(|e| format!("Failed to backup binary: {e}"))?;
        if let Err(e) = std::fs::copy(&new_bin, &current_exe) {
            let _ = std::fs::rename(&backup, &current_exe);
            return Err(format!("Failed to copy new binary: {e}"));
        }
        let _ = std::fs::remove_file(&backup);
        let _ = std::fs::remove_dir_all(stage_dir);
        spawn_delayed_relaunch("sleep 1; \"$1\" &", &current_exe);
        Ok(InstallOutcome::ReadyToRestart)
    }
}

#[cfg(target_os = "linux")]
fn install_extracted_platform(
    flavor: AppFlavor,
    archive_path: &Path,
    extract_dir: &Path,
    stage_dir: &Path,
) -> Result<InstallOutcome, String> {
    use std::os::unix::fs::PermissionsExt;

    let out = std::process::Command::new("tar")
        .arg("-xzf")
        .arg(archive_path)
        .arg("-C")
        .arg(extract_dir)
        .output()
        .map_err(|e| format!("Failed to run tar: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "tar extract failed: {}",
            String::from_utf8_lossy(&out.stderr)
        ));
    }

    let bin_name = match flavor {
        AppFlavor::Desktop => "grimlite-ri",
        AppFlavor::Headless => "grimlite-headless",
    };
    let new_bin = find_entry_named(extract_dir, bin_name)
        .ok_or_else(|| format!("Updated binary `{bin_name}` not found in archive"))?;

    let current_exe =
        std::env::current_exe().map_err(|e| format!("Cannot resolve current_exe: {e}"))?;
    let target_dir = current_exe
        .parent()
        .ok_or_else(|| "Invalid executable directory".to_string())?;

    // Stage into the same directory as `current_exe` so the final `rename` stays on the same
    // filesystem (avoiding EXDEV when `/tmp` is a separate tmpfs) and remains atomic.
    let staged_bin = target_dir.join(format!(".{bin_name}.update-{}.tmp", std::process::id()));
    if let Err(e) = std::fs::copy(&new_bin, &staged_bin) {
        let _ = std::fs::remove_dir_all(stage_dir);
        return Err(format!(
            "Failed to stage updated binary in {} (is the install directory writable?): {e}",
            target_dir.display()
        ));
    }
    if let Err(e) = std::fs::set_permissions(&staged_bin, std::fs::Permissions::from_mode(0o755)) {
        let _ = std::fs::remove_file(&staged_bin);
        let _ = std::fs::remove_dir_all(stage_dir);
        return Err(format!("Failed to mark updated binary executable: {e}"));
    }
    if let Err(e) = std::fs::rename(&staged_bin, &current_exe) {
        let _ = std::fs::remove_file(&staged_bin);
        let _ = std::fs::remove_dir_all(stage_dir);
        return Err(format!("Failed to replace running binary: {e}"));
    }

    if flavor == AppFlavor::Desktop {
        let bots_src = extract_dir.join("bots");
        if bots_src.is_dir() {
            let _ = copy_dir_recursive(&bots_src, &target_dir.join("bots"));
        }
    }

    let _ = std::fs::remove_dir_all(stage_dir);
    spawn_delayed_relaunch("sleep 1; \"$1\" >/dev/null 2>&1 &", &current_exe);
    Ok(InstallOutcome::ReadyToRestart)
}

#[cfg(any(target_os = "linux", test))]
fn copy_dir_recursive(src: &Path, dst: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let src_path = entry.path();
        let dst_path = dst.join(entry.file_name());
        if src_path.is_dir() {
            copy_dir_recursive(&src_path, &dst_path)?;
        } else {
            std::fs::copy(&src_path, &dst_path)?;
        }
    }
    Ok(())
}

#[cfg(target_os = "android")]
fn install_extracted_platform(
    _flavor: AppFlavor,
    archive_path: &Path,
    _extract_dir: &Path,
    _stage_dir: &Path,
) -> Result<InstallOutcome, String> {
    let hook = APK_INSTALL_HOOK
        .get()
        .and_then(|slot| slot.lock().clone())
        .ok_or_else(|| "Android in-app APK installer is not initialized.".to_string())?;
    hook(archive_path)?;
    Ok(InstallOutcome::InstallerLaunched)
}

#[cfg(not(any(
    target_os = "windows",
    target_os = "macos",
    target_os = "linux",
    target_os = "android"
)))]
fn install_extracted_platform(
    _flavor: AppFlavor,
    _archive_path: &Path,
    _extract_dir: &Path,
    stage_dir: &Path,
) -> Result<InstallOutcome, String> {
    let _ = std::fs::remove_dir_all(stage_dir);
    Err("Automatic in-place install is not supported on this platform.".into())
}

#[cfg(any(target_os = "windows", target_os = "macos", target_os = "linux"))]
fn find_entry_named(root: &Path, target_name: &str) -> Option<PathBuf> {
    let entries = std::fs::read_dir(root).ok()?;
    let mut subdirs = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.file_name().is_some_and(|n| n == target_name) {
            return Some(path);
        }
        if path.is_dir() {
            subdirs.push(path);
        }
    }
    for sub in subdirs {
        if let Some(found) = find_entry_named(&sub, target_name) {
            return Some(found);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_comparison_handles_v_prefix_and_ordering() {
        assert!(is_newer_version("v0.2.1", "0.2.0"));
        assert!(is_newer_version("0.3.0", "v0.2.9"));
        assert!(is_newer_version("1.0.0", "0.9.9"));
        assert!(!is_newer_version("v0.2.0", "0.2.0"));
        assert!(!is_newer_version("0.1.9", "0.2.0"));
        assert!(is_newer_version("v0.2.1-beta.1", "0.2.0"));
    }

    #[test]
    fn select_asset_matches_flavor_and_platform() {
        let assets = vec![
            GitHubAsset {
                name: "grimlite-ri-v0.2.1-macos-arm64.zip".into(),
                browser_download_url: "https://example/ri-mac.zip".into(),
                size: 10,
            },
            GitHubAsset {
                name: "grimlite-headless-v0.2.1-macos-arm64.zip".into(),
                browser_download_url: "https://example/hl-mac.zip".into(),
                size: 20,
            },
            GitHubAsset {
                name: "grimlite-ri-v0.2.1-windows-x64.zip".into(),
                browser_download_url: "https://example/ri-win.zip".into(),
                size: 30,
            },
            GitHubAsset {
                name: "grimlite-headless-v0.2.1-windows-x64.zip".into(),
                browser_download_url: "https://example/hl-win.zip".into(),
                size: 40,
            },
            GitHubAsset {
                name: "grimlite-ri-v0.2.1-linux-x64.tar.gz".into(),
                browser_download_url: "https://example/ri-linux-x64.tar.gz".into(),
                size: 42,
            },
            GitHubAsset {
                name: "grimlite-headless-v0.2.1-linux-x64.tar.gz".into(),
                browser_download_url: "https://example/hl-linux-x64.tar.gz".into(),
                size: 44,
            },
            GitHubAsset {
                name: "grimlite-ri-v0.2.1-linux-arm64.tar.gz".into(),
                browser_download_url: "https://example/ri-linux-arm64.tar.gz".into(),
                size: 46,
            },
            GitHubAsset {
                name: "grimlite-ri-v0.2.1-android-arm64-v8a.apk".into(),
                browser_download_url: "https://example/ri.apk".into(),
                size: 50,
            },
        ];

        assert_eq!(
            select_asset(&assets, AppFlavor::Desktop, "macos", "aarch64").map(|a| a.name.as_str()),
            Some("grimlite-ri-v0.2.1-macos-arm64.zip")
        );
        assert_eq!(
            select_asset(&assets, AppFlavor::Headless, "macos", "aarch64")
                .map(|a| a.name.as_str()),
            Some("grimlite-headless-v0.2.1-macos-arm64.zip")
        );
        assert_eq!(
            select_asset(&assets, AppFlavor::Desktop, "windows", "x86_64")
                .map(|a| a.name.as_str()),
            Some("grimlite-ri-v0.2.1-windows-x64.zip")
        );
        assert_eq!(
            select_asset(&assets, AppFlavor::Headless, "windows", "x86_64")
                .map(|a| a.name.as_str()),
            Some("grimlite-headless-v0.2.1-windows-x64.zip")
        );
        assert_eq!(
            select_asset(&assets, AppFlavor::Desktop, "linux", "x86_64").map(|a| a.name.as_str()),
            Some("grimlite-ri-v0.2.1-linux-x64.tar.gz")
        );
        assert_eq!(
            select_asset(&assets, AppFlavor::Headless, "linux", "x86_64").map(|a| a.name.as_str()),
            Some("grimlite-headless-v0.2.1-linux-x64.tar.gz")
        );
        assert_eq!(
            select_asset(&assets, AppFlavor::Desktop, "linux", "aarch64").map(|a| a.name.as_str()),
            Some("grimlite-ri-v0.2.1-linux-arm64.tar.gz")
        );
        assert!(select_asset(&assets, AppFlavor::Headless, "linux", "riscv64").is_none());
        assert_eq!(
            select_asset(&assets, AppFlavor::Desktop, "android", "aarch64")
                .map(|a| a.name.as_str()),
            Some("grimlite-ri-v0.2.1-android-arm64-v8a.apk")
        );
        assert!(select_asset(&assets, AppFlavor::Headless, "android", "aarch64").is_none());
    }

    #[test]
    fn archive_filename_matches_extension() {
        assert_eq!(
            archive_filename_for_url(
                "https://github.com/Froztt13/Grimlite-Ri/releases/download/v0.5.2/grimlite-ri-v0.5.2-linux-x64.tar.gz"
            ),
            "update.tar.gz"
        );
        assert_eq!(
            archive_filename_for_url("https://example/file.tar.gz?token=abc"),
            "update.tar.gz"
        );
        assert_eq!(
            archive_filename_for_url("https://example/grimlite-ri-v0.5.2-windows-x64.zip"),
            "update.zip"
        );
        assert_eq!(
            archive_filename_for_url(
                "https://github.com/Froztt13/Grimlite-Ri/releases/download/v0.5.3/grimlite-ri-v0.5.3-android-arm64-v8a.apk"
            ),
            "update.apk"
        );
    }

    #[test]
    fn copy_dir_recursive_copies_nested_files() {
        let base = std::env::temp_dir().join(format!(
            "grimlite-updater-copy-test-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&base);
        let src = base.join("src");
        let dst = base.join("dst");
        std::fs::create_dir_all(src.join("nested")).unwrap();
        std::fs::write(src.join("a.gbot"), b"root").unwrap();
        std::fs::write(src.join("nested").join("b.gbot"), b"leaf").unwrap();

        copy_dir_recursive(&src, &dst).unwrap();

        assert_eq!(std::fs::read(dst.join("a.gbot")).unwrap(), b"root");
        assert_eq!(
            std::fs::read(dst.join("nested").join("b.gbot")).unwrap(),
            b"leaf"
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn auto_check_runs_at_most_once_per_day() {
        assert!(should_auto_check_on_date(None, "2026-12-03"));
        assert!(should_auto_check_on_date(Some("2026-12-02"), "2026-12-03"));
        assert!(!should_auto_check_on_date(Some("2026-12-03\n"), "2026-12-03"));
    }

    #[test]
    fn windows_update_script_avoids_timeout_and_retries_copy() {
        let script = build_windows_update_script(
            4242,
            Path::new("C:\\Temp\\new.exe"),
            Path::new("C:\\App\\grimlite-ri.exe"),
            Path::new("C:\\Temp\\stage"),
            Some(Path::new("C:\\Temp\\bots")),
            Path::new("C:\\App\\bots"),
        );
        assert!(!script.contains("timeout "));
        assert!(script.contains("ping -n 2 127.0.0.1"));
        assert!(script.contains("/FO CSV /NH"));
        assert!(script.contains(":copy_loop"));
        assert!(script.contains("xcopy /E /I /Y"));
    }

    #[test]
    fn parse_sha256_for_asset_handles_standard_and_binary_manifests() {
        let hash_win = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
        let hash_apk = "ABCDEF0123456789ABCDEF0123456789ABCDEF0123456789ABCDEF0123456789";
        let manifest = format!(
            "# Official checksums\n{hash_win}  grimlite-ri-v0.7.0-windows-x64.zip\n{hash_apk} *./grimlite-ri-v0.7.0-android-arm64-v8a.apk\nnotahash  broken.zip\n"
        );
        assert_eq!(
            parse_sha256_for_asset(&manifest, "grimlite-ri-v0.7.0-windows-x64.zip").as_deref(),
            Some(hash_win)
        );
        assert_eq!(
            parse_sha256_for_asset(&manifest, "grimlite-ri-v0.7.0-android-arm64-v8a.apk").as_deref(),
            Some(hash_apk.to_ascii_lowercase().as_str())
        );
        assert_eq!(parse_sha256_for_asset(&manifest, "broken.zip"), None);
        assert_eq!(parse_sha256_for_asset(&manifest, "missing.zip"), None);
    }
}
