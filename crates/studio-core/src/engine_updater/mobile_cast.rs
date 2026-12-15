use super::*;

/// Returns `true` for the optional TikTok iOS & Android Mobile Casting pack (~6.5 MB compressed):
/// wired USB drivers/libusb/OpenSSL (`sdk/lib/wired/*`) plus ByteLink/AirPlay/CastMate DLLs.
pub fn classify_mobile_casting_file(rel_slash: &str) -> bool {
    let clean = rel_slash.trim_start_matches('/');
    if clean.is_empty() || clean.contains("..") {
        return false;
    }
    let low = clean.to_ascii_lowercase();
    let Some(sub) = low.strip_prefix("resources/app/electron/sdk/lib/") else {
        return false;
    };
    if sub.starts_with("wired/") {
        return true;
    }
    matches!(
        sub,
        "acast.dll"
            | "castmate.dll"
            | "qcast.dll"
            | "mdnsresponderdll.dll"
            | "camera/castmateappvirtualcamera.dll"
            | "mediasdk_v2/plugins/bytelink_visual_source.dll"
    )
}

/// Returns `true` when the optional iOS & Android Mobile Casting pack is installed inside `.runtime`.
pub fn is_mobile_casting_installed(project_root: &Path) -> bool {
    let rt = project_root.join(".runtime");
    let sdk_lib = rt
        .join("resources")
        .join("app")
        .join("electron")
        .join("sdk")
        .join("lib");
    rt.join(".mobile_cast_installed").is_file()
        && sdk_lib.join("wired").join("libusb-1.0.dll").is_file()
        && sdk_lib.join("acast.dll").is_file()
        && sdk_lib
            .join("MediaSDK_V2")
            .join("plugins")
            .join("bytelink_visual_source.dll")
            .is_file()
}

/// Downloads ONLY the optional iOS & Android Mobile Casting pack (~6.5 MB compressed) from
/// TikTok's official CDN directly into `.runtime` using HTTP Range, without touching the rest of
/// the base engine.
pub fn install_mobile_casting_from_cdn(
    project_root: &Path,
    cancel: &AtomicBool,
    mut on_progress: impl FnMut(EngineDownloadProgress),
) -> Result<usize, String> {
    let runtime_dir = project_root.join(".runtime");
    if !runtime_dir.is_dir() {
        return Err("Install core TikTok LIVE engine first before adding Mobile Casting.".into());
    }

    on_progress(EngineDownloadProgress {
        stage: "Checking Mobile Casting pack...".into(),
        downloaded_bytes: 0,
        total_bytes: 0,
        files_done: 0,
        files_total: 0,
    });
    let check = check_latest_tiktok_engine(project_root)?;
    let release = check.latest;
    let pack = install_verified_pack(
        &runtime_dir,
        &release.url,
        &release.version,
        "Mobile Casting",
        classify_mobile_casting_file,
        cancel,
        &mut on_progress,
    )?;
    let verified_files = pack.files;
    let usb_driver_signer = pack.signer;
    let total_batch_bytes = pack.bytes;
    let files_done = verified_files.len();
    let files_total = files_done;

    // Record per-file MD5 hashes and the already-verified USB driver Authenticode signer thumbprint
    // before parking zadig*.exe as `.disabled`, so on-demand driver launches verify offline without
    // re-fetching from the network.
    let mut file_hashes = serde_json::Map::with_capacity(verified_files.len());
    let mut usb_driver_rel_path: Option<String> = None;
    for (rel_path, file_bytes) in &verified_files {
        let norm = normalize_manifest_rel_path(rel_path);
        let hash = compute_md5_hex(file_bytes);
        if norm.starts_with("resources/app/electron/sdk/lib/wired/")
            && norm.contains("zadig")
            && norm.ends_with(".exe")
        {
            usb_driver_rel_path = Some(norm.clone());
        }
        file_hashes.insert(norm, Value::String(hash));
    }

    // Park zadig*.exe as `.disabled` so castmate.dll does not prompt Windows UAC on every launch.
    // Users can run the USB driver installer once on demand via `run_mobile_cast_usb_driver_once`.
    suppress_mobile_cast_auto_uac(project_root);

    let marker = serde_json::to_string_pretty(&json!({
        "version": release.version,
        "files": files_done,
        "protocols": ["ios_wireless", "ios_wired", "android_wireless", "android_wired"],
        "file_hashes": Value::Object(file_hashes),
        "usb_driver_rel_path": usb_driver_rel_path,
        "usb_driver_signer": usb_driver_signer
    }))
    .unwrap_or_default();
    std::fs::write(runtime_dir.join(".mobile_cast_installed"), marker)
        .map_err(|e| format!("Failed writing .mobile_cast_installed: {e}"))?;

    on_progress(EngineDownloadProgress {
        stage: "Mobile Casting (iOS & Android) ready".into(),
        downloaded_bytes: total_batch_bytes,
        total_bytes: total_batch_bytes,
        files_done,
        files_total,
    });
    Ok(files_done)
}

