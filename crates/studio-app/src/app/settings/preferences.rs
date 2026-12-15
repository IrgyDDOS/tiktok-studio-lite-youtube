use super::*;

impl StudioLiteApp {
    pub(in crate::app) fn ui_modal_obs_settings(&mut self, ctx: &egui::Context) {
        if !self.show_settings_modal {
            return;
        }
        let mut open = self.show_settings_modal;
        let mut clicked_done_settings = false;
        let mut changed_canvas = false;
        let mut run_speedtest_calc = false;
        let mut browse_record_dir = false;
        let mut open_adv_audio = false;
        let mut check_engine_now = false;
        let mut install_engine_rel: Option<EngineReleaseInfo> = None;
        let mut cancel_engine_dl = false;
        let mut open_hub = false;
        let mut open_accounts_from_settings = false;
        let mut start_yt_now = false;
        let mut stop_yt_now = false;
        let mut pick_yt_thumb_settings = false;
        let mut clear_yt_thumb_settings = false;
        let yt_thumb_tex = self.ensure_yt_thumbnail_texture(ctx);

        show_studio_modal(
            ctx,
            "obs_settings_modal",
            "Settings",
            Some(ObsIcon::Gear),
            584.0,
            &mut open,
            |ui, _inner_w| {
                ui.horizontal_top(|ui| {
                    // OBS-style left sidebar navigation
                    ui.vertical(|ui| {
                        ui.set_width(120.0);
                        for (tab, lbl) in [
                            (SettingsTab::Stream, "Stream"),
                            (SettingsTab::Output, "Output"),
                            (SettingsTab::Audio, "Audio"),
                            (SettingsTab::Video, "Video"),
                            (SettingsTab::AutoAdapt, "Adaptive"),
                            (SettingsTab::Hotkeys, "Hotkeys"),
                            (SettingsTab::About, "About / Legal"),
                        ] {
                            let sel = self.settings_tab == tab;
                            let btn = egui::Button::new(
                                RichText::new(lbl)
                                    .color(if sel { Color32::WHITE } else { TEXT_SECONDARY })
                                    .size(12.0),
                            )
                            .fill(if sel {
                                OBS_BLUE_SELECTED
                            } else {
                                Color32::TRANSPARENT
                            })
                            .stroke(Stroke::NONE)
                            .min_size(Vec2::new(116.0, 26.0));
                            if ui.add(btn).clicked() {
                                self.settings_tab = tab;
                            }
                        }
                    });
                    ui.separator();
                    ui.vertical(|ui| {
                        ui.set_min_width(400.0);
                        let settings_scroll_h =
                            (ctx.screen_rect().height() - 190.0).clamp(320.0, 560.0);
                        match self.settings_tab {
                            SettingsTab::Stream => {
                                egui::ScrollArea::vertical()
                                    .id_salt("obs_settings_stream_scroll")
                                    .min_scrolled_height(settings_scroll_h.min(420.0))
                                    .max_height(settings_scroll_h)
                                    .auto_shrink([false, false])
                                    .show(ui, |ui| {
                                ui.label(RichText::new("Title").color(TEXT_SECONDARY).size(12.0));
                                if ui
                                    .add_enabled(
                                        !self.is_live,
                                        egui::TextEdit::singleline(&mut self.profile.room_title)
                                            .hint_text("Stream title...")
                                            .desired_width(f32::INFINITY),
                                    )
                                    .changed()
                                {
                                    self.save_profile();
                                }
                                ui.add_space(6.0);
                                if ui
                                    .checkbox(&mut self.profile.is_game_topic, "Gaming Category")
                                    .changed()
                                {
                                    self.save_profile();
                                }
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new("Game Tag").color(TEXT_SECONDARY).size(12.0),
                                    );
                                    if ui
                                        .add_enabled(
                                            !self.is_live,
                                            egui::TextEdit::singleline(
                                                &mut self.profile.game_tag_id,
                                            )
                                            .hint_text("Optional")
                                            .desired_width(160.0),
                                        )
                                        .changed()
                                    {
                                        self.profile.game_tag_name = self
                                            .profile
                                            .cached_game_tags
                                            .iter()
                                            .find(|t| t.id == self.profile.game_tag_id.trim())
                                            .map_or_else(String::new, |t| t.name.clone());
                                        self.save_profile();
                                    }
                                    if !self.profile.game_tag_name.is_empty() {
                                        ui.label(
                                            RichText::new(&self.profile.game_tag_name)
                                                .color(TEXT_MUTED)
                                                .size(11.5),
                                        );
                                    }
                                });

                                ui.add_space(12.0);
                                ui.separator();
                                ui.add_space(6.0);
                                ui.label(
                                    RichText::new("YouTube Double Stream")
                                        .color(TEXT_PRIMARY)
                                        .strong()
                                        .size(12.5),
                                );
                                if ui
                                    .add_enabled(
                                        !self.yt_is_live,
                                        egui::Checkbox::new(
                                            &mut self.profile.youtube.enabled,
                                            "Auto-stream to YouTube when going LIVE on TikTok",
                                        ),
                                    )
                                    .changed()
                                {
                                    self.save_profile();
                                }
                                ui.add_space(4.0);
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new("Mode").color(TEXT_SECONDARY).size(11.5));
                                    if ui
                                        .add_enabled(
                                            !self.yt_is_live,
                                            egui::RadioButton::new(
                                                self.profile.youtube.auth_mode
                                                    == YoutubeAuthMode::GoogleAccount,
                                                "Google Account",
                                            ),
                                        )
                                        .clicked()
                                    {
                                        self.profile.youtube.auth_mode =
                                            YoutubeAuthMode::GoogleAccount;
                                        self.save_profile();
                                    }
                                    if ui
                                        .add_enabled(
                                            !self.yt_is_live,
                                            egui::RadioButton::new(
                                                self.profile.youtube.auth_mode
                                                    == YoutubeAuthMode::StreamKey,
                                                "Manual Stream Key",
                                            ),
                                        )
                                        .clicked()
                                    {
                                        self.profile.youtube.auth_mode =
                                            YoutubeAuthMode::StreamKey;
                                        self.save_profile();
                                    }
                                });
                                ui.add_space(4.0);
                                match self.profile.youtube.auth_mode {
                                    YoutubeAuthMode::GoogleAccount => {
                                        ui.horizontal(|ui| {
                                            if self.yt_logged_in {
                                                let ch = if !self.yt_channel_title.is_empty() {
                                                    self.yt_channel_title.as_str()
                                                } else {
                                                    "Connected"
                                                };
                                                paint_status_pill(
                                                    ui,
                                                    STATE_EMERALD,
                                                    Color32::from_rgb(17, 34, 28),
                                                    Color32::from_rgb(26, 58, 46),
                                                    STATE_EMERALD,
                                                    ch,
                                                );
                                            } else {
                                                ui.label(
                                                    RichText::new("Not connected")
                                                        .color(TEXT_MUTED)
                                                        .size(11.5),
                                                );
                                            }
                                            if ui.button("Manage Google Account").clicked() {
                                                open_accounts_from_settings = true;
                                            }
                                        });
                                        ui.add_space(4.0);
                                        if ui
                                            .add_enabled(
                                                !self.yt_is_live,
                                                egui::Checkbox::new(
                                                    &mut self.profile.youtube.sync_title_with_tiktok,
                                                    "Use same Stream Title as TikTok",
                                                ),
                                            )
                                            .changed()
                                        {
                                            self.save_profile();
                                        }
                                        if !self.profile.youtube.sync_title_with_tiktok
                                            && ui
                                                .add_enabled(
                                                    !self.yt_is_live,
                                                    egui::TextEdit::singleline(
                                                        &mut self.profile.youtube.custom_title,
                                                    )
                                                    .hint_text("YouTube broadcast title...")
                                                    .desired_width(f32::INFINITY),
                                                )
                                                .changed()
                                        {
                                            self.save_profile();
                                        }
                                        ui.add_space(4.0);
                                        ui.label(
                                            RichText::new("Description")
                                                .color(TEXT_SECONDARY)
                                                .size(11.5),
                                        );
                                        if ui
                                            .add_enabled(
                                                !self.yt_is_live,
                                                egui::TextEdit::multiline(
                                                    &mut self.profile.youtube.description,
                                                )
                                                .hint_text("YouTube stream description...")
                                                .desired_rows(2)
                                                .desired_width(f32::INFINITY),
                                            )
                                            .changed()
                                        {
                                            self.save_profile();
                                        }
                                        ui.add_space(4.0);
                                        ui.horizontal(|ui| {
                                            let cur_cat = YOUTUBE_CATEGORIES
                                                .iter()
                                                .find(|(id, _)| {
                                                    *id == self.profile.youtube.category_id.as_str()
                                                })
                                                .map_or("Gaming", |(_, name)| *name);
                                            egui::ComboBox::from_id_salt("yt_cat_combo_settings")
                                                .selected_text(cur_cat)
                                                .width(126.0)
                                                .show_ui(ui, |ui| {
                                                    for (cid, cname) in YOUTUBE_CATEGORIES {
                                                        if ui
                                                            .selectable_value(
                                                                &mut self
                                                                    .profile
                                                                    .youtube
                                                                    .category_id,
                                                                (*cid).to_string(),
                                                                *cname,
                                                            )
                                                            .changed()
                                                        {
                                                            self.save_profile();
                                                        }
                                                    }
                                                });
                                            egui::ComboBox::from_id_salt(
                                                "yt_privacy_combo_settings",
                                            )
                                            .selected_text(
                                                match self.profile.youtube.privacy.as_str() {
                                                    "unlisted" => "Unlisted",
                                                    "private" => "Private",
                                                    _ => "Public",
                                                },
                                            )
                                            .width(92.0)
                                            .show_ui(ui, |ui| {
                                                for (val, lbl) in [
                                                    ("public", "Public"),
                                                    ("unlisted", "Unlisted"),
                                                    ("private", "Private"),
                                                ] {
                                                    if ui
                                                        .selectable_value(
                                                            &mut self.profile.youtube.privacy,
                                                            val.to_string(),
                                                            lbl,
                                                        )
                                                        .changed()
                                                    {
                                                        self.save_profile();
                                                    }
                                                }
                                            });
                                            egui::ComboBox::from_id_salt(
                                                "yt_latency_combo_settings",
                                            )
                                            .selected_text(
                                                match self.profile.youtube.latency.as_str() {
                                                    "normal" => "Normal",
                                                    "ultraLow" => "Ultra-Low",
                                                    _ => "Low Latency",
                                                },
                                            )
                                            .width(104.0)
                                            .show_ui(ui, |ui| {
                                                for (val, lbl) in [
                                                    ("normal", "Normal"),
                                                    ("low", "Low Latency"),
                                                    ("ultraLow", "Ultra-Low"),
                                                ] {
                                                    if ui
                                                        .selectable_value(
                                                            &mut self.profile.youtube.latency,
                                                            val.to_string(),
                                                            lbl,
                                                        )
                                                        .changed()
                                                    {
                                                        self.save_profile();
                                                    }
                                                }
                                            });
                                        });
                                        ui.add_space(4.0);
                                        ui.horizontal(|ui| {
                                            if let Some(tid) = yt_thumb_tex {
                                                ui.image((tid, Vec2::new(80.0, 45.0)));
                                            }
                                            if ui
                                                .add_enabled(
                                                    !self.yt_is_live,
                                                    egui::Button::new("Thumbnail..."),
                                                )
                                                .clicked()
                                            {
                                                pick_yt_thumb_settings = true;
                                            }
                                            if !self.profile.youtube.thumbnail_path.is_empty()
                                                && ui
                                                    .add_enabled(
                                                        !self.yt_is_live,
                                                        egui::Button::new("Clear"),
                                                    )
                                                    .clicked()
                                            {
                                                clear_yt_thumb_settings = true;
                                            }
                                            if ui
                                                .add_enabled(
                                                    !self.yt_is_live,
                                                    egui::Checkbox::new(
                                                        &mut self.profile.youtube.made_for_kids,
                                                        "Kids",
                                                    ),
                                                )
                                                .changed()
                                            {
                                                self.save_profile();
                                            }
                                            if ui
                                                .add_enabled(
                                                    !self.yt_is_live,
                                                    egui::Checkbox::new(
                                                        &mut self.profile.youtube.enable_dvr,
                                                        "DVR",
                                                    ),
                                                )
                                                .changed()
                                            {
                                                self.save_profile();
                                            }
                                        });
                                    }
                                    YoutubeAuthMode::StreamKey => {
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                RichText::new("RTMP URL")
                                                    .color(TEXT_SECONDARY)
                                                    .size(11.5),
                                            );
                                            if ui
                                                .add_enabled(
                                                    !self.yt_is_live,
                                                    egui::TextEdit::singleline(
                                                        &mut self.profile.youtube.rtmp_url,
                                                    )
                                                    .hint_text("rtmp://a.rtmp.youtube.com/live2")
                                                    .desired_width(280.0),
                                                )
                                                .changed()
                                            {
                                                self.save_profile();
                                            }
                                        });
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                RichText::new("Stream Key")
                                                    .color(TEXT_SECONDARY)
                                                    .size(11.5),
                                            );
                                            if ui
                                                .add_enabled(
                                                    !self.yt_is_live,
                                                    egui::TextEdit::singleline(
                                                        &mut self.profile.youtube.stream_key,
                                                    )
                                                    .password(!self.yt_show_stream_key)
                                                    .hint_text("xxxx-xxxx-xxxx-xxxx-xxxx")
                                                    .desired_width(220.0),
                                                )
                                                .changed()
                                            {
                                                self.save_profile();
                                            }
                                            if ui
                                                .button(if self.yt_show_stream_key {
                                                    "Hide"
                                                } else {
                                                    "Show"
                                                })
                                                .clicked()
                                            {
                                                self.yt_show_stream_key = !self.yt_show_stream_key;
                                            }
                                        });
                                    }
                                }
                                ui.add_space(4.0);
                                ui.horizontal(|ui| {
                                    if self.yt_is_live {
                                        if ui
                                            .add_enabled(
                                                !self.yt_busy,
                                                egui::Button::new(
                                                    RichText::new("Stop YouTube")
                                                        .color(Color32::WHITE)
                                                        .strong(),
                                                )
                                                .fill(ACCENT_CRIMSON),
                                            )
                                            .clicked()
                                        {
                                            stop_yt_now = true;
                                        }
                                        ui.label(
                                            RichText::new(format!(
                                                "LIVE · {:.0} kbps",
                                                self.yt_bitrate_kbps
                                            ))
                                            .color(STATE_EMERALD)
                                            .size(11.5),
                                        );
                                        if !self.yt_watch_url.is_empty()
                                            && ui.small_button("Copy Watch Link").clicked()
                                        {
                                            ui.ctx().copy_text(self.yt_watch_url.clone());
                                        }
                                    } else {
                                        let can_start_yt = self.mediasdk_ready
                                            && !self.yt_busy
                                            && self.youtube_is_ready()
                                            && !self.active_scene().layers.is_empty();
                                        if ui
                                            .add_enabled(
                                                can_start_yt,
                                                egui::Button::new("Start YouTube Now"),
                                            )
                                            .clicked()
                                        {
                                            start_yt_now = true;
                                        }
                                    }
                                });
                                if let Some(yt_err) = &self.yt_error {
                                    ui.label(RichText::new(yt_err).color(STATE_RED).size(11.0));
                                }

                                ui.add_space(12.0);
                                ui.separator();
                                ui.add_space(6.0);
                                ui.label(
                                    RichText::new("TikTok LIVE Engine")
                                        .color(TEXT_PRIMARY)
                                        .strong()
                                        .size(12.5),
                                );
                                let ver_lbl = match (
                                    self.engine_version.as_deref(),
                                    self.engine_standalone,
                                ) {
                                    (Some(v), true) => format!("v{v}  ·  Standalone"),
                                    (Some(v), false) => format!("v{v}  ·  Linked"),
                                    (None, _) => "Not installed".to_string(),
                                };
                                ui.label(RichText::new(ver_lbl).color(TEXT_SECONDARY).size(11.5));

                                if let Some(prog) = &self.engine_download_progress {
                                    let frac = if prog.total_bytes > 0 {
                                        (prog.downloaded_bytes as f32 / prog.total_bytes as f32)
                                            .clamp(0.0, 1.0)
                                    } else {
                                        0.0
                                    };
                                    ui.add_space(4.0);
                                    ui.add(
                                        egui::ProgressBar::new(frac)
                                            .desired_width(ui.available_width())
                                            .text(format!("{:.0}%", frac * 100.0)),
                                    );
                                }
                                if !self.engine_status_text.is_empty() {
                                    ui.label(
                                        RichText::new(&self.engine_status_text)
                                            .color(TEXT_MUTED)
                                            .size(11.0),
                                    );
                                }
                                ui.add_space(4.0);
                                ui.horizontal(|ui| {
                                    if self.engine_download_inflight {
                                        if ui.button("Cancel").clicked() {
                                            cancel_engine_dl = true;
                                        }
                                    } else {
                                        let can_check =
                                            !self.engine_check_inflight && !self.is_live;
                                        if ui
                                            .add_enabled(
                                                can_check,
                                                egui::Button::new("Check Update"),
                                            )
                                            .clicked()
                                        {
                                            check_engine_now = true;
                                        }
                                        if let Some(info) = &self.engine_update_info
                                            && info.supported
                                            && (info.update_available || !self.engine_standalone)
                                        {
                                            let lbl = if info.update_available {
                                                format!("Update to v{}", info.latest.version)
                                            } else {
                                                format!(
                                                    "Install Standalone v{}",
                                                    info.latest.version
                                                )
                                            };
                                            if ui
                                                .add_enabled(
                                                    !self.is_live,
                                                    egui::Button::new(
                                                        RichText::new(lbl)
                                                            .color(Color32::WHITE)
                                                            .strong(),
                                                    )
                                                    .fill(OBS_BLUE_SELECTED),
                                                )
                                                .clicked()
                                            {
                                                install_engine_rel = Some(info.latest.clone());
                                            }
                                        }
                                    }
                                });

                                ui.add_space(12.0);
                                ui.separator();
                                ui.add_space(6.0);
                                ui.label(RichText::new("Optional features").strong());
                                ui.small(
                                    "Manage Viewer Wishes, Camera Support and Mobile Casting in Extension Hub.",
                                );
                                open_hub = icon_label_button(
                                    ui,
                                    ObsIcon::CloudDownload,
                                    "Open Extension Hub",
                                    0.0,
                                    26.0,
                                    true,
                                )
                                .clicked();
                                    });
                            }
                            SettingsTab::Output => {
                                ui.label(RichText::new("Streaming").strong().size(12.5));
                                if !self.catalog.encoders.is_empty() {
                                    egui::ComboBox::from_label("Video Encoder")
                                        .selected_text(self.profile.video_codec_name.to_uppercase())
                                        .width(240.0)
                                        .show_ui(ui, |ui| {
                                            for enc in &self.catalog.encoders {
                                                if ui
                                                    .selectable_value(
                                                        &mut self.profile.video_codec_name,
                                                        enc.codec.clone(),
                                                        &enc.label,
                                                    )
                                                    .changed()
                                                {
                                                    self.save_profile();
                                                }
                                            }
                                        });
                                }

                                ui.horizontal(|ui| {
                                    ui.label("Video Bitrate");
                                    if ui
                                        .add_enabled(
                                            !self.is_live,
                                            egui::Slider::new(
                                                &mut self.profile.bitrate_kbps,
                                                800..=12_000,
                                            )
                                            .suffix(" kbps"),
                                        )
                                        .changed()
                                    {
                                        self.save_profile();
                                    }
                                });

                                egui::ComboBox::from_label("Audio Bitrate")
                                    .selected_text(format!(
                                        "{} kbps",
                                        self.profile.audio_bitrate_kbps
                                    ))
                                    .show_ui(ui, |ui| {
                                        for abr in [128, 160, 192, 256] {
                                            if ui
                                                .selectable_value(
                                                    &mut self.profile.audio_bitrate_kbps,
                                                    abr,
                                                    format!("{abr} kbps"),
                                                )
                                                .changed()
                                            {
                                                self.save_profile();
                                            }
                                        }
                                    });

                                ui.separator();
                                ui.label(RichText::new("Recording").strong().size(12.5));
                                ui.horizontal(|ui| {
                                    ui.label("Path");
                                    if ui
                                        .add(
                                            egui::TextEdit::singleline(
                                                &mut self.profile.record_output_dir,
                                            )
                                            .hint_text("Default Videos\\TikTok LIVE Studio Lite")
                                            .desired_width(240.0),
                                        )
                                        .changed()
                                    {
                                        self.save_profile();
                                    }
                                    if ui.button("Browse").clicked() {
                                        browse_record_dir = true;
                                    }
                                });
                                ui.horizontal(|ui| {
                                    egui::ComboBox::from_label("Format")
                                        .selected_text(self.profile.record_format.to_uppercase())
                                        .width(90.0)
                                        .show_ui(ui, |ui| {
                                            for fmt in ["mp4", "mkv", "flv"] {
                                                if ui
                                                    .selectable_value(
                                                        &mut self.profile.record_format,
                                                        fmt.to_string(),
                                                        fmt.to_uppercase(),
                                                    )
                                                    .changed()
                                                {
                                                    self.save_profile();
                                                }
                                            }
                                        });
                                    ui.label("Bitrate");
                                    if ui
                                        .add(
                                            egui::DragValue::new(
                                                &mut self.profile.record_bitrate_kbps,
                                            )
                                            .range(0..=30_000)
                                            .speed(250)
                                            .suffix(" kbps"),
                                        )
                                        .on_hover_text("0 = Match stream (min 8000 kbps)")
                                        .changed()
                                    {
                                        self.save_profile();
                                    }
                                });

                                ui.separator();
                                ui.label(RichText::new("Bandwidth Preset").strong().size(12.5));
                                ui.horizontal(|ui| {
                                    ui.label("Upload Speed");
                                    ui.add(
                                        egui::DragValue::new(&mut self.profile.probe_upload_mbps)
                                            .range(0.5..=200.0)
                                            .speed(0.5)
                                            .suffix(" Mbps"),
                                    );
                                    if ui
                                        .add_enabled(
                                            !self.is_live,
                                            egui::Button::new("Apply Preset"),
                                        )
                                        .clicked()
                                    {
                                        run_speedtest_calc = true;
                                    }
                                });
                            }
                            SettingsTab::Audio => {
                                ui.label(RichText::new("Audio Mixer").strong().size(12.5));
                                ui.horizontal(|ui| {
                                    let is_vert =
                                        self.profile.mixer_layout == AudioMixerLayout::Vertical;
                                    let mut v = is_vert;
                                    if ui.checkbox(&mut v, "Vertical Mixer Layout").changed() {
                                        self.profile.mixer_layout = if v {
                                            AudioMixerLayout::Vertical
                                        } else {
                                            AudioMixerLayout::Horizontal
                                        };
                                        self.save_profile();
                                    }
                                });
                                ui.add_space(6.0);
                                if ui.button("Open Advanced Audio Properties").clicked() {
                                    open_adv_audio = true;
                                }
                            }
                            SettingsTab::Video => {
                                ui.label(
                                    RichText::new("Resolution").color(TEXT_SECONDARY).size(12.0),
                                );
                                ui.horizontal(|ui| {
                                    for (w, h, lbl) in
                                        [(1920, 1080, "1920 x 1080"), (1280, 720, "1280 x 720")]
                                    {
                                        if ui
                                            .add_enabled(
                                                !self.is_live,
                                                egui::SelectableLabel::new(
                                                    self.profile.width == w
                                                        && self.profile.height == h,
                                                    lbl,
                                                ),
                                            )
                                            .clicked()
                                        {
                                            self.profile.width = w;
                                            self.profile.height = h;
                                            self.profile.is_portrait = false;
                                            changed_canvas = true;
                                        }
                                    }
                                });
                                ui.horizontal(|ui| {
                                    for (w, h, lbl) in
                                        [(1080, 1920, "1080 x 1920"), (720, 1280, "720 x 1280")]
                                    {
                                        if ui
                                            .add_enabled(
                                                !self.is_live,
                                                egui::SelectableLabel::new(
                                                    self.profile.width == w
                                                        && self.profile.height == h,
                                                    lbl,
                                                ),
                                            )
                                            .clicked()
                                        {
                                            self.profile.width = w;
                                            self.profile.height = h;
                                            self.profile.is_portrait = true;
                                            changed_canvas = true;
                                        }
                                    }
                                });

                                ui.add_space(6.0);
                                egui::ComboBox::from_label("Frame Rate")
                                    .selected_text(format!("{} FPS", self.profile.fps))
                                    .show_ui(ui, |ui| {
                                        for f in [60, 50, 30] {
                                            if ui
                                                .selectable_value(
                                                    &mut self.profile.fps,
                                                    f,
                                                    format!("{f} FPS"),
                                                )
                                                .changed()
                                            {
                                                changed_canvas = true;
                                            }
                                        }
                                    });
                                ui.add_space(6.0);
                                if ui
                                    .checkbox(
                                        &mut self.profile.eco_mode,
                                        "Eco mode (pause preview while live, cap offline preview)",
                                    )
                                    .changed()
                                {
                                    self.save_profile();
                                }
                            }
                            SettingsTab::AutoAdapt => {
                                if ui
                                    .checkbox(
                                        &mut self.profile.auto_adapt_enabled,
                                        "Adaptive Bitrate & Resolution",
                                    )
                                    .changed()
                                {
                                    self.save_profile();
                                }
                            }
                            SettingsTab::Hotkeys => {
                                let mut reset_defaults = false;
                                let mut clear_action = None;
                                egui::ScrollArea::vertical()
                                    .id_salt("obs_hotkeys_scroll")
                                    .max_height(265.0)
                                    .show(ui, |ui| {
                                        ui.spacing_mut().item_spacing.y = 4.0;
                                        for action in HotkeyAction::ALL {
                                            let is_capturing =
                                                self.capturing_hotkey == Some(action);
                                            let cur_binding = self.profile.hotkeys.get(action);
                                            let key_text = if is_capturing {
                                                "Press key...".to_string()
                                            } else if let Some(b) = cur_binding {
                                                b.display_label()
                                            } else {
                                                "Unbound".to_string()
                                            };

                                            ui.horizontal(|ui| {
                                                ui.add_sized(
                                                    [195.0, 24.0],
                                                    egui::Label::new(
                                                        RichText::new(action.label())
                                                            .color(TEXT_PRIMARY)
                                                            .size(12.0),
                                                    )
                                                    .truncate(),
                                                );
                                                let bind_btn = egui::Button::new(
                                                    RichText::new(&key_text)
                                                        .color(if is_capturing {
                                                            Color32::WHITE
                                                        } else if cur_binding.is_some() {
                                                            TEXT_PRIMARY
                                                        } else {
                                                            TEXT_MUTED
                                                        })
                                                        .size(11.5),
                                                )
                                                .fill(if is_capturing {
                                                    OBS_BLUE_SELECTED
                                                } else {
                                                    BG_STAGE
                                                })
                                                .stroke(Stroke::new(
                                                    1.0_f32,
                                                    if is_capturing {
                                                        OBS_BLUE_ACCENT
                                                    } else {
                                                        BORDER_CONTROL
                                                    },
                                                ))
                                                .corner_radius(CornerRadius::same(4));
                                                if ui
                                                    .add_sized([132.0, 24.0], bind_btn)
                                                    .on_hover_text("Click to bind key")
                                                    .clicked()
                                                {
                                                    self.capturing_hotkey = if is_capturing {
                                                        None
                                                    } else {
                                                        Some(action)
                                                    };
                                                }
                                                let has_bind = cur_binding.is_some();
                                                if icon_button(
                                                    ui,
                                                    ObsIcon::Close,
                                                    24.0,
                                                    if has_bind {
                                                        ICON_IDLE
                                                    } else {
                                                        Color32::from_rgb(66, 74, 90)
                                                    },
                                                    BG_ROW_HOVER,
                                                    "Clear",
                                                )
                                                .clicked()
                                                    && has_bind
                                                {
                                                    clear_action = Some(action);
                                                }
                                            });
                                        }
                                    });

                                ui.add_space(6.0);
                                ui.separator();
                                ui.add_space(4.0);
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(
                                            "Arrows: Nudge  |  1-9: Scenes  |  Esc: Cancel",
                                        )
                                        .color(TEXT_MUTED)
                                        .size(10.5),
                                    );
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if ui.button("Reset Defaults").clicked() {
                                            reset_defaults = true;
                                        }
                                    });
                                });

                                if let Some(act) = clear_action {
                                    self.profile.hotkeys.set(act, None);
                                    if self.capturing_hotkey == Some(act) {
                                        self.capturing_hotkey = None;
                                    }
                                    self.save_profile();
                                }
                                if reset_defaults {
                                    self.profile.hotkeys = HotkeyMap::default();
                                    self.capturing_hotkey = None;
                                    self.save_profile();
                                }
                            }
                            SettingsTab::About => {
                                const NOTICE_TEXT: &str = include_str!("../../../../../NOTICE");
                                const REPO_URL: &str =
                                    "https://github.com/hayzeedsukacuking/tiktok-studio-lite";
                                ui.label(
                                    RichText::new("TikTok LIVE Studio Lite")
                                        .strong()
                                        .color(TEXT_PRIMARY)
                                        .size(14.0),
                                );
                                ui.label(
                                    RichText::new(
                                        "License: GNU General Public License v3.0 (GPL-3.0-only)",
                                    )
                                    .color(TEXT_SECONDARY)
                                    .size(11.5),
                                );
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new("Repository:")
                                            .color(TEXT_SECONDARY)
                                            .size(11.5),
                                    );
                                    ui.hyperlink(REPO_URL);
                                });
                                ui.add_space(6.0);
                                egui::Frame::new()
                                    .fill(BG_STAGE)
                                    .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                                    .corner_radius(CornerRadius::same(6))
                                    .inner_margin(Margin::same(10))
                                    .show(ui, |ui| {
                                        egui::ScrollArea::vertical()
                                            .id_salt("settings_about_notice_scroll")
                                            .max_height(280.0)
                                            .show(ui, |ui| {
                                                ui.add(
                                                    egui::Label::new(
                                                        RichText::new(NOTICE_TEXT)
                                                            .monospace()
                                                            .color(TEXT_SECONDARY)
                                                            .size(10.5),
                                                    )
                                                    .wrap(),
                                                );
                                            });
                                    });
                            }
                        }
                    });
                });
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
                        clicked_done_settings = true;
                    }
                });
            },
        );

        if browse_record_dir {
            self.spawn_native_record_folder_picker();
        }
        if open_adv_audio {
            self.show_advanced_audio_modal = true;
        }
        if run_speedtest_calc {
            self.apply_speedtest_recommendation();
        }
        if cancel_engine_dl {
            self.engine_download_cancel.store(true, Ordering::SeqCst);
        }
        if check_engine_now {
            self.check_engine_updates(false);
        }
        if let Some(rel) = install_engine_rel {
            self.start_engine_cdn_install(rel, ctx);
        }
        if open_accounts_from_settings {
            self.show_account_modal = true;
        }
        if start_yt_now {
            self.start_youtube_stream();
        }
        if stop_yt_now {
            self.stop_youtube_stream();
        }
        if pick_yt_thumb_settings {
            self.spawn_youtube_thumbnail_picker();
        }
        if clear_yt_thumb_settings {
            self.profile.youtube.thumbnail_path.clear();
            self.yt_thumb_preview = None;
            self.save_profile();
        }
        if open_hub {
            self.hub.open = true;
            open = false;
            self.save_profile();
        }
        if changed_canvas {
            self.mark_scene_dirty();
        }
        if clicked_done_settings {
            self.save_profile();
            open = false;
        }
        if !open {
            self.capturing_hotkey = None;
        }
        self.show_settings_modal = open;
    }
}
