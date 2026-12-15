#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod brand;
mod bundle;

use brand::{make_header_logo_image, make_window_icon};
use bundle::{extract_bundle, validate_install_dir};
use eframe::egui::{
    self, Color32, CornerRadius, FontId, Frame, Margin, Pos2, Rect, RichText, Sense, Stroke,
    StrokeKind, TextureHandle, TextureOptions, Vec2,
};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::thread;
use studio_core::bridge_client::{
    cleanup_stale_staged_runtime_processes, is_standalone_runtime_ready,
    is_supported_runtime_version, read_staged_package_json_version, staged_runtime_version,
    sync_bridge_js_into_runtime,
};
use studio_core::engine_updater::{check_latest_tiktok_engine, install_or_update_engine_from_cdn};
use studio_core::hide_console_window;

const APP_NAME: &str = "TikTok LIVE Studio Lite";
const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
const UNINSTALL_REG_KEY: &str =
    r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\TikTokLiveStudioLite";

static EMBEDDED_PAYLOAD: &[u8] = include_bytes!(env!("TTL_EMBEDDED_PAYLOAD"));

// TikTok Creator Studio Palette
const BG_WINDOW: Color32 = Color32::from_rgb(11, 13, 18); // #0B0D12
const BG_CARD: Color32 = Color32::from_rgb(18, 21, 30); // #12151E
const BG_INPUT: Color32 = Color32::from_rgb(12, 15, 22); // #0C0F16
const BG_BTN_SECONDARY: Color32 = Color32::from_rgb(27, 32, 46); // #1B202E
const BG_BTN_SECONDARY_HOVER: Color32 = Color32::from_rgb(36, 43, 61);
const BORDER_SUBTLE: Color32 = Color32::from_rgb(36, 42, 58); // #242A3A
const BORDER_STRONG: Color32 = Color32::from_rgb(52, 62, 84);
const TEXT_PRIMARY: Color32 = Color32::from_rgb(242, 245, 250);
const TEXT_MUTED: Color32 = Color32::from_rgb(148, 158, 180);
const TIKTOK_ROSE: Color32 = Color32::from_rgb(254, 44, 85); // #FE2C55
const TIKTOK_ROSE_HOVER: Color32 = Color32::from_rgb(255, 68, 105);
const TIKTOK_ROSE_BG: Color32 = Color32::from_rgb(44, 18, 28);
const TIKTOK_CYAN: Color32 = Color32::from_rgb(37, 244, 238); // #25F4EE
const ACCENT_GREEN: Color32 = Color32::from_rgb(34, 197, 132);
const ACCENT_RED: Color32 = Color32::from_rgb(244, 72, 92);

enum WorkerEvent {
    Progress { frac: f32, text: String },
    FolderPicked(String),
    InstallDone(Result<PathBuf, String>),
    UninstallDone(Result<(), String>),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum WizardStage {
    Configure,
    Working,
    Finished,
}

struct SetupApp {
    uninstall_mode: bool,
    install_dir: String,
    create_start_menu: bool,
    create_desktop: bool,
    download_engine: bool,
    launch_after: bool,
    remove_userdata: bool,
    stage: WizardStage,
    progress_frac: f32,
    status_text: String,
    error_text: Option<String>,
    installed_exe: Option<PathBuf>,
    cancel_flag: Arc<AtomicBool>,
    logo_tex: Option<TextureHandle>,
    rx: mpsc::Receiver<WorkerEvent>,
    tx: mpsc::Sender<WorkerEvent>,
}

fn default_install_dir() -> String {
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        return PathBuf::from(local)
            .join("Programs")
            .join(APP_NAME)
            .to_string_lossy()
            .into_owned();
    }
    r"C:\TikTok LIVE Studio Lite".into()
}

fn detect_uninstall_dir() -> String {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_string_lossy().into_owned()))
        .unwrap_or_else(default_install_dir)
}

fn ps_escape(s: &str) -> String {
    s.replace('\'', "''")
}

