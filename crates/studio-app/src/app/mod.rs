use crate::obs_icons::{
    ICON_IDLE, ObsIcon, icon_button, icon_label_button, paint_icon, segmented_icon_tab,
};
use crate::obs_model::{
    AudioCandidate, AudioChannelKind, AudioFilterClipboard, AudioMixerLayout, BoostCard,
    BrowserContentBounds, CanvasZoomMode, DEFAULT_AUDIO_DEVICE_ID, DragHandle, FeedCssPreset,
    GameTag, HardwareCatalog, HotkeyAction, HotkeyBinding, HotkeyMap, LayerKind, LinkHealth,
    LiveFeedFilter, LiveFeedItem, LiveFeedKind, LiveFeedState, ObsAudioChannel, ObsCollectionFile,
    ObsLayer, ObsProfile, ObsScene, RuntimeCadence, RuntimePowerInput, SceneTransitionKind,
    SnapGuides, SourceCandidate, StreamSyncAction, StreamSyncMonitor, SyncedLayerInfo,
    TRANSITION_EASINGS, TransitionComposite, TransitionLayerDraw, UndoHistory, VisualFilterConfig,
    VisualFilterKind, YOUTUBE_CATEGORIES, YoutubeAuthMode, YoutubeBroadcastItem,
    app_target_from_audio_payload, app_target_from_source_payload, apply_browser_auto_fit_bounds,
    apply_drag_step, apply_runtime_layer_resize, apply_synced_layer_sizes, boost_use_blocker,
    browser_auto_fit_enabled, browser_frame_latest_path, build_create_room_params,
    canvas_to_screen_rect, compile_feed_theme_css, compute_runtime_cadence,
    compute_transition_composite, compute_zoomed_stage_rect, decode_base64_bytes,
    default_browser_source_dimensions, default_initial_audio_channels, detect_alert_sound_kind,
    discover_obs_scene_collections, display_slot_to_layer_index, duplicate_layer,
    effective_preview_target_size, egui_key_to_token, filter_game_tags, flatten_scene_layers,
    format_boost_duration, format_boost_expiry, format_compact_count, go_live_blocker,
    handle_positions, hit_test_handles, is_live_stream_genuinely_stressed, layer_display_name,
    linear_gain_to_db_label, link_health, match_game_tag, migrate_audio_defaults, move_item,
    nudge_layer, parse_boost_cards, parse_game_tags, parse_hardware_catalog, parse_json_i64,
    parse_json_id, parse_scene_collection_with_assets, parse_synced_layers,
    reset_layer_crop_preserving_visual_position, resolve_audio_channel_device_label,
    resolve_streamlabs_manifest_name,
};
use crate::obs_widgets::{
    AddSourceChoice, AudioMenuAction, OBS_BLUE_ACCENT, OBS_BLUE_SELECTED, audio_dots_menu_items,
    obs_horizontal_fader, obs_vertical_fader, paint_obs_db_meter_horizontal,
    paint_obs_db_meter_vertical, sources_add_popup_menu,
};
use crate::source_render::{
    ALERT_BOX_DEFAULT_H, ALERT_BOX_DEFAULT_W, AlertCardSpec, AlertKind, TextRenderSpec,
    render_alert_box_png, render_color_source_png, render_text_gdi_png,
    render_transparent_alert_png,
};
use crate::win_preview::{
    OfficialBrandIcon, OwnedWin32WindowIcons, POPOUT_COLORKEY_RGB, PreviewImageCache,
    WinMultimediaTimerGuard, apply_window_transparency_titled, augment_catalog_with_win32_windows,
    compose_local_obs_preview, decode_avatar_bytes_to_color_image,
    decode_image_bytes_to_color_image, disable_current_process_eco_qos,
    load_image_file_to_color_image, load_official_tiktok_icon, optimize_media_child_processes,
    play_live_alert_sound, preview_frame_fingerprint, set_current_thread_below_normal,
    trim_process_working_set,
};
use eframe::egui::{
    self, Align, Color32, ColorImage, CornerRadius, FontId, Id, Layout, Margin, Pos2, Rect,
    RichText, Sense, Stroke, StrokeKind, TextureHandle, TextureOptions, Vec2,
};
use qrcode::QrCode;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use studio_core::algorithm::{
    AutoAdaptDecision, LiveHealthMetrics, StartStreamInput, build_http_dns_request,
    build_start_stream_config, compute_clock_offset_ms, evaluate_auto_adapt, recommend_profile,
};
use studio_core::bridge_client::{
    BridgeClient, ENGINE_NOT_INSTALLED_ERR, SUPPORTED_RUNTIME_VERSIONS,
    is_standalone_runtime_ready, read_staged_package_json_version, staged_runtime_version,
    validate_runtime_version,
};
use studio_core::engine_updater::{
    EngineDownloadProgress, EngineReleaseInfo, EngineUpdateCheck, check_latest_tiktok_engine,
    ensure_windows_start_menu_shortcut, install_mobile_casting_from_cdn,
    install_or_update_engine_from_cdn, is_mobile_casting_installed,
    run_mobile_cast_usb_driver_once, suppress_mobile_cast_auto_uac, uninstall_mobile_casting,
};
use studio_core::runtime_guard::check_no_conflicting_tiktok_studio;
use studio_core::session_import::{
    copy_original_session_storage, default_original_tiktok_appdata, resolve_userdata_dir,
};