struct VerifiedPack {
    files: Vec<(String, Vec<u8>)>,
    bytes: u64,
    signer: Option<String>,
}

fn install_verified_pack(
    runtime_dir: &Path,
    url: &str,
    version: &str,
    name: &str,
    keep: fn(&str) -> bool,
    cancel: &AtomicBool,
    mut on_progress: impl FnMut(EngineDownloadProgress),
) -> Result<VerifiedPack, String> {
    if !is_allowed_tiktok_release_url(url) {
        return Err(format!("Refused non-TikTok release URL: {url}"));
    }
    validate_runtime_version(Some(version))?;
    let (manifest, md5_manifest) =
        download::load_manifest(url, cancel, |path| keep(path).then_some(false))?;
    let batches = coalesce_range_batches(&manifest, 192 * 1024, 12 * 1024 * 1024);
    let total_batch_bytes: u64 = batches
        .iter()
        .map(|b| (b.abs_end_inclusive - b.abs_start) + 1)
        .sum();
    let files_total = manifest.files.len();
    let mut downloaded_bytes: u64 = 0;
    let mut files_done: usize = 0;
    let mut verified_files: Vec<(String, Vec<u8>)> = Vec::with_capacity(files_total);

    for batch in &batches {
        if cancel.load(Ordering::SeqCst) {
            return Err(format!("{name} download cancelled"));
        }
        let mut accum: u64 = 0;
        let (_, chunk) = winhttp_client::https_get_bytes(
            url,
            Some((batch.abs_start, batch.abs_end_inclusive)),
            Some(cancel),
            |n| {
                downloaded_bytes += n as u64;
                accum += n as u64;
                if accum >= 128 * 1024 {
                    accum = 0;
                    on_progress(EngineDownloadProgress {
                        stage: format!(
                            "Downloading {name} ({:.1} / {:.1} MB)...",
                            downloaded_bytes as f64 / (1024.0 * 1024.0),
                            total_batch_bytes as f64 / (1024.0 * 1024.0)
                        ),
                        downloaded_bytes,
                        total_bytes: total_batch_bytes,
                        files_done,
                        files_total,
                    });
                }
            },
        )?;

        for &fidx in &batch.file_indices {
            let f = &manifest.files[fidx];
            let entry_abs = manifest.db_abs_base + f.db_offset;
            let rel_off = (entry_abs - batch.abs_start) as usize;
            let file_bytes =
                extract_and_verify_nsis_entry(&chunk, rel_off, f.comp_span, &f.rel_path)?;
            // MD5 against the in-archive `md5.json` catches transport/decompression corruption,
            // NOT publisher forgery (an attacker controlling the archive can regenerate `md5.json`).
            // Cryptographic authenticity of all staged `.exe`/`.dll` binaries is enforced via
            // Windows Authenticode right after extraction, BEFORE any binary is executed or committed.
            md5_manifest.verify_file_bytes(&f.rel_path, &file_bytes)?;
            verified_files.push((f.rel_path.clone(), file_bytes));
            files_done += 1;
        }
    }

    // Verify Windows Authenticode signatures fail-closed on EVERY `.exe` and `.dll` in the
    // pack BEFORE committing any file into `.runtime`.
    on_progress(EngineDownloadProgress {
        stage: format!("Verifying {name} digital signatures..."),
        downloaded_bytes: total_batch_bytes,
        total_bytes: total_batch_bytes,
        files_done,
        files_total,
    });
    let usb_driver_signer = verify_mobile_cast_binaries_authenticode(&verified_files)?;

    // All pack files passed NSIS size + MD5 + Authenticode verification; commit
    // atomically via `*.tmp` and verify MD5 of any locked existing DLL before allowing it to stay.
    commit_verified_mobile_cast_files(runtime_dir, &verified_files, &md5_manifest)?;
    Ok(VerifiedPack {
        files: verified_files,
        bytes: total_batch_bytes,
        signer: usb_driver_signer,
    })
}