fn create_windows_shortcuts(install_dir: &Path, start_menu: bool, desktop: bool) {
    #[cfg(target_os = "windows")]
    {
        if !start_menu && !desktop {
            return;
        }
        let target_exe = install_dir.join("tiktok-studio-lite.exe");
        let icon_ico = install_dir
            .join(".runtime")
            .join("resources")
            .join("app")
            .join("assets")
            .join("icon.ico");
        let icon_loc = if icon_ico.is_file() {
            format!("{},0", icon_ico.display())
        } else {
            format!("{},0", target_exe.display())
        };

        let mut destinations = Vec::new();
        if start_menu && let Some(appdata) = std::env::var_os("APPDATA") {
            destinations.push(
                PathBuf::from(appdata)
                    .join("Microsoft")
                    .join("Windows")
                    .join("Start Menu")
                    .join("Programs")
                    .join(format!("{APP_NAME}.lnk")),
            );
        }
        if desktop && let Some(profile) = std::env::var_os("USERPROFILE") {
            destinations.push(
                PathBuf::from(profile)
                    .join("Desktop")
                    .join(format!("{APP_NAME}.lnk")),
            );
        }
        if destinations.is_empty() {
            return;
        }

        let mut ps = format!(
            "$Wsh = New-Object -ComObject WScript.Shell; \
             $make = {{ param($p) \
               $d = Split-Path -Parent $p; \
               if ($d -and -not (Test-Path $d)) {{ New-Item -ItemType Directory -Force -Path $d | Out-Null }}; \
               $L = $Wsh.CreateShortcut($p); \
               $L.TargetPath = '{}'; \
               $L.WorkingDirectory = '{}'; \
               $L.Description = '{APP_NAME}'; \
               $L.IconLocation = '{}'; \
               $L.Save() \
             }}",
            ps_escape(&target_exe.to_string_lossy()),
            ps_escape(&install_dir.to_string_lossy()),
            ps_escape(&icon_loc),
        );
        for dst in &destinations {
            ps.push_str(&format!(
                "; & $make '{}'",
                ps_escape(&dst.to_string_lossy())
            ));
        }

        let mut cmd = Command::new("powershell");
        hide_console_window(&mut cmd);
        let _ = cmd
            .args(["-NoProfile", "-NonInteractive", "-Command", &ps])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    #[cfg(not(target_os = "windows"))]
    let _ = (install_dir, start_menu, desktop);
}

fn register_windows_uninstaller(install_dir: &Path) {
    #[cfg(target_os = "windows")]
    {
        let uninstall_exe = install_dir.join("Uninstall.exe");
        if let Ok(self_exe) = std::env::current_exe()
            && self_exe != uninstall_exe
        {
            let _ = std::fs::copy(&self_exe, &uninstall_exe);
        }
        let icon_ico = install_dir
            .join(".runtime")
            .join("resources")
            .join("app")
            .join("assets")
            .join("icon.ico");
        let display_icon = if icon_ico.is_file() {
            icon_ico.to_string_lossy().into_owned()
        } else {
            install_dir
                .join("tiktok-studio-lite.exe")
                .to_string_lossy()
                .into_owned()
        };
        let uninstall_cmd = format!("\"{}\" --uninstall", uninstall_exe.display());
        let reg_entries = [
            ("DisplayName", "REG_SZ", APP_NAME.to_string()),
            ("DisplayVersion", "REG_SZ", APP_VERSION.to_string()),
            ("Publisher", "REG_SZ", "TikTok LIVE Studio Lite".to_string()),
            (
                "InstallLocation",
                "REG_SZ",
                install_dir.to_string_lossy().into_owned(),
            ),
            ("DisplayIcon", "REG_SZ", display_icon),
            ("UninstallString", "REG_SZ", uninstall_cmd),
            ("NoModify", "REG_DWORD", "1".to_string()),
            ("NoRepair", "REG_DWORD", "1".to_string()),
        ];
        for (name, ty, val) in reg_entries {
            let mut cmd = Command::new("reg");
            hide_console_window(&mut cmd);
            let _ = cmd
                .args([
                    "add",
                    UNINSTALL_REG_KEY,
                    "/v",
                    name,
                    "/t",
                    ty,
                    "/d",
                    &val,
                    "/f",
                ])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
    }
    #[cfg(not(target_os = "windows"))]
    let _ = install_dir;
}

fn remove_windows_shortcuts_and_reg() {
    #[cfg(target_os = "windows")]
    {
        if let Some(appdata) = std::env::var_os("APPDATA") {
            let _ = std::fs::remove_file(
                PathBuf::from(appdata)
                    .join("Microsoft")
                    .join("Windows")
                    .join("Start Menu")
                    .join("Programs")
                    .join(format!("{APP_NAME}.lnk")),
            );
        }
        if let Some(profile) = std::env::var_os("USERPROFILE") {
            let _ = std::fs::remove_file(
                PathBuf::from(profile)
                    .join("Desktop")
                    .join(format!("{APP_NAME}.lnk")),
            );
        }
        let mut cmd = Command::new("reg");
        hide_console_window(&mut cmd);
        let _ = cmd
            .args(["delete", UNINSTALL_REG_KEY, "/f"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
}

fn pick_folder_windows(initial: &str) -> Option<String> {
    #[cfg(target_os = "windows")]
    {
        let ps = format!(
            "Add-Type -AssemblyName System.Windows.Forms; \
             $d = New-Object System.Windows.Forms.FolderBrowserDialog; \
             $d.Description = 'Select installation folder for {APP_NAME}'; \
             $d.SelectedPath = '{}'; \
             if ($d.ShowDialog() -eq 'OK') {{ Write-Output $d.SelectedPath }}",
            ps_escape(initial)
        );
        let mut cmd = Command::new("powershell");
        hide_console_window(&mut cmd);
        let out = cmd
            .args(["-Sta", "-NoProfile", "-NonInteractive", "-Command", &ps])
            .stdin(Stdio::null())
            .output()
            .ok()?;
        let picked = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if picked.is_empty() {
            None
        } else {
            Some(picked)
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = initial;
        None
    }
}

fn schedule_self_cleanup_dir(dir: &Path, remove_all: bool) {
    #[cfg(target_os = "windows")]
    {
        let script = if remove_all {
            format!(
                "ping 127.0.0.1 -n 2 >nul & rmdir /s /q \"{}\"",
                dir.display()
            )
        } else {
            format!(
                "ping 127.0.0.1 -n 2 >nul & del /f /q \"{}\"",
                dir.join("Uninstall.exe").display()
            )
        };
        let mut cmd = Command::new("cmd");
        hide_console_window(&mut cmd);
        let _ = cmd
            .args(["/C", &script])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
    }
    #[cfg(not(target_os = "windows"))]
    let _ = (dir, remove_all);
}

fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    Color32::from_rgb(
        (a.r() as f32 + (b.r() as f32 - a.r() as f32) * t).round() as u8,
        (a.g() as f32 + (b.g() as f32 - a.g() as f32) * t).round() as u8,
        (a.b() as f32 + (b.b() as f32 - a.b() as f32) * t).round() as u8,
    )
}

fn paint_gradient_bar(ui: &mut egui::Ui, rect: Rect, rounding: f32) {
    let painter = ui.painter();
    let steps = 28usize;
    let w = rect.width() / steps as f32;
    for i in 0..steps {
        let t = (i as f32 + 0.5) / steps as f32;
        let seg = Rect::from_min_max(
            Pos2::new(rect.left() + i as f32 * w, rect.top()),
            Pos2::new(
                (rect.left() + (i + 1) as f32 * w + 0.6).min(rect.right()),
                rect.bottom(),
            ),
        );
        let c = lerp_color(TIKTOK_CYAN, TIKTOK_ROSE, t);
        let cr = if i == 0 {
            CornerRadius {
                nw: rounding as u8,
                sw: rounding as u8,
                ne: 0,
                se: 0,
            }
        } else if i + 1 == steps {
            CornerRadius {
                nw: 0,
                sw: 0,
                ne: rounding as u8,
                se: rounding as u8,
            }
        } else {
            CornerRadius::ZERO
        };
        painter.rect_filled(seg, cr, c);
    }
}

fn paint_tiktok_progress(ui: &mut egui::Ui, frac: f32, status: &str) {
    let avail_w = ui.available_width();
    let (track_rect, _) = ui.allocate_exact_size(Vec2::new(avail_w, 12.0), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(track_rect, CornerRadius::same(6), BG_INPUT);
    painter.rect_stroke(
        track_rect,
        CornerRadius::same(6),
        Stroke::new(1.0_f32, BORDER_SUBTLE),
        StrokeKind::Inside,
    );
    let clamped = frac.clamp(0.0, 1.0);
    if clamped > 0.01 {
        let fill_w = (track_rect.width() * clamped)
            .max(12.0)
            .min(track_rect.width());
        let fill_rect = Rect::from_min_size(track_rect.min, Vec2::new(fill_w, track_rect.height()));
        paint_gradient_bar(ui, fill_rect, 6.0);
    }
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new(status).color(TEXT_MUTED).size(11.5));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                RichText::new(format!("{:.0}%", clamped * 100.0))
                    .color(TIKTOK_CYAN)
                    .size(11.5)
                    .strong(),
            );
        });
    });
}