mod docks;
mod hotkeys;
mod login;
mod menu;
use menu::menu_command;
mod downloads;
use downloads::ExtensionHub;
mod settings;
mod state;
mod studio_mode;
mod wishes;
use crate::obs_model::ViewerWish;
use wishes::{WishEditor, WishSession};

fn transform_fields(ui: &mut egui::Ui, layer: &mut ObsLayer, per_row: usize) -> bool {
    let (mut w, mut h) = (layer.width, layer.height);
    let mut changed = false;
    for (i, (label, value)) in [
        ("X", &mut layer.x),
        ("Y", &mut layer.y),
        ("W", &mut w),
        ("H", &mut h),
    ]
    .into_iter()
    .enumerate()
    {
        ui.label(RichText::new(label).color(TEXT_MUTED).size(11.5));
        let mut drag = egui::DragValue::new(value).speed(2.0).fixed_decimals(0);
        if i >= 2 {
            drag = drag.range(32.0..=7680.0).clamp_existing_to_range(false);
        }
        changed |= ui.add_enabled(i >= 2 || !layer.locked, drag).changed();
        if per_row < 4 && (i + 1) % per_row == 0 {
            ui.end_row();
        }
    }
    if changed {
        layer.resize_by(w - layer.width, h - layer.height, 7680.0);
    }
    changed
}

pub(crate) use docks::configure_studio_theme;
use docks::{
    dock_button, layer_menu_items, modal_footer_sep, modal_primary_button, modal_secondary_button,
    paint_count_pill, paint_keyboard_focus_ring, paint_status_pill, show_studio_modal,
    text_input_focused,
};
use login::render_qr_texture;
use state::*;
pub(crate) use state::{
    APP_WINDOW_TITLE, StudioLiteApp, resolve_project_root, run_headless_self_check,
};