/// Verifies Windows Authenticode signatures fail-closed on every `.exe` and `.dll` in a
/// downloaded Mobile Casting payload before committing any file into `.runtime`.
///
/// Why MD5 alone is not enough: `md5.json` comes from the same NSIS installer archive, so MD5 only
/// detects accidental corruption. Authenticode proves cryptographic publisher trust via Windows
/// `WinVerifyTrust`. Non-`wired/` binaries (`acast.dll`, `castmate.dll`,
/// `bytelink_visual_source.dll`) must additionally match the TikTok/ByteDance/Microsoft publisher
/// allowlist; third-party USB helpers under `sdk/lib/wired/` (such as `zadig*.exe`) must pass full
/// Windows Authenticode verification, and `zadig*.exe`'s verified leaf thumbprint is returned for
/// offline pinning in `.mobile_cast_installed`.
pub fn verify_mobile_cast_binaries_authenticode(
    verified_files: &[(String, Vec<u8>)],
) -> Result<Option<String>, String> {
    let unique = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let temp_dir =
        std::env::temp_dir().join(format!("ttl_mc_auth_{}_{}", std::process::id(), unique));
    std::fs::create_dir_all(&temp_dir)
        .map_err(|e| format!("Failed creating Mobile Casting Authenticode temp dir: {e}"))?;
    let _guard = StagingDirGuard::new(temp_dir.clone());

    let mut checked = 0usize;
    let mut zadig_thumbprint: Option<String> = None;

    for (rel_path, file_bytes) in verified_files {
        let norm = normalize_manifest_rel_path(rel_path);
        let rel_as_path = Path::new(&norm);
        if !crate::authenticode::is_authenticode_target_binary(rel_as_path) {
            continue;
        }
        let tmp_file = temp_dir.join(norm.replace('/', std::path::MAIN_SEPARATOR_STR));
        if let Some(parent) = tmp_file.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("Failed creating temp dir for '{norm}': {e}"))?;
        }
        std::fs::write(&tmp_file, file_bytes)
            .map_err(|e| format!("Failed staging '{norm}' for Authenticode check: {e}"))?;

        let info = crate::authenticode::verify_file_authenticode(&tmp_file)
            .map_err(|e| format!("Mobile Casting Authenticode check failed for '{norm}': {e}"))?;

        let is_wired_helper = norm.starts_with("resources/app/electron/sdk/lib/wired/");
        if !is_wired_helper && !crate::authenticode::is_trusted_engine_signer(&info.subject) {
            return Err(format!(
                "Mobile Casting Authenticode check rejected untrusted publisher for '{norm}': '{}'",
                info.subject
            ));
        }
        if is_wired_helper && norm.contains("zadig") && norm.ends_with(".exe") {
            zadig_thumbprint = Some(info.thumbprint);
        }
        checked += 1;
    }

    if checked == 0 {
        return Err(
            "Mobile Casting Authenticode check failed: payload contains no .exe/.dll binaries"
                .into(),
        );
    }
    Ok(zadig_thumbprint)
}