fn styled_checkbox(ui: &mut egui::Ui, enabled: bool, checked: &mut bool, label: &str) {
    ui.add_enabled_ui(enabled, |ui| {
        ui.horizontal(|ui| {
            let box_size = Vec2::splat(18.0);
            let (rect, resp) = ui.allocate_exact_size(box_size, Sense::click());
            if resp.clicked() {
                *checked = !*checked;
            }
            let painter = ui.painter();
            let (fill, stroke_col) = if *checked {
                (
                    if resp.hovered() {
                        TIKTOK_ROSE_HOVER
                    } else {
                        TIKTOK_ROSE
                    },
                    TIKTOK_ROSE,
                )
            } else {
                (
                    BG_INPUT,
                    if resp.hovered() {
                        TIKTOK_CYAN
                    } else {
                        BORDER_STRONG
                    },
                )
            };
            painter.rect_filled(rect, CornerRadius::same(4), fill);
            painter.rect_stroke(
                rect,
                CornerRadius::same(4),
                Stroke::new(1.2_f32, stroke_col),
                StrokeKind::Inside,
            );
            if *checked {
                let p1 = Pos2::new(rect.left() + 4.2, rect.center().y + 0.3);
                let p2 = Pos2::new(rect.center().x - 1.0, rect.bottom() - 4.4);
                let p3 = Pos2::new(rect.right() - 3.8, rect.top() + 4.4);
                let st = Stroke::new(2.0_f32, Color32::WHITE);
                painter.line_segment([p1, p2], st);
                painter.line_segment([p2, p3], st);
            }
            ui.add_space(4.0);
            let text_resp = ui.add(
                egui::Label::new(
                    RichText::new(label)
                        .color(if enabled { TEXT_PRIMARY } else { TEXT_MUTED })
                        .size(12.5),
                )
                .sense(Sense::click()),
            );
            if text_resp.clicked() {
                *checked = !*checked;
            }
        });
    });
}