impl eframe::App for StudioLiteApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if !self.win32_icons_applied
            && let Some(icons) = &self.win32_window_icons
        {
            self.win32_icons_applied = icons.apply_to_window_titled(APP_WINDOW_TITLE);
        }
        if let Some(shot_path) = self.auto_screenshot_path.clone() {
            let captured = ctx.input(|i| {
                i.events.iter().find_map(|ev| {
                    if let egui::Event::Screenshot { image, .. } = ev {
                        Some(Arc::clone(image))
                    } else {
                        None
                    }
                })
            });
            if let Some(image) = captured {
                if let Some(parent) = shot_path.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                let raw: Vec<u8> = image.pixels.iter().flat_map(|c| c.to_array()).collect();
                if let Some(rgba) =
                    image::RgbaImage::from_raw(image.width() as u32, image.height() as u32, raw)
                {
                    let _ = rgba.save(&shot_path);
                }
                self.auto_screenshot_path = None;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                return;
            }
        }

        self.drain_worker_messages(ctx);
        self.tick_alert_box_layers();
        self.tick_wishes();
        self.poll_qr_if_needed();

        let (minimized, focused) = ctx.input(|i| {
            let vp = i.viewport();
            (vp.minimized.unwrap_or(false), vp.focused.unwrap_or(true))
        });
        let has_visible_layers = self.active_scene().layers.iter().any(|l| l.visible);
        let cadence = compute_runtime_cadence(RuntimePowerInput {
            minimized,
            focused,
            preview_enabled: self.profile.preview_enabled,
            has_visible_layers,
            has_audio_channels: !self.profile.audio_channels.is_empty(),
            is_live: self.is_live || self.yt_is_live,
            is_recording: self.is_recording,
            eco_mode: self.profile.eco_mode,
            busy_or_polling: self.qr_token.is_some()
                || self.busy_label.is_some()
                || self.yt_busy
                || self
                    .sdk_transition_preview_until
                    .is_some_and(|u| Instant::now() < u)
                || self.live_chat_sending
                || self.boost_cards_inflight.load(Ordering::SeqCst)
                || self.boost_consume_inflight.load(Ordering::SeqCst)
                || self.engine_check_inflight
                || self.engine_download_inflight,
        });
        self.preview_paused_by_eco = cadence.preview_paused_by_eco;

        if cadence.drop_preview_buffers {
            self.preview_texture = None;
            self.program_preview_texture = None;
            self.active_transition = None;
            if !self.preview_buffers_trimmed {
                // Dropped textures must be uploaded again even if the scene is static.
                self.preview_scene_gen = self.preview_scene_gen.wrapping_add(1);
                self.program_scene_gen = self.program_scene_gen.wrapping_add(1);
                if let Ok(mut guard) = self.local_image_cache.lock() {
                    guard.trim_memory();
                }
                trim_process_working_set();
                self.preview_buffers_trimmed = true;
            }
        } else {
            self.preview_buffers_trimmed = false;
        }

        self.tick_live_preview_and_audio_meters(cadence);
        self.handle_shortcuts(ctx);

        if self
            .sdk_transition_preview_until
            .is_some_and(|u| Instant::now() < u)
        {
            ctx.request_repaint_after(Duration::from_millis(16));
        } else if let Some(ms) = cadence.repaint_interval_ms {
            ctx.request_repaint_after(Duration::from_millis(ms));
        }

        self.ui_menu_bar(ctx);
        self.ui_bottom_status_bar(ctx);
        self.ui_obs_docks(ctx);
        self.ui_live_feed_dock(ctx);
        self.ui_central_obs_stage(ctx);
        self.ui_modals(ctx);
        paint_keyboard_focus_ring(ctx);
        self.history_tick(ctx);
        if Instant::now() < self.history_hold_until {
            ctx.request_repaint_after(Duration::from_millis(650));
        }

        if self.auto_screenshot_path.is_some() && !self.auto_screenshot_requested {
            ctx.request_repaint_after(Duration::from_millis(80));
            let elapsed = self.startup_instant.elapsed();
            let boost_ready = !self.show_boost_cards_modal
                || !self.logged_in
                || self.boost_cards_fetched_session
                || (!self.boost_cards_inflight.load(Ordering::SeqCst)
                    && elapsed >= Duration::from_secs(12));
            let avatars_ready =
                self.avatar_pending.is_empty() || elapsed >= Duration::from_secs(12);
            let ready = self.scene_synced_once
                && self.preview_frames_after_sync >= 2
                && boost_ready
                && avatars_ready
                && elapsed >= Duration::from_secs(6);
            let offline_ready = std::env::var_os("TTL_OFFLINE_SCREENSHOT").is_some()
                && elapsed >= Duration::from_secs(2);
            if ready || offline_ready || elapsed >= Duration::from_secs(45) {
                self.auto_screenshot_requested = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
                ctx.request_repaint();
            }
        } else if self.auto_screenshot_path.is_some() {
            ctx.request_repaint_after(Duration::from_millis(40));
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.save_profile();
        if let Some(flag) = self.live_stop_flag.take() {
            flag.store(true, Ordering::SeqCst);
        }
        if let Some(flag) = self.yt_stop_flag.take() {
            flag.store(true, Ordering::SeqCst);
        }
        if let Some(client) = self.bridge.take() {
            client.shutdown();
        }
        if self.hub.restart
            && let Err(err) =
                std::env::current_exe().and_then(|exe| std::process::Command::new(exe).spawn())
        {
            eprintln!("Restart failed: {err}. Reopen Studio Lite manually.");
        }
    }
}
