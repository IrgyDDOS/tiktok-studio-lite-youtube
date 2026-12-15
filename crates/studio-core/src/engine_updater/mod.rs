use crate::bridge_client::{
    cleanup_stale_staged_runtime_processes, is_supported_runtime_version, parse_semver_tuple,
    staged_runtime_version, validate_runtime_version,
};
use flate2::read::DeflateDecoder;
use md5::{Digest, Md5};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeSet, HashMap};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};

mod mobile_cast;

// DirectShow cameras are attached with CreateCanvasItemWithFilter even when no beauty effects are selected.
const CAMERA_FILTER: &str =
    "resources/app/electron/sdk/lib/MediaSDK_V2/plugins/effect_universal_visual_filter.dll";
const CAMERA_EFFECT: &str = "resources/app/electron/sdk/lib/MediaSDK_V2/libeffect/effect.dll";

pub(crate) fn camera_support_ready(rt: &Path) -> bool {
    rt.join(CAMERA_FILTER).is_file() && rt.join(CAMERA_EFFECT).is_file()
}

pub fn is_camera_installed(project_root: &Path) -> bool {
    camera_support_ready(&project_root.join(".runtime"))
}

fn camera_file(path: &str) -> bool {
    let p = path.trim_start_matches('/').to_ascii_lowercase();
    !p.contains("..")
        && (p.eq_ignore_ascii_case(CAMERA_FILTER)
            || p.starts_with("resources/app/electron/sdk/lib/mediasdk_v2/libeffect/"))
}

pub fn install_camera_support(
    project_root: &Path,
    cancel: &AtomicBool,
    mut on_progress: impl FnMut(EngineDownloadProgress),
) -> Result<(), String> {
    let rt = project_root.join(".runtime");
    if camera_support_ready(&rt) {
        return Ok(());
    }
    let marker: Value = serde_json::from_slice(
        &std::fs::read(rt.join(".staged_source.json")).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    let url = marker["sourceDir"]
        .as_str()
        .and_then(|s| s.strip_prefix("cdn:"))
        .ok_or("Camera runtime needs restaging from TikTok LIVE Studio")?;
    let version = marker["version"]
        .as_str()
        .ok_or("Missing MediaSDK version")?;
    if !url.contains(&format!("/{version}/"))
        || staged_runtime_version(project_root).as_deref() != Some(version)
    {
        return Err("MediaSDK version mismatch".into());
    }
    if !is_allowed_tiktok_release_url(url) {
        return Err("Invalid camera download URL".into());
    }
    validate_runtime_version(Some(version))?;
    let (manifest, hashes) =
        download::load_manifest(url, cancel, |p| camera_file(p).then_some(false))?;
    let stage = project_root.join(".camera_staging");
    let _guard = download::prepare_stage(&stage)?;
    download::stage_files(
        url,
        manifest,
        &hashes,
        &stage,
        cancel,
        "Downloading Camera Support...",
        &mut on_progress,
    )?;
    crate::authenticode::verify_staged_directory_authenticode(&stage, true)?;
    if !camera_support_ready(&stage) {
        return Err("Incomplete camera package".into());
    }
    if cancel.load(Ordering::SeqCst) {
        return Err("Camera download cancelled".into());
    }
    // Publish the plug-in last so an interrupted install is never treated as ready.
    let effects = Path::new(CAMERA_EFFECT).parent().unwrap();
    let dest = rt.join(effects);
    std::fs::create_dir_all(&dest).map_err(|e| e.to_string())?;
    for entry in std::fs::read_dir(stage.join(effects)).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        std::fs::rename(entry.path(), dest.join(entry.file_name()))
            .map_err(|e| format!("Installing camera library: {e}"))?;
    }
    std::fs::rename(stage.join(CAMERA_FILTER), rt.join(CAMERA_FILTER))
        .map_err(|e| format!("Installing camera filter: {e}"))?;
    if !camera_support_ready(&rt) {
        return Err("Camera filter was not found in the engine package".into());
    }
    Ok(())
}
mod download;
mod nsis;
mod winhttp;

#[cfg(test)]
use mobile_cast::{USB_DRIVER_INTEGRITY_ERR, compute_md5_hex};
pub use mobile_cast::{
    classify_mobile_casting_file, commit_verified_mobile_cast_files,
    install_mobile_casting_from_cdn, is_mobile_casting_installed, run_mobile_cast_usb_driver_once,
    suppress_mobile_cast_auto_uac, uninstall_mobile_casting,
    verify_mobile_cast_binaries_authenticode, verify_usb_driver_against_marker,
    windows_powershell_exe,
};
pub use nsis::{
    coalesce_range_batches, extract_and_verify_nsis_entry, find_nsis_firstheader,
    parse_nsis_engine_manifest, parse_nsis_manifest_with_filter,
};
use nsis::{fetch_nsis_md5_manifest, inflate_raw_deflate};
use winhttp::winhttp_client;

/// Catalog data only; no executable content is fetched for Viewer Wishes.
pub fn download_wishes_catalog(cancel: &std::sync::atomic::AtomicBool) -> Result<Vec<u8>, String> {
    let (status, data) = winhttp_client::https_get_bytes(
        "https://raw.githubusercontent.com/WaGi-Coding/tiktok-gift-ids/main/gift-ids.json",
        None,
        Some(cancel),
        |_| {},
    )?;
    if status != 200 {
        return Err(format!("Gift catalog download failed (HTTP {status})"));
    }
    Ok(data)
}

const SETTINGS_HOSTS: &[&str] = &[
    "https://webcast.tiktokv.com",
    "https://api16-normal-c-alisg.tiktokv.com",
];

const ALLOWED_DOWNLOAD_HOST_SUFFIXES: &[&str] = &[
    ".tiktok.com",
    ".tiktokv.com",
    ".tiktokcdn.com",
    ".bytelemon.com",
];

const NSIS_SIG: &[u8; 16] = b"\xef\xbe\xad\xdeNullsoftInst";

const EXCLUDED_TOP_LEVEL: &[&str] = &[
    "lynx.dll",
    "lynx_core.js",
    "app_shell_updater.exe",
    "dump_reporter.exe",
    "elevation_service.exe",
    "parfait_crash_handler.exe",
    "tt_crash_reporter.exe",
    "tt_crash_reporter_config.dat",
    "tiktok live studio uninstaller.exe",
    "tiktok live studio launcher.backup",
    "licenses.chromium.html",
    "open source notice",
    "md5.json",
    "graph.json",
    "startup.zip",
];

const EXCLUDED_TOP_EXT: &[&str] = &[".pdb", ".log", ".backup", ".zip", ".html", ".txt"];

const EXCLUDED_MEDIASDK_PLUGINS: &[&str] = &[
    "effect_universal_canvas_filter.dll",
    "browser_visual_source.dll",
    "graffiti_visual_source.dll",
];

/// Non-executable static assets omitted from TikTok's own `md5.json` in v1.41.2.
/// Every other extracted file MUST be present in `md5.json` and pass MD5 verification.
const MD5_ALLOWLIST_MISSING: &[&str] = &[
    "locales/en-us.pak",
    "resources/app/assets/icon.ico",
    "resources/app/static/sound/coins.wav",
    "resources/app/static/sound/ding.wav",
];

/// Upper bound on a single decompressed NSIS file (512 MiB) to guard against corrupt streams.
const MAX_NSIS_INFLATED_FILE_BYTES: u64 = 512 * 1024 * 1024;