impl SetupApp {
    fn new(uninstall_mode: bool) -> Self {
        let (tx, rx) = mpsc::channel();
        let install_dir = if uninstall_mode {
            detect_uninstall_dir()
        } else {
            default_install_dir()
        };
        Self {
            uninstall_mode,
            install_dir,
            create_start_menu: true,
            create_desktop: true,
            download_engine: true,
            launch_after: true,
            remove_userdata: false,
            stage: WizardStage::Configure,
            progress_frac: 0.0,
            status_text: String::new(),
            error_text: None,
            installed_exe: None,
            cancel_flag: Arc::new(AtomicBool::new(false)),
            logo_tex: None,
            rx,
            tx,
        }
    }

    fn start_install(&mut self, ctx: &egui::Context) {
        let target_dir = match validate_install_dir(&self.install_dir) {
            Ok(p) => p,
            Err(e) => {
                self.error_text = Some(e);
                return;
            }
        };
        self.error_text = None;
        self.stage = WizardStage::Working;
        self.progress_frac = 0.02;
        self.status_text = "Preparing installation folder...".into();
        self.cancel_flag.store(false, Ordering::SeqCst);

        let tx = self.tx.clone();
        let egui_ctx = ctx.clone();
        let cancel = Arc::clone(&self.cancel_flag);
        let create_start_menu = self.create_start_menu;
        let create_desktop = self.create_desktop;
        let download_engine = self.download_engine;

        thread::spawn(move || {
            let emit = |frac: f32, text: String| {
                let _ = tx.send(WorkerEvent::Progress { frac, text });
                egui_ctx.request_repaint();
            };

            let run = || -> Result<PathBuf, String> {
                emit(0.05, "Stopping running instances...".into());
                cleanup_stale_staged_runtime_processes(&target_dir);

                let extract_weight = if download_engine { 0.15 } else { 0.85 };
                emit(0.08, "Extracting TikTok LIVE Studio Lite...".into());
                extract_bundle(EMBEDDED_PAYLOAD, &target_dir, |done, total| {
                    let p = if total > 0 {
                        done as f32 / total as f32
                    } else {
                        1.0
                    };
                    emit(
                        0.08 + p * extract_weight,
                        format!("Extracting files ({done}/{total})..."),
                    );
                })?;

                if cancel.load(Ordering::SeqCst) {
                    return Err("Installation cancelled.".into());
                }

                if download_engine && reusable_engine(&target_dir) {
                    emit(0.94, "Using installed TikTok LIVE engine...".into());
                    sync_bridge_js_into_runtime(&target_dir);
                } else if download_engine {
                    emit(0.24, "Checking TikTok CDN for latest core engine...".into());
                    let check = check_latest_tiktok_engine(&target_dir)?;
                    install_or_update_engine_from_cdn(
                        &target_dir,
                        &check.latest,
                        &cancel,
                        |prog| {
                            let dl_frac = if prog.total_bytes > 0 {
                                (prog.downloaded_bytes as f32 / prog.total_bytes as f32)
                                    .clamp(0.0, 1.0)
                            } else {
                                0.0
                            };
                            emit(0.25 + dl_frac * 0.68, prog.stage);
                        },
                    )?;
                }

                emit(0.95, "Creating shortcuts & Windows registration...".into());
                register_windows_uninstaller(&target_dir);
                create_windows_shortcuts(&target_dir, create_start_menu, create_desktop);
                emit(1.0, "Installation complete.".into());
                Ok(target_dir.join("tiktok-studio-lite.exe"))
            };

            let _ = tx.send(WorkerEvent::InstallDone(run()));
            egui_ctx.request_repaint();
        });
    }

