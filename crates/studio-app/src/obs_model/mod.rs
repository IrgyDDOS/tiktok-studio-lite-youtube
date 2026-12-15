mod audio;
mod hotkeys;
mod live_feed;
mod obs_import;
mod profile;
mod scene;

pub use audio::*;
pub use hotkeys::*;
pub use live_feed::*;
pub use obs_import::*;
pub use profile::*;
pub use scene::*;

pub const DEFAULT_AUDIO_DEVICE_ID: &str = "default";
pub const GAMING_HASHTAG_ID: i64 = 5;

pub(super) fn default_true() -> bool {
    true
}
pub(super) fn default_one() -> f32 {
    1.0
}
pub(super) fn default_chroma_color() -> [u8; 4] {
    [0, 255, 0, 255]
}
pub(super) fn default_similarity() -> f32 {
    35.0
}
pub(super) fn default_smoothness() -> f32 {
    8.0
}
pub(super) fn default_spill() -> f32 {
    10.0
}
pub(super) fn default_opacity() -> f32 {
    100.0
}
pub(super) fn default_sharpness() -> f32 {
    0.08
}
pub(super) fn default_corner_radius() -> f32 {
    24.0
}
pub(super) fn default_border_width() -> f32 {
    4.0
}
pub(super) fn default_color_source_rgba() -> [u8; 4] {
    [30, 64, 175, 255]
}
pub(super) fn default_text_font_family() -> String {
    "Segoe UI".into()
}
pub(super) fn default_text_font_size() -> u32 {
    48
}
pub(super) fn default_text_color() -> [u8; 4] {
    [255, 255, 255, 255]
}
pub(super) fn default_text_outline_color() -> [u8; 4] {
    [0, 0, 0, 220]
}
pub(super) fn default_slideshow_interval() -> f32 {
    5.0
}
pub(super) fn default_audio_monitor_type() -> i32 {
    1
}
pub(super) fn default_record_format() -> String {
    "mp4".into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{Pos2, Rect, Vec2};
    use serde_json::{Value, json};
    use std::collections::HashSet;

    #[test]
    fn base64_decoder_handles_standard_and_data_uri_payloads() {
        let decoded = decode_base64_bytes("data:image/png;base64,SGVsbG8h").expect("valid base64");
        assert_eq!(decoded, b"Hello!");
    }

    #[test]
    fn layer_fit_and_magnetic_snap_preserve_obs_canvas_geometry() {
        let mut layer = ObsLayer {
            id: "l1".into(),
            name: "Cam".into(),
            kind: LayerKind::Camera,
            source_key: "c1".into(),
            x: 7.0,
            y: -6.0,
            width: 640.0,
            height: 360.0,
            source_width: 1280.0,
            source_height: 720.0,
            ..ObsLayer::default()
        };

        apply_handle_drag(
            &mut layer,
            DragHandle::MoveInside,
            Vec2::ZERO,
            1920.0,
            1080.0,
            12.0,
        );
        assert_eq!(layer.x, 0.0);
        assert_eq!(layer.y, 0.0);

        apply_handle_drag(
            &mut layer,
            DragHandle::BottomRight,
            Vec2::new(160.0, 90.0),
            1920.0,
            1080.0,
            0.0,
        );
        assert_eq!(layer.width, 800.0);
        assert_eq!(layer.height, 450.0);

        layer.fit_to_canvas(1080.0, 1920.0);
        assert_eq!(layer.width, 1080.0);
        assert_eq!(layer.height, 608.0);
        assert_eq!(layer.x, 0.0);
        assert_eq!(layer.y, 656.0);
    }

    #[test]
    fn independent_locks_preserve_geometry_across_drag_and_reload() {
        let mut l = ObsLayer {
            width: 640.0,
            height: 360.0,
            x: 50.0,
            y: 20.0,
            ratio_locked: true,
            ..Default::default()
        };
        apply_handle_drag(
            &mut l,
            DragHandle::Left,
            Vec2::new(-160.0, 0.0),
            1920.0,
            1080.0,
            0.0,
        );
        assert_eq!((l.x, l.width, l.height), (-110.0, 800.0, 450.0));
        l.locked = true;
        let mut l: ObsLayer = serde_json::from_value(serde_json::to_value(l).unwrap()).unwrap();
        for handle in [DragHandle::MoveInside, DragHandle::TopLeft] {
            apply_handle_drag(&mut l, handle, Vec2::splat(100.0), 1920.0, 1080.0, 0.0);
        }
        nudge_layer(&mut l, 1, 1, true);
        l.center_on_canvas(1920.0, 1080.0);
        l.stretch_to_canvas(1920.0, 1080.0);
        assert_eq!((l.x, l.y, l.width, l.height), (-110.0, 20.0, 800.0, 450.0));
        l.resize_by(0.0, -900.0, 7680.0);
        assert!((l.height - 32.0).abs() < 0.001);
        assert!((l.width / l.height - 16.0 / 9.0).abs() < 0.001);
        l.ratio_locked = false;
        l.resize_by(0.0, 100.0, 7680.0);
        assert!((l.height - 132.0).abs() < 0.001 && l.width < 60.0);
    }

    #[test]
    fn profile_deserializes_legacy_json_and_persists_cached_account() {
        let mut legacy = serde_json::to_value(ObsProfile::default()).expect("to_value");
        if let Some(obj) = legacy.as_object_mut() {
            obj.remove("last_nickname");
            obj.remove("last_uid");
        }
        let parsed: ObsProfile = serde_json::from_value(legacy).expect("legacy profile");
        assert!(parsed.last_nickname.is_empty());
        assert!(parsed.last_uid.is_empty());
        assert!(!parsed.youtube.enabled);
        assert_eq!(parsed.youtube.auth_mode, YoutubeAuthMode::GoogleAccount);
        assert_eq!(parsed.youtube.rtmp_url, "rtmp://a.rtmp.youtube.com/live2");
        assert!(parsed.youtube.sync_title_with_tiktok);
    }

    fn test_layer(id: &str, x: f32, y: f32, w: f32, h: f32) -> ObsLayer {
        ObsLayer {
            id: id.into(),
            name: format!("Layer {id}"),
            kind: LayerKind::Monitor,
            source_key: "m".into(),
            x,
            y,
            width: w,
            height: h,
            source_width: w,
            source_height: h,
            ..ObsLayer::default()
        }
    }

    #[test]
    fn undo_history_is_bounded_and_redo_clears_on_new_edit() {
        let mut h = UndoHistory::new(3);
        assert!(!h.can_undo());
        for before in 0..5 {
            h.record(before);
        }
        // Only the newest 3 "before" states survive: 2, 3, 4. Current state is 5.
        assert_eq!(h.undo(5), Some(4));
        assert_eq!(h.undo(4), Some(3));
        assert_eq!(h.undo(3), Some(2));
        assert_eq!(h.undo(2), None);
        assert!(h.can_redo());
        assert_eq!(h.redo(2), Some(3));
        assert_eq!(h.redo(3), Some(4));
        h.record(4);
        assert!(!h.can_redo());
        assert_eq!(h.redo(9), None);
        assert_eq!(h.undo(7), Some(4));
    }

    #[test]
    fn nudge_moves_one_or_ten_canvas_pixels() {
        let mut l = test_layer("a", 100.0, 50.0, 640.0, 360.0);
        nudge_layer(&mut l, 1, 0, false);
        assert_eq!((l.x, l.y), (101.0, 50.0));
        nudge_layer(&mut l, 0, -1, true);
        assert_eq!((l.x, l.y), (101.0, 40.0));
        nudge_layer(&mut l, -5, 3, false);
        assert_eq!((l.x, l.y), (100.0, 41.0));
    }

    #[test]
    fn snap_reports_guides_for_edges_and_center() {
        let mut l = test_layer("a", 5.0, 1070.0 - 360.0 + 4.0, 640.0, 360.0);
        let g = snap_layer_to_guides(&mut l, 1920.0, 1080.0, 12.0);
        assert_eq!(g.x, Some(0.0));
        assert_eq!(g.y, Some(1080.0));
        assert_eq!((l.x, l.y), (0.0, 720.0));

        let mut c = test_layer("b", 645.0, 355.0, 640.0, 360.0);
        let g = snap_layer_to_guides(&mut c, 1920.0, 1080.0, 12.0);
        assert_eq!(g.x, Some(960.0));
        assert_eq!(g.y, Some(540.0));
        assert_eq!((c.x, c.y), (640.0, 360.0));

        let mut far = test_layer("c", 300.0, 200.0, 640.0, 360.0);
        assert_eq!(
            snap_layer_to_guides(&mut far, 1920.0, 1080.0, 12.0),
            SnapGuides::default()
        );
    }

    #[test]
    fn slow_drag_can_leave_a_snap_line() {
        let mut target = test_layer("a", 0.0, 300.0, 640.0, 360.0);
        let mut raw = target.clone();
        // 4 px per frame: snapping on the target must not swallow the accumulated motion.
        let mut last = SnapGuides::default();
        for _ in 0..5 {
            last = apply_drag_step(
                &mut raw,
                &mut target,
                DragHandle::MoveInside,
                Vec2::new(4.0, 0.0),
                1920.0,
                1080.0,
                12.0,
            );
        }
        assert_eq!(raw.x, 20.0);
        assert_eq!(target.x, 20.0);
        assert_eq!(last.x, None);
    }

    #[test]
    fn layer_label_drops_device_size_suffix() {
        assert_eq!(layer_display_name("Display 1 (1920x1080)"), "Display 1");
        assert_eq!(layer_display_name("Camera (Front)"), "Camera (Front)");
        assert_eq!(layer_display_name("Game"), "Game");
        assert_eq!(layer_display_name("Clip (x)"), "Clip (x)");
        let d = duplicate_layer(&test_layer("a", 0.0, 0.0, 10.0, 10.0), "b".into());
        assert_eq!(d.id, "b");
        assert_eq!(d.name, "Layer a Copy");
        assert_eq!((d.x, d.y), (20.0, 20.0));
    }

    #[test]
    fn display_slot_maps_to_bottom_to_top_index() {
        // Layers bottom-to-top: [A, B, C]. Display shows C, B, A.
        let mut v = vec!['A', 'B', 'C'];
        // Drag A (index 0, shown last) to the very top slot.
        let to = display_slot_to_layer_index(0, 0, 3);
        assert!(move_item(&mut v, 0, to));
        assert_eq!(v, vec!['B', 'C', 'A']);
        // Drag A (now index 2, shown first) below the last row.
        let to = display_slot_to_layer_index(2, 3, 3);
        assert!(move_item(&mut v, 2, to));
        assert_eq!(v, vec!['A', 'B', 'C']);
        // Dropping onto its own slot is a no-op.
        let to = display_slot_to_layer_index(1, 1, 3);
        assert!(!move_item(&mut v, 1, to));
        assert_eq!(display_slot_to_layer_index(1, 2, 3), 1);
    }

    #[test]
    fn go_live_needs_engine_sign_in_and_a_visible_source() {
        let mut hidden = test_layer("a", 0.0, 0.0, 10.0, 10.0);
        hidden.visible = false;
        let shown = test_layer("b", 0.0, 0.0, 10.0, 10.0);
        assert_eq!(go_live_blocker(false, false, true, &[]), Some("Starting"));
        assert_eq!(
            go_live_blocker(true, true, true, std::slice::from_ref(&shown)),
            Some("Please wait")
        );
        assert_eq!(
            go_live_blocker(true, false, false, std::slice::from_ref(&shown)),
            Some("Sign in first")
        );
        assert_eq!(
            go_live_blocker(true, false, true, std::slice::from_ref(&hidden)),
            Some("Add a source")
        );
        assert_eq!(go_live_blocker(true, false, true, &[hidden, shown]), None);
    }

    #[test]
    fn link_health_uses_bitrate_ratio_and_new_drops() {
        assert_eq!(link_health(0.0, 6000, 0, 0), LinkHealth::Unknown);
        assert_eq!(link_health(5900.0, 6000, 0, 3), LinkHealth::Good);
        assert_eq!(link_health(5900.0, 6000, 4, 3), LinkHealth::Fair);
        assert_eq!(link_health(3600.0, 6000, 0, 3), LinkHealth::Fair);
        assert_eq!(link_health(1200.0, 6000, 0, 3), LinkHealth::Poor);
        assert_eq!(link_health(5900.0, 6000, 90, 3), LinkHealth::Poor);
    }

    #[test]
    fn fader_maps_pointer_and_wheel_steps() {
        assert_eq!(fader_value_from_x(0.0, 0.0, 200.0), 0.0);
        assert_eq!(fader_value_from_x(100.0, 0.0, 200.0), 1.0);
        assert_eq!(fader_value_from_x(500.0, 0.0, 200.0), 2.0);
        assert_eq!(fader_step(1.0, 1), 1.05);
        assert_eq!(fader_step(1.0, -3), 0.85);
        assert_eq!(fader_step(1.98, 2), 2.0);
        assert_eq!(fader_step(0.02, -1), 0.0);
    }

    #[test]
    fn physical_stage_rect_snaps_to_exact_device_pixels_across_dpi_scales() {
        let viewport = Rect::from_min_max(Pos2::new(10.3, 52.7), Pos2::new(1209.7, 468.3));
        for ppp in [1.0_f32, 1.25, 1.5, 2.0] {
            let (snapped, (phys_w, phys_h)) =
                compute_physical_stage_rect(viewport, 1920.0, 1080.0, ppp);
            let min_x_px = snapped.min.x * ppp;
            let min_y_px = snapped.min.y * ppp;
            let max_x_px = snapped.max.x * ppp;
            let max_y_px = snapped.max.y * ppp;

            assert!((min_x_px - min_x_px.round()).abs() < 1e-3);
            assert!((min_y_px - min_y_px.round()).abs() < 1e-3);
            assert!((max_x_px - max_x_px.round()).abs() < 1e-3);
            assert!((max_y_px - max_y_px.round()).abs() < 1e-3);
            assert_eq!(phys_w, (snapped.width() * ppp).round() as u32);
            assert_eq!(phys_h, (snapped.height() * ppp).round() as u32);
            assert!(phys_w >= 64 && phys_h >= 64);
        }
    }

    fn test_audio_channel(id: &str, kind: AudioChannelKind, dev_id: &str) -> ObsAudioChannel {
        ObsAudioChannel {
            id: id.into(),
            name: kind.label().into(),
            kind,
            device_id: dev_id.into(),
            device_payload: json!({ "id": dev_id, "name": format!("Dev {dev_id}") }),
            ..ObsAudioChannel::default()
        }
    }

    #[test]
    fn audio_default_migration_updates_auto_desktop_once_and_preserves_user_channels() {
        let mut profile = ObsProfile {
            audio_channels: vec![
                test_audio_channel("aud_mic_100_1", AudioChannelKind::Mic, "mic_vm"),
                test_audio_channel("aud_spk_100_2", AudioChannelKind::Speaker, "spk_cable"),
                test_audio_channel("aud_100_3", AudioChannelKind::Speaker, "spk_user_custom"),
            ],
            ..Default::default()
        };
        assert!(!profile.audio_default_migrated);

        assert!(migrate_audio_defaults(&mut profile));
        assert!(profile.audio_default_migrated);
        assert_eq!(profile.audio_channels[0].device_id, "mic_vm");
        assert_eq!(profile.audio_channels[1].device_id, DEFAULT_AUDIO_DEVICE_ID);
        assert_eq!(
            profile.audio_channels[1].to_bridge_json()["device"]["id"],
            DEFAULT_AUDIO_DEVICE_ID
        );
        assert_eq!(profile.audio_channels[2].device_id, "spk_user_custom");

        // User explicitly selects a specific speaker later; migration must not run again.
        profile.audio_channels[1].device_id = "spk_headphones".into();
        profile.audio_channels[1].device_payload =
            json!({ "id": "spk_headphones", "name": "Headphones" });
        assert!(!migrate_audio_defaults(&mut profile));
        assert_eq!(profile.audio_channels[1].device_id, "spk_headphones");
    }

    #[test]
    fn catalog_prepends_default_entry_and_resolves_default_device_labels() {
        let cat = parse_hardware_catalog(&json!({
            "defaultMicId": "mic_usb",
            "defaultSpeakerId": "spk_realtek",
            "appAudioSupported": true,
            "microphones": [
                { "id": "mic_vm", "name": "Voicemeeter Out" },
                { "id": "mic_usb", "name": "USB Condenser Mic" }
            ],
            "speakers": [
                { "id": "spk_cable", "name": "CABLE In 16ch" },
                { "id": "spk_realtek", "name": "Speakers (Realtek Audio)" }
            ],
            "appAudios": [
                { "id": "4242", "name": "Minecraft", "exe": "javaw.exe", "pid": 4242 }
            ]
        }));

        assert!(cat.app_audio_supported);
        assert_eq!(cat.mics[0].id, DEFAULT_AUDIO_DEVICE_ID);
        assert_eq!(cat.mics[0].label, "Default");
        assert_eq!(cat.speakers[0].id, DEFAULT_AUDIO_DEVICE_ID);
        assert_eq!(cat.speakers[0].label, "Default");
        assert_eq!(cat.app_audios.len(), 1);
        assert_eq!(cat.app_audios[0].label, "Minecraft (javaw.exe)");

        let def_mic =
            test_audio_channel("aud_mic_1", AudioChannelKind::Mic, DEFAULT_AUDIO_DEVICE_ID);
        let def_spk = test_audio_channel(
            "aud_spk_1",
            AudioChannelKind::Speaker,
            DEFAULT_AUDIO_DEVICE_ID,
        );
        let custom_spk = test_audio_channel("aud_2", AudioChannelKind::Speaker, "spk_cable");
        assert_eq!(
            resolve_audio_channel_device_label(&def_mic, &cat),
            "USB Condenser Mic"
        );
        assert_eq!(
            resolve_audio_channel_device_label(&def_spk, &cat),
            "Speakers (Realtek Audio)"
        );
        assert_eq!(
            resolve_audio_channel_device_label(&custom_spk, &cat),
            "CABLE In 16ch"
        );
    }

    #[test]
    fn source_audio_requires_opt_in_and_support_and_deduplicates_processes() {
        let mut game = test_layer("g1", 0.0, 0.0, 1920.0, 1080.0);
        game.kind = LayerKind::Game;
        game.name = "Minecraft (1920x1080)".into();
        game.payload = json!({
            "pid": "4242",
            "executeName": "C:\\Program Files\\Java\\bin\\javaw.exe",
            "titleName": "Minecraft 1.21.4"
        });

        let mut catalog = HardwareCatalog::default();
        let desktop = ObsAudioChannel {
            kind: AudioChannelKind::Speaker,
            ..Default::default()
        };
        let channels = std::slice::from_ref(&desktop);
        let new_id = || "aud_app_1".into();
        assert!(
            catalog
                .source_audio_channel(&game, channels, true, new_id)
                .is_none()
        );
        catalog.app_audio_supported = true;
        assert!(
            catalog
                .source_audio_channel(&game, channels, false, new_id)
                .is_none()
        );
        let ch = catalog
            .source_audio_channel(&game, channels, true, new_id)
            .expect("opted-in game audio channel");
        assert_eq!(ch.name, "Minecraft Audio");
        assert_eq!(ch.kind, AudioChannelKind::App);
        let target = ch.target.as_ref().expect("app target");
        assert_eq!(target.pid, 4242);
        assert_eq!(target.exe_name, "javaw.exe");
        assert_eq!(target.window_title, "Minecraft 1.21.4");
        let bridge_json = ch.to_bridge_json();
        assert_eq!(bridge_json["kind"], "app");
        assert_eq!(bridge_json["target"]["pid"], 4242);
        assert_eq!(bridge_json["target"]["exeName"], "javaw.exe");
        assert_eq!(bridge_json["target"]["windowTitle"], "Minecraft 1.21.4");

        // Deduplicated case-insensitively when another source uses the same exe.
        let mut second_mc = game.clone();
        second_mc.id = "g2".into();
        second_mc.kind = LayerKind::Window;
        second_mc.payload = json!({
            "pid": 9999,
            "executeName": "JAVAW.EXE",
            "titleName": "Minecraft Launcher"
        });
        assert!(
            catalog
                .source_audio_channel(&second_mc, std::slice::from_ref(&ch), true, || "aud_app_2"
                    .into())
                .is_none()
        );

        // Allowed for a different Window source exe.
        let mut notepad = test_layer("w1", 0.0, 0.0, 1000.0, 700.0);
        notepad.kind = LayerKind::Window;
        notepad.name = "Notepad".into();
        notepad.payload = json!({
            "pid": 5150,
            "executeName": "notepad.exe",
            "titleName": "notes.txt - Notepad"
        });
        assert!(
            catalog
                .source_audio_channel(&notepad, &[], false, new_id)
                .is_none()
        );
        let win_ch = catalog
            .source_audio_channel(&notepad, std::slice::from_ref(&ch), true, || {
                "aud_app_3".into()
            })
            .expect("window app audio");
        assert_eq!(win_ch.name, "Notepad Audio");
        assert_eq!(
            win_ch.target.as_ref().expect("target").exe_name,
            "notepad.exe"
        );

        // Monitor / Camera / Image never auto-add app audio.
        let mon = test_layer("m1", 0.0, 0.0, 1920.0, 1080.0);
        assert!(
            catalog
                .source_audio_channel(&mon, &[], true, new_id)
                .is_none()
        );
    }

    #[test]
    fn fill_to_canvas_covers_exact_canvas_with_symmetric_crop() {
        // Wider source (2560x1080) on 1920x1080 -> symmetric horizontal crop.
        let mut wide = test_layer("w", 100.0, 50.0, 640.0, 360.0);
        wide.source_width = 2560.0;
        wide.source_height = 1080.0;
        wide.fill_to_canvas(1920.0, 1080.0);
        assert_eq!(
            (wide.x, wide.y, wide.width, wide.height),
            (0.0, 0.0, 1920.0, 1080.0)
        );
        assert_eq!(wide.crop_left, 320.0);
        assert_eq!(wide.crop_right, 320.0);
        assert_eq!(wide.crop_top, 0.0);
        assert_eq!(wide.crop_bottom, 0.0);

        // Taller source (1920x1200) on 1920x1080 -> symmetric vertical crop.
        let mut tall = test_layer("t", 0.0, 0.0, 1920.0, 1200.0);
        tall.fill_to_canvas(1920.0, 1080.0);
        assert_eq!(
            (tall.x, tall.y, tall.width, tall.height),
            (0.0, 0.0, 1920.0, 1080.0)
        );
        assert_eq!(tall.crop_left, 0.0);
        assert_eq!(tall.crop_right, 0.0);
        assert_eq!(tall.crop_top, 60.0);
        assert_eq!(tall.crop_bottom, 60.0);

        // Landscape source (1920x1080) on portrait canvas (1080x1920) -> exact uniform cover.
        let mut port = test_layer("p", 0.0, 0.0, 1920.0, 1080.0);
        port.fill_to_canvas(1080.0, 1920.0);
        assert_eq!(
            (port.x, port.y, port.width, port.height),
            (0.0, 0.0, 1080.0, 1920.0)
        );
        assert_eq!(port.crop_left, port.crop_right);
        assert!((port.crop_left - 656.25).abs() < 1e-3);
        let clipped_w = port.source_width - port.crop_left - port.crop_right;
        let clipped_h = port.source_height - port.crop_top - port.crop_bottom;
        let scale_x = port.width / clipped_w;
        let scale_y = port.height / clipped_h;
        assert!((scale_x - scale_y).abs() < 1e-4);

        // Non-integer aspect (1000x700 on 1920x1080) -> symmetric top/bottom crop, uniform scale.
        let mut win = test_layer("win", 0.0, 0.0, 1000.0, 700.0);
        win.fill_to_canvas(1920.0, 1080.0);
        assert_eq!(win.crop_top, win.crop_bottom);
        assert_eq!((win.crop_left, win.crop_right), (0.0, 0.0));
        let eff_h = win.source_height - win.crop_top - win.crop_bottom;
        assert!((win.width / win.source_width - win.height / eff_h).abs() < 1e-4);
    }

    #[test]
    fn new_game_layer_aspect_rule_fills_maximized_windows_without_crop_and_fits_wider_mismatches() {
        assert!(should_fill_new_game_layer(1920.0, 1080.0, 1920.0, 1080.0));
        assert!(should_fill_new_game_layer(1280.0, 700.0, 1920.0, 1080.0)); // ~2.86% diff
        assert!(should_fill_new_game_layer(1920.0, 1009.0, 1920.0, 1080.0)); // ~7.04% maximized win11
        assert!(!should_fill_new_game_layer(1920.0, 1200.0, 1920.0, 1080.0)); // 10% diff
        assert!(!should_fill_new_game_layer(1024.0, 768.0, 1920.0, 1080.0)); // 25% diff
        assert!(!should_fill_new_game_layer(1920.0, 1080.0, 1080.0, 1920.0)); // portrait

        let mut game_near = test_layer("g_near", 0.0, 0.0, 1920.0, 1080.0);
        game_near.kind = LayerKind::Game;
        let mut game_far = test_layer("g_far", 0.0, 0.0, 1920.0, 1080.0);
        game_far.kind = LayerKind::Game;
        let mut win_new = test_layer("w_new", 0.0, 0.0, 1280.0, 720.0);
        win_new.kind = LayerKind::Window;
        let mut existing = test_layer("w_old", 40.0, 50.0, 800.0, 600.0);
        existing.kind = LayerKind::Window;

        let mut layers = vec![game_near, game_far, win_new, existing];
        let mut just_added = HashSet::from([
            "g_near".to_string(),
            "g_far".to_string(),
            "w_new".to_string(),
        ]);
        let synced = parse_synced_layers(&json!({
            "layers": [
                { "id": "g_near", "sourceWidth": 1280, "sourceHeight": 700, "method": "game" },
                { "id": "g_far", "sourceWidth": 1024, "sourceHeight": 768, "method": "game" },
                { "id": "w_new", "sourceWidth": 1000, "sourceHeight": 700, "method": "wgc" },
                { "id": "w_old", "sourceWidth": 900, "sourceHeight": 650, "method": "wgc" }
            ]
        }));

        let updated =
            apply_synced_layer_sizes(&mut layers, &synced, &mut just_added, 1920.0, 1080.0);
        assert_eq!(updated.len(), 4);
        assert!(just_added.is_empty());

        // g_near (2.86% diff) -> Fill full-canvas with zero edge crop so HUD corners stay intact.
        assert_eq!((layers[0].width, layers[0].height), (1920.0, 1080.0));
        assert_eq!(
            (
                layers[0].crop_left,
                layers[0].crop_top,
                layers[0].crop_right,
                layers[0].crop_bottom
            ),
            (0.0, 0.0, 0.0, 0.0)
        );

        // g_far (4:3) -> Fit (centered, no crop).
        assert_eq!((layers[1].width, layers[1].height), (1440.0, 1080.0));
        assert_eq!(layers[1].x, 240.0);
        assert_eq!(layers[1].crop_left, 0.0);

        // w_new (Window) -> Fit to client size (no borders).
        assert_eq!(
            (layers[2].source_width, layers[2].source_height),
            (1000.0, 700.0)
        );
        assert_eq!((layers[2].width, layers[2].height), (1543.0, 1080.0));
        assert_eq!(layers[2].crop_left, 0.0);

        // w_old -> updates source_width/height but keeps custom x/y/width/height.
        assert_eq!(
            (layers[3].source_width, layers[3].source_height),
            (900.0, 650.0)
        );
        assert_eq!(
            (layers[3].x, layers[3].y, layers[3].width, layers[3].height),
            (40.0, 50.0, 800.0, 600.0)
        );
    }

    #[test]
    fn game_tag_matching_handles_minecraft_exes_and_fuzzy_names() {
        let tags = parse_game_tags(&json!({
            "tags": [
                { "id": "71", "name": "Minecraft" },
                { "id": 72, "name": "VALORANT" },
                { "id": "73", "name": "Counter-Strike" },
                { "id": "74", "name": "Counter-Strike 2" },
                { "id": "75", "name": "Genshin Impact" },
                { "id": "76", "name": "Elden Ring" },
                { "id": "77", "name": "Fortnite" }
            ]
        }));
        assert_eq!(tags.len(), 7);

        // Minecraft aliases: javaw.exe and Minecraft.Windows.exe
        assert_eq!(
            match_game_tag(&tags, "C:\\Java\\bin\\javaw.exe", "Lunar Client 1.8.9")
                .map(|t| t.id.as_str()),
            Some("71")
        );
        assert_eq!(
            match_game_tag(&tags, "Minecraft.Windows.exe", "Minecraft").map(|t| t.id.as_str()),
            Some("71")
        );

        // Exact / normalized / exe compact / fuzzy matches
        assert_eq!(
            match_game_tag(&tags, "VALORANT-Win64-Shipping.exe", "VALORANT  ")
                .map(|t| t.id.as_str()),
            Some("72")
        );
        assert_eq!(
            match_game_tag(&tags, "cs2.exe", "Counter-Strike 2").map(|t| t.id.as_str()),
            Some("74")
        );
        assert_eq!(
            match_game_tag(&tags, "GenshinImpact.exe", "").map(|t| t.id.as_str()),
            Some("75")
        );
        assert_eq!(
            match_game_tag(&tags, "eldenring.exe", "ELDEN RING™").map(|t| t.id.as_str()),
            Some("76")
        );
        assert_eq!(
            match_game_tag(&tags, "unknown.exe", "Minecrft").map(|t| t.id.as_str()),
            Some("71")
        );
        assert_eq!(
            match_game_tag(&tags, "notepad.exe", "notes.txt - Notepad"),
            None
        );

        // Search filter ranks prefix hits before mid-string hits.
        let filtered = filter_game_tags(&tags, "mine");
        assert_eq!(filtered.len(), 1);
        assert_eq!(filtered[0].name, "Minecraft");

        // createRoom params include hashtagId: 5 and gameTagId when is_game_topic is true.
        let p_game = build_create_room_params("Playing MC", true, "71");
        assert_eq!(p_game["hashtagId"], 5);
        assert_eq!(p_game["gameTagId"], "71");
        assert_eq!(p_game["isGameTopic"], true);

        let p_non_game = build_create_room_params("Chatting", false, "71");
        assert_eq!(p_non_game["hashtagId"], Value::Null);
        assert_eq!(p_non_game["gameTagId"], Value::Null);
        assert_eq!(p_non_game["isGameTopic"], false);
    }

    #[test]
    fn boost_cards_parser_normalizes_types_dedupes_and_skips_invalid() {
        let cards = parse_boost_cards(&json!({
            "ok": true,
            "statusCode": 0,
            "cards": [
                {
                    "id": "card_101",
                    "taskId": "task_9",
                    "name": "  Promote Card  ",
                    "status": 1,
                    "expireTime": 1_800_000_000,
                    "effectiveDurationSec": 900,
                    "cardSource": "activity"
                },
                {
                    "id": "card_101",
                    "taskId": "dup",
                    "name": "Duplicate"
                },
                {
                    "id": 202,
                    "taskId": 88,
                    "name": "",
                    "status": "2",
                    "expireTime": 1_800_000_000_000_i64,
                    "effectiveDurationSec": "3600",
                    "cardSource": 3
                },
                {
                    "id": "",
                    "name": "Missing ID"
                }
            ],
            "total": 2
        }));
        assert_eq!(cards.len(), 2);
        assert_eq!(
            cards[0],
            BoostCard {
                id: "card_101".into(),
                task_id: "task_9".into(),
                name: "Promote Card".into(),
                status: 1,
                expire_time: 1_800_000_000,
                effective_duration_sec: 900,
                card_source: "activity".into(),
            }
        );
        assert_eq!(
            cards[1],
            BoostCard {
                id: "202".into(),
                task_id: "88".into(),
                name: "Boost Card".into(),
                status: 2,
                expire_time: 1_800_000_000,
                effective_duration_sec: 3600,
                card_source: "3".into(),
            }
        );
        assert!(parse_boost_cards(&json!({})).is_empty());
    }

    #[test]
    fn boost_duration_and_expiry_format_compactly() {
        assert_eq!(format_boost_duration(0), "");
        assert_eq!(format_boost_duration(-10), "");
        assert_eq!(format_boost_duration(45), "45s");
        assert_eq!(format_boost_duration(900), "15m");
        assert_eq!(format_boost_duration(3600), "1h");
        assert_eq!(format_boost_duration(5400), "1h 30m");

        let now = 1_750_000_000;
        assert_eq!(format_boost_expiry(0, now), "");
        assert_eq!(format_boost_expiry(now, now), "Expired");
        assert_eq!(format_boost_expiry(now - 60, now), "Expired");
        assert_eq!(format_boost_expiry(now + 30, now), "<1m left");
        assert_eq!(format_boost_expiry(now + 15 * 60, now), "15m left");
        assert_eq!(format_boost_expiry(now + 5 * 3600 + 120, now), "5h left");
        assert_eq!(format_boost_expiry(now + 2 * 86_400 + 3600, now), "2d left");
    }

    #[test]
    fn boost_use_blocker_enforces_sign_in_expiry_active_and_live() {
        assert_eq!(
            boost_use_blocker(false, false, false, false),
            Some("Sign in first")
        );
        assert_eq!(boost_use_blocker(true, false, false, true), Some("Expired"));
        assert_eq!(
            boost_use_blocker(true, true, true, false),
            Some("Already active")
        );
        assert_eq!(
            boost_use_blocker(true, false, false, false),
            Some("Go live first")
        );
        assert_eq!(boost_use_blocker(true, true, false, false), None);
    }

    #[test]
    fn flatten_scene_layers_expands_nested_scenes_safely_and_applies_group_visibility() {
        let mut grp = test_layer("grp_1", 0.0, 0.0, 1920.0, 1080.0);
        grp.kind = LayerKind::Group;
        grp.visible = false;

        let mut child = test_layer("child_1", 10.0, 10.0, 400.0, 300.0);
        child.group_id = Some("grp_1".into());
        child.visible = true;

        let mut nested = test_layer("nest_1", 0.0, 0.0, 1920.0, 1080.0);
        nested.kind = LayerKind::NestedScene;
        nested.nested_scene_id = "scene_2".into();

        let mut cyclic = test_layer("cyc_1", 0.0, 0.0, 1920.0, 1080.0);
        cyclic.kind = LayerKind::NestedScene;
        cyclic.nested_scene_id = "scene_1".into();

        let sub_cam = test_layer("sub_cam", 100.0, 100.0, 320.0, 180.0);

        let scenes = vec![
            ObsScene {
                id: "scene_1".into(),
                name: "Main".into(),
                layers: vec![grp, child, nested],
            },
            ObsScene {
                id: "scene_2".into(),
                name: "Overlay".into(),
                layers: vec![sub_cam, cyclic],
            },
        ];

        let flat = flatten_scene_layers(&scenes, 0);
        assert_eq!(flat.len(), 2);
        assert_eq!(flat[0].id, "child_1");
        assert!(!flat[0].visible); // inherited hidden state from grp_1
        assert_eq!(flat[1].id, "nest_1_sub_cam");
        assert!(flat[1].visible);
    }

    #[test]
    fn audio_filter_clipboard_and_db_meter_math_preserve_obs_ranges() {
        let mut mic = test_audio_channel("m1", AudioChannelKind::Mic, "default");
        mic.ans_option = 3;
        mic.agc_option = 2;
        mic.aec_option = 1;
        mic.mono = true;
        mic.sync_offset_ms = 85;
        mic.balance = -0.25;
        mic.monitor_type = 3;

        let clip = mic.copy_filters();
        let mut dest = test_audio_channel("m2", AudioChannelKind::Speaker, "default");
        dest.paste_filters(&clip);
        assert_eq!(dest.ans_option, 3);
        assert_eq!(dest.aec_option, 1);
        assert_eq!(dest.sync_offset_ms, 85);
        assert_eq!(dest.monitor_type, 3);
        assert!((dest.balance - (-0.25)).abs() < 1e-6);

        assert!((linear_peak_to_db(0.0) - (-60.0)).abs() < 1e-5);
        assert!((linear_peak_to_db(1.0) - 0.0).abs() < 1e-5);
        assert!((db_to_meter_fraction(-60.0) - 0.0).abs() < 1e-5);
        assert!((db_to_meter_fraction(-30.0) - 0.5).abs() < 1e-5);
        assert!((db_to_meter_fraction(0.0) - 1.0).abs() < 1e-5);
    }

    #[test]
    fn visual_filter_config_serializes_bridge_json_for_all_supported_kinds() {
        let ck = VisualFilterConfig::new("f1".into(), VisualFilterKind::ChromaKey);
        let j = ck.to_bridge_json();
        assert_eq!(j["kind"], "chroma_key");
        assert_eq!(j["color"], 0x00ff00);
        assert_eq!(j["similarity"], 35.0);

        let mut cc = VisualFilterConfig::new("f2".into(), VisualFilterKind::ColorCorrection);
        cc.saturation = -50.0;
        let jc = cc.to_bridge_json();
        assert_eq!(jc["kind"], "color_correction");
        assert_eq!(jc["saturation"], -50.0);
    }

    #[test]
    fn runtime_cadence_pauses_when_minimized_and_throttles_for_eco_and_unfocused_gaming() {
        let base = RuntimePowerInput {
            minimized: false,
            focused: true,
            preview_enabled: true,
            has_visible_layers: true,
            has_audio_channels: true,
            is_live: false,
            is_recording: false,
            eco_mode: false,
            busy_or_polling: false,
        };

        // Focused offline: fluid ~60 FPS local preview
        let normal = compute_runtime_cadence(base);
        assert_eq!(normal.preview_interval_ms, Some(16));
        assert_eq!(normal.peaks_interval_ms, Some(100));
        assert!(normal.allow_mediasdk_snapshot);
        assert!(!normal.drop_preview_buffers);

        // Unfocused while live (2nd monitor gaming): fluid ~36 FPS fast GDI, zero MediaSDK GPU stalls
        let gaming = compute_runtime_cadence(RuntimePowerInput {
            focused: false,
            is_live: true,
            ..base
        });
        assert_eq!(gaming.preview_interval_ms, Some(28));
        assert_eq!(gaming.peaks_interval_ms, Some(180));
        assert!(!gaming.allow_mediasdk_snapshot);
        assert!(gaming.fast_preview_scale);
        assert_eq!(gaming.max_preview_dim, 960);

        // High 3D shader GPU usage alone must NOT trigger stress while NVENC holds steady FPS
        assert!(!is_live_stream_genuinely_stressed(
            59.0, 60, 52.0, 5800.0, 6000
        ));
        assert!(is_live_stream_genuinely_stressed(
            42.0, 60, 52.0, 5800.0, 6000
        ));
        assert!(is_live_stream_genuinely_stressed(
            59.0, 60, 95.0, 5800.0, 6000
        ));
        assert!(is_live_stream_genuinely_stressed(
            59.0, 60, 45.0, 1800.0, 6000
        ));

        // Eco mode while live: preview auto-paused and buffers dropped
        let eco_live = compute_runtime_cadence(RuntimePowerInput {
            eco_mode: true,
            is_live: true,
            ..base
        });
        assert_eq!(eco_live.preview_interval_ms, None);
        assert!(eco_live.drop_preview_buffers);
        assert!(eco_live.preview_paused_by_eco);

        // Minimized offline: 0 polling, 0 repaint, buffers dropped
        let min_idle = compute_runtime_cadence(RuntimePowerInput {
            minimized: true,
            ..base
        });
        assert_eq!(min_idle.preview_interval_ms, None);
        assert_eq!(min_idle.peaks_interval_ms, None);
        assert_eq!(min_idle.repaint_interval_ms, None);
        assert!(min_idle.drop_preview_buffers);

        // Idle offline with preview off & no audio: 0 repaint
        let idle = compute_runtime_cadence(RuntimePowerInput {
            preview_enabled: false,
            has_audio_channels: false,
            ..base
        });
        assert_eq!(idle.repaint_interval_ms, None);
        assert!(idle.drop_preview_buffers);

        // Eco preview cap keeps aspect ratio at max 640px
        assert_eq!(
            effective_preview_target_size(Some((1280, 720)), 1920, 1080, 640),
            Some((640, 360))
        );
        assert_eq!(
            effective_preview_target_size(Some((500, 281)), 1920, 1080, 640),
            Some((500, 281))
        );
    }

    #[test]
    fn default_initial_audio_channels_bind_input_and_output_to_system_default() {
        let channels = default_initial_audio_channels();
        assert_eq!(channels.len(), 2);
        assert_eq!(channels[0].kind, AudioChannelKind::Speaker);
        assert_eq!(channels[0].name, "Desktop Audio");
        assert_eq!(channels[0].device_id, DEFAULT_AUDIO_DEVICE_ID);
        assert_eq!(channels[1].kind, AudioChannelKind::Mic);
        assert_eq!(channels[1].name, "Mic/Aux");
        assert_eq!(channels[1].device_id, DEFAULT_AUDIO_DEVICE_ID);
        assert_eq!(channels[1].ans_option, 0);
        assert_eq!(channels[1].agc_option, 1);
    }

    #[test]
    fn hotkey_map_defaults_rebind_dedupes_and_roundtrips_json() {
        let mut hk = HotkeyMap::default();
        assert_eq!(
            hk.match_action("F", false, false, false),
            Some(HotkeyAction::FillSource)
        );
        assert_eq!(
            hk.match_action("D", true, false, false),
            Some(HotkeyAction::DuplicateSource)
        );
        assert_eq!(hk.get(HotkeyAction::ToggleStream), None);

        // Rebinding ToggleStream to F9 and ToggleRecord to F (conflicts with FillSource -> unbinds FillSource)
        hk.set(
            HotkeyAction::ToggleStream,
            Some(HotkeyBinding::new("F9", true, false, true)),
        );
        assert_eq!(
            hk.get(HotkeyAction::ToggleStream)
                .map(HotkeyBinding::display_label),
            Some("Ctrl+Shift+F9".to_string())
        );
        hk.set(
            HotkeyAction::ToggleRecord,
            Some(HotkeyBinding::new("F", false, false, false)),
        );
        assert_eq!(hk.get(HotkeyAction::FillSource), None);
        assert_eq!(
            hk.match_action("F", false, false, false),
            Some(HotkeyAction::ToggleRecord)
        );

        let raw = serde_json::to_string(&hk).expect("serialize");
        let parsed: HotkeyMap = serde_json::from_str(&raw).expect("deserialize");
        assert_eq!(parsed, hk);
    }

    #[test]
    fn parse_hardware_catalog_excludes_self_studio_windows_from_games_and_windows() {
        let raw = json!({
            "games": [
                { "hwnd": "1", "titleName": "TikTok LIVE Studio Lite", "executeName": "tiktok-studio-lite.exe" },
                { "hwnd": "2", "titleName": "Render Window", "executeName": "C:\\bin\\tiktok-studio-lite.exe" },
                { "hwnd": "3", "titleName": "Minecraft 1.21.4", "executeName": "javaw.exe" }
            ],
            "windows": [
                { "hwnd": "1", "titleName": "TikTok LIVE Studio Lite", "executeName": "tiktok-studio-lite.exe" },
                { "hwnd": "4", "titleName": "Discord", "executeName": "Discord.exe" }
            ]
        });
        let cat = parse_hardware_catalog(&raw);
        assert_eq!(cat.games.len(), 1);
        assert_eq!(cat.games[0].label, "[javaw.exe] Minecraft 1.21.4");
        assert_eq!(cat.windows.len(), 1);
        assert_eq!(cat.windows[0].label, "[Discord.exe] Discord");
    }

    #[test]
    fn live_feed_ingests_chat_gift_combos_follows_shares_likes_and_bounds_ring_buffer() {
        let mut feed = LiveFeedState::default();
        let batch1 = json!({
            "transport": "ws",
            "viewerCount": 42,
            "totalLikes": 120,
            "events": [
                { "kind": "chat", "msgId": "m1", "userId": "10", "username": "Raka", "text": "halo!" },
                { "kind": "chat", "msgId": "m_self", "userId": "999", "username": "Host", "text": "own echo" },
                { "kind": "gift", "msgId": "g1", "userId": "20", "username": "Nadia", "giftId": "5655", "giftName": "Rose", "count": 3, "diamonds": 3, "isCombo": true, "repeatEnd": false, "groupId": "grp1" },
                { "kind": "follow", "msgId": "f1", "userId": "30", "username": "Dika" },
                { "kind": "share", "msgId": "s1", "userId": "31", "username": "Budi" },
                { "kind": "like", "msgId": "l1", "userId": "32", "username": "Sari", "count": 10, "totalLikes": 130 },
                { "kind": "like", "msgId": "l2", "userId": "32", "username": "Sari", "count": 5, "totalLikes": 135 }
            ]
        });
        assert_eq!(feed.ingest_im_events(&batch1, "999"), 5);
        assert_eq!(feed.viewer_count, 42);
        assert_eq!(feed.total_likes, 135);
        assert_eq!(feed.total_diamonds, 3);
        assert_eq!(feed.follow_count, 1);
        assert_eq!(feed.share_count, 1);

        // Gift combo continuation merges in-place and adds only delta diamonds
        let batch2 = json!({
            "transport": "ws",
            "events": [
                { "kind": "gift", "msgId": "g2", "userId": "20", "username": "Nadia", "giftId": "5655", "giftName": "Rose", "count": 10, "diamonds": 10, "isCombo": true, "repeatEnd": true, "groupId": "grp1" }
            ]
        });
        assert_eq!(feed.ingest_im_events(&batch2, "999"), 0);
        assert_eq!(feed.total_diamonds, 10);
        let gift_item = feed
            .items
            .iter()
            .find(|i| i.kind == LiveFeedKind::Gift)
            .unwrap();
        assert_eq!(gift_item.count, 10);
        assert!(gift_item.repeat_end);

        // Ring buffer caps at MAX_LIVE_FEED_ITEMS
        for idx in 0..(MAX_LIVE_FEED_ITEMS + 25) {
            feed.push_host_chat("Host", "", &format!("msg {idx}"));
        }
        assert_eq!(feed.items.len(), MAX_LIVE_FEED_ITEMS);
        assert_eq!(format_compact_count(950), "950");
        assert_eq!(format_compact_count(2_450), "2.5K");
        assert_eq!(format_compact_count(1_250_000), "1.2M");
    }

    #[test]
    fn runtime_layer_resize_reframes_fit_and_fill_but_preserves_custom_pip() {
        let mut fit_game = test_layer("g1", 0.0, 0.0, 1280.0, 720.0);
        fit_game.kind = LayerKind::Game;
        fit_game.source_width = 854.0;
        fit_game.source_height = 480.0;
        fit_game.fit_to_canvas(1280.0, 720.0);
        // 854/480 = 1.7792 -> height rounds to 719 on 1280x720 (centered at y=1)
        assert_eq!(
            (fit_game.x, fit_game.y, fit_game.width, fit_game.height),
            (0.0, 1.0, 1280.0, 719.0)
        );

        // Minecraft maximizes from 854x480 -> 1920x1009 (windowed maximized)
        let (src_chg, geom_chg) =
            apply_runtime_layer_resize(&mut fit_game, 1920.0, 1009.0, 1280.0, 720.0);
        assert!(src_chg);
        assert!(geom_chg);
        assert_eq!(
            (fit_game.source_width, fit_game.source_height),
            (1920.0, 1009.0)
        );
        assert_eq!(
            (fit_game.x, fit_game.y, fit_game.width, fit_game.height),
            (0.0, 24.0, 1280.0, 673.0)
        );

        // Minecraft enters F11 fullscreen 1920x1080 -> snaps cleanly back to 1280x720
        let (src_chg2, geom_chg2) =
            apply_runtime_layer_resize(&mut fit_game, 1920.0, 1080.0, 1280.0, 720.0);
        assert!(src_chg2);
        assert!(geom_chg2);
        assert_eq!(
            (fit_game.x, fit_game.y, fit_game.width, fit_game.height),
            (0.0, 0.0, 1280.0, 720.0)
        );

        // Fill-mode layer (ultrawide 1000x448 > 8.5% delta) recomputes symmetric crop cleanly
        let mut fill_game = test_layer("g2", 0.0, 0.0, 1280.0, 720.0);
        fill_game.kind = LayerKind::Game;
        fill_game.source_width = 1000.0;
        fill_game.source_height = 448.0;
        fill_game.fill_to_canvas(1280.0, 720.0);
        assert!(fill_game.crop_left > 20.0);
        let (f_src, f_geom) =
            apply_runtime_layer_resize(&mut fill_game, 1920.0, 1080.0, 1280.0, 720.0);
        assert!(f_src);
        assert!(f_geom);
        assert_eq!((fill_game.crop_left, fill_game.crop_right), (0.0, 0.0));
        assert_eq!((fill_game.width, fill_game.height), (1280.0, 720.0));

        // Custom PiP box keeps its exact screen placement on source resize
        let mut pip_game = test_layer("g3", 820.0, 430.0, 400.0, 225.0);
        pip_game.kind = LayerKind::Game;
        pip_game.source_width = 854.0;
        pip_game.source_height = 480.0;
        let (p_src, p_geom) =
            apply_runtime_layer_resize(&mut pip_game, 1920.0, 1080.0, 1280.0, 720.0);
        assert!(p_src);
        assert!(!p_geom);
        assert_eq!(
            (pip_game.x, pip_game.y, pip_game.width, pip_game.height),
            (820.0, 430.0, 400.0, 225.0)
        );
    }

    #[test]
    fn stream_sync_monitor_sheds_bitrate_on_mild_delay_and_resyncs_on_severe_backlog_or_drop() {
        let mut mon = StreamSyncMonitor::default();
        // Normal low delay: no action
        assert_eq!(
            mon.evaluate(true, 300, 3500.0, 60.0, 60, ""),
            StreamSyncAction::None
        );
        // Mild delay >= 1500ms: immediately shed ABR offset to drain queue
        assert_eq!(
            mon.evaluate(true, 1800, 2200.0, 60.0, 60, ""),
            StreamSyncAction::SetAbrOffset(-600)
        );
        // Once queue drains < 800ms: restore full ABR target (offset 0)
        assert_eq!(
            mon.evaluate(true, 500, 3400.0, 60.0, 60, ""),
            StreamSyncAction::SetAbrOffset(0)
        );
        // Sustained severe backlog >= 4000ms for 2 consecutive ticks triggers full stream resync
        assert_eq!(
            mon.evaluate(true, 4500, 900.0, 60.0, 60, ""),
            StreamSyncAction::SetAbrOffset(-600)
        );
        assert!(matches!(
            mon.evaluate(true, 4800, 700.0, 60.0, 60, ""),
            StreamSyncAction::ResyncStream { delay_ms: 4800, .. }
        ));
        mon.record_resync_attempt(true);

        // Cooldown prevents thrashing immediately after resync
        assert_eq!(
            mon.evaluate(true, 7500, 500.0, 60.0, 5, ""),
            StreamSyncAction::SetAbrOffset(-600)
        );

        // Transient RTMP disconnect auto-resyncs on same room while under retry cap
        assert!(matches!(
            mon.evaluate(false, 0, 0.0, 0.0, 30, "network timeout"),
            StreamSyncAction::ResyncStream { .. }
        ));
    }

    #[test]
    fn transition_composite_handles_cut_fade_fade_to_color_slide_and_swipe() {
        let stage = Rect::from_min_size(Pos2::new(100.0, 50.0), Vec2::new(800.0, 450.0));

        // Cut snaps immediately to incoming scene
        let cut = compute_transition_composite(stage, SceneTransitionKind::Cut, 0, [0; 4], 0.25);
        assert!(cut.from.is_none());
        assert_eq!(cut.to.unwrap().rect, stage);

        // Fade cross-dissolves smoothly at midpoint (0.5 -> alpha 0.5)
        let fade = compute_transition_composite(stage, SceneTransitionKind::Fade, 0, [0; 4], 0.5);
        assert_eq!(fade.from.unwrap().alpha, 1.0);
        assert!((fade.to.unwrap().alpha - 0.5).abs() < 1e-4);

        // FadeToColor dips through chosen RGB color at 0.5
        let col = [24, 120, 240, 255];
        let dip_in =
            compute_transition_composite(stage, SceneTransitionKind::FadeToColor, 0, col, 0.25);
        assert!(dip_in.from.is_some() && dip_in.to.is_none());
        let (rgb1, a1) = dip_in.overlay_color.unwrap();
        assert_eq!(rgb1, [24, 120, 240]);
        assert!((a1 - 0.5).abs() < 1e-4);

        let dip_out =
            compute_transition_composite(stage, SceneTransitionKind::FadeToColor, 0, col, 0.75);
        assert!(dip_out.from.is_none() && dip_out.to.is_some());
        let (rgb2, a2) = dip_out.overlay_color.unwrap();
        assert_eq!(rgb2, [24, 120, 240]);
        assert!((a2 - 0.5).abs() < 1e-4);

        // Slide Left keeps outgoing right edge welded to incoming left edge with zero gap
        let slide = compute_transition_composite(stage, SceneTransitionKind::Slide, 0, [0; 4], 0.5);
        let f_r = slide.from.unwrap().rect;
        let t_r = slide.to.unwrap().rect;
        assert!((f_r.max.x - t_r.min.x).abs() < 1e-3);
        assert!((t_r.min.x - (stage.min.x + 400.0)).abs() < 1e-3);

        // Swipe Right reveals left half with matching UV [0.0..0.5]
        let swipe = compute_transition_composite(stage, SceneTransitionKind::Swipe, 1, [0; 4], 0.5);
        let sw_to = swipe.to.unwrap();
        assert!((sw_to.rect.width() - 400.0).abs() < 1e-3);
        assert!((sw_to.uv.min.x - 0.0).abs() < 1e-4);
        assert!((sw_to.uv.max.x - 0.5).abs() < 1e-4);
    }

    #[test]
    fn sanitize_browser_layer_id_matches_js_vectors_and_builds_latest_path() {
        // Identical vectors are asserted in `bridge/test/browser.test.js`
        // against `sanitizeBrowserLayerId` in `bridge/app/protocol_core.js`.
        let astral_long = "🔥".repeat(52);
        let underscores_48 = "_".repeat(48);
        let cases: Vec<(&str, &str)> = vec![
            ("browser_1797001119943_1", "browser_1797001119943_1"),
            ("my-overlay_01", "my-overlay_01"),
            ("layer with spaces", "layer_with_spaces"),
            ("héllo 世界 🚀 123", "h_llo______123"),
            ("", "browser"),
            ("   ", "___"),
            ("../evil/path?a=1&b=2", "___evil_path_a_1_b_2"),
            (
                "abcdefghijklmnopqrstuvwxyz0123456789_ABCDEFGHIJKLMNOPQRST",
                "abcdefghijklmnopqrstuvwxyz0123456789_ABCDEFGHIJK",
            ),
            (astral_long.as_str(), underscores_48.as_str()),
        ];

        for (input, expected) in cases {
            assert_eq!(
                sanitize_browser_layer_id(input),
                expected,
                "mismatch for input {input:?}"
            );
        }

        let ud = std::path::Path::new("custom_userdata");
        let p = browser_frame_latest_path(ud, "layer with spaces");
        assert_eq!(
            p,
            ud.join("browser_frames")
                .join("browser_layer_with_spaces_latest.png")
        );

        let browser = ObsLayer {
            id: "browser_1".into(),
            kind: LayerKind::Browser,
            image_path: "C:\\stale\\abs.png".into(),
            ..ObsLayer::default()
        };
        assert_eq!(browser.to_bridge_json()["imagePath"], "");

        let img = ObsLayer {
            id: "img_1".into(),
            kind: LayerKind::Image,
            image_path: "C:\\art\\logo.png".into(),
            ..ObsLayer::default()
        };
        assert_eq!(img.to_bridge_json()["imagePath"], "C:\\art\\logo.png");
    }

    #[test]
    fn default_browser_source_dimensions_matches_canvas_orientation() {
        assert_eq!(default_browser_source_dimensions(1080, 1920), (1080, 1920));
        assert_eq!(default_browser_source_dimensions(720, 1280), (1080, 1920));
        assert_eq!(default_browser_source_dimensions(1920, 1080), (800, 600));
        assert_eq!(default_browser_source_dimensions(1080, 1080), (800, 600));
    }

    #[test]
    fn browser_auto_fit_trims_transparent_margins_and_expands_monotonically() {
        let mut layer = ObsLayer {
            id: "browser_1".into(),
            kind: LayerKind::Browser,
            x: 100.0,
            y: 50.0,
            width: 800.0,
            height: 600.0,
            source_width: 800.0,
            source_height: 600.0,
            payload: json!({ "url": "https://sociabuzz.com/test" }),
            ..ObsLayer::default()
        };

        // Thin loading bar (<24px tall) must not prematurely shrink the box
        let bar = BrowserContentBounds {
            layer_id: "browser_1".into(),
            img_w: 800,
            img_h: 600,
            min_x: 120,
            min_y: 315,
            max_x: 680,
            max_y: 320,
        };
        assert!(!apply_browser_auto_fit_bounds(&mut layer, &bar));
        assert_eq!(layer.crop_left, 0.0);

        // First real Mediashare frame [120..680, 0..410] trims margins with 8px padding
        // while keeping visible content pixel-locked at canvas x=220..780, y=50..460
        let media = BrowserContentBounds {
            layer_id: "browser_1".into(),
            img_w: 800,
            img_h: 600,
            min_x: 120,
            min_y: 0,
            max_x: 680,
            max_y: 410,
        };
        assert!(apply_browser_auto_fit_bounds(&mut layer, &media));
        assert_eq!(layer.crop_left, 112.0);
        assert_eq!(layer.crop_top, 0.0);
        assert_eq!(layer.crop_right, 112.0);
        assert_eq!(layer.crop_bottom, 182.0);
        assert_eq!(layer.x, 212.0);
        assert_eq!(layer.y, 50.0);
        assert_eq!(layer.width, 576.0);
        assert_eq!(layer.height, 418.0);

        // Smaller subsequent frame must NOT shrink or jitter
        let smaller = BrowserContentBounds {
            layer_id: "browser_1".into(),
            img_w: 800,
            img_h: 600,
            min_x: 200,
            min_y: 40,
            max_x: 600,
            max_y: 300,
        };
        assert!(!apply_browser_auto_fit_bounds(&mut layer, &smaller));

        // User resizes layer to 50% scale; a taller message arriving later must expand
        // crop_bottom while keeping top anchor and 0.5x pixel scale intact
        layer.width = 288.0;
        layer.height = 209.0;
        let taller = BrowserContentBounds {
            layer_id: "browser_1".into(),
            img_w: 800,
            img_h: 600,
            min_x: 120,
            min_y: 0,
            max_x: 680,
            max_y: 470,
        };
        assert!(apply_browser_auto_fit_bounds(&mut layer, &taller));
        assert_eq!(layer.crop_bottom, 122.0);
        assert_eq!(layer.y, 50.0);
        assert_eq!(layer.height, 239.0);

        // Reset restores uncropped dimensions at the same 0.5x scale
        assert!(reset_layer_crop_preserving_visual_position(&mut layer));
        assert_eq!(layer.crop_left, 0.0);
        assert_eq!(layer.crop_bottom, 0.0);
        assert_eq!(layer.width, 400.0);
        assert_eq!(layer.height, 300.0);

        // Disabled autoFitBounds skips adjustments
        layer.payload["autoFitBounds"] = json!(false);
        assert!(!apply_browser_auto_fit_bounds(&mut layer, &media));
    }

    #[test]
    fn fill_stretch_fit_and_profile_heal_uncrop_maximized_game_sources() {
        // Maximized windowed Minecraft (1920x1009 on 1920x1080) fills full-canvas with zero crop.
        let mut mc = test_layer("mc", 0.0, 0.0, 1920.0, 1009.0);
        mc.kind = LayerKind::Game;
        mc.fill_to_canvas(1920.0, 1080.0);
        assert_eq!(
            (mc.x, mc.y, mc.width, mc.height),
            (0.0, 0.0, 1920.0, 1080.0)
        );
        assert_eq!(
            (mc.crop_left, mc.crop_top, mc.crop_right, mc.crop_bottom),
            (0.0, 0.0, 0.0, 0.0)
        );

        // Runtime resize from maximized (1920x1009) to fullscreen (1920x1080) keeps full-canvas Fill.
        let (src_changed, _geom_changed) =
            apply_runtime_layer_resize(&mut mc, 1920.0, 1080.0, 1920.0, 1080.0);
        assert!(src_changed);
        assert_eq!(
            (mc.x, mc.y, mc.width, mc.height),
            (0.0, 0.0, 1920.0, 1080.0)
        );
        assert_eq!((mc.crop_left, mc.crop_right), (0.0, 0.0));

        // Switching from Fill (ultrawide 2560x1080 with 320px side crops) to Stretch clears crops.
        let mut wide = test_layer("wide", 0.0, 0.0, 2560.0, 1080.0);
        wide.fill_to_canvas(1920.0, 1080.0);
        assert_eq!((wide.crop_left, wide.crop_right), (320.0, 320.0));
        wide.stretch_to_canvas(1920.0, 1080.0);
        assert_eq!(
            (
                wide.crop_left,
                wide.crop_top,
                wide.crop_right,
                wide.crop_bottom
            ),
            (0.0, 0.0, 0.0, 0.0)
        );

        // Switching from Fill to Fit clears symmetric Fill crop so the full frame is shown.
        wide.fill_to_canvas(1920.0, 1080.0);
        assert_eq!((wide.crop_left, wide.crop_right), (320.0, 320.0));
        wide.fit_to_canvas(1920.0, 1080.0);
        assert_eq!((wide.crop_left, wide.crop_right), (0.0, 0.0));
        assert_eq!((wide.width, wide.height), (1920.0, 810.0));

        // Fit preserves an intentional asymmetric manual crop.
        let mut manual = test_layer("manual", 0.0, 0.0, 1920.0, 1080.0);
        manual.crop_left = 120.0;
        manual.fit_to_canvas(1920.0, 1080.0);
        assert_eq!(manual.crop_left, 120.0);

        // Healing a saved legacy profile uncrops maximized 1920x1009 Minecraft while sparing 21:9.
        let mut saved_mc = test_layer("saved_mc", 0.0, 0.0, 1920.0, 1080.0);
        saved_mc.kind = LayerKind::Game;
        saved_mc.source_width = 1920.0;
        saved_mc.source_height = 1009.0;
        saved_mc.crop_left = 63.111084;
        saved_mc.crop_right = 63.111084;
        assert!(saved_mc.heal_stale_maximized_fill_crop(1920.0, 1080.0));
        assert_eq!((saved_mc.crop_left, saved_mc.crop_right), (0.0, 0.0));

        let mut saved_wide = test_layer("saved_wide", 0.0, 0.0, 1920.0, 1080.0);
        saved_wide.kind = LayerKind::Game;
        saved_wide.source_width = 2560.0;
        saved_wide.source_height = 1080.0;
        saved_wide.crop_left = 320.0;
        saved_wide.crop_right = 320.0;
        assert!(!saved_wide.heal_stale_maximized_fill_crop(1920.0, 1080.0));
        assert_eq!(
            (saved_wide.crop_left, saved_wide.crop_right),
            (320.0, 320.0)
        );
    }
}
