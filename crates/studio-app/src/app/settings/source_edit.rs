use super::*;

impl StudioLiteApp {
    pub(in crate::app) fn ui_modal_edit_source(&mut self, ctx: &egui::Context) {
        let Some(edit_id) = self.edit_source_layer_id.clone() else {
            return;
        };
        let mut open = true;
        let mut trigger_full_sync = false;
        let mut trigger_transform_only = None;
        let mut trigger_regen_asset = false;
        let mut browse_for_layer = None;
        let mut browse_media_for_layer = None;
        let mut browse_slideshow_for_layer = None;
        let mut refresh_browser_for_layer: Option<String> = None;
        let mut test_alert_kind_props: Option<LiveFeedKind> = None;
        let mut pick_alert_sound_props: Option<LiveFeedKind> = None;
        let mut pick_alert_bg_img_props = false;
        let mut clear_alert_bg_img_props = false;
        let mut alert_feed_modified = false;
        let mut clicked_done_props = false;
        let mut alert_feed_settings = self.profile.live_feed_settings.clone();
        let mut browser_url_draft = self
            .edit_browser_url_draft
            .take()
            .filter(|(lid, _)| lid == &edit_id)
            .map(|(_, draft)| draft);
        let is_alert_layer = self
            .active_scene()
            .layers
            .iter()
            .any(|l| l.id == edit_id && l.kind == LayerKind::AlertBox);

        // The properties window can cover the entire canvas. Show the actual generated card here too.
        let preview_file = self
            .test_alert
            .as_ref()
            .filter(|(id, _, _)| id == &edit_id)
            .and_then(|_| self.active_scene().layers.iter().find(|l| l.id == edit_id))
            .map(|l| l.image_path.as_str());
        if let Some(path) = preview_file {
            if self
                .alert_preview_texture
                .as_ref()
                .is_none_or(|(key, _)| key != path)
            {
                self.alert_preview_texture = load_image_file_to_color_image(Path::new(path), None)
                    .map(|image| {
                        (
                            path.to_owned(),
                            ctx.load_texture("alert_test_preview", image, TextureOptions::LINEAR),
                        )
                    });
            }
        } else {
            self.alert_preview_texture = None;
        }
        let preview_texture = self.alert_preview_texture.as_ref().map(|(_, tex)| tex.id());
        let catalog_snapshot = self.catalog.clone();
        let all_scenes_snap: Vec<(String, String)> = self
            .profile
            .scenes
            .iter()
            .map(|s| (s.id.clone(), s.name.clone()))
            .collect();
        let cur_scene_id = self.active_scene().id.clone();
        let groups_snap: Vec<(String, String)> = self
            .active_scene()
            .layers
            .iter()
            .filter(|l| l.kind == LayerKind::Group && l.id != edit_id)
            .map(|l| (l.id.clone(), l.name.clone()))
            .collect();
        show_studio_modal(
            ctx,
            "obs_edit_source_modal",
            if is_alert_layer {
                "Alert Box Properties"
            } else {
                "Source Properties"
            },
            Some(if is_alert_layer {
                ObsIcon::AlertBox
            } else {
                ObsIcon::Gear
            }),
            if is_alert_layer { 840.0 } else { 440.0 },
            &mut open,
            |ui, inner_w| {
                let Some(layer) = self
                    .active_scene_mut()
                    .layers
                    .iter_mut()
                    .find(|l| l.id == edit_id)
                else {
                    return;
                };

                ui.label(RichText::new("Name").color(TEXT_SECONDARY).size(11.5));
                if ui
                    .add(
                        egui::TextEdit::singleline(&mut layer.name)
                            .desired_width(inner_w)
                            .margin(Margin::symmetric(8, 6)),
                    )
                    .changed()
                {
                    trigger_transform_only = Some(layer.clone());
                }
                ui.add_space(4.0);
                ui.separator();

                match layer.kind {
                    LayerKind::ViewerWishes => unreachable!("Viewer Wishes has its own editor"),
                    LayerKind::Monitor => {
                        let cur_lbl = catalog_snapshot
                            .monitors
                            .iter()
                            .find(|m| m.key == layer.source_key)
                            .map_or(layer.source_key.as_str(), |m| m.label.as_str());
                        ui.label(RichText::new("Display").color(TEXT_SECONDARY).size(12.0));
                        egui::ComboBox::from_id_salt("edit_mon_combo")
                            .selected_text(cur_lbl)
                            .width(360.0)
                            .show_ui(ui, |ui| {
                                for m in &catalog_snapshot.monitors {
                                    if ui
                                        .selectable_label(layer.source_key == m.key, &m.label)
                                        .clicked()
                                    {
                                        layer.source_key = m.key.clone();
                                        layer.payload = m.payload.clone();
                                        layer.source_width = m.source_width;
                                        layer.source_height = m.source_height;
                                        trigger_full_sync = true;
                                    }
                                }
                            });
                        if ui.checkbox(&mut layer.show_cursor, "Show Cursor").changed() {
                            trigger_full_sync = true;
                        }
                    }
                    LayerKind::Game => {
                        let cur_lbl = catalog_snapshot
                            .games
                            .iter()
                            .find(|g| g.key == layer.source_key)
                            .map_or(layer.name.as_str(), |g| g.label.as_str());
                        ui.label(RichText::new("Game").color(TEXT_SECONDARY).size(12.0));
                        egui::ComboBox::from_id_salt("edit_game_combo")
                            .selected_text(cur_lbl)
                            .width(360.0)
                            .show_ui(ui, |ui| {
                                for g in &catalog_snapshot.games {
                                    if ui
                                        .selectable_label(layer.source_key == g.key, &g.label)
                                        .clicked()
                                    {
                                        layer.source_key = g.key.clone();
                                        layer.payload = g.payload.clone();
                                        layer.source_width = g.source_width;
                                        layer.source_height = g.source_height;
                                        trigger_full_sync = true;
                                    }
                                }
                            });
                        if ui
                            .checkbox(&mut layer.forbid_game_inject, "Anti-Cheat Safe")
                            .changed()
                        {
                            trigger_full_sync = true;
                        }
                    }
                    LayerKind::Window => {
                        let cur_lbl = catalog_snapshot
                            .windows
                            .iter()
                            .find(|w| w.key == layer.source_key)
                            .map_or(layer.name.as_str(), |w| w.label.as_str());
                        ui.label(RichText::new("Window").color(TEXT_SECONDARY).size(12.0));
                        egui::ComboBox::from_id_salt("edit_win_combo")
                            .selected_text(cur_lbl)
                            .width(360.0)
                            .show_ui(ui, |ui| {
                                for w in &catalog_snapshot.windows {
                                    if ui
                                        .selectable_label(layer.source_key == w.key, &w.label)
                                        .clicked()
                                    {
                                        layer.source_key = w.key.clone();
                                        layer.payload = w.payload.clone();
                                        layer.source_width = w.source_width;
                                        layer.source_height = w.source_height;
                                        trigger_full_sync = true;
                                    }
                                }
                            });
                        if ui
                            .checkbox(&mut layer.force_winrt, "Window Capture Compatibility")
                            .changed()
                        {
                            trigger_full_sync = true;
                        }
                    }
                    LayerKind::Camera => {
                        let cur_lbl = catalog_snapshot
                            .cameras
                            .iter()
                            .find(|c| c.key == layer.source_key)
                            .map_or(layer.name.as_str(), |c| c.label.as_str());
                        ui.label(RichText::new("Camera").color(TEXT_SECONDARY).size(12.0));
                        egui::ComboBox::from_id_salt("edit_cam_combo")
                            .selected_text(cur_lbl)
                            .width(360.0)
                            .show_ui(ui, |ui| {
                                for c in &catalog_snapshot.cameras {
                                    if ui
                                        .selectable_label(layer.source_key == c.key, &c.label)
                                        .clicked()
                                    {
                                        layer.source_key = c.key.clone();
                                        layer.payload = c.payload.clone();
                                        trigger_full_sync = true;
                                    }
                                }
                            });
                        ui.small("The closest mode supported by your camera will be used.");
                        camera_privacy_hint(ui);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Resolution").color(TEXT_SECONDARY).size(12.0));
                            if ui
                                .add(
                                    egui::DragValue::new(&mut layer.source_width)
                                        .range(320.0..=3840.0)
                                        .fixed_decimals(0),
                                )
                                .changed()
                            {
                                trigger_full_sync = true;
                            }
                            ui.label("x");
                            if ui
                                .add(
                                    egui::DragValue::new(&mut layer.source_height)
                                        .range(240.0..=2160.0)
                                        .fixed_decimals(0),
                                )
                                .changed()
                            {
                                trigger_full_sync = true;
                            }
                            ui.label(RichText::new("FPS").color(TEXT_SECONDARY).size(12.0));
                            if ui
                                .add(egui::DragValue::new(&mut layer.camera_fps).range(15..=60))
                                .changed()
                            {
                                trigger_full_sync = true;
                            }
                        });
                    }
                    LayerKind::Browser => {
                        let committed_url = layer
                            .payload
                            .get("url")
                            .and_then(Value::as_str)
                            .unwrap_or(layer.source_key.as_str())
                            .to_string();
                        let draft_url =
                            browser_url_draft.get_or_insert_with(|| committed_url.clone());
                        let mut cur_muted = layer
                            .payload
                            .get("muted")
                            .and_then(Value::as_bool)
                            .unwrap_or(false);
                        let mut cur_auto_fit = browser_auto_fit_enabled(layer);
                        let mut cur_css = layer
                            .payload
                            .get("customCss")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string();
                        let mut cur_w = (layer.source_width.round() as u32).clamp(160, 1920);
                        let mut cur_h = (layer.source_height.round() as u32).clamp(90, 1920);
                        let prev_w = cur_w;
                        let prev_h = cur_h;
                        let mut other_changed = false;
                        let mut auto_fit_toggled = false;
                        let mut reset_border_clicked = false;

                        ui.label(RichText::new("URL").color(TEXT_SECONDARY).size(12.0));
                        let url_resp = ui.add(
                            egui::TextEdit::singleline(draft_url)
                                .desired_width(inner_w)
                                .margin(Margin::symmetric(8, 5)),
                        );
                        let url_commit_requested = url_resp.lost_focus()
                            || (url_resp.has_focus()
                                && ui.input(|i| i.key_pressed(egui::Key::Enter)));
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.label("Width");
                            if ui
                                .add(
                                    egui::DragValue::new(&mut cur_w)
                                        .range(160..=1920)
                                        .suffix(" px"),
                                )
                                .changed()
                            {
                                other_changed = true;
                            }
                            ui.label("Height");
                            if ui
                                .add(
                                    egui::DragValue::new(&mut cur_h)
                                        .range(90..=1920)
                                        .suffix(" px"),
                                )
                                .changed()
                            {
                                other_changed = true;
                            }
                            ui.label("FPS");
                            if ui
                                .add(egui::DragValue::new(&mut layer.camera_fps).range(5..=30))
                                .changed()
                            {
                                other_changed = true;
                            }
                        });
                        ui.horizontal(|ui| {
                            if ui.checkbox(&mut cur_muted, "Mute browser audio").changed() {
                                other_changed = true;
                            }
                            if ui
                                .checkbox(&mut cur_auto_fit, "Auto-fit border to content")
                                .changed()
                            {
                                auto_fit_toggled = true;
                            }
                        });
                        ui.label(
                            RichText::new("Custom CSS (optional)")
                                .color(TEXT_SECONDARY)
                                .size(11.5),
                        );
                        if ui
                            .add(
                                egui::TextEdit::multiline(&mut cur_css)
                                    .desired_rows(2)
                                    .desired_width(inner_w),
                            )
                            .changed()
                        {
                            other_changed = true;
                        }
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            if ui.button("Refresh Cache").clicked() {
                                refresh_browser_for_layer = Some(layer.id.clone());
                            }
                            if ui.button("Reset Border").clicked() {
                                reset_border_clicked = true;
                            }
                        });
                        let trimmed_draft = draft_url.trim().to_string();
                        let url_changed = url_commit_requested && trimmed_draft != committed_url;
                        let dims_changed = cur_w != prev_w || cur_h != prev_h;
                        if reset_border_clicked {
                            cur_auto_fit = true;
                            reset_layer_crop_preserving_visual_position(layer);
                            if let Some(obj) = layer.payload.as_object_mut() {
                                obj.insert("autoFitBounds".into(), json!(true));
                            }
                            trigger_transform_only = Some(layer.clone());
                        } else if auto_fit_toggled && !url_changed && !other_changed {
                            if let Some(obj) = layer.payload.as_object_mut() {
                                obj.insert("autoFitBounds".into(), json!(cur_auto_fit));
                            }
                            if cur_auto_fit {
                                reset_layer_crop_preserving_visual_position(layer);
                            }
                            trigger_transform_only = Some(layer.clone());
                        }
                        if url_changed || other_changed {
                            let effective_url = if url_changed {
                                trimmed_draft
                            } else {
                                committed_url
                            };
                            if (url_changed || dims_changed) && cur_auto_fit {
                                reset_layer_crop_preserving_visual_position(layer);
                            }
                            layer.source_key = effective_url.clone();
                            layer.source_width = cur_w as f32;
                            layer.source_height = cur_h as f32;
                            layer.payload = json!({
                                "url": effective_url,
                                "muted": cur_muted,
                                "customCss": cur_css,
                                "autoFitBounds": cur_auto_fit,
                            });
                            trigger_full_sync = true;
                        }
                    }
                    LayerKind::AlertBox => {
                        let col_w = ((inner_w - 20.0) * 0.5).max(340.0);
                        ui.horizontal_top(|ui| {
                            // LEFT COLUMN: Events & Display + Alert Audio (Follow / Gift / Share)
                            ui.vertical(|ui| {
                                ui.set_width(col_w);
                                ui.spacing_mut().item_spacing.y = 6.0;
                                ui.label(RichText::new("Events & Display").strong().size(12.0));
                                ui.horizontal(|ui| {
                                    if ui
                                        .checkbox(&mut layer.alert_show_follow, "Follow")
                                        .changed()
                                    {
                                        trigger_regen_asset = true;
                                    }
                                    if ui.checkbox(&mut layer.alert_show_gift, "Gift").changed() {
                                        trigger_regen_asset = true;
                                    }
                                    if ui.checkbox(&mut layer.alert_show_share, "Share").changed() {
                                        trigger_regen_asset = true;
                                    }
                                    ui.add_space(6.0);
                                    ui.label("Duration");
                                    if ui
                                        .add(
                                            egui::DragValue::new(&mut layer.alert_duration_sec)
                                                .range(2.0..=15.0)
                                                .speed(0.5)
                                                .suffix(" s"),
                                        )
                                        .changed()
                                    {
                                        trigger_regen_asset = true;
                                    }
                                });
                                ui.horizontal(|ui| {
                                    if ui
                                        .checkbox(&mut layer.alert_light_card, "Light card")
                                        .changed()
                                    {
                                        trigger_regen_asset = true;
                                    }
                                    if ui
                                        .checkbox(
                                            &mut layer.alert_preview_always,
                                            "Keep preview visible (for positioning)",
                                        )
                                        .changed()
                                    {
                                        trigger_regen_asset = true;
                                    }
                                });

                                ui.separator();
                                if ui
                                    .checkbox(
                                        &mut alert_feed_settings.sound_enabled,
                                        RichText::new("Alert Audio (Follow / Gift / Share)")
                                            .strong()
                                            .size(12.0),
                                    )
                                    .changed()
                                {
                                    alert_feed_modified = true;
                                }
                                for (kind, title, default_desc) in [
                                    (LiveFeedKind::Follow, "Follow", "TikTok OG (ding.wav)"),
                                    (LiveFeedKind::Gift, "Gift", "TikTok OG (coins.wav)"),
                                    (LiveFeedKind::Share, "Share", "Studio Share Chime"),
                                ] {
                                    egui::Frame::new()
                                        .fill(BG_STAGE)
                                        .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                                        .corner_radius(CornerRadius::same(4))
                                        .inner_margin(Margin::symmetric(8, 5))
                                        .show(ui, |ui| {
                                            ui.horizontal(|ui| {
                                                let en_ref = match kind {
                                                    LiveFeedKind::Follow => {
                                                        &mut alert_feed_settings.sound_follow
                                                    }
                                                    LiveFeedKind::Gift => {
                                                        &mut alert_feed_settings.sound_gift
                                                    }
                                                    _ => &mut alert_feed_settings.sound_share,
                                                };
                                                if ui
                                                    .checkbox(en_ref, RichText::new(title).strong())
                                                    .changed()
                                                {
                                                    alert_feed_modified = true;
                                                }
                                                let cur_custom = alert_feed_settings
                                                    .custom_sound_for(kind)
                                                    .to_string();
                                                let file_lbl = if cur_custom.is_empty() {
                                                    default_desc.to_string()
                                                } else {
                                                    Path::new(&cur_custom)
                                                        .file_name()
                                                        .and_then(|n| n.to_str())
                                                        .unwrap_or(cur_custom.as_str())
                                                        .to_string()
                                                };
                                                ui.label(
                                                    RichText::new(file_lbl)
                                                        .color(TEXT_MUTED)
                                                        .size(10.5),
                                                );
                                                ui.with_layout(
                                                    Layout::right_to_left(Align::Center),
                                                    |ui| {
                                                        if !cur_custom.is_empty()
                                                            && ui.small_button("Reset").clicked()
                                                        {
                                                            match kind {
                                                                LiveFeedKind::Follow => {
                                                                    alert_feed_settings
                                                                        .custom_sound_follow
                                                                        .clear();
                                                                }
                                                                LiveFeedKind::Gift => {
                                                                    alert_feed_settings
                                                                        .custom_sound_gift
                                                                        .clear();
                                                                }
                                                                _ => {
                                                                    alert_feed_settings
                                                                        .custom_sound_share
                                                                        .clear();
                                                                }
                                                            }
                                                            alert_feed_modified = true;
                                                        }
                                                        if ui.small_button("Import...").clicked() {
                                                            pick_alert_sound_props = Some(kind);
                                                        }
                                                        if ui.small_button("Test").clicked() {
                                                            test_alert_kind_props = Some(kind);
                                                        }
                                                    },
                                                );
                                            });
                                        });
                                }
                            });

                            ui.separator();

                            // RIGHT COLUMN: Alert Background (Image/Color) + Custom Code (CSS) + Test buttons
                            ui.vertical(|ui| {
                                ui.set_width(col_w);
                                ui.spacing_mut().item_spacing.y = 6.0;
                                ui.label(
                                    RichText::new("Alert Background (PNG / JPG / WEBP / GIF or Color)")
                                        .strong()
                                        .size(12.0),
                                );
                                ui.horizontal(|ui| {
                                    let cur_bg = alert_feed_settings
                                        .alert_bg_image_path
                                        .trim()
                                        .to_string();
                                    let bg_lbl = if cur_bg.is_empty() {
                                        "Image: None (use theme)".to_string()
                                    } else {
                                        let base = Path::new(&cur_bg)
                                            .file_name()
                                            .and_then(|n| n.to_str())
                                            .unwrap_or(cur_bg.as_str());
                                        format!("Image: {base}")
                                    };
                                    ui.label(
                                        RichText::new(bg_lbl).color(TEXT_SECONDARY).size(11.0),
                                    );
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if !cur_bg.is_empty()
                                            && ui.small_button("Clear").clicked()
                                        {
                                            alert_feed_settings.alert_bg_image_path.clear();
                                            clear_alert_bg_img_props = true;
                                            alert_feed_modified = true;
                                            trigger_regen_asset = true;
                                        }
                                        if ui.small_button("Import Image...").clicked() {
                                            pick_alert_bg_img_props = true;
                                        }
                                    });
                                });
                                ui.horizontal(|ui| {
                                    if ui
                                        .checkbox(
                                            &mut alert_feed_settings.alert_use_custom_bg_color,
                                            "Custom background / tint color",
                                        )
                                        .changed()
                                    {
                                        alert_feed_modified = true;
                                        trigger_regen_asset = true;
                                    }
                                    if alert_feed_settings.alert_use_custom_bg_color
                                        && ui
                                            .color_edit_button_srgba_unmultiplied(
                                                &mut alert_feed_settings.alert_bg_rgba,
                                            )
                                            .changed()
                                    {
                                        alert_feed_modified = true;
                                        trigger_regen_asset = true;
                                    }
                                });

                                ui.separator();
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new("Custom Code (Fast Native CSS)")
                                            .strong()
                                            .size(12.0),
                                    );
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if !alert_feed_settings
                                            .alert_custom_css
                                            .trim()
                                            .is_empty()
                                            && ui.small_button("Reset Default").clicked()
                                        {
                                            alert_feed_settings.alert_custom_css.clear();
                                            alert_feed_modified = true;
                                            trigger_regen_asset = true;
                                        }
                                    });
                                });
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(
                                        RichText::new("Presets:").color(TEXT_MUTED).size(10.5),
                                    );
                                    for preset in FeedCssPreset::ALL {
                                        if ui.small_button(preset.label()).clicked() {
                                            alert_feed_settings.alert_custom_css =
                                                preset.css_source().to_string();
                                            alert_feed_modified = true;
                                            trigger_regen_asset = true;
                                        }
                                    }
                                });
                                if ui
                                    .add(
                                        egui::TextEdit::multiline(
                                            &mut alert_feed_settings.alert_custom_css,
                                        )
                                        .code_editor()
                                        .desired_rows(5)
                                        .desired_width(col_w)
                                        .hint_text(
                                            ":root {\n  --card-bg: rgba(18, 22, 30, 0.92);\n  --card-radius: 8px;\n  --follow-color: #00f2ea;\n  --gift-color: #facc15;\n  --share-color: #38bdf8;\n}",
                                        ),
                                    )
                                    .changed()
                                {
                                    alert_feed_modified = true;
                                    trigger_regen_asset = true;
                                }
                                ui.horizontal(|ui| {
                                    if ui.button("Test Follow").clicked() {
                                        test_alert_kind_props = Some(LiveFeedKind::Follow);
                                    }
                                    if ui.button("Test Gift").clicked() {
                                        test_alert_kind_props = Some(LiveFeedKind::Gift);
                                    }
                                    if ui.button("Test Share").clicked() {
                                        test_alert_kind_props = Some(LiveFeedKind::Share);
                                    }
                                });
                            });
                        });
                    }
                    LayerKind::MobileCast => {
                        let mut cur_proto = layer
                            .payload
                            .get("protocol")
                            .and_then(Value::as_u64)
                            .unwrap_or(1) as u8;
                        let mut cur_name = layer
                            .payload
                            .get("castName")
                            .and_then(Value::as_str)
                            .unwrap_or("TikTok LIVE Studio Lite")
                            .to_string();
                        ui.label(
                            RichText::new("Connection Mode")
                                .color(TEXT_SECONDARY)
                                .size(12.0),
                        );
                        let mut changed = mobile_connection_mode(ui, &mut cur_proto, 360.0);
                        ui.label(
                            RichText::new("Cast Receiver Name")
                                .color(TEXT_SECONDARY)
                                .size(12.0),
                        );
                        if ui.text_edit_singleline(&mut cur_name).changed() {
                            changed = true;
                        }
                        if changed {
                            layer.source_key = format!("mobile_cast:{cur_proto}:{cur_name}");
                            layer.payload = json!({
                                "protocol": cur_proto,
                                "castName": cur_name,
                            });
                            trigger_full_sync = true;
                        }
                    }
                    LayerKind::Image => {
                        ui.label(RichText::new("Image File").color(TEXT_SECONDARY).size(12.0));
                        ui.horizontal(|ui| {
                            if ui.text_edit_singleline(&mut layer.image_path).changed() {
                                trigger_full_sync = true;
                            }
                            if ui.button("Browse").clicked() {
                                browse_for_layer = Some(layer.id.clone());
                            }
                        });
                    }
                    LayerKind::Media => {
                        ui.label(RichText::new("Local File").color(TEXT_SECONDARY).size(12.0));
                        ui.horizontal(|ui| {
                            if ui.text_edit_singleline(&mut layer.media_path).changed() {
                                layer.source_key = layer.media_path.clone();
                                layer.payload = json!({ "path": layer.media_path });
                                trigger_full_sync = true;
                            }
                            if ui.button("Browse").clicked() {
                                browse_media_for_layer = Some(layer.id.clone());
                            }
                        });
                        if ui.checkbox(&mut layer.media_loop, "Loop").changed() {
                            trigger_full_sync = true;
                        }
                        if ui
                            .checkbox(&mut layer.media_hard_decode, "Hardware Decoding")
                            .changed()
                        {
                            trigger_full_sync = true;
                        }
                        if ui
                            .checkbox(
                                &mut layer.media_restart_on_active,
                                "Restart playback when source becomes active",
                            )
                            .changed()
                        {
                            trigger_full_sync = true;
                        }
                        ui.horizontal(|ui| {
                            ui.label("Volume");
                            if ui
                                .add(egui::Slider::new(&mut layer.media_volume, 0.0..=2.0))
                                .changed()
                            {
                                trigger_full_sync = true;
                            }
                            if ui.checkbox(&mut layer.media_muted, "Mute").changed() {
                                trigger_full_sync = true;
                            }
                        });
                    }
                    LayerKind::Color => {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Color").color(TEXT_SECONDARY).size(12.0));
                            if ui
                                .color_edit_button_srgba_unmultiplied(&mut layer.color_rgba)
                                .changed()
                            {
                                trigger_regen_asset = true;
                            }
                        });
                    }
                    LayerKind::Text => {
                        ui.label(RichText::new("Text").color(TEXT_SECONDARY).size(12.0));
                        if ui
                            .add(
                                egui::TextEdit::multiline(&mut layer.text_content)
                                    .desired_rows(3)
                                    .desired_width(f32::INFINITY),
                            )
                            .changed()
                        {
                            trigger_regen_asset = true;
                        }
                        ui.horizontal(|ui| {
                            ui.label("Font");
                            let fonts = [
                                "Segoe UI", "Arial", "Impact", "Consolas", "Calibri", "Georgia",
                                "Verdana",
                            ];
                            egui::ComboBox::from_id_salt("edit_text_font_combo")
                                .selected_text(&layer.text_font_family)
                                .width(150.0)
                                .show_ui(ui, |ui| {
                                    for f in fonts {
                                        if ui
                                            .selectable_value(
                                                &mut layer.text_font_family,
                                                f.to_string(),
                                                f,
                                            )
                                            .changed()
                                        {
                                            trigger_regen_asset = true;
                                        }
                                    }
                                });
                            ui.label("Size");
                            if ui
                                .add(
                                    egui::DragValue::new(&mut layer.text_font_size)
                                        .range(12..=200)
                                        .suffix(" px"),
                                )
                                .changed()
                            {
                                trigger_regen_asset = true;
                            }
                        });
                        ui.horizontal(|ui| {
                            if ui.checkbox(&mut layer.text_bold, "Bold").changed() {
                                trigger_regen_asset = true;
                            }
                            if ui.checkbox(&mut layer.text_italic, "Italic").changed() {
                                trigger_regen_asset = true;
                            }
                            if ui.checkbox(&mut layer.text_outline, "Outline").changed() {
                                trigger_regen_asset = true;
                            }
                        });
                        ui.horizontal(|ui| {
                            ui.label("Color");
                            if ui
                                .color_edit_button_srgba_unmultiplied(&mut layer.text_color)
                                .changed()
                            {
                                trigger_regen_asset = true;
                            }
                            ui.label("Outline");
                            if ui
                                .color_edit_button_srgba_unmultiplied(&mut layer.text_outline_color)
                                .changed()
                            {
                                trigger_regen_asset = true;
                            }
                            ui.label("Background");
                            if ui
                                .color_edit_button_srgba_unmultiplied(&mut layer.text_bg_color)
                                .changed()
                            {
                                trigger_regen_asset = true;
                            }
                        });
                    }
                    LayerKind::ImageSlideshow => {
                        ui.horizontal(|ui| {
                            ui.label("Interval");
                            if ui
                                .add(
                                    egui::DragValue::new(&mut layer.slideshow_interval_sec)
                                        .range(1.0..=120.0)
                                        .speed(0.5)
                                        .suffix(" s"),
                                )
                                .changed()
                            {
                                trigger_full_sync = true;
                            }
                            if ui.checkbox(&mut layer.slideshow_loop, "Loop").changed() {
                                trigger_full_sync = true;
                            }
                            if ui.button("Add Files").clicked() {
                                browse_slideshow_for_layer = Some(layer.id.clone());
                            }
                        });
                        let mut remove_slide = None;
                        egui::ScrollArea::vertical()
                            .id_salt("edit_slideshow_list")
                            .max_height(100.0)
                            .show(ui, |ui| {
                                for (i, p) in layer.slideshow_paths.iter().enumerate() {
                                    ui.horizontal(|ui| {
                                        let short = Path::new(p)
                                            .file_name()
                                            .and_then(|s| s.to_str())
                                            .unwrap_or(p);
                                        ui.label(RichText::new(short).size(11.5));
                                        ui.with_layout(
                                            Layout::right_to_left(Align::Center),
                                            |ui| {
                                                if ui.small_button("X").clicked() {
                                                    remove_slide = Some(i);
                                                }
                                            },
                                        );
                                    });
                                }
                            });
                        if let Some(i) = remove_slide {
                            layer.slideshow_paths.remove(i);
                            if layer.slideshow_index >= layer.slideshow_paths.len() {
                                layer.slideshow_index = 0;
                            }
                            layer.image_path = layer
                                .slideshow_paths
                                .get(layer.slideshow_index)
                                .cloned()
                                .unwrap_or_default();
                            trigger_full_sync = true;
                        }
                    }
                    LayerKind::NestedScene => {
                        let cur_name = all_scenes_snap
                            .iter()
                            .find(|(id, _)| *id == layer.nested_scene_id)
                            .map_or("Select scene", |(_, n)| n.as_str());
                        egui::ComboBox::from_label("Scene")
                            .selected_text(cur_name)
                            .width(260.0)
                            .show_ui(ui, |ui| {
                                for (sid, sname) in &all_scenes_snap {
                                    if *sid == cur_scene_id {
                                        continue;
                                    }
                                    if ui
                                        .selectable_label(layer.nested_scene_id == *sid, sname)
                                        .clicked()
                                    {
                                        layer.nested_scene_id = sid.clone();
                                        trigger_full_sync = true;
                                    }
                                }
                            });
                    }
                    LayerKind::Group => {
                        ui.label(
                            RichText::new("Assign sources to this group from their Properties.")
                                .color(TEXT_MUTED)
                                .size(11.5),
                        );
                    }
                }

                if layer.kind != LayerKind::Group && !groups_snap.is_empty() {
                    ui.add_space(4.0);
                    let cur_grp = layer
                        .group_id
                        .as_deref()
                        .and_then(|gid| {
                            groups_snap
                                .iter()
                                .find(|(id, _)| id == gid)
                                .map(|(_, n)| n.as_str())
                        })
                        .unwrap_or("None");
                    egui::ComboBox::from_label("Group")
                        .selected_text(cur_grp)
                        .width(240.0)
                        .show_ui(ui, |ui| {
                            if ui
                                .selectable_label(layer.group_id.is_none(), "None")
                                .clicked()
                            {
                                layer.group_id = None;
                                trigger_full_sync = true;
                            }
                            for (gid, gname) in &groups_snap {
                                if ui
                                    .selectable_label(
                                        layer.group_id.as_deref() == Some(gid.as_str()),
                                        gname,
                                    )
                                    .clicked()
                                {
                                    layer.group_id = Some(gid.clone());
                                    trigger_full_sync = true;
                                }
                            }
                        });
                }

                ui.separator();
                if is_alert_layer {
                    let width = (inner_w - 20.0) * 0.5;
                    let origin = ui.cursor().min + Vec2::new(inner_w - width, 0.0);
                    let area = Rect::from_min_size(
                        origin + Vec2::new(0.0, 23.0),
                        Vec2::new(
                            width,
                            width * ALERT_BOX_DEFAULT_H as f32 / ALERT_BOX_DEFAULT_W as f32,
                        ),
                    );
                    let paint = ui.painter();
                    paint.text(
                        origin,
                        egui::Align2::LEFT_TOP,
                        if layer.visible {
                            "Test preview"
                        } else {
                            "Test preview · Source hidden"
                        },
                        FontId::proportional(12.5),
                        TEXT_PRIMARY,
                    );
                    paint.rect(
                        area,
                        5.0,
                        BG_SURFACE,
                        Stroke::new(1.0_f32, BORDER_CONTROL),
                        StrokeKind::Inside,
                    );
                    if let Some(tex) = preview_texture {
                        paint.image(
                            tex,
                            area,
                            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                            Color32::WHITE,
                        );
                    } else {
                        paint.text(
                            area.center(),
                            egui::Align2::CENTER_CENTER,
                            "Click Test Follow, Gift or Share",
                            FontId::proportional(12.0),
                            TEXT_SECONDARY,
                        );
                    }
                }
                ui.label(RichText::new("Transform & Crop").strong().size(12.5));
                let mut t_mod = false;
                let mut crop_mod = false;
                ui.horizontal(|ui| {
                    t_mod |= ui.checkbox(&mut layer.locked, "Lock position").changed();
                    t_mod |= ui
                        .checkbox(&mut layer.ratio_locked, "Lock aspect ratio")
                        .changed();
                });
                egui::Grid::new("crop_transform_grid")
                    .num_columns(4)
                    .spacing([10.0, 6.0])
                    .show(ui, |ui| {
                        t_mod |= transform_fields(ui, layer, 2);
                        ui.label("Crop Left");
                        crop_mod |= ui
                            .add(
                                egui::DragValue::new(&mut layer.crop_left)
                                    .range(0.0..=3000.0)
                                    .fixed_decimals(0),
                            )
                            .changed();
                        ui.label("Crop Right");
                        crop_mod |= ui
                            .add(
                                egui::DragValue::new(&mut layer.crop_right)
                                    .range(0.0..=3000.0)
                                    .fixed_decimals(0),
                            )
                            .changed();
                        ui.end_row();

                        ui.label("Crop Top");
                        crop_mod |= ui
                            .add(
                                egui::DragValue::new(&mut layer.crop_top)
                                    .range(0.0..=3000.0)
                                    .fixed_decimals(0),
                            )
                            .changed();
                        ui.label("Crop Bottom");
                        crop_mod |= ui
                            .add(
                                egui::DragValue::new(&mut layer.crop_bottom)
                                    .range(0.0..=3000.0)
                                    .fixed_decimals(0),
                            )
                            .changed();
                        ui.end_row();
                    });

                if crop_mod && layer.kind == LayerKind::Browser {
                    if let Some(obj) = layer.payload.as_object_mut() {
                        obj.insert("autoFitBounds".into(), json!(false));
                    }
                    t_mod = true;
                } else if crop_mod {
                    t_mod = true;
                }

                if t_mod {
                    trigger_transform_only = Some(layer.clone());
                }

                ui.add_space(6.0);
                ui.separator();
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let done_btn = egui::Button::new(
                        RichText::new("Done")
                            .color(Color32::WHITE)
                            .strong()
                            .size(12.0),
                    )
                    .fill(OBS_BLUE_SELECTED)
                    .stroke(Stroke::new(1.0_f32, OBS_BLUE_ACCENT))
                    .corner_radius(CornerRadius::same(4))
                    .min_size(Vec2::new(84.0, 28.0));
                    if ui.add(done_btn).clicked() {
                        clicked_done_props = true;
                    }
                });
            },
        );

        if let Some(lid) = browse_for_layer {
            self.spawn_native_image_picker(Some(lid));
        }
        if let Some(lid) = browse_media_for_layer {
            self.spawn_native_media_picker(Some(lid));
        }
        if let Some(lid) = browse_slideshow_for_layer {
            self.spawn_native_slideshow_picker(lid);
        }
        if let Some(lid) = refresh_browser_for_layer
            && let Some(client) = self.bridge.clone()
        {
            self.browser_loading_layers
                .insert(lid.clone(), Instant::now());
            let tx = self.tx.clone();
            thread::spawn(move || {
                let res = client.call(
                    "mediasdk.refreshBrowserSource",
                    json!({ "clientId": lid }),
                    Duration::from_secs(10),
                );
                if let Err(err) = res {
                    let _ = tx.send(WorkerMsg::Error(format!("Browser refresh failed: {err}")));
                }
            });
        }
        if clear_alert_bg_img_props {
            self.alert_bg_cached_image = None;
        }
        if alert_feed_modified {
            self.profile.live_feed_settings = alert_feed_settings;
            self.alert_last_rendered_key.clear();
            self.save_profile();
        }
        if let Some(kind) = pick_alert_sound_props {
            self.spawn_native_sound_picker(kind);
        }
        if pick_alert_bg_img_props {
            self.spawn_native_alert_bg_picker();
        }
        if let Some(kind) = test_alert_kind_props {
            self.trigger_test_alert(&edit_id, kind);
            ctx.request_repaint();
            play_live_alert_sound(kind, &self.project_root, &self.profile.live_feed_settings);
        }
        if trigger_regen_asset {
            self.alert_last_rendered_key.remove(&edit_id);
            if !is_alert_layer {
                self.regenerate_generated_layer_asset(&edit_id);
            }
            self.mark_scene_dirty();
        } else if trigger_full_sync {
            let is_browser = self
                .active_scene()
                .layers
                .iter()
                .any(|l| l.id == edit_id && l.kind == LayerKind::Browser);
            if is_browser {
                self.browser_loading_layers
                    .insert(edit_id.clone(), Instant::now());
            }
            self.mark_scene_dirty();
            if is_browser && !self.studio_mode {
                self.trigger_scene_sync();
            }
        } else if let Some(l) = trigger_transform_only {
            self.pending_auto_frame_layers.remove(&l.id);
            self.push_single_layer_transform(&l);
            self.save_profile();
        }
        if clicked_done_props {
            if let Some(draft) = browser_url_draft.take() {
                let trimmed = draft.trim().to_string();
                if let Some(layer) = self
                    .active_scene_mut()
                    .layers
                    .iter_mut()
                    .find(|l| l.id == edit_id && l.kind == LayerKind::Browser)
                {
                    let committed = layer
                        .payload
                        .get("url")
                        .and_then(Value::as_str)
                        .unwrap_or(layer.source_key.as_str());
                    if trimmed != committed {
                        layer.source_key = trimmed.clone();
                        if let Some(obj) = layer.payload.as_object_mut() {
                            obj.insert("url".into(), json!(trimmed));
                        } else {
                            layer.payload = json!({ "url": trimmed });
                        }
                        self.browser_loading_layers
                            .insert(edit_id.clone(), Instant::now());
                        self.mark_scene_dirty();
                        if !self.studio_mode {
                            self.trigger_scene_sync();
                        }
                    }
                }
            }
            self.save_profile();
            open = false;
        }
        if !open {
            self.alert_preview_texture = None;
            self.edit_source_layer_id = None;
            self.edit_browser_url_draft = None;
        } else {
            self.edit_browser_url_draft = browser_url_draft.map(|draft| (edit_id, draft));
        }
    }
}