    fn start_uninstall(&mut self, ctx: &egui::Context) {
        let target_dir = PathBuf::from(&self.install_dir);
        self.error_text = None;
        self.stage = WizardStage::Working;
        self.progress_frac = 0.15;
        self.status_text = "Removing TikTok LIVE Studio Lite...".into();

        let tx = self.tx.clone();
        let egui_ctx = ctx.clone();
        let remove_userdata = self.remove_userdata;

        thread::spawn(move || {
            let run = || -> Result<(), String> {
                cleanup_stale_staged_runtime_processes(&target_dir);
                remove_windows_shortcuts_and_reg();
                for entry in [
                    "tiktok-studio-lite.exe",
                    "README.md",
                    "LICENSE",
                    "NOTICE",
                    "TikTok LIVE Studio Lite.lnk",
                ] {
                    let _ = std::fs::remove_file(target_dir.join(entry));
                }
                for dir in [
                    ".runtime",
                    ".runtime_staging",
                    ".runtime_old",
                    "bridge",
                    "scripts",
                ] {
                    let _ = std::fs::remove_dir_all(target_dir.join(dir));
                }
                if remove_userdata {
                    let _ = std::fs::remove_dir_all(target_dir.join(".userdata"));
                    let _ = std::fs::remove_file(target_dir.join("obs_profile.json"));
                }
                schedule_self_cleanup_dir(&target_dir, remove_userdata);
                Ok(())
            };
            let _ = tx.send(WorkerEvent::UninstallDone(run()));
            egui_ctx.request_repaint();
        });
    }
}