/// Commits verified Mobile Casting files atomically into `runtime_dir`:
/// 1. Writes every file to `<dst>.tmp` first (RAII guard cleans up all `.tmp` files on error).
/// 2. Pre-checks every existing target file: if a file is locked by the running bridge/stream,
///    reads the on-disk file and verifies its MD5 against `md5_manifest`.
///    - Matching MD5 -> keep existing locked file untouched.
///    - Mismatched or unreadable -> fail closed BEFORE renaming any file, instructing the user
///      to stop the stream/bridge first.
/// 3. Renames every staged `.tmp` file into place so a mid-loop failure never leaves a mixed
///    set of old and new files.
pub fn commit_verified_mobile_cast_files(
    runtime_dir: &Path,
    verified_files: &[(String, Vec<u8>)],
    md5_manifest: &Md5Manifest,
) -> Result<(), String> {
    struct TempFilesGuard(Vec<PathBuf>);
    impl Drop for TempFilesGuard {
        fn drop(&mut self) {
            for p in &self.0 {
                if p.exists() {
                    let _ = std::fs::remove_file(p);
                }
            }
        }
    }

    let mut staged: Vec<(&str, PathBuf, PathBuf, bool)> = Vec::with_capacity(verified_files.len());
    let mut tmp_guard = TempFilesGuard(Vec::with_capacity(verified_files.len()));

    // Phase 1: pre-check locked existing files & write all new payloads to `*.tmp`
    for (rel_path, file_bytes) in verified_files {
        let dst = runtime_dir.join(rel_path.replace('/', std::path::MAIN_SEPARATOR_STR));
        if let Some(parent) = dst.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("Failed creating {}: {e}", parent.display()))?;
        }

        let mut skip_locked_valid = false;
        if dst.is_file() {
            // Probe whether the existing file is locked by the running bridge/stream
            if std::fs::OpenOptions::new().write(true).open(&dst).is_err() {
                let existing = std::fs::read(&dst).map_err(|e| {
                    format!(
                        "File '{rel_path}' is locked by the running bridge/stream and could not be read ({e}). Stop the stream and close TikTok LIVE Studio Lite before updating Mobile Casting."
                    )
                })?;
                md5_manifest.verify_file_bytes(rel_path, &existing).map_err(|_| {
                    format!(
                        "File '{rel_path}' is locked by the running bridge/stream and its MD5 does not match the new package. Stop the stream and close TikTok LIVE Studio Lite before updating Mobile Casting."
                    )
                })?;
                skip_locked_valid = true;
            }
        }

        let mut tmp_os = dst.as_os_str().to_os_string();
        tmp_os.push(".tmp");
        let tmp_path = PathBuf::from(tmp_os);
        if !skip_locked_valid {
            std::fs::write(&tmp_path, file_bytes)
                .map_err(|e| format!("Failed writing {}: {e}", tmp_path.display()))?;
            tmp_guard.0.push(tmp_path.clone());
        }
        staged.push((rel_path.as_str(), dst, tmp_path, skip_locked_valid));
    }

    // Phase 2: atomically rename all staged `*.tmp` files into place.
    // On Windows, `std::fs::rename` uses `MoveFileExW` with `MOVEFILE_REPLACE_EXISTING`,
    // so replacing an existing destination is atomic and leaves the old `dst` intact if rename fails.
    for (rel_path, dst, tmp_path, skip_locked_valid) in staged {
        if skip_locked_valid {
            continue;
        }
        if let Err(err) = std::fs::rename(&tmp_path, &dst) {
            if dst.is_file() {
                let existing = std::fs::read(&dst).map_err(|e| {
                    format!(
                        "File '{rel_path}' became locked during update and could not be read ({e}). Stop the stream and close TikTok LIVE Studio Lite before retrying."
                    )
                })?;
                md5_manifest.verify_file_bytes(rel_path, &existing).map_err(|_| {
                    format!(
                        "File '{rel_path}' is locked by the running bridge/stream and its MD5 does not match the new package. Stop the stream and close TikTok LIVE Studio Lite before retrying."
                    )
                })?;
                let _ = std::fs::remove_file(&tmp_path);
            } else {
                return Err(format!(
                    "Failed committing {} -> {}: {err}",
                    tmp_path.display(),
                    dst.display()
                ));
            }
        }
    }

    Ok(())
}

/// Parks `sdk/lib/wired/*zadig*.exe` as `<name>.disabled` so `castmate.dll`'s `start_zadig...`
/// hook does not trigger a Windows UAC administrator prompt on every app launch.
/// Once the WinUSB driver is installed on Windows, `libusb-1.0.dll` and `CastMate` work without
/// relaunching `zadig.exe`.
pub fn suppress_mobile_cast_auto_uac(project_root: &Path) {
    let wired_dir = project_root
        .join(".runtime")
        .join("resources")
        .join("app")
        .join("electron")
        .join("sdk")
        .join("lib")
        .join("wired");
    let Ok(entries) = std::fs::read_dir(&wired_dir) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if !p.is_file() {
            continue;
        }
        let name_low = entry.file_name().to_string_lossy().to_ascii_lowercase();
        if name_low.contains("zadig") && name_low.ends_with(".exe") {
            let mut disabled_os = p.as_os_str().to_os_string();
            disabled_os.push(".disabled");
            let disabled = PathBuf::from(disabled_os);
            if disabled.exists() {
                let _ = std::fs::remove_file(&disabled);
            }
            let _ = std::fs::rename(&p, &disabled);
        }
    }
}

pub(super) const USB_DRIVER_INTEGRITY_ERR: &str =
    "USB driver installer failed integrity check, reinstall Mobile Casting";

