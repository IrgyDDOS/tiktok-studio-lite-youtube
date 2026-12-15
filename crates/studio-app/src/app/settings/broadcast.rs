use super::*;

impl StudioLiteApp {
    pub(in crate::app) fn ui_modal_manage_broadcast(&mut self, ctx: &egui::Context) {
        if !self.show_manage_broadcast_modal {
            return;
        }
        let mut open = self.show_manage_broadcast_modal;
        let mut close_now = false;
        let mut trigger_tag_refresh = false;
        let mut open_boost_now = false;
        let mut open_account_now = false;
        let mut open_yt_settings_now = false;
        let mut toggle_yt_live_now = false;
        let mut pick_yt_thumb_now = false;
        let mut clear_yt_thumb_now = false;
        let mut refresh_yt_broadcasts_now = false;
        let mut picked_tag: Option<(String, String)> = None;
        let yt_thumb_tex = self.ensure_yt_thumbnail_texture(ctx);

        let scroll_max_h = (ctx.screen_rect().height() - 165.0).clamp(320.0, 620.0);
        show_studio_modal(
            ctx,
            "obs_manage_broadcast_modal",
            "Manage Broadcast",
            None,
            540.0,
            &mut open,
            |ui, inner_w| {
                egui::ScrollArea::vertical()
                    .id_salt("obs_manage_broadcast_scroll")
                    .min_scrolled_height(scroll_max_h.min(460.0))
                    .max_height(scroll_max_h)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                ui.label(
                    RichText::new("TikTok Broadcast")
                        .color(TEXT_PRIMARY)
                        .strong()
                        .size(12.5),
                );
                ui.add_space(4.0);
                ui.label(
                    RichText::new("Stream Title")
                        .color(TEXT_SECONDARY)
                        .size(11.5),
                );
                ui.add_space(2.0);
                if ui
                    .add_enabled(
                        !self.is_live,
                        egui::TextEdit::singleline(&mut self.profile.room_title)
                            .hint_text("Stream title...")
                            .desired_width(inner_w)
                            .margin(Margin::symmetric(10, 6)),
                    )
                    .changed()
                {
                    self.save_profile();
                }

                ui.add_space(10.0);
                if ui
                    .add_enabled(
                        !self.is_live,
                        egui::Checkbox::new(&mut self.profile.is_game_topic, "Gaming Category"),
                    )
                    .changed()
                {
                    self.save_profile();
                }

                ui.add_space(8.0);
                ui.label(RichText::new("Game").color(TEXT_SECONDARY).size(11.5));
                ui.add_space(2.0);

                let combo_w = (inner_w - 34.0).max(180.0);
                let popup_id = Id::new("manage_bc_game_dropdown_popup");
                let selected_label = if self.profile.game_tag_name.is_empty() {
                    "Select game...".to_string()
                } else {
                    self.profile.game_tag_name.clone()
                };
                let has_game = !self.profile.game_tag_name.is_empty();
                let is_open = ui.memory(|m| m.is_popup_open(popup_id));

                let mut dropdown_resp_opt = None;
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let sense = if self.is_live {
                        Sense::hover()
                    } else {
                        Sense::click()
                    };
                    let (dd_rect, dd_resp) =
                        ui.allocate_exact_size(Vec2::new(combo_w, 28.0), sense);
                    let dd_fill = if is_open {
                        Color32::from_rgb(32, 40, 56)
                    } else if dd_resp.hovered() && !self.is_live {
                        Color32::from_rgb(35, 43, 60)
                    } else {
                        BG_SURFACE
                    };
                    let dd_stroke = if is_open {
                        OBS_BLUE_ACCENT
                    } else {
                        BORDER_CONTROL
                    };
                    ui.painter().rect(
                        dd_rect,
                        CornerRadius::same(5),
                        dd_fill,
                        Stroke::new(1.0_f32, dd_stroke),
                        StrokeKind::Inside,
                    );
                    let text_col = if self.is_live {
                        TEXT_MUTED
                    } else if has_game {
                        TEXT_PRIMARY
                    } else {
                        TEXT_MUTED
                    };
                    let galley = ui.painter().layout(
                        selected_label.clone(),
                        FontId::proportional(12.0),
                        text_col,
                        (combo_w - 32.0).max(60.0),
                    );
                    ui.painter()
                        .with_clip_rect(dd_rect.shrink2(Vec2::new(10.0, 2.0)))
                        .galley(
                            Pos2::new(
                                dd_rect.min.x + 10.0,
                                dd_rect.center().y - galley.size().y * 0.5,
                            ),
                            galley,
                            text_col,
                        );
                    let chev_rect = Rect::from_center_size(
                        Pos2::new(dd_rect.max.x - 14.0, dd_rect.center().y),
                        Vec2::splat(15.0),
                    );
                    paint_icon(
                        ui.painter(),
                        chev_rect,
                        ObsIcon::Down,
                        if self.is_live { TEXT_MUTED } else { ICON_IDLE },
                    );
                    if dd_resp.clicked() && !self.is_live {
                        ui.memory_mut(|m| m.toggle_popup(popup_id));
                        self.game_tag_search.clear();
                    }
                    dropdown_resp_opt = Some(dd_resp);

                    let refreshing = self.game_tags_inflight.load(Ordering::SeqCst);
                    let (ref_rect, ref_resp) = ui.allocate_exact_size(
                        Vec2::splat(28.0),
                        if refreshing {
                            Sense::hover()
                        } else {
                            Sense::click()
                        },
                    );
                    let ref_fill = if ref_resp.hovered() && !refreshing {
                        Color32::from_rgb(38, 46, 64)
                    } else {
                        BG_SURFACE
                    };
                    ui.painter().rect(
                        ref_rect,
                        CornerRadius::same(5),
                        ref_fill,
                        Stroke::new(1.0_f32, BORDER_CONTROL),
                        StrokeKind::Inside,
                    );
                    paint_icon(
                        ui.painter(),
                        ref_rect.shrink(4.5),
                        ObsIcon::Refresh,
                        if refreshing {
                            TEXT_MUTED
                        } else if ref_resp.hovered() {
                            Color32::WHITE
                        } else {
                            ICON_IDLE
                        },
                    );
                    if ref_resp.on_hover_text("Refresh games").clicked() && !refreshing {
                        trigger_tag_refresh = true;
                    }
                });

                if let Some(dd_resp) = dropdown_resp_opt {
                    let filtered =
                        filter_game_tags(&self.profile.cached_game_tags, &self.game_tag_search);
                    egui::popup_below_widget(
                        ui,
                        popup_id,
                        &dd_resp,
                        egui::PopupCloseBehavior::CloseOnClickOutside,
                        |ui| {
                            ui.set_width((combo_w - 8.0).max(200.0));
                            ui.spacing_mut().item_spacing.y = 4.0;
                            ui.add(
                                egui::TextEdit::singleline(&mut self.game_tag_search)
                                    .hint_text("Search game...")
                                    .desired_width(f32::INFINITY)
                                    .margin(Margin::symmetric(8, 5)),
                            );
                            ui.separator();
                            egui::ScrollArea::vertical()
                                .id_salt("manage_bc_games_scroll")
                                .max_height(190.0)
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    if has_game
                                        && ui
                                            .add_sized(
                                                [ui.available_width(), 24.0],
                                                egui::Button::new(
                                                    RichText::new("None")
                                                        .color(TEXT_MUTED)
                                                        .size(12.0),
                                                )
                                                .fill(Color32::TRANSPARENT)
                                                .stroke(Stroke::NONE),
                                            )
                                            .clicked()
                                    {
                                        picked_tag = Some((String::new(), String::new()));
                                        self.game_tag_search.clear();
                                        ui.memory_mut(|m| m.close_popup());
                                    }
                                    if filtered.is_empty() {
                                        ui.label(
                                            RichText::new(
                                                if self.game_tags_inflight.load(Ordering::SeqCst) {
                                                    "Loading..."
                                                } else {
                                                    "No games"
                                                },
                                            )
                                            .color(TEXT_MUTED)
                                            .size(11.5),
                                        );
                                    } else {
                                        for tag in filtered.into_iter().take(100) {
                                            let selected = self.profile.game_tag_id == tag.id;
                                            let row_btn = egui::Button::new(
                                                RichText::new(&tag.name)
                                                    .color(if selected {
                                                        Color32::WHITE
                                                    } else {
                                                        TEXT_PRIMARY
                                                    })
                                                    .size(12.0),
                                            )
                                            .fill(if selected {
                                                OBS_BLUE_SELECTED
                                            } else {
                                                Color32::TRANSPARENT
                                            })
                                            .stroke(Stroke::NONE)
                                            .corner_radius(CornerRadius::same(4));
                                            if ui
                                                .add_sized([ui.available_width(), 24.0], row_btn)
                                                .clicked()
                                            {
                                                picked_tag =
                                                    Some((tag.id.clone(), tag.name.clone()));
                                                self.game_tag_search.clear();
                                                ui.memory_mut(|m| m.close_popup());
                                            }
                                        }
                                    }
                                });
                        },
                    );
                }

                ui.add_space(10.0);
                ui.separator();
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(
                            !self.yt_is_live,
                            egui::Checkbox::new(
                                &mut self.profile.youtube.enabled,
                                "YouTube Double Stream",
                            ),
                        )
                        .changed()
                    {
                        self.save_profile();
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.small_button("Configure").clicked() {
                            open_yt_settings_now = true;
                        }
                        if self.yt_is_live {
                            if ui
                                .add_enabled(
                                    !self.yt_busy,
                                    egui::Button::new(
                                        RichText::new("Stop YT").color(Color32::WHITE).size(11.0),
                                    )
                                    .fill(ACCENT_CRIMSON),
                                )
                                .clicked()
                            {
                                toggle_yt_live_now = true;
                            }
                        } else if self.youtube_is_ready()
                            && self.mediasdk_ready
                            && ui
                                .add_enabled(
                                    !self.yt_busy && !self.active_scene().layers.is_empty(),
                                    egui::Button::new(RichText::new("Start YT").size(11.0)),
                                )
                                .clicked()
                        {
                            toggle_yt_live_now = true;
                        }
                    });
                });
                let yt_summary = match self.profile.youtube.auth_mode {
                    YoutubeAuthMode::GoogleAccount => {
                        if self.yt_logged_in {
                            let ch = if !self.yt_channel_title.is_empty() {
                                self.yt_channel_title.as_str()
                            } else {
                                "Google Account"
                            };
                            format!("Google: {ch} ({})", self.profile.youtube.privacy)
                        } else {
                            "Google Account not connected (click Accounts or Configure)".into()
                        }
                    }
                    YoutubeAuthMode::StreamKey => {
                        if self.profile.youtube.stream_key.trim().is_empty() {
                            "Manual Stream Key not set (click Configure)".into()
                        } else {
                            format!("Manual RTMP ready ({})", self.profile.youtube.rtmp_url)
                        }
                    }
                };
                ui.label(
                    RichText::new(yt_summary)
                        .color(if self.youtube_is_ready() {
                            TEXT_SECONDARY
                        } else {
                            STATE_AMBER
                        })
                        .size(11.0),
                );

                if self.profile.youtube.auth_mode == YoutubeAuthMode::GoogleAccount {
                    ui.add_space(6.0);
                    // Broadcast selector: Create New Broadcast or pick scheduled YouTube broadcast
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Broadcast").color(TEXT_SECONDARY).size(11.5));
                        let cur_bc_lbl = if self.profile.youtube.existing_broadcast_id.is_empty() {
                            "Create New Broadcast".to_string()
                        } else {
                            self.yt_broadcasts
                                .iter()
                                .find(|b| b.id == self.profile.youtube.existing_broadcast_id)
                                .map(|b| format!("{} ({})", b.title, b.privacy_status))
                                .unwrap_or_else(|| {
                                    format!(
                                        "Scheduled ({})",
                                        self.profile.youtube.existing_broadcast_id
                                    )
                                })
                        };
                        egui::ComboBox::from_id_salt("yt_existing_bc_combo")
                            .selected_text(cur_bc_lbl)
                            .width((inner_w - 155.0).max(160.0))
                            .show_ui(ui, |ui| {
                                if ui
                                    .selectable_value(
                                        &mut self.profile.youtube.existing_broadcast_id,
                                        String::new(),
                                        "Create New Broadcast",
                                    )
                                    .changed()
                                {
                                    self.save_profile();
                                }
                                for bc in &self.yt_broadcasts {
                                    let lbl = format!("{} ({})", bc.title, bc.privacy_status);
                                    if ui
                                        .selectable_value(
                                            &mut self.profile.youtube.existing_broadcast_id,
                                            bc.id.clone(),
                                            lbl,
                                        )
                                        .changed()
                                    {
                                        self.save_profile();
                                    }
                                }
                            });
                        if ui
                            .add_enabled(
                                self.yt_logged_in && !self.yt_broadcasts_loading && !self.yt_is_live,
                                egui::Button::new(if self.yt_broadcasts_loading {
                                    "..."
                                } else {
                                    "Refresh"
                                }),
                            )
                            .on_hover_text("Load upcoming scheduled YouTube broadcasts")
                            .clicked()
                        {
                            refresh_yt_broadcasts_now = true;
                        }
                    });

                    if self.profile.youtube.existing_broadcast_id.is_empty() {
                        ui.add_space(4.0);
                        if ui
                            .add_enabled(
                                !self.yt_is_live,
                                egui::Checkbox::new(
                                    &mut self.profile.youtube.sync_title_with_tiktok,
                                    "Use same Title as TikTok",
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
                                    .hint_text("YouTube live title...")
                                    .desired_width((inner_w - 16.0).max(200.0)),
                                )
                                .changed()
                        {
                            self.save_profile();
                        }

                        ui.add_space(4.0);
                        ui.label(
                            RichText::new("YouTube Description")
                                .color(TEXT_SECONDARY)
                                .size(11.5),
                        );
                        if ui
                            .add_enabled(
                                !self.yt_is_live,
                                egui::TextEdit::multiline(&mut self.profile.youtube.description)
                                    .hint_text("Stream description, links, socials...")
                                    .desired_rows(3)
                                    .desired_width((inner_w - 16.0).max(200.0)),
                            )
                            .changed()
                        {
                            self.save_profile();
                        }

                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            let cur_cat = YOUTUBE_CATEGORIES
                                .iter()
                                .find(|(id, _)| *id == self.profile.youtube.category_id.as_str())
                                .map_or("Gaming", |(_, name)| *name);
                            egui::ComboBox::from_id_salt("yt_bc_category_combo")
                                .selected_text(cur_cat)
                                .width(136.0)
                                .show_ui(ui, |ui| {
                                    for (cid, cname) in YOUTUBE_CATEGORIES {
                                        if ui
                                            .selectable_value(
                                                &mut self.profile.youtube.category_id,
                                                (*cid).to_string(),
                                                *cname,
                                            )
                                            .changed()
                                        {
                                            self.save_profile();
                                        }
                                    }
                                });
                            egui::ComboBox::from_id_salt("yt_bc_privacy_combo")
                                .selected_text(match self.profile.youtube.privacy.as_str() {
                                    "unlisted" => "Unlisted",
                                    "private" => "Private",
                                    _ => "Public",
                                })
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
                            egui::ComboBox::from_id_salt("yt_bc_latency_combo")
                                .selected_text(match self.profile.youtube.latency.as_str() {
                                    "normal" => "Normal",
                                    "ultraLow" => "Ultra-Low",
                                    _ => "Low Latency",
                                })
                                .width(102.0)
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
                        ui.horizontal_wrapped(|ui| {
                            if ui
                                .add_enabled(
                                    !self.yt_is_live,
                                    egui::Checkbox::new(
                                        &mut self.profile.youtube.made_for_kids,
                                        "Made for Kids",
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
                                        "Enable DVR",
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
                                        &mut self.profile.youtube.enable_auto_start,
                                        "Auto-start",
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
                                        &mut self.profile.youtube.enable_auto_stop,
                                        "Auto-stop",
                                    ),
                                )
                                .changed()
                            {
                                self.save_profile();
                            }
                        });
                    }

                    ui.add_space(6.0);
                    ui.label(
                        RichText::new("YouTube Thumbnail (JPG/PNG, max 2 MB)")
                            .color(TEXT_SECONDARY)
                            .size(11.5),
                    );
                    ui.add_space(3.0);
                    ui.horizontal(|ui| {
                        if let Some(tid) = yt_thumb_tex {
                            ui.image((tid, Vec2::new(112.0, 63.0)));
                        }
                        ui.vertical(|ui| {
                            ui.horizontal(|ui| {
                                if ui
                                    .add_enabled(
                                        !self.yt_is_live,
                                        egui::Button::new("Select Thumbnail..."),
                                    )
                                    .clicked()
                                {
                                    pick_yt_thumb_now = true;
                                }
                                if !self.profile.youtube.thumbnail_path.is_empty()
                                    && ui
                                        .add_enabled(!self.yt_is_live, egui::Button::new("Clear"))
                                        .clicked()
                                {
                                    clear_yt_thumb_now = true;
                                }
                            });
                            if !self.profile.youtube.thumbnail_path.is_empty() {
                                let fname = Path::new(&self.profile.youtube.thumbnail_path)
                                    .file_name()
                                    .and_then(|s| s.to_str())
                                    .unwrap_or(&self.profile.youtube.thumbnail_path);
                                ui.label(RichText::new(fname).color(TEXT_MUTED).size(10.5));
                            }
                        });
                    });
                }

                if let Some(yt_err) = &self.yt_error {
                    ui.add_space(4.0);
                    ui.label(RichText::new(yt_err).color(STATE_RED).size(11.0));
                }
                });

                modal_footer_sep(ui, inner_w);
                ui.horizontal(|ui| {
                    let boost_cnt = self.boost_cards.len();
                    let boost_lbl = if boost_cnt > 0 {
                        format!("Boost Cards ({boost_cnt})")
                    } else {
                        "Boost Cards".to_string()
                    };
                    if ui
                        .add(egui::Button::new(boost_lbl).min_size(Vec2::new(0.0, 28.0)))
                        .clicked()
                    {
                        open_boost_now = true;
                    }
                    let acct_lbl = if self.logged_in {
                        format_account_handle(&self.nickname, &self.uid)
                    } else {
                        "Sign In".to_string()
                    };
                    if ui
                        .add(egui::Button::new(acct_lbl).min_size(Vec2::new(0.0, 28.0)))
                        .clicked()
                    {
                        open_account_now = true;
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if modal_primary_button(ui, "Done", true).clicked() {
                            close_now = true;
                        }
                    });
                });
            },
        );

        if trigger_tag_refresh {
            self.fetch_game_tags();
        }
        if let Some((tid, tname)) = picked_tag {
            self.profile.game_tag_id = tid;
            self.profile.game_tag_name = tname;
            self.save_profile();
        }
        if open_boost_now {
            self.show_boost_cards_modal = true;
            if self.logged_in && !self.boost_cards_fetched_session {
                self.fetch_boost_cards(false);
            }
        }
        if open_account_now {
            self.show_account_modal = true;
        }
        if open_yt_settings_now {
            self.settings_tab = SettingsTab::Stream;
            self.show_settings_modal = true;
            open = false;
        }
        if toggle_yt_live_now {
            if self.yt_is_live {
                self.stop_youtube_stream();
            } else {
                self.start_youtube_stream();
            }
        }
        if pick_yt_thumb_now {
            self.spawn_youtube_thumbnail_picker();
        }
        if clear_yt_thumb_now {
            self.profile.youtube.thumbnail_path.clear();
            self.yt_thumb_preview = None;
            self.save_profile();
        }
        if refresh_yt_broadcasts_now {
            self.fetch_youtube_broadcasts();
        }
        if close_now {
            open = false;
        }
        self.show_manage_broadcast_modal = open;
    }

    pub(in crate::app) fn ui_modal_boost_cards(&mut self, ctx: &egui::Context) {
        if !self.show_boost_cards_modal {
            return;
        }
        let mut open = self.show_boost_cards_modal;
        let mut trigger_refresh = false;
        let mut pending_use: Option<(String, String)> = None;

        let loading = self.boost_cards_inflight.load(Ordering::SeqCst);
        let consume_busy = self.boost_consume_inflight.load(Ordering::SeqCst);
        let active_boost = self.has_active_boost();
        let now = now_unix_secs();
        show_studio_modal(
            ctx,
            "obs_boost_cards_modal",
            "Boost Cards",
            None,
            416.0,
            &mut open,
            |ui, _inner_w| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Cards").color(TEXT_SECONDARY).size(12.0));
                    paint_count_pill(ui, self.boost_cards.len());
                    if active_boost {
                        let pill_label = if self.boosted_users > 0 {
                            format!("+{} boosted", self.boosted_users)
                        } else {
                            let rem = (self.active_boost_end_time - now).max(0);
                            if rem > 0 {
                                format!("Active ({})", format_boost_duration(rem))
                            } else {
                                "Active".to_string()
                            }
                        };
                        paint_status_pill(
                            ui,
                            STATE_EMERALD,
                            Color32::from_rgb(17, 34, 28),
                            Color32::from_rgb(26, 58, 46),
                            STATE_EMERALD,
                            &pill_label,
                        );
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let can_refresh =
                            self.logged_in && self.bridge.is_some() && !loading && !consume_busy;
                        if dock_button(ui, can_refresh, "Refresh").clicked() {
                            trigger_refresh = true;
                        }
                        if loading {
                            ui.spinner();
                        }
                    });
                });

                ui.add_space(6.0);
                ui.separator();
                ui.add_space(6.0);

                if !self.logged_in {
                    egui::Frame::new()
                        .fill(BG_STAGE)
                        .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                        .corner_radius(CornerRadius::same(5))
                        .inner_margin(Margin::symmetric(12, 18))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.vertical_centered(|ui| {
                                ui.label(
                                    RichText::new("Sign in first").color(TEXT_MUTED).size(12.5),
                                );
                            });
                        });
                } else if self.boost_cards.is_empty() {
                    let msg = if loading {
                        "Loading..."
                    } else {
                        "No boost cards"
                    };
                    egui::Frame::new()
                        .fill(BG_STAGE)
                        .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                        .corner_radius(CornerRadius::same(5))
                        .inner_margin(Margin::symmetric(12, 18))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.vertical_centered(|ui| {
                                ui.label(RichText::new(msg).color(TEXT_MUTED).size(12.5));
                            });
                        });
                } else {
                    egui::ScrollArea::vertical()
                        .id_salt("obs_boost_cards_scroll")
                        .max_height(280.0)
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 5.0;
                            for card in &self.boost_cards {
                                let expired = card.expire_time > 0 && card.expire_time <= now;
                                let dur = format_boost_duration(card.effective_duration_sec);
                                let exp = format_boost_expiry(card.expire_time, now);
                                let meta = match (dur.is_empty(), exp.is_empty()) {
                                    (false, false) => format!("{dur}  ·  {exp}"),
                                    (false, true) => dur,
                                    (true, false) => exp,
                                    (true, true) => String::new(),
                                };
                                let blocker = boost_use_blocker(
                                    self.logged_in,
                                    self.is_live,
                                    active_boost,
                                    expired,
                                );
                                let can_use =
                                    blocker.is_none() && !consume_busy && self.bridge.is_some();

                                egui::Frame::new()
                                    .fill(BG_STAGE)
                                    .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                                    .corner_radius(CornerRadius::same(5))
                                    .inner_margin(Margin::symmetric(10, 8))
                                    .show(ui, |ui| {
                                        let row_w = ui.available_width();
                                        let btn_w = 56.0_f32;
                                        let left_w = (row_w - btn_w - 10.0).max(120.0);
                                        ui.horizontal(|ui| {
                                            ui.allocate_ui_with_layout(
                                                Vec2::new(left_w, 0.0),
                                                Layout::top_down(Align::LEFT),
                                                |ui| {
                                                    ui.set_max_width(left_w);
                                                    ui.spacing_mut().item_spacing.y = 2.0;
                                                    ui.add(
                                                        egui::Label::new(
                                                            RichText::new(&card.name)
                                                                .color(if expired {
                                                                    TEXT_MUTED
                                                                } else {
                                                                    TEXT_PRIMARY
                                                                })
                                                                .strong()
                                                                .size(12.5),
                                                        )
                                                        .truncate(),
                                                    );
                                                    if !meta.is_empty() {
                                                        ui.add(
                                                            egui::Label::new(
                                                                RichText::new(meta)
                                                                    .color(TEXT_MUTED)
                                                                    .size(11.0),
                                                            )
                                                            .truncate(),
                                                        );
                                                    }
                                                },
                                            );
                                            ui.with_layout(
                                                Layout::right_to_left(Align::Center),
                                                |ui| {
                                                    let btn = if can_use {
                                                        egui::Button::new(
                                                            RichText::new("Use")
                                                                .color(Color32::WHITE)
                                                                .strong()
                                                                .size(12.0),
                                                        )
                                                        .fill(ACCENT_CRIMSON)
                                                        .stroke(Stroke::NONE)
                                                        .min_size(Vec2::new(btn_w, DOCK_BUTTON_H))
                                                    } else {
                                                        egui::Button::new(
                                                            RichText::new("Use")
                                                                .color(TEXT_MUTED)
                                                                .size(12.0),
                                                        )
                                                        .min_size(Vec2::new(btn_w, DOCK_BUTTON_H))
                                                    };
                                                    let resp = ui.add_enabled(can_use, btn);
                                                    if can_use {
                                                        if resp.clicked() {
                                                            pending_use = Some((
                                                                card.id.clone(),
                                                                card.task_id.clone(),
                                                            ));
                                                        }
                                                    } else {
                                                        let tip =
                                                            blocker.unwrap_or(if consume_busy {
                                                                "Please wait"
                                                            } else {
                                                                "Starting"
                                                            });
                                                        resp.on_disabled_hover_text(tip);
                                                    }
                                                },
                                            );
                                        });
                                    });
                            }
                        });
                }
            },
        );

        if trigger_refresh {
            self.fetch_boost_cards(true);
        }
        if let Some((card_id, task_id)) = pending_use {
            self.pending_confirm = Some(ConfirmAction::ConsumeBoostCard { card_id, task_id });
        }
        self.show_boost_cards_modal = open;
    }
}