impl eframe::App for SetupApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.logo_tex.is_none() {
            let img = make_header_logo_image(96);
            self.logo_tex = Some(ctx.load_texture("tiktok_logo", img, TextureOptions::LINEAR));
        }

        while let Ok(ev) = self.rx.try_recv() {
            match ev {
                WorkerEvent::Progress { frac, text } => {
                    self.progress_frac = frac.clamp(0.0, 1.0);
                    self.status_text = text;
                }
                WorkerEvent::FolderPicked(dir) => {
                    let p = PathBuf::from(&dir);
                    let ends_with_name = p
                        .file_name()
                        .and_then(|n| n.to_str())
                        .is_some_and(|n| n.eq_ignore_ascii_case(APP_NAME));
                    self.install_dir = if ends_with_name {
                        dir
                    } else {
                        p.join(APP_NAME).to_string_lossy().into_owned()
                    };
                }
                WorkerEvent::InstallDone(Ok(exe)) => {
                    self.installed_exe = Some(exe.clone());
                    self.progress_frac = 1.0;
                    self.status_text = format!("Installed to {}", self.install_dir);
                    self.stage = WizardStage::Finished;
                    if self.launch_after && exe.is_file() {
                        let mut cmd = Command::new(&exe);
                        if let Some(parent) = exe.parent() {
                            cmd.current_dir(parent);
                        }
                        let _ = cmd.spawn();
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                }
                WorkerEvent::InstallDone(Err(e)) => {
                    self.error_text = Some(e);
                    self.stage = WizardStage::Configure;
                }
                WorkerEvent::UninstallDone(Ok(())) => {
                    self.progress_frac = 1.0;
                    self.status_text = "TikTok LIVE Studio Lite has been removed.".into();
                    self.stage = WizardStage::Finished;
                }
                WorkerEvent::UninstallDone(Err(e)) => {
                    self.error_text = Some(e);
                    self.stage = WizardStage::Configure;
                }
            }
        }

        egui::CentralPanel::default()
            .frame(Frame::new().fill(BG_WINDOW).inner_margin(Margin::ZERO))
            .show(ctx, |ui| {
                // Top 3px TikTok Cyan -> Rose signature accent bar
                let full_w = ui.available_width();
                let (top_bar, _) = ui.allocate_exact_size(Vec2::new(full_w, 3.0), Sense::hover());
                paint_gradient_bar(ui, top_bar, 0.0);

                Frame::new()
                    .inner_margin(Margin {
                        left: 24,
                        right: 24,
                        top: 20,
                        bottom: 18,
                    })
                    .show(ui, |ui| {
                        // Brand header with 44x44 TikTok Logo + title + version pill
                        ui.horizontal(|ui| {
                            if let Some(tex) = &self.logo_tex {
                                ui.add(egui::Image::new(tex).fit_to_exact_size(Vec2::splat(40.0)));
                                ui.add_space(10.0);
                            }
                            ui.label(
                                RichText::new(if self.uninstall_mode {
                                    "Uninstall TikTok LIVE Studio Lite"
                                } else {
                                    "TikTok LIVE Studio Lite"
                                })
                                .font(FontId::proportional(20.0))
                                .color(TEXT_PRIMARY)
                                .strong(),
                            );
                            ui.add_space(6.0);
                            Frame::new()
                                .fill(TIKTOK_ROSE_BG)
                                .stroke(Stroke::new(1.0_f32, TIKTOK_ROSE))
                                .corner_radius(CornerRadius::same(10))
                                .inner_margin(Margin::symmetric(8, 2))
                                .show(ui, |ui| {
                                    ui.label(
                                        RichText::new(format!("v{APP_VERSION}"))
                                            .color(TIKTOK_ROSE)
                                            .size(10.5)
                                            .strong(),
                                    );
                                });
                        });

                        ui.add_space(16.0);

                        Frame::new()
                            .fill(BG_CARD)
                            .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                            .corner_radius(CornerRadius::same(10))
                            .inner_margin(Margin::same(18))
                            .show(ui, |ui| {
                                if self.uninstall_mode {
                                    self.ui_uninstall_body(ui);
                                } else {
                                    self.ui_install_body(ui, ctx);
                                }
                            });

                        if let Some(err) = &self.error_text {
                            ui.add_space(10.0);
                            Frame::new()
                                .fill(Color32::from_rgb(42, 16, 22))
                                .stroke(Stroke::new(1.0_f32, ACCENT_RED))
                                .corner_radius(CornerRadius::same(6))
                                .inner_margin(Margin::symmetric(10, 6))
                                .show(ui, |ui| {
                                    ui.label(RichText::new(err).color(ACCENT_RED).size(11.5));
                                });
                        }

                        ui.with_layout(egui::Layout::bottom_up(egui::Align::RIGHT), |ui| {
                            ui.horizontal(|ui| match self.stage {
                                WizardStage::Configure => {
                                    let label = if self.uninstall_mode {
                                        "Uninstall"
                                    } else {
                                        "Install Now"
                                    };
                                    let fill = if self.uninstall_mode {
                                        ACCENT_RED
                                    } else {
                                        TIKTOK_ROSE
                                    };
                                    if ui
                                        .add_sized(
                                            Vec2::new(124.0, 34.0),
                                            egui::Button::new(
                                                RichText::new(label)
                                                    .color(Color32::WHITE)
                                                    .size(13.0)
                                                    .strong(),
                                            )
                                            .fill(fill)
                                            .corner_radius(CornerRadius::same(7)),
                                        )
                                        .clicked()
                                    {
                                        if self.uninstall_mode {
                                            self.start_uninstall(ctx);
                                        } else {
                                            self.start_install(ctx);
                                        }
                                    }
                                    ui.add_space(6.0);
                                    if ui
                                        .add_sized(
                                            Vec2::new(88.0, 34.0),
                                            egui::Button::new(
                                                RichText::new("Close")
                                                    .color(TEXT_PRIMARY)
                                                    .size(12.5),
                                            )
                                            .fill(BG_BTN_SECONDARY)
                                            .stroke(Stroke::new(1.0_f32, BORDER_STRONG))
                                            .corner_radius(CornerRadius::same(7)),
                                        )
                                        .clicked()
                                    {
                                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                                    }
                                }
                                WizardStage::Working => {
                                    if !self.uninstall_mode
                                        && ui
                                            .add_sized(
                                                Vec2::new(100.0, 34.0),
                                                egui::Button::new(
                                                    RichText::new("Cancel")
                                                        .color(TEXT_PRIMARY)
                                                        .size(12.5),
                                                )
                                                .fill(BG_BTN_SECONDARY)
                                                .stroke(Stroke::new(1.0_f32, BORDER_STRONG))
                                                .corner_radius(CornerRadius::same(7)),
                                            )
                                            .clicked()
                                    {
                                        self.cancel_flag.store(true, Ordering::SeqCst);
                                        self.status_text = "Cancelling...".into();
                                    }
                                }
                                WizardStage::Finished => {
                                    if !self.uninstall_mode
                                        && let Some(exe) = self.installed_exe.clone()
                                        && ui
                                            .add_sized(
                                                Vec2::new(128.0, 34.0),
                                                egui::Button::new(
                                                    RichText::new("Launch Now")
                                                        .color(Color32::WHITE)
                                                        .size(13.0)
                                                        .strong(),
                                                )
                                                .fill(ACCENT_GREEN)
                                                .corner_radius(CornerRadius::same(7)),
                                            )
                                            .clicked()
                                    {
                                        let mut cmd = Command::new(&exe);
                                        if let Some(parent) = exe.parent() {
                                            cmd.current_dir(parent);
                                        }
                                        let _ = cmd.spawn();
                                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                                    }
                                    ui.add_space(6.0);
                                    if ui
                                        .add_sized(
                                            Vec2::new(92.0, 34.0),
                                            egui::Button::new(
                                                RichText::new("Finish")
                                                    .color(TEXT_PRIMARY)
                                                    .size(12.5),
                                            )
                                            .fill(BG_BTN_SECONDARY)
                                            .stroke(Stroke::new(1.0_f32, BORDER_STRONG))
                                            .corner_radius(CornerRadius::same(7)),
                                        )
                                        .clicked()
                                    {
                                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                                    }
                                }
                            });
                        });
                    });
            });
    }
}