#[derive(Debug, Clone)]
pub struct Md5Manifest {
    files: HashMap<String, String>,
}

impl Md5Manifest {
    /// Parses TikTok's `md5.json` (`{"criticalFiles": [...], "files": {"rel\\path": "<32-hex>"}}`)
    /// into a normalized lowercase-slash lookup table.
    pub fn parse(raw_json: &[u8]) -> Result<Self, String> {
        let root: Value = serde_json::from_slice(raw_json)
            .map_err(|e| format!("Invalid md5.json in TikTok package: {e}"))?;
        let files_obj = root
            .get("files")
            .and_then(Value::as_object)
            .ok_or_else(|| "md5.json is missing required 'files' object".to_string())?;
        if files_obj.is_empty() {
            return Err("md5.json 'files' map is empty".into());
        }
        let mut files = HashMap::with_capacity(files_obj.len());
        for (raw_path, val) in files_obj {
            let Some(raw_hash) = val.as_str() else {
                return Err(format!(
                    "md5.json entry '{raw_path}' has non-string hash value"
                ));
            };
            let hash = raw_hash.trim().to_ascii_lowercase();
            if hash.len() != 32 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err(format!(
                    "md5.json entry '{raw_path}' has invalid MD5 digest '{raw_hash}'"
                ));
            }
            let norm = normalize_manifest_rel_path(raw_path);
            files.insert(norm, hash);
        }
        Ok(Self { files })
    }

    pub fn len(&self) -> usize {
        self.files.len()
    }

    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }

    /// Verifies `bytes` against `md5.json` (fail-closed).
    /// Only the 2 explicitly allowlisted non-executable static assets may be absent from `md5.json`.
    pub fn verify_file_bytes(&self, rel_path: &str, bytes: &[u8]) -> Result<(), String> {
        self.verify_digest(rel_path, Md5::digest(bytes).into())
    }

    fn verify_digest(&self, rel_path: &str, digest: [u8; 16]) -> Result<(), String> {
        let norm = normalize_manifest_rel_path(rel_path);
        let Some(expected) = self.files.get(&norm) else {
            if MD5_ALLOWLIST_MISSING.contains(&norm.as_str()) {
                return Ok(());
            }
            return Err(format!(
                "Integrity check failed: '{rel_path}' is missing from TikTok md5.json"
            ));
        };
        let mut actual = String::with_capacity(32);
        for b in digest {
            use std::fmt::Write;
            let _ = write!(&mut actual, "{b:02x}");
        }
        if actual != *expected {
            return Err(format!(
                "Integrity check failed: MD5 mismatch for '{rel_path}' (expected {expected}, got {actual})"
            ));
        }
        Ok(())
    }
}

fn normalize_manifest_rel_path(rel_path: &str) -> String {
    rel_path
        .replace('\\', "/")
        .trim_start_matches('/')
        .to_ascii_lowercase()
}

/// RAII guard that removes a temporary staging directory on any early error return,
/// ensuring fail-closed installs never leave partial files behind.
struct StagingDirGuard {
    path: PathBuf,
    committed: bool,
}

impl StagingDirGuard {
    fn new(path: PathBuf) -> Self {
        Self {
            path,
            committed: false,
        }
    }

    fn mark_committed(&mut self) {
        self.committed = true;
    }
}