pub(super) fn compute_md5_hex(bytes: &[u8]) -> String {
    let digest = Md5::digest(bytes);
    let mut out = String::with_capacity(32);
    for b in digest {
        use std::fmt::Write;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

/// Resolves Windows PowerShell via its absolute system path
/// (`%SystemRoot%\System32\WindowsPowerShell\v1.0\powershell.exe`) instead of relying on `PATH`.
pub fn windows_powershell_exe() -> PathBuf {
    let sys_root = std::env::var_os("SystemRoot")
        .or_else(|| std::env::var_os("WINDIR"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
    sys_root
        .join("System32")
        .join("WindowsPowerShell")
        .join("v1.0")
        .join("powershell.exe")
}

/// Verifies the Windows Authenticode signature of `exe_path` natively via `WinVerifyTrust` and
/// returns its uppercase SHA-1 signer certificate thumbprint only when cryptographically valid.
#[cfg(target_os = "windows")]
fn query_authenticode_signer_thumbprint(exe_path: &Path) -> Result<String, String> {
    let info = crate::authenticode::verify_file_authenticode(exe_path)
        .map_err(|_| USB_DRIVER_INTEGRITY_ERR.to_string())?;
    let thumb = info.thumbprint.trim().to_ascii_uppercase();
    if thumb.len() < 32 || !thumb.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(USB_DRIVER_INTEGRITY_ERR.into());
    }
    Ok(thumb)
}

#[cfg(not(target_os = "windows"))]
fn query_authenticode_signer_thumbprint(_exe_path: &Path) -> Result<String, String> {
    Err(USB_DRIVER_INTEGRITY_ERR.into())
}

/// Verifies `exe_bytes` offline against the per-file MD5 hash recorded in `.mobile_cast_installed`.
/// Returns the recorded Authenticode signer thumbprint (if present) on MD5 match, or
/// `USB_DRIVER_INTEGRITY_ERR` if the marker is missing hashes, missing the entry, or mismatched.
pub fn verify_usb_driver_against_marker(
    marker_json: &[u8],
    rel_path: &str,
    exe_bytes: &[u8],
) -> Result<Option<String>, String> {
    let val: Value =
        serde_json::from_slice(marker_json).map_err(|_| USB_DRIVER_INTEGRITY_ERR.to_string())?;
    let hashes = val
        .get("file_hashes")
        .and_then(Value::as_object)
        .ok_or_else(|| USB_DRIVER_INTEGRITY_ERR.to_string())?;
    let norm = normalize_manifest_rel_path(rel_path);
    let expected = hashes
        .get(&norm)
        .and_then(Value::as_str)
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|h| h.len() == 32 && h.bytes().all(|b| b.is_ascii_hexdigit()))
        .ok_or_else(|| USB_DRIVER_INTEGRITY_ERR.to_string())?;
    let actual = compute_md5_hex(exe_bytes);
    if actual != expected {
        return Err(USB_DRIVER_INTEGRITY_ERR.into());
    }
    let signer = val
        .get("usb_driver_signer")
        .and_then(Value::as_str)
        .map(|s| s.trim().to_ascii_uppercase())
        .filter(|s| !s.is_empty());
    Ok(signer)
}

/// Runs the Mobile Casting USB driver installer (`zadig*.exe`) once on demand with a single
/// Windows UAC prompt after verifying both its recorded MD5 hash (from `.mobile_cast_installed`)
/// and its Windows Authenticode signature (`Status == Valid` + recorded signer thumbprint).
/// If either check fails, the binary is deleted and never executed.
pub fn run_mobile_cast_usb_driver_once(project_root: &Path) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        let runtime_dir = project_root.join(".runtime");
        let wired_dir = runtime_dir
            .join("resources")
            .join("app")
            .join("electron")
            .join("sdk")
            .join("lib")
            .join("wired");
        let entries = std::fs::read_dir(&wired_dir)
            .map_err(|_| "Mobile Casting pack is not installed yet.".to_string())?;
        let mut target_disabled: Option<PathBuf> = None;
        let mut target_active: Option<PathBuf> = None;
        for entry in entries.flatten() {
            let p = entry.path();
            if !p.is_file() {
                continue;
            }
            let name_low = entry.file_name().to_string_lossy().to_ascii_lowercase();
            if name_low.contains("zadig") && name_low.ends_with(".exe.disabled") {
                target_disabled = Some(p);
                break;
            }
            if name_low.contains("zadig") && name_low.ends_with(".exe") {
                target_active = Some(p);
            }
        }

        let (current_path, exe_path, park_path, was_disabled) = if let Some(dis) = target_disabled {
            let s = dis.to_string_lossy();
            let active = PathBuf::from(s.trim_end_matches(".disabled"));
            (dis.clone(), active, dis, true)
        } else if let Some(act) = target_active {
            let mut dis_os = act.as_os_str().to_os_string();
            dis_os.push(".disabled");
            (act.clone(), act, PathBuf::from(dis_os), false)
        } else {
            return Err("USB driver installer not found in Mobile Casting pack.".into());
        };

        let exe_name = exe_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("zadig.exe");
        let rel_path = format!("resources/app/electron/sdk/lib/wired/{exe_name}");

        let fail_and_delete = |paths: &[&Path]| -> String {
            for p in paths {
                if p.exists() {
                    let _ = std::fs::remove_file(p);
                }
            }
            USB_DRIVER_INTEGRITY_ERR.to_string()
        };

        // 1. Offline MD5 verification against `.mobile_cast_installed` before renaming or elevating
        let marker_bytes = match std::fs::read(runtime_dir.join(".mobile_cast_installed")) {
            Ok(b) => b,
            Err(_) => return Err(fail_and_delete(&[&current_path, &exe_path, &park_path])),
        };
        let exe_bytes = match std::fs::read(&current_path) {
            Ok(b) => b,
            Err(_) => return Err(fail_and_delete(&[&current_path, &exe_path, &park_path])),
        };
        let expected_signer =
            match verify_usb_driver_against_marker(&marker_bytes, &rel_path, &exe_bytes) {
                Ok(s) => s,
                Err(_) => return Err(fail_and_delete(&[&current_path, &exe_path, &park_path])),
            };

        // Temporarily restore `.exe` extension so Windows Authenticode SIP & Start-Process work,
        // with RAII guard re-parking it to `.disabled` when done.
        if was_disabled {
            std::fs::rename(&park_path, &exe_path)
                .map_err(|e| format!("Could not prepare USB driver installer: {e}"))?;
        }

        struct ReParkGuard {
            active: PathBuf,
            disabled: PathBuf,
        }
        impl Drop for ReParkGuard {
            fn drop(&mut self) {
                if self.active.is_file() {
                    let _ = std::fs::rename(&self.active, &self.disabled);
                }
            }
        }
        let _guard = ReParkGuard {
            active: exe_path.clone(),
            disabled: park_path.clone(),
        };

        // 2. Authenticode signature verification (Valid status + matches signer recorded at install)
        let Some(recorded_thumb) = expected_signer else {
            return Err(fail_and_delete(&[&exe_path, &park_path]));
        };
        let actual_thumb = match query_authenticode_signer_thumbprint(&exe_path) {
            Ok(t) => t,
            Err(_) => return Err(fail_and_delete(&[&exe_path, &park_path])),
        };
        if actual_thumb != recorded_thumb {
            return Err(fail_and_delete(&[&exe_path, &park_path]));
        }

        // 3. Invoke PowerShell via absolute system path (never bare `powershell`)
        let esc = exe_path.to_string_lossy().replace('\'', "''");
        let ps = format!("Start-Process -FilePath '{esc}' -Verb RunAs -Wait");
        let mut cmd = Command::new(windows_powershell_exe());
        crate::hide_console_window(&mut cmd);
        let status = cmd
            .args(["-NoProfile", "-NonInteractive", "-Command", &ps])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map_err(|e| format!("Failed launching USB driver installer: {e}"))?;
        if !status.success() {
            return Err("USB driver installation was cancelled or did not complete.".into());
        }
        Ok(())
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = project_root;
        Err("USB driver installation is only supported on Windows.".into())
    }
}

/// Removes the optional Mobile Casting wired USB pack and marker from `.runtime`.
pub fn uninstall_mobile_casting(project_root: &Path) -> Result<(), String> {
    let rt = project_root.join(".runtime");
    let wired_dir = rt
        .join("resources")
        .join("app")
        .join("electron")
        .join("sdk")
        .join("lib")
        .join("wired");
    if wired_dir.exists() {
        std::fs::remove_dir_all(&wired_dir)
            .map_err(|e| format!("Failed removing wired cast drivers: {e}"))?;
    }
    let marker = rt.join(".mobile_cast_installed");
    if marker.exists() {
        let _ = std::fs::remove_file(marker);
    }
    Ok(())
}