impl SetupApp {
    fn ui_install_body(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let enabled = self.stage == WizardStage::Configure;
        ui.label(
            RichText::new("INSTALL LOCATION")
                .color(TIKTOK_CYAN)
                .size(10.5)
                .strong(),
        );
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            let input_w = (ui.available_width() - 94.0).max(180.0);
            ui.add_enabled(
                enabled,
                egui::TextEdit::singleline(&mut self.install_dir)
                    .desired_width(input_w)
                    .margin(Margin::symmetric(10, 7)),
            );
            ui.add_space(4.0);
            if ui
                .add_enabled(
                    enabled,
                    egui::Button::new(RichText::new("Browse...").color(TEXT_PRIMARY).size(12.0))
                        .fill(BG_BTN_SECONDARY)
                        .stroke(Stroke::new(1.0_f32, BORDER_STRONG))
                        .corner_radius(CornerRadius::same(6))
                        .min_size(Vec2::new(84.0, 30.0)),
                )
                .clicked()
            {
                let initial = self.install_dir.clone();
                let tx = self.tx.clone();
                let egui_ctx = ctx.clone();
                thread::spawn(move || {
                    if let Some(picked) = pick_folder_windows(&initial) {
                        let _ = tx.send(WorkerEvent::FolderPicked(picked));
                        egui_ctx.request_repaint();
                    }
                });
            }
        });

        ui.add_space(16.0);
        ui.label(
            RichText::new("COMPONENTS & OPTIONS")
                .color(TIKTOK_CYAN)
                .size(10.5)
                .strong(),
        );
        ui.add_space(8.0);
        styled_checkbox(
            ui,
            enabled,
            &mut self.create_start_menu,
            "Create Start Menu shortcut (Windows Search)",
        );
        ui.add_space(6.0);
        styled_checkbox(
            ui,
            enabled,
            &mut self.create_desktop,
            "Create Desktop shortcut",
        );
        ui.add_space(6.0);
        styled_checkbox(
            ui,
            enabled,
            &mut self.download_engine,
            "Install TikTok LIVE core engine if needed",
        );
        ui.add_space(6.0);
        styled_checkbox(
            ui,
            enabled,
            &mut self.launch_after,
            "Launch TikTok LIVE Studio Lite after setup",
        );

        if self.stage != WizardStage::Configure {
            ui.add_space(16.0);
            paint_tiktok_progress(ui, self.progress_frac, &self.status_text);
        }
    }

    fn ui_uninstall_body(&mut self, ui: &mut egui::Ui) {
        let enabled = self.stage == WizardStage::Configure;
        ui.label(
            RichText::new("INSTALLED FOLDER")
                .color(TIKTOK_CYAN)
                .size(10.5)
                .strong(),
        );
        ui.add_space(6.0);
        ui.label(
            RichText::new(&self.install_dir)
                .color(TEXT_PRIMARY)
                .size(12.5),
        );
        ui.add_space(14.0);
        styled_checkbox(
            ui,
            enabled,
            &mut self.remove_userdata,
            "Also remove saved TikTok login & OBS profile (.userdata)",
        );
        if self.stage != WizardStage::Configure {
            ui.add_space(16.0);
            paint_tiktok_progress(ui, self.progress_frac, &self.status_text);
        }
    }
}