impl Drop for StagingDirGuard {
    fn drop(&mut self) {
        if !self.committed && self.path.exists() {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EngineReleaseInfo {
    pub version: String,
    pub url: String,
    pub md5: String,
    pub pack_size_mb: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EngineUpdateCheck {
    pub installed_version: Option<String>,
    pub latest: EngineReleaseInfo,
    pub update_available: bool,
    pub supported: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EngineDownloadProgress {
    pub stage: String,
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
    pub files_done: usize,
    pub files_total: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NsisEngineFile {
    pub rel_path: String,
    pub db_offset: u64,
    pub comp_span: u64,
    pub temp_only: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NsisManifest {
    pub db_abs_base: u64,
    pub files: Vec<NsisEngineFile>,
    pub total_download_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RangeBatch {
    pub abs_start: u64,
    pub abs_end_inclusive: u64,
    pub file_indices: Vec<usize>,
}

/// Validates that a URL is HTTPS, has a non-empty path, and belongs to an official TikTok / ByteDance release domain.
pub fn is_allowed_tiktok_release_url(url: &str) -> bool {
    let trimmed = url.trim();
    let Some(rest) = trimmed.strip_prefix("https://") else {
        return false;
    };
    let Some(slash_idx) = rest.find('/') else {
        return false;
    };
    let authority = &rest[..slash_idx];
    if authority.contains('?') || authority.contains('#') || authority.contains('@') {
        return false;
    }
    let path = &rest[slash_idx..];
    if path.len() <= 1 {
        return false;
    }
    let host = authority
        .split(':')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    if host.is_empty() {
        return false;
    }
    ALLOWED_DOWNLOAD_HOST_SUFFIXES
        .iter()
        .any(|suf| host.ends_with(suf) || host == suf[1..])
}

/// Parses TikTok's official `/service/settings/v3/` JSON response into an `EngineReleaseInfo`.
pub fn parse_tiktok_settings_release(raw_json: &str) -> Result<EngineReleaseInfo, String> {
    let root: Value =
        serde_json::from_str(raw_json).map_err(|e| format!("Invalid TikTok settings JSON: {e}"))?;
    let settings = root
        .get("data")
        .and_then(|d| d.get("settings"))
        .ok_or_else(|| "Missing data.settings in TikTok update response".to_string())?;

    for key in [
        "live_studio_upgrade_windows",
        "live_studio_downloader_windows",
    ] {
        let Some(entry) = settings.get(key) else {
            continue;
        };
        let enabled = entry.get("enable").and_then(Value::as_bool).unwrap_or(true);
        let version = entry
            .get("version")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        let url = entry
            .get("url")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        if enabled && parse_semver_tuple(&version).is_some() && is_allowed_tiktok_release_url(&url)
        {
            let md5 = entry
                .get("md5")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string();
            let pack_size_mb = entry.get("pack_size").and_then(Value::as_u64).unwrap_or(0);
            return Ok(EngineReleaseInfo {
                version,
                url,
                md5,
                pack_size_mb,
            });
        }
    }
    Err("No valid Windows TikTok LIVE Studio release found in server response".into())
}

/// Decides whether a relative path inside the TikTok LIVE Studio installer is needed for the
/// lean headless standalone engine (`Some(temp_only)` -> `true` for `main-bundle.js` which is
/// deleted immediately after extracting `mediasdk_proto.json`).
pub fn classify_engine_file(rel_slash: &str) -> Option<bool> {
    let clean = rel_slash.trim_start_matches('/');
    if clean.is_empty() || clean.contains("..") {
        return None;
    }
    let low = clean.to_ascii_lowercase();
    let (dir_low, base_low) = match low.rsplit_once('/') {
        Some((d, b)) => (d, b),
        None => ("", low.as_str()),
    };

    if dir_low.is_empty() {
        if EXCLUDED_TOP_LEVEL.contains(&base_low) || base_low.starts_with("license.") {
            return None;
        }
        if EXCLUDED_TOP_EXT.iter().any(|ext| base_low.ends_with(ext)) {
            return None;
        }
        return Some(false);
    }

    if low == "locales/en-us.pak"
        || low == "resources/app/assets/icon.ico"
        || low == "resources/app/static/sound/coins.wav"
        || low == "resources/app/static/sound/ding.wav"
    {
        return Some(false);
    }
    if low == "resources/app/electron/main-bundle.js" {
        return Some(true);
    }
    if low.starts_with("data/") {
        return Some(false);
    }
    if let Some(sub) = low.strip_prefix("resources/app/electron/sdk/lib/") {
        // MediaSDK_Server imports castmate.dll at startup even without a casting source.
        // Keep the SDK's root libraries together; only the plug-ins and drivers are optional.
        if !sub.contains('/') {
            return Some(false);
        }
        if classify_mobile_casting_file(clean) || camera_file(clean) {
            return None;
        }
        if sub.starts_with("ttlh_module/")
            || sub.starts_with("camera/")
            || sub.starts_with("mediasdk_v2/rtcsdk_res/")
        {
            return Some(false);
        }
        if let Some(v2_sub) = sub.strip_prefix("mediasdk_v2/") {
            if !v2_sub.contains('/') {
                return Some(false);
            }
            if let Some(plug_sub) = v2_sub.strip_prefix("plugins/")
                && !plug_sub.contains('/')
                && !EXCLUDED_MEDIASDK_PLUGINS.contains(&base_low)
            {
                return Some(false);
            }
        }
    }
    None
}

/// Checks TikTok's official public release settings API for the latest Windows engine version.
pub fn check_latest_tiktok_engine(project_root: &Path) -> Result<EngineUpdateCheck, String> {
    let installed_version = staged_runtime_version(project_root);
    let query_ver = installed_version.as_deref().unwrap_or("1.40.0");
    let mut last_err = String::new();

    for host in SETTINGS_HOSTS {
        let url = format!(
            "{host}/service/settings/v3/?caller_name=live_studio_upgrade_windows&aid=8311&device_platform=win&version_code={query_ver}"
        );
        match winhttp_client::https_get_bytes(&url, None, None, |_| {}) {
            Ok((200, bytes)) => {
                let text = String::from_utf8_lossy(&bytes);
                match parse_tiktok_settings_release(&text) {
                    Ok(latest) => {
                        let supported = is_supported_runtime_version(&latest.version);
                        let newer = match (
                            installed_version.as_deref().and_then(parse_semver_tuple),
                            parse_semver_tuple(&latest.version),
                        ) {
                            (Some(cur), Some(new_v)) => new_v > cur,
                            (None, Some(_)) => true,
                            _ => false,
                        };
                        // Never mark an unsupported TikTok version as an available auto-update
                        let update_available = supported && newer;
                        return Ok(EngineUpdateCheck {
                            installed_version,
                            latest,
                            update_available,
                            supported,
                        });
                    }
                    Err(e) => last_err = e,
                }
            }
            Ok((status, _)) => last_err = format!("HTTP {status} from {host}"),
            Err(e) => last_err = e,
        }
    }

    Err(format!("Failed to check TikTok engine updates: {last_err}"))
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<(), String> {
    std::fs::create_dir_all(dst).map_err(|e| format!("Failed creating {}: {e}", dst.display()))?;
    let entries =
        std::fs::read_dir(src).map_err(|e| format!("Failed reading {}: {e}", src.display()))?;
    for entry in entries.flatten() {
        let src_path = entry.path();
        let dst_path = dst.join(entry.file_name());
        if src_path.is_dir() {
            copy_dir_recursive(&src_path, &dst_path)?;
        } else {
            std::fs::copy(&src_path, &dst_path).map_err(|e| {
                format!(
                    "Failed copying {} -> {}: {e}",
                    src_path.display(),
                    dst_path.display()
                )
            })?;
        }
    }
    Ok(())
}

/// Creates or refreshes both the Windows Start Menu shortcut (so pressing the Windows key and
/// searching "TikTok LIVE Studio Lite" finds the app with its official icon) and the local
/// shortcut in `project_root`. Uses a stamp file so subsequent launches take <0.1 ms with zero
/// PowerShell spawn unless the exe moved or the Start Menu shortcut was deleted.
pub fn ensure_windows_start_menu_shortcut(project_root: &Path) {
    #[cfg(target_os = "windows")]
    {
        let target_exe = std::env::current_exe()
            .ok()
            .filter(|p| {
                p.is_file()
                    && p.file_name()
                        .and_then(|n| n.to_str())
                        .is_some_and(|n| n.eq_ignore_ascii_case("tiktok-studio-lite.exe"))
            })
            .unwrap_or_else(|| {
                let root_exe = project_root.join("tiktok-studio-lite.exe");
                if root_exe.is_file() {
                    root_exe
                } else {
                    project_root
                        .join("target")
                        .join("release")
                        .join("tiktok-studio-lite.exe")
                }
            });
        if !target_exe.is_file() {
            return;
        }
        let icon = project_root
            .join(".runtime")
            .join("resources")
            .join("app")
            .join("assets")
            .join("icon.ico");
        let local_lnk = project_root.join("TikTok LIVE Studio Lite.lnk");
        let start_menu_lnk = std::env::var_os("APPDATA").map(|appdata| {
            PathBuf::from(appdata)
                .join("Microsoft")
                .join("Windows")
                .join("Start Menu")
                .join("Programs")
                .join("TikTok LIVE Studio Lite.lnk")
        });

        let stamp_path = project_root.join(".runtime").join(".shortcut_stamp");
        let expected_stamp = format!(
            "{}|{}|{}|{}",
            target_exe.display(),
            icon.is_file(),
            local_lnk.display(),
            start_menu_lnk
                .as_ref()
                .map(|p| p.display().to_string())
                .unwrap_or_default()
        );
        let start_menu_ok = start_menu_lnk.as_ref().is_none_or(|p| p.is_file());
        if start_menu_ok
            && local_lnk.is_file()
            && std::fs::read_to_string(&stamp_path)
                .map(|s| s.trim() == expected_stamp)
                .unwrap_or(false)
        {
            return;
        }

        let esc = |p: &Path| p.to_string_lossy().replace('\'', "''");
        let mut ps = format!(
            "$Wsh = New-Object -ComObject WScript.Shell; \
             $make = {{ param($p) \
               $d = Split-Path -Parent $p; \
               if ($d -and -not (Test-Path $d)) {{ New-Item -ItemType Directory -Force -Path $d | Out-Null }}; \
               $L = $Wsh.CreateShortcut($p); \
               $L.TargetPath = '{}'; \
               $L.WorkingDirectory = '{}'; \
               $L.Description = 'TikTok LIVE Studio Lite'; \
               if (Test-Path '{}') {{ $L.IconLocation = '{},0' }}; \
               $L.Save() \
             }}; \
             & $make '{}'",
            esc(&target_exe),
            esc(project_root),
            esc(&icon),
            esc(&icon),
            esc(&local_lnk),
        );
        if let Some(sm) = &start_menu_lnk {
            ps.push_str(&format!("; & $make '{}'", esc(sm)));
        }
        let mut cmd = Command::new("powershell");
        crate::hide_console_window(&mut cmd);
        if let Ok(st) = cmd
            .args(["-NoProfile", "-NonInteractive", "-Command", &ps])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            && st.success()
        {
            let _ = std::fs::write(&stamp_path, expected_stamp);
        }
    }
    #[cfg(not(target_os = "windows"))]
    let _ = project_root;
}

/// Downloads the core engine files from TikTok's
/// official CDN using HTTP Range on the non-solid NSIS archive, inflates them into a staged
/// `.runtime_staging` directory, extracts `mediasdk_proto.json`, removes `main-bundle.js`, and
/// atomically swaps `.runtime` so the app runs 100% standalone with zero bloat.
pub fn install_or_update_engine_from_cdn(
    project_root: &Path,
    release: &EngineReleaseInfo,
    cancel: &AtomicBool,
    mut on_progress: impl FnMut(EngineDownloadProgress),
) -> Result<String, String> {
    if !is_allowed_tiktok_release_url(&release.url) {
        return Err(format!("Refused non-TikTok release URL: {}", release.url));
    }
    validate_runtime_version(Some(&release.version))?;

    on_progress(EngineDownloadProgress {
        stage: format!("Reading TikTok LIVE v{} manifest...", release.version),
        downloaded_bytes: 0,
        total_bytes: 0,
        files_done: 0,
        files_total: 0,
    });

    // An explicit engine update should also refresh camera support if it was installed.
    let with_camera = is_camera_installed(project_root);
    let (manifest, hashes) = download::load_manifest(&release.url, cancel, |p| {
        classify_engine_file(p).or_else(|| (with_camera && camera_file(p)).then_some(false))
    })?;
    let files_total = manifest.files.len();
    let temp_main_bundle = manifest
        .files
        .iter()
        .any(|f| f.temp_only)
        .then(|| project_root.join(".runtime_staging/_tmp_main_bundle.js"));
    let staging_dir = project_root.join(".runtime_staging");
    let mut staging_guard = download::prepare_stage(&staging_dir)?;
    let total_batch_bytes = download::stage_files(
        &release.url,
        manifest,
        &hashes,
        &staging_dir,
        cancel,
        &format!("Downloading TikTok engine v{}...", release.version),
        &mut on_progress,
    )?;
    let files_done = files_total;

    // Verify Windows Authenticode signatures fail-closed on EVERY staged `.exe` and `.dll`
    // BEFORE running `TikTok LIVE Studio.exe` to extract the protobuf schema or committing into
    // `.runtime`. On any failure, `staging_guard` deletes `.runtime_staging` automatically and
    // leaves the existing valid `.runtime` untouched.
    on_progress(EngineDownloadProgress {
        stage: "Verifying digital signatures (Authenticode)...".into(),
        downloaded_bytes: total_batch_bytes,
        total_bytes: total_batch_bytes,
        files_done,
        files_total,
    });
    crate::authenticode::verify_staged_directory_authenticode(&staging_dir, true)?;

    // 4. Populate headless bridge app & extract MediaSDK protobuf schema from temp main-bundle.js
    on_progress(EngineDownloadProgress {
        stage: "Extracting MediaSDK protocol schema...".into(),
        downloaded_bytes: total_batch_bytes,
        total_bytes: total_batch_bytes,
        files_done,
        files_total,
    });

    let app_dst = staging_dir.join("resources").join("app");
    let proto_dst_dir = app_dst.join("proto");
    std::fs::create_dir_all(&proto_dst_dir)
        .map_err(|e| format!("Failed creating app/proto dir: {e}"))?;

    let runtime_pkg = serde_json::to_string_pretty(&json!({
        "name": "TikTok LIVE Studio",
        "version": release.version,
        "private": true,
        "main": "bridge.js"
    }))
    .unwrap_or_default();
    std::fs::write(app_dst.join("package.json"), runtime_pkg)
        .map_err(|e| format!("Failed writing runtime package.json: {e}"))?;

    for fname in ["bridge.js", "protocol_core.js", "browser_source_preload.js"] {
        let src = project_root.join("bridge").join("app").join(fname);
        if !src.is_file() {
            let _ = std::fs::remove_dir_all(&staging_dir);
            return Err(format!("Missing bridge script: {}", src.display()));
        }
        std::fs::copy(&src, app_dst.join(fname))
            .map_err(|e| format!("Failed copying {fname}: {e}"))?;
    }
    for subdir in ["rpc", "protocol", "runtime"] {
        let sub_src = project_root.join("bridge").join("app").join(subdir);
        if sub_src.is_dir() {
            copy_dir_recursive(&sub_src, &app_dst.join(subdir))?;
        }
    }
    let node_modules_src = project_root.join("bridge").join("app").join("node_modules");
    if node_modules_src.is_dir() {
        copy_dir_recursive(&node_modules_src, &app_dst.join("node_modules"))?;
    }

    let proto_cache_dir = project_root.join("bridge").join("proto");
    let _ = std::fs::create_dir_all(&proto_cache_dir);
    let proto_cache_file = proto_cache_dir.join("mediasdk_proto.json");
    let proto_runtime_file = proto_dst_dir.join("mediasdk_proto.json");

    if let Some(mb_path) = temp_main_bundle {
        let extractor = project_root
            .join("scripts")
            .join("extract_mediasdk_proto.js");
        let staged_exe = staging_dir.join("TikTok LIVE Studio.exe");
        let mut cmd = Command::new(&staged_exe);
        crate::hide_console_window(&mut cmd);
        let cur_path = std::env::var("PATH").unwrap_or_default();
        let output = cmd
            .args([
                extractor.to_string_lossy().as_ref(),
                mb_path.to_string_lossy().as_ref(),
                proto_runtime_file.to_string_lossy().as_ref(),
            ])
            .env("ELECTRON_RUN_AS_NODE", "1")
            .env("__COMPAT_LAYER", "RunAsInvoker")
            .env("PATH", format!("{};{cur_path}", staging_dir.display()))
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .output()
            .map_err(|e| format!("Failed running schema extractor: {e}"))?;
        // Remove temporary main-bundle.js immediately so zero OG bundle bloat remains on disk
        let _ = std::fs::remove_file(&mb_path);
        if !output.status.success() || !proto_runtime_file.is_file() {
            let _ = std::fs::remove_dir_all(&staging_dir);
            let stderr_snip = String::from_utf8_lossy(&output.stderr)
                .trim()
                .chars()
                .take(180)
                .collect::<String>();
            let code_desc = output
                .status
                .code()
                .map(|c| format!("0x{:08X}", c as u32))
                .unwrap_or_else(|| "unknown".into());
            let detail = if stderr_snip.is_empty() {
                format!("exit={code_desc}")
            } else {
                format!("exit={code_desc}: {stderr_snip}")
            };
            return Err(format!(
                "Failed extracting MediaSDK protobuf schema ({detail})"
            ));
        }
        let _ = std::fs::copy(&proto_runtime_file, &proto_cache_file);
    } else if proto_cache_file.is_file() {
        let _ = std::fs::copy(&proto_cache_file, &proto_runtime_file);
    } else {
        let _ = std::fs::remove_dir_all(&staging_dir);
        return Err("main-bundle.js was missing from manifest and no cached schema exists".into());
    }

    let marker = serde_json::to_string_pretty(&json!({
        "sourceDir": format!("cdn:{}", release.url),
        "version": release.version,
        "md5": release.md5,
        "standalone": true
    }))
    .unwrap_or_default();
    std::fs::write(staging_dir.join(".staged_source.json"), marker)
        .map_err(|e| format!("Failed writing .staged_source.json: {e}"))?;

    // 5. Atomically swap `.runtime_staging` into `.runtime`
    on_progress(EngineDownloadProgress {
        stage: "Finalizing standalone engine...".into(),
        downloaded_bytes: total_batch_bytes,
        total_bytes: total_batch_bytes,
        files_done,
        files_total,
    });

    cleanup_stale_staged_runtime_processes(project_root);
    let runtime_dir = project_root.join(".runtime");
    let old_dir = project_root.join(".runtime_old");
    if old_dir.exists() {
        let _ = std::fs::remove_dir_all(&old_dir);
    }
    if runtime_dir.exists() {
        std::fs::rename(&runtime_dir, &old_dir)
            .map_err(|e| format!("Close running engine before updating (.runtime locked): {e}"))?;
    }
    if let Err(e) = std::fs::rename(&staging_dir, &runtime_dir) {
        if old_dir.exists() {
            let _ = std::fs::rename(&old_dir, &runtime_dir);
        }
        return Err(format!("Failed activating new .runtime: {e}"));
    }
    staging_guard.mark_committed();
    if old_dir.exists() {
        let _ = std::fs::remove_dir_all(&old_dir);
    }
    ensure_windows_start_menu_shortcut(project_root);

    Ok(release.version.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_official_tiktok_settings_release_and_rejects_untrusted_hosts() {
        let sample = r#"{
            "data": {
                "settings": {
                    "live_studio_downloader_windows": {
                        "enable": true,
                        "pack_size": 820,
                        "md5": "c31a4353dbf7b41cd6d630b54106cbd5",
                        "url": "https://www.tiktok.com/tos-live-studio/releases/979472295/1.41.2/win32-x64/tiktok_live_studio-1.41.2-x64.exe",
                        "version": "1.41.2"
                    }
                }
            }
        }"#;
        let rel = parse_tiktok_settings_release(sample).expect("parse valid release");
        assert_eq!(rel.version, "1.41.2");
        assert_eq!(rel.pack_size_mb, 820);
        assert!(is_allowed_tiktok_release_url(&rel.url));
        assert!(!is_allowed_tiktok_release_url(
            "http://www.tiktok.com/a.exe"
        ));
        assert!(!is_allowed_tiktok_release_url("https://evil.example/a.exe"));
    }

    #[test]
    fn engine_file_classifier_keeps_core_standalone_files_and_strips_all_bloat() {
        assert_eq!(classify_engine_file("TikTok LIVE Studio.exe"), Some(false));
        assert_eq!(
            classify_engine_file("tt_crash_reporter_dylib.dll"),
            Some(false)
        );
        assert_eq!(classify_engine_file("ttnet.json"), Some(false));
        assert_eq!(classify_engine_file("locales/en-US.pak"), Some(false));
        assert_eq!(classify_engine_file("data/icudtl.dat"), Some(false));
        assert_eq!(
            classify_engine_file("resources/app/assets/icon.ico"),
            Some(false)
        );
        assert_eq!(
            classify_engine_file("resources/app/electron/main-bundle.js"),
            Some(true)
        );
        assert_eq!(
            classify_engine_file("resources/app/electron/sdk/lib/MediaSDK_V2/MediaSDK_Server.exe"),
            Some(false)
        );
        assert_eq!(
            classify_engine_file("resources/app/electron/sdk/lib/ttlh_module/ttlh.dll"),
            Some(false)
        );
        assert_eq!(
            classify_engine_file("resources/app/electron/sdk/lib/camera/cam.dll"),
            Some(false)
        );
        assert_eq!(
            classify_engine_file("resources/app/electron/sdk/lib/MediaSDK_V2/RTCSDK_RES/a.bin"),
            Some(false)
        );
        assert_eq!(
            classify_engine_file(
                "resources/app/electron/sdk/lib/MediaSDK_V2/plugins/win_capture.dll"
            ),
            Some(false)
        );

        // Bloat must be excluded
        assert_eq!(classify_engine_file("lynx.dll"), None);
        assert_eq!(classify_engine_file("tt_crash_reporter.exe"), None);
        assert_eq!(classify_engine_file("locales/fr.pak"), None);
        assert_eq!(
            classify_engine_file("resources/app/static/js/main.js"),
            None
        );
        assert_eq!(
            classify_engine_file("resources/app/electron/aisdk/a.dll"),
            None
        );
        for path in [CAMERA_FILTER, CAMERA_EFFECT] {
            assert_eq!(classify_engine_file(path), None);
            assert!(camera_file(path));
        }
        for suffix in [
            "acast.dll",
            "QCast.dll",
            "castmate.dll",
            "mDNSResponderDLL.dll",
        ] {
            let path = format!("resources/app/electron/sdk/lib/{suffix}");
            assert_eq!(classify_engine_file(&path), Some(false));
        }
        for suffix in [
            "camera/CastMateAppVirtualCamera.dll",
            "MediaSDK_V2/plugins/bytelink_visual_source.dll",
            "wired/libusb-1.0.dll",
        ] {
            let path = format!("resources/app/electron/sdk/lib/{suffix}");
            assert!(classify_mobile_casting_file(&path));
            assert_eq!(classify_engine_file(&path), None);
        }
        assert_eq!(
            classify_engine_file(
                "resources/app/electron/sdk/lib/MediaSDK_V2/plugins/effect_universal_canvas_filter.dll"
            ),
            None
        );

        // Optional Mobile Casting pack classifier
        assert!(classify_mobile_casting_file(
            "resources/app/electron/sdk/lib/wired/libusb-1.0.dll"
        ));
        assert!(classify_mobile_casting_file(
            "resources/app/electron/sdk/lib/wired/zadig.exe"
        ));
        assert!(classify_mobile_casting_file(
            "resources/app/electron/sdk/lib/acast.dll"
        ));
        assert!(classify_mobile_casting_file(
            "resources/app/electron/sdk/lib/MediaSDK_V2/plugins/bytelink_visual_source.dll"
        ));
        assert!(!classify_mobile_casting_file("lynx.dll"));
        assert!(!classify_mobile_casting_file(
            "resources/app/static/image/ios.png"
        ));
    }

    #[test]
    fn range_coalescer_batches_adjacent_files_and_skips_large_bloat_gaps() {
        let manifest = NsisManifest {
            db_abs_base: 1000,
            files: vec![
                NsisEngineFile {
                    rel_path: "a.dll".into(),
                    db_offset: 0,
                    comp_span: 1000,
                    temp_only: false,
                },
                NsisEngineFile {
                    rel_path: "b.dll".into(),
                    db_offset: 5000, // 4 KB gap -> coalesced
                    comp_span: 2000,
                    temp_only: false,
                },
                NsisEngineFile {
                    rel_path: "c.dll".into(),
                    db_offset: 5_000_000, // ~5 MB bloat gap -> new batch
                    comp_span: 3000,
                    temp_only: false,
                },
            ],
            total_download_bytes: 6000,
        };
        let batches = coalesce_range_batches(&manifest, 192 * 1024, 12 * 1024 * 1024);
        assert_eq!(batches.len(), 2);
        assert_eq!(batches[0].abs_start, 1000);
        assert_eq!(batches[0].abs_end_inclusive, 1000 + 7000 - 1);
        assert_eq!(batches[0].file_indices, vec![0, 1]);
        assert_eq!(batches[1].abs_start, 1000 + 5_000_000);
        assert_eq!(batches[1].file_indices, vec![2]);
    }

    #[test]
    fn md5_manifest_verifies_matching_files_rejects_mismatch_and_fails_closed_on_missing() {
        // MD5("hello engine") = 5d0217b7e51d20b67e79a26d437c6677 (computed dynamically to avoid typos)
        let exe_bytes = b"fake-tiktok-live-studio-binary";
        let dll_bytes = b"fake-mediasdk-plugin-bytes";
        let hex_md5 = |data: &[u8]| -> String {
            let mut s = String::with_capacity(32);
            for b in Md5::digest(data) {
                use std::fmt::Write;
                let _ = write!(&mut s, "{b:02x}");
            }
            s
        };
        let exe_hash = hex_md5(exe_bytes);
        let dll_hash = hex_md5(dll_bytes);

        let raw = format!(
            r#"{{
                "criticalFiles": ["TikTok LIVE Studio.exe"],
                "files": {{
                    "TikTok LIVE Studio.exe": "{exe_hash}",
                    "resources\\app\\electron\\sdk\\lib\\MediaSDK_Server.exe": "{}"
                }}
            }}"#,
            dll_hash.to_ascii_uppercase()
        );
        let manifest = Md5Manifest::parse(raw.as_bytes()).expect("parse valid md5.json");
        assert_eq!(manifest.len(), 2);

        // 1. Exact match (both root and Windows-backslash nested path, case-insensitive)
        assert!(
            manifest
                .verify_file_bytes("TikTok LIVE Studio.exe", exe_bytes)
                .is_ok()
        );
        assert!(
            manifest
                .verify_file_bytes(
                    "resources/app/electron/sdk/lib/MediaSDK_Server.exe",
                    dll_bytes
                )
                .is_ok()
        );

        // 2. Hash mismatch -> fail closed
        let mut tampered = exe_bytes.to_vec();
        tampered[0] ^= 0xFF;
        let mismatch_err = manifest
            .verify_file_bytes("TikTok LIVE Studio.exe", &tampered)
            .expect_err("tampered bytes must fail MD5 verification");
        assert!(
            mismatch_err.contains("MD5 mismatch"),
            "unexpected error: {mismatch_err}"
        );

        // 3. Missing entry -> fail closed for normal binaries/DLLs
        let missing_err = manifest
            .verify_file_bytes("resources/app/electron/sdk/lib/evil.dll", b"payload")
            .expect_err("missing non-allowlisted entry must fail closed");
        assert!(
            missing_err.contains("missing from TikTok md5.json"),
            "unexpected error: {missing_err}"
        );

        // 4. Explicitly allowlisted non-executable static assets omitted by TikTok's md5.json
        assert!(
            manifest
                .verify_file_bytes("locales/en-US.pak", b"pak-data")
                .is_ok()
        );
        assert!(
            manifest
                .verify_file_bytes("resources/app/assets/icon.ico", b"ico-data")
                .is_ok()
        );

        // 5. Malformed or empty md5.json must be rejected
        assert!(Md5Manifest::parse(br#"{"files": {}}"#).is_err());
        assert!(Md5Manifest::parse(br#"{"files": {"a.dll": "not-a-valid-md5"}}"#).is_err());
    }

    #[test]
    fn nsis_entry_extraction_verifies_compressed_and_uncompressed_sizes() {
        use flate2::Compression;
        use flate2::write::DeflateEncoder;
        use std::io::Write;

        let plain = b"TikTok LIVE Studio NSIS payload check 1234567890";

        // Uncompressed NSIS block: 4-byte length (bit 31 = 0) + raw payload
        let mut stored_block = Vec::new();
        stored_block.extend_from_slice(&(plain.len() as u32).to_le_bytes());
        stored_block.extend_from_slice(plain);
        let out = extract_and_verify_nsis_entry(
            &stored_block,
            0,
            stored_block.len() as u64,
            "stored.bin",
        )
        .expect("uncompressed entry with matching span");
        assert_eq!(out, plain);

        // Compressed NSIS block: 4-byte length (bit 31 = 1) + raw deflate payload
        let mut enc = DeflateEncoder::new(Vec::new(), Compression::default());
        enc.write_all(plain).unwrap();
        let deflated = enc.finish().unwrap();
        let mut comp_block = Vec::new();
        let raw_hdr = (deflated.len() as u32) | 0x8000_0000;
        comp_block.extend_from_slice(&raw_hdr.to_le_bytes());
        comp_block.extend_from_slice(&deflated);
        let out_comp = extract_and_verify_nsis_entry(
            &comp_block,
            0,
            comp_block.len() as u64,
            "compressed.bin",
        )
        .expect("compressed entry with matching span");
        assert_eq!(out_comp, plain);

        // Larger manifest span (e.g. non-file NSIS datablock entries like uninstaller/plugins
        // sitting between two EW_EXTRACTFILE entries, as seen after vulkan-1.dll) is valid
        let out_with_gap = extract_and_verify_nsis_entry(
            &comp_block,
            0,
            (comp_block.len() + 1024) as u64,
            "vulkan-1.dll",
        )
        .expect("entry followed by non-file NSIS datablock gap must succeed");
        assert_eq!(out_with_gap, plain);

        // Header declaring more bytes than the manifest span must fail closed
        let span_err = extract_and_verify_nsis_entry(
            &comp_block,
            0,
            (comp_block.len() - 1) as u64,
            "compressed.bin",
        )
        .expect_err("declared span exceeding manifest span must fail");
        assert!(span_err.contains("NSIS size check failed"), "{span_err}");

        // Truncated chunk must fail closed
        let trunc_err = extract_and_verify_nsis_entry(
            &comp_block[..comp_block.len() - 3],
            0,
            comp_block.len() as u64,
            "compressed.bin",
        )
        .expect_err("truncated payload must fail");
        assert!(trunc_err.contains("Truncated NSIS payload"), "{trunc_err}");
    }

    #[test]
    fn staging_dir_guard_cleans_up_on_failure_and_keeps_on_commit() {
        let base =
            std::env::temp_dir().join(format!("ttl_staging_guard_test_{}", std::process::id()));
        let fail_dir = base.join("fail_stage");
        let ok_dir = base.join("ok_stage");
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&fail_dir).unwrap();
        std::fs::write(fail_dir.join("partial.dll"), b"bad").unwrap();
        {
            let _guard = StagingDirGuard::new(fail_dir.clone());
        }
        assert!(
            !fail_dir.exists(),
            "uncommitted staging dir must be deleted on drop"
        );

        std::fs::create_dir_all(&ok_dir).unwrap();
        std::fs::write(ok_dir.join("good.dll"), b"ok").unwrap();
        {
            let mut guard = StagingDirGuard::new(ok_dir.clone());
            guard.mark_committed();
        }
        assert!(
            ok_dir.join("good.dll").is_file(),
            "committed staging dir must not be deleted"
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn updater_refuses_unsupported_runtime_version_before_download() {
        let rel = EngineReleaseInfo {
            version: "1.99.0".into(),
            url: "https://www.tiktok.com/tos-live-studio/releases/1.99.0/tiktok.exe".into(),
            md5: "00000000000000000000000000000000".into(),
            pack_size_mb: 800,
        };
        let cancel = AtomicBool::new(false);
        let err = install_or_update_engine_from_cdn(Path::new("."), &rel, &cancel, |_| {})
            .expect_err("unsupported runtime version must be refused");
        assert!(err.contains("1.99.0") && err.contains("1.41.2"), "{err}");
    }

    #[test]
    fn mobile_cast_atomic_commit_handles_locked_file_matching_and_mismatched_hash() {
        let hex_md5 = |data: &[u8]| -> String {
            let mut s = String::with_capacity(32);
            for b in Md5::digest(data) {
                use std::fmt::Write;
                let _ = write!(&mut s, "{b:02x}");
            }
            s
        };

        let dll_a = b"valid-acast-dll-v1412";
        let dll_b = b"valid-castmate-dll-v1412";
        let manifest_json = format!(
            r#"{{
                "criticalFiles": [],
                "files": {{
                    "resources\\app\\electron\\sdk\\lib\\acast.dll": "{}",
                    "resources\\app\\electron\\sdk\\lib\\castmate.dll": "{}"
                }}
            }}"#,
            hex_md5(dll_a),
            hex_md5(dll_b)
        );
        let md5_manifest = Md5Manifest::parse(manifest_json.as_bytes()).unwrap();
        let verified = vec![
            (
                "resources/app/electron/sdk/lib/acast.dll".to_string(),
                dll_a.to_vec(),
            ),
            (
                "resources/app/electron/sdk/lib/castmate.dll".to_string(),
                dll_b.to_vec(),
            ),
        ];

        let base = std::env::temp_dir().join(format!(
            "ttl_mobile_cast_atomic_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&base);
        let sdk_lib = base
            .join("resources")
            .join("app")
            .join("electron")
            .join("sdk")
            .join("lib");
        std::fs::create_dir_all(&sdk_lib).unwrap();

        let acast_path = sdk_lib.join("acast.dll");
        let castmate_path = sdk_lib.join("castmate.dll");

        // Helper: lock a file so reads still succeed (FILE_SHARE_READ) while writes/renames fail
        #[cfg(target_os = "windows")]
        let open_read_only_lock = |p: &Path| -> std::fs::File {
            use std::os::windows::fs::OpenOptionsExt;
            const FILE_SHARE_READ: u32 = 0x0000_0001;
            std::fs::OpenOptions::new()
                .read(true)
                .share_mode(FILE_SHARE_READ)
                .open(p)
                .expect("open with FILE_SHARE_READ lock")
        };

        // Case 1: Locked existing file with MATCHING MD5 -> succeeds and commits sibling file
        std::fs::write(&acast_path, dll_a).unwrap();
        #[cfg(target_os = "windows")]
        {
            let _lock = open_read_only_lock(&acast_path);
            commit_verified_mobile_cast_files(&base, &verified, &md5_manifest)
                .expect("locked file with matching MD5 should succeed");
            assert_eq!(std::fs::read(&castmate_path).unwrap(), dll_b);
            assert!(!sdk_lib.join("acast.dll.tmp").exists());
            assert!(!sdk_lib.join("castmate.dll.tmp").exists());
        }

        // Case 2: Locked existing file with MISMATCHED MD5 -> fails closed before modifying sibling
        let old_castmate = b"old-castmate-must-stay-untouched";
        std::fs::write(&acast_path, b"stale-corrupted-acast-dll").unwrap();
        std::fs::write(&castmate_path, old_castmate).unwrap();
        #[cfg(target_os = "windows")]
        {
            let _lock = open_read_only_lock(&acast_path);
            let err = commit_verified_mobile_cast_files(&base, &verified, &md5_manifest)
                .expect_err("locked file with mismatched MD5 must fail closed");
            assert!(
                err.contains("Stop the stream") && err.contains("MD5"),
                "unexpected error: {err}"
            );
            // Sibling file must NOT have been partially updated, and zero `.tmp` files remain
            assert_eq!(std::fs::read(&castmate_path).unwrap(), old_castmate);
            assert!(!sdk_lib.join("acast.dll.tmp").exists());
            assert!(!sdk_lib.join("castmate.dll.tmp").exists());
        }

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn mobile_cast_suppresses_zadig_auto_uac_without_breaking_install_check() {
        let base =
            std::env::temp_dir().join(format!("ttl_zadig_suppress_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let rt = base.join(".runtime");
        let sdk_lib = rt
            .join("resources")
            .join("app")
            .join("electron")
            .join("sdk")
            .join("lib");
        let wired = sdk_lib.join("wired");
        let plugins = sdk_lib.join("MediaSDK_V2").join("plugins");
        std::fs::create_dir_all(&wired).unwrap();
        std::fs::create_dir_all(&plugins).unwrap();
        std::fs::write(rt.join(".mobile_cast_installed"), "{}").unwrap();
        std::fs::write(wired.join("libusb-1.0.dll"), b"dll").unwrap();
        std::fs::write(wired.join("zadig.exe"), b"exe").unwrap();
        std::fs::write(sdk_lib.join("acast.dll"), b"dll").unwrap();
        std::fs::write(plugins.join("bytelink_visual_source.dll"), b"dll").unwrap();

        suppress_mobile_cast_auto_uac(&base);
        assert!(
            !wired.join("zadig.exe").exists(),
            "zadig.exe must be parked to stop per-launch UAC prompts"
        );
        assert!(
            wired.join("zadig.exe.disabled").is_file(),
            "zadig.exe.disabled must be kept for on-demand 1x driver setup"
        );
        assert!(
            is_mobile_casting_installed(&base),
            "parking zadig.exe must not break is_mobile_casting_installed"
        );

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn usb_driver_integrity_checks_match_mismatch_missing_hash_and_deletes_on_failure() {
        let zadig_bytes = b"fake-zadig-installer-binary-payload";
        let zadig_hash = compute_md5_hex(zadig_bytes);
        let rel = "resources/app/electron/sdk/lib/wired/zadig.exe";
        let signer_thumb = "AABBCCDD00112233445566778899AABBCCDDEEFF";

        // 1. Matching MD5 in marker -> succeeds and returns recorded signer thumbprint
        let good_marker = json!({
            "version": "1.41.2",
            "file_hashes": {
                rel: zadig_hash,
            },
            "usb_driver_signer": signer_thumb,
        })
        .to_string();
        let signer = verify_usb_driver_against_marker(good_marker.as_bytes(), rel, zadig_bytes)
            .expect("matching MD5 must pass");
        assert_eq!(signer.as_deref(), Some(signer_thumb));

        // 2. Mismatched MD5 -> fails with exact required error message
        let mut tampered = zadig_bytes.to_vec();
        tampered[0] ^= 0xFF;
        let mismatch_err = verify_usb_driver_against_marker(good_marker.as_bytes(), rel, &tampered)
            .expect_err("tampered binary must fail MD5 verification");
        assert_eq!(mismatch_err, USB_DRIVER_INTEGRITY_ERR);

        // 3. Marker without `file_hashes` -> fails with exact required error message
        let legacy_marker = json!({
            "version": "1.41.2",
            "files": 13,
        })
        .to_string();
        let no_hash_err =
            verify_usb_driver_against_marker(legacy_marker.as_bytes(), rel, zadig_bytes)
                .expect_err("marker without file_hashes must fail closed");
        assert_eq!(no_hash_err, USB_DRIVER_INTEGRITY_ERR);

        // 4. End-to-end `run_mobile_cast_usb_driver_once` on tampered file MUST NOT execute it,
        // MUST delete the file, and MUST return the exact integrity error
        let base = std::env::temp_dir().join(format!(
            "ttl_usb_driver_failclosed_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&base);
        let rt = base.join(".runtime");
        let wired = rt
            .join("resources")
            .join("app")
            .join("electron")
            .join("sdk")
            .join("lib")
            .join("wired");
        std::fs::create_dir_all(&wired).unwrap();
        let disabled_exe = wired.join("zadig.exe.disabled");
        std::fs::write(&disabled_exe, &tampered).unwrap();
        std::fs::write(rt.join(".mobile_cast_installed"), &good_marker).unwrap();

        let err = run_mobile_cast_usb_driver_once(&base)
            .expect_err("tampered zadig must be rejected and deleted");
        assert_eq!(err, USB_DRIVER_INTEGRITY_ERR);
        assert!(
            !disabled_exe.exists() && !wired.join("zadig.exe").exists(),
            "failed integrity check must delete the unverified driver binary"
        );

        // Also test marker without `file_hashes` deletes the binary
        std::fs::write(&disabled_exe, zadig_bytes).unwrap();
        std::fs::write(rt.join(".mobile_cast_installed"), &legacy_marker).unwrap();
        let err2 = run_mobile_cast_usb_driver_once(&base)
            .expect_err("marker without file_hashes must reject and delete zadig");
        assert_eq!(err2, USB_DRIVER_INTEGRITY_ERR);
        assert!(!disabled_exe.exists() && !wired.join("zadig.exe").exists());

        // Absolute PowerShell path check
        let ps = windows_powershell_exe();
        assert!(ps.is_absolute());
        assert!(
            ps.to_string_lossy()
                .to_ascii_lowercase()
                .ends_with(r"system32\windowspowershell\v1.0\powershell.exe")
        );

        let _ = std::fs::remove_dir_all(&base);
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn mobile_cast_authenticode_accepts_signed_windows_binary_and_fails_closed_on_unsigned() {
        let sys_root = std::env::var_os("SystemRoot")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
        let kernel32_bytes = std::fs::read(sys_root.join("System32").join("kernel32.dll"))
            .expect("read Windows kernel32.dll");

        // 1. Valid Microsoft-signed binary passes Authenticode + publisher allowlist
        let good_payload = vec![(
            "resources/app/electron/sdk/lib/acast.dll".to_string(),
            kernel32_bytes.clone(),
        )];
        let thumb = verify_mobile_cast_binaries_authenticode(&good_payload)
            .expect("valid signed binary should pass Mobile Casting Authenticode check");
        assert!(thumb.is_none());

        // 2. Signed wired zadig.exe records its verified thumbprint
        let zadig_payload = vec![(
            "resources/app/electron/sdk/lib/wired/zadig.exe".to_string(),
            kernel32_bytes,
        )];
        let zadig_thumb = verify_mobile_cast_binaries_authenticode(&zadig_payload)
            .expect("signed wired exe should return verified thumbprint");
        assert_eq!(zadig_thumb.as_deref().map(str::len), Some(40));

        // 3. Unsigned or tampered DLL fails closed before commit
        let bad_payload = vec![(
            "resources/app/electron/sdk/lib/acast.dll".to_string(),
            b"MZ-unsigned-trojan-dll".to_vec(),
        )];
        let err = verify_mobile_cast_binaries_authenticode(&bad_payload)
            .expect_err("unsigned DLL must fail closed");
        assert!(err.contains("Authenticode check failed"), "{err}");

        // 4. Empty payload with no PE binaries fails closed
        let empty_err = verify_mobile_cast_binaries_authenticode(&[(
            "resources/app/readme.txt".to_string(),
            b"hello".to_vec(),
        )])
        .expect_err("payload without binaries must fail closed");
        assert!(empty_err.contains("no .exe/.dll"), "{empty_err}");
    }

    #[test]
    fn engine_updater_failure_paths_reject_corrupt_manifest_spoofed_host_and_truncated_archive() {
        // 1. Host allowlist & pre-download guard refuse spoofed / non-allowlisted hosts
        for bad_url in [
            "https://www.tiktok.com.evil.example/release.exe",
            "https://evil-tiktok.com/release.exe",
            "https://evil.example?bypass=.tiktok.com/release.exe",
            "https://evil.example#bypass=.tiktok.com/release.exe",
            "https://www.tiktok.com@evil.example/release.exe",
            "https://127.0.0.1/release.exe",
            "http://www.tiktok.com/release.exe",
            "https://www.tiktok.com",
            "https://www.tiktok.com/",
            "ftp://www.tiktok.com/release.exe",
        ] {
            assert!(
                !is_allowed_tiktok_release_url(bad_url),
                "expected untrusted URL to be rejected: {bad_url}"
            );
        }
        let spoofed_rel = EngineReleaseInfo {
            version: "1.41.2".into(),
            url: "https://www.tiktok.com.evil.example/tiktok.exe".into(),
            md5: "00000000000000000000000000000000".into(),
            pack_size_mb: 800,
        };
        let cancel = AtomicBool::new(false);
        let host_err =
            install_or_update_engine_from_cdn(Path::new("."), &spoofed_rel, &cancel, |_| {})
                .expect_err("spoofed CDN host must be refused before any network request");
        assert!(
            host_err.contains("Refused non-TikTok release URL"),
            "{host_err}"
        );

        // 2. Malformed / disabled / incomplete settings JSON must fail closed
        assert!(parse_tiktok_settings_release("not json {{{").is_err());
        assert!(parse_tiktok_settings_release(r#"{"data":{"settings":{}}}"#).is_err());
        assert!(
            parse_tiktok_settings_release(
                r#"{"data":{"settings":{"live_studio_downloader_windows":{"enable":false,"url":"https://www.tiktok.com/a.exe","version":"1.41.2"}}}}"#
            )
            .is_err()
        );
        assert!(
            parse_tiktok_settings_release(
                r#"{"data":{"settings":{"live_studio_downloader_windows":{"enable":true,"url":"","version":"1.41.2"}}}}"#
            )
            .is_err()
        );

        // 3. Corrupted / truncated NSIS archive & manifest headers fail closed
        assert!(find_nsis_firstheader(b"too short").is_err());
        assert!(find_nsis_firstheader(&vec![0xAA; 4096]).is_err());
        assert!(inflate_raw_deflate(&[0xFF, 0xFF, 0x00, 0x01]).is_err());
        assert!(parse_nsis_engine_manifest(&[0u8; 16], 1024, 4096, 512).is_err());
        assert!(parse_nsis_engine_manifest(&vec![0u8; 512], 1024, 4096, 512).is_err());
        // Truncated NSIS block header (< 4 bytes remaining) fails closed
        assert!(extract_and_verify_nsis_entry(&[0x01, 0x02], 0, 10, "a.dll").is_err());
        // Corrupt compressed NSIS block payload fails deflate cleanly
        let bad_deflate_hdr = (6u32 | 0x8000_0000).to_le_bytes();
        let mut corrupt_comp = Vec::new();
        corrupt_comp.extend_from_slice(&bad_deflate_hdr);
        corrupt_comp.extend_from_slice(&[0xFF, 0xFE, 0xFD, 0xFC, 0xFB, 0xFA]);
        assert!(
            extract_and_verify_nsis_entry(&corrupt_comp, 0, corrupt_comp.len() as u64, "bad.dll")
                .is_err()
        );
    }
}