fn reusable_engine(root: &std::path::Path) -> bool {
    is_standalone_runtime_ready(root)
        && staged_runtime_version(root).is_some_and(|v| {
            is_supported_runtime_version(&v)
                && read_staged_package_json_version(root).as_deref() == Some(v.as_str())
                && [
                    "main.dll",
                    "resources/app/electron/sdk/lib/MediaSDK_Client.node",
                ]
                .iter()
                .all(|p| root.join(".runtime").join(p).is_file())
        })
}

fn main() -> eframe::Result<()> {
    let uninstall_mode = std::env::args().any(|a| a.eq_ignore_ascii_case("--uninstall"));
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(if uninstall_mode {
                "Uninstall TikTok LIVE Studio Lite"
            } else {
                "TikTok LIVE Studio Lite Setup"
            })
            .with_icon(Arc::new(make_window_icon()))
            .with_inner_size([548.0, 454.0])
            .with_resizable(false),
        ..Default::default()
    };
    eframe::run_native(
        "TikTok LIVE Studio Lite Setup",
        options,
        Box::new(move |cc| {
            let mut visuals = egui::Visuals::dark();
            visuals.panel_fill = BG_WINDOW;
            visuals.extreme_bg_color = BG_INPUT;
            visuals.override_text_color = Some(TEXT_PRIMARY);
            visuals.selection.bg_fill = TIKTOK_ROSE_BG;
            visuals.selection.stroke = Stroke::new(1.2_f32, TIKTOK_CYAN);
            visuals.widgets.inactive.bg_fill = BG_BTN_SECONDARY;
            visuals.widgets.inactive.weak_bg_fill = BG_BTN_SECONDARY;
            visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER_SUBTLE);
            visuals.widgets.hovered.bg_fill = BG_BTN_SECONDARY_HOVER;
            visuals.widgets.hovered.weak_bg_fill = BG_BTN_SECONDARY_HOVER;
            visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, TIKTOK_CYAN);
            visuals.widgets.active.bg_fill = TIKTOK_ROSE;
            visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, TIKTOK_ROSE_HOVER);
            cc.egui_ctx.set_theme(egui::Theme::Dark);
            cc.egui_ctx
                .set_visuals_of(egui::Theme::Dark, visuals.clone());
            cc.egui_ctx.set_visuals_of(egui::Theme::Light, visuals);
            cc.egui_ctx
                .send_viewport_cmd(egui::ViewportCommand::SetTheme(egui::SystemTheme::Dark));
            Ok(Box::new(SetupApp::new(uninstall_mode)))
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reuse_requires_complete_compatible_runtime_but_no_optional_extensions() {
        let root = std::env::temp_dir().join(format!("ttl_setup_reuse_{}", std::process::id()));
        let rt = root.join(".runtime");
        let sdk = rt.join("resources/app/electron/sdk/lib");
        for dir in [
            rt.join("data"),
            rt.join("resources/app/proto"),
            sdk.join("ttlh_module"),
            sdk.join("camera"),
            sdk.join("MediaSDK_V2/RTCSDK_RES"),
        ] {
            std::fs::create_dir_all(dir).unwrap();
        }
        for path in [
            "TikTok LIVE Studio.exe",
            "main.dll",
            "tt_crash_reporter_dylib.dll",
            "resources/app/bridge.js",
            "resources/app/proto/mediasdk_proto.json",
            "resources/app/electron/sdk/lib/MediaSDK_Server.exe",
            "resources/app/electron/sdk/lib/MediaSDK_Client.node",
        ] {
            std::fs::write(rt.join(path), b"fixture").unwrap();
        }
        let pkg = rt.join("resources/app/package.json");
        let marker = rt.join(".staged_source.json");
        let version = studio_core::bridge_client::SUPPORTED_RUNTIME_VERSIONS[0];
        let json = format!(r#"{{"version":"{version}","standalone":true}}"#);
        std::fs::write(&marker, &json).unwrap();
        std::fs::write(&pkg, r#"{"version":"0.0.0"}"#).unwrap();
        assert!(!reusable_engine(&root));
        std::fs::write(&pkg, json).unwrap();
        assert!(reusable_engine(&root));
        std::fs::remove_file(rt.join("main.dll")).unwrap();
        assert!(!reusable_engine(&root));
        std::fs::remove_dir_all(root).unwrap();
    }
}
