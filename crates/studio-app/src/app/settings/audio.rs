use super::*;

impl StudioLiteApp {
    pub(in crate::app) fn ui_modal_add_audio(&mut self, ctx: &egui::Context) {
        if !self.show_add_audio_modal {
            return;
        }
        let mut open = self.show_add_audio_modal;
        let mut close_now = false;
        let mut trigger_refresh = false;
        let mut add_selected: Option<AudioCandidate> = None;

        let (audio_modal_title, audio_modal_icon) = if self.add_audio_kind_locked {
            match self.add_audio_kind {
                AudioChannelKind::Mic => ("Create Audio Input Capture", ObsIcon::Mic),
                AudioChannelKind::Speaker => ("Create Audio Output Capture", ObsIcon::SpeakerOn),
                AudioChannelKind::App => ("Create Application Audio Capture", ObsIcon::AppAudio),
            }
        } else {
            ("Add Audio", ObsIcon::SpeakerOn)
        };

        show_studio_modal(
            ctx,
            "obs_add_audio_modal",
            audio_modal_title,
            Some(audio_modal_icon),
            428.0,
            &mut open,
            |ui, inner_w| {
                if !self.add_audio_kind_locked {
                    // Full-width recessed 3-way segmented switcher when opened from Audio Mixer '+'
                    egui::Frame::new()
                        .fill(BG_STAGE)
                        .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(Margin::same(3))
                        .show(ui, |ui| {
                            ui.set_width((inner_w - 8.0).max(240.0));
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 3.0;
                                let seg_w = ((inner_w - 14.0) / 3.0).floor().max(80.0);
                                for (kind, icon, lbl) in [
                                    (AudioChannelKind::Mic, ObsIcon::Mic, "Microphone"),
                                    (
                                        AudioChannelKind::Speaker,
                                        ObsIcon::SpeakerOn,
                                        "Desktop Audio",
                                    ),
                                    (AudioChannelKind::App, ObsIcon::AppAudio, "App Audio"),
                                ] {
                                    if segmented_icon_tab(
                                        ui,
                                        icon,
                                        lbl,
                                        self.add_audio_kind == kind,
                                        seg_w,
                                        28.0,
                                    )
                                    .clicked()
                                    {
                                        self.add_audio_kind = kind;
                                        self.add_audio_idx = 0;
                                        self.add_audio_name = kind.label().to_string();
                                    }
                                }
                            });
                        });
                    ui.add_space(12.0);
                }

                ui.label(RichText::new("Name").color(TEXT_SECONDARY).size(11.5));
                ui.add_space(2.0);
                ui.add(
                    egui::TextEdit::singleline(&mut self.add_audio_name)
                        .desired_width(inner_w)
                        .margin(Margin::symmetric(10, 6)),
                );

                let list: &[AudioCandidate] = match self.add_audio_kind {
                    AudioChannelKind::Mic => &self.catalog.mics,
                    AudioChannelKind::Speaker => &self.catalog.speakers,
                    AudioChannelKind::App => &self.catalog.app_audios,
                };

                ui.add_space(10.0);
                let dev_field_lbl = if self.add_audio_kind == AudioChannelKind::App {
                    "Application"
                } else {
                    "Device"
                };
                ui.label(
                    RichText::new(dev_field_lbl)
                        .color(TEXT_SECONDARY)
                        .size(11.5),
                );
                ui.add_space(2.0);

                let combo_w = (inner_w - 34.0).max(180.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    if list.is_empty() {
                        let empty_msg = if self.add_audio_kind == AudioChannelKind::App
                            && !self.catalog.app_audio_supported
                        {
                            "Not supported"
                        } else if self.add_audio_kind == AudioChannelKind::App {
                            "No apps found"
                        } else {
                            "No devices found"
                        };
                        egui::Frame::new()
                            .fill(BG_STAGE)
                            .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                            .corner_radius(CornerRadius::same(5))
                            .inner_margin(Margin::symmetric(10, 5))
                            .show(ui, |ui| {
                                ui.set_min_size(Vec2::new((combo_w - 22.0).max(120.0), 18.0));
                                ui.label(RichText::new(empty_msg).color(TEXT_MUTED).size(12.0));
                            });
                    } else {
                        if self.add_audio_idx >= list.len() {
                            self.add_audio_idx = 0;
                        }
                        egui::ComboBox::from_id_salt("add_audio_dev_combo")
                            .selected_text(&list[self.add_audio_idx].label)
                            .width(combo_w)
                            .height(260.0)
                            .show_ui(ui, |ui| {
                                for (i, d) in list.iter().enumerate() {
                                    ui.selectable_value(&mut self.add_audio_idx, i, &d.label);
                                }
                            });
                    }

                    let (ref_rect, ref_resp) =
                        ui.allocate_exact_size(Vec2::splat(28.0), Sense::click());
                    let ref_fill = if ref_resp.hovered() {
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
                        if ref_resp.hovered() {
                            Color32::WHITE
                        } else {
                            ICON_IDLE
                        },
                    );
                    if ref_resp.on_hover_text("Refresh").clicked() {
                        trigger_refresh = true;
                    }
                });

                modal_footer_sep(ui, inner_w);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    let can_add = !list.is_empty();
                    if modal_primary_button(ui, "Add", can_add).clicked() && can_add {
                        add_selected = Some(list[self.add_audio_idx].clone());
                    }
                    if modal_secondary_button(ui, "Cancel").clicked() {
                        close_now = true;
                    }
                });
            },
        );

        if trigger_refresh {
            self.refresh_sources();
        }
        if let Some(cand) = add_selected {
            let target = (cand.kind == AudioChannelKind::App)
                .then(|| app_target_from_audio_payload(&cand.payload, &cand.id, &cand.label));
            self.profile.audio_channels.push(ObsAudioChannel {
                id: next_unique_id("aud"),
                name: if self.add_audio_name.trim().is_empty() {
                    cand.label.clone()
                } else {
                    self.add_audio_name.trim().into()
                },
                kind: cand.kind,
                device_id: cand.id,
                device_payload: cand.payload,
                target,
                ans_option: 0,
                agc_option: 1,
                ..ObsAudioChannel::default()
            });
            self.mark_scene_dirty();
            close_now = true;
        }
        if close_now {
            open = false;
        }
        self.show_add_audio_modal = open;
    }

    pub(in crate::app) fn ui_modal_edit_audio(&mut self, ctx: &egui::Context) {
        let Some(edit_aid) = self.edit_audio_channel_id.clone() else {
            return;
        };
        let ch_name = self
            .profile
            .audio_channels
            .iter()
            .find(|c| c.id == edit_aid)
            .map(|c| c.name.clone())
            .unwrap_or_else(|| "Audio".into());
        let mut open = true;
        let mut close_ok = false;
        let mut full_resync = false;
        let mut fast_update = None;
        let catalog_snap = self.catalog.clone();

        // Clean OBS Audio Device Properties layout (Ref Image 4)
        show_studio_modal(
            ctx,
            "obs_edit_audio_modal",
            format!("Properties for '{ch_name}'"),
            Some(ObsIcon::Gear),
            480.0,
            &mut open,
            |ui, inner_w| {
                let Some(ch) = self
                    .profile
                    .audio_channels
                    .iter_mut()
                    .find(|c| c.id == edit_aid)
                else {
                    return;
                };

                let list: &[AudioCandidate] = match ch.kind {
                    AudioChannelKind::Mic => &catalog_snap.mics,
                    AudioChannelKind::Speaker => &catalog_snap.speakers,
                    AudioChannelKind::App => &catalog_snap.app_audios,
                };
                let cur_dev_lbl = if ch.device_id == DEFAULT_AUDIO_DEVICE_ID {
                    let resolved = resolve_audio_channel_device_label(ch, &catalog_snap);
                    if resolved != "Default" && !resolved.is_empty() {
                        format!("Default ({resolved})")
                    } else {
                        "Default".to_string()
                    }
                } else {
                    resolve_audio_channel_device_label(ch, &catalog_snap)
                };
                let cur_app_exe = ch
                    .effective_app_target()
                    .map(|t| t.exe_name)
                    .unwrap_or_default();

                let field_lbl = if ch.kind == AudioChannelKind::App {
                    "Application"
                } else {
                    "Device"
                };
                let lbl_w = 78.0_f32;
                let ctrl_w = (inner_w - lbl_w - 8.0).max(200.0);
                ui.horizontal(|ui| {
                    ui.add_sized(
                        [lbl_w, 24.0],
                        egui::Label::new(RichText::new(field_lbl).color(TEXT_SECONDARY).size(12.0)),
                    );
                    egui::ComboBox::from_id_salt("edit_audio_dev_combo")
                        .selected_text(&cur_dev_lbl)
                        .width(ctrl_w)
                        .height(320.0)
                        .show_ui(ui, |ui| {
                            for d in list {
                                let is_selected = if ch.kind == AudioChannelKind::App {
                                    ch.device_id == d.id
                                        || (!cur_app_exe.is_empty()
                                            && app_target_from_audio_payload(
                                                &d.payload, &d.id, &d.label,
                                            )
                                            .exe_name
                                            .eq_ignore_ascii_case(&cur_app_exe))
                                } else {
                                    ch.device_id == d.id
                                };
                                if ui.selectable_label(is_selected, &d.label).clicked() {
                                    ch.device_id = d.id.clone();
                                    ch.device_payload = d.payload.clone();
                                    ch.target = (ch.kind == AudioChannelKind::App).then(|| {
                                        app_target_from_audio_payload(&d.payload, &d.id, &d.label)
                                    });
                                    full_resync = true;
                                }
                            }
                        });
                });

                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.add_sized(
                        [lbl_w, 24.0],
                        egui::Label::new(RichText::new("Name").color(TEXT_SECONDARY).size(12.0)),
                    );
                    if ui
                        .add(
                            egui::TextEdit::singleline(&mut ch.name)
                                .desired_width(ctrl_w)
                                .margin(Margin::symmetric(8, 5)),
                        )
                        .changed()
                    {
                        fast_update = Some(ch.clone());
                    }
                });

                modal_footer_sep(ui, inner_w);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if modal_primary_button(ui, "OK", true).clicked() {
                        close_ok = true;
                    }
                });
            },
        );

        if full_resync {
            self.mark_scene_dirty();
        } else if let Some(ch) = fast_update {
            self.push_single_audio_channel(&ch);
            self.save_profile();
        }
        if !open || close_ok {
            self.edit_audio_channel_id = None;
        }
    }

    pub(in crate::app) fn ui_modal_audio_filters(&mut self, ctx: &egui::Context) {
        let Some(aid) = self.edit_audio_filters_channel_id.clone() else {
            return;
        };
        let ch_name = self
            .profile
            .audio_channels
            .iter()
            .find(|c| c.id == aid)
            .map(|c| c.name.clone())
            .unwrap_or_else(|| "Audio".into());
        let mut open = true;
        let mut fast_update = None;

        show_studio_modal(
            ctx,
            "obs_audio_filters_modal",
            format!("Filters for '{ch_name}'"),
            Some(ObsIcon::Filters),
            396.0,
            &mut open,
            |ui, _inner_w| {
                let Some(ch) = self.profile.audio_channels.iter_mut().find(|c| c.id == aid) else {
                    return;
                };
                let mut f_mod = false;

                let ans_label = match ch.ans_option {
                    1 => "Low",
                    2 => "Medium",
                    3 => "High",
                    5 => "Auto",
                    _ => "Off",
                };
                egui::ComboBox::from_label("Noise Suppression")
                    .selected_text(ans_label)
                    .show_ui(ui, |ui| {
                        for (val, txt) in [
                            (0, "Off"),
                            (5, "Auto"),
                            (1, "Low"),
                            (2, "Medium"),
                            (3, "High"),
                        ] {
                            f_mod |= ui.selectable_value(&mut ch.ans_option, val, txt).changed();
                        }
                    });

                let agc_label = match ch.agc_option {
                    2 => "On",
                    1 => "Off",
                    _ => "Auto",
                };
                egui::ComboBox::from_label("Auto Gain Control")
                    .selected_text(agc_label)
                    .show_ui(ui, |ui| {
                        for (val, txt) in [(0, "Auto"), (1, "Off"), (2, "On")] {
                            f_mod |= ui.selectable_value(&mut ch.agc_option, val, txt).changed();
                        }
                    });

                let aec_label = match ch.aec_option {
                    1 => "On",
                    2 => "Auto",
                    _ => "Off",
                };
                egui::ComboBox::from_label("Echo Cancellation")
                    .selected_text(aec_label)
                    .show_ui(ui, |ui| {
                        for (val, txt) in [(0, "Off"), (1, "On"), (2, "Auto")] {
                            f_mod |= ui.selectable_value(&mut ch.aec_option, val, txt).changed();
                        }
                    });

                ui.add_space(4.0);
                f_mod |= ui.checkbox(&mut ch.mono, "Downmix to Mono").changed();

                if f_mod {
                    fast_update = Some(ch.clone());
                }
            },
        );

        if let Some(ch) = fast_update {
            self.push_single_audio_channel(&ch);
            // Re-sync audio pipeline when DSP filters change so pure WASAPI <-> Lyrax toggles cleanly
            if ch.kind == AudioChannelKind::Mic {
                self.mark_scene_dirty();
            }
            self.save_profile();
        }
        if !open {
            self.edit_audio_filters_channel_id = None;
        }
    }

    pub(in crate::app) fn ui_modal_advanced_audio_properties(&mut self, ctx: &egui::Context) {
        if !self.show_advanced_audio_modal {
            return;
        }
        let mut open = self.show_advanced_audio_modal;
        let mut updated_indices: Vec<usize> = Vec::new();

        show_studio_modal(
            ctx,
            "obs_advanced_audio_modal",
            "Advanced Audio Properties",
            Some(ObsIcon::Gear),
            780.0,
            &mut open,
            |ui, _inner_w| {
                if self.profile.audio_channels.is_empty() {
                    ui.label(RichText::new("No audio channels").color(TEXT_MUTED));
                    return;
                }
                egui::ScrollArea::horizontal()
                    .id_salt("obs_adv_audio_scroll")
                    .show(ui, |ui| {
                        egui::Grid::new("obs_adv_audio_table")
                            .num_columns(7)
                            .striped(true)
                            .spacing([12.0, 6.0])
                            .show(ui, |ui| {
                                for h in [
                                    "Name",
                                    "Status",
                                    "Volume",
                                    "Mono",
                                    "Balance",
                                    "Sync Offset",
                                    "Audio Monitoring",
                                ] {
                                    ui.label(RichText::new(h).strong().size(12.0));
                                }
                                ui.end_row();

                                for (idx, ch) in self.profile.audio_channels.iter_mut().enumerate()
                                {
                                    let mut ch_mod = false;
                                    ui.label(
                                        RichText::new(&ch.name).color(TEXT_PRIMARY).size(12.0),
                                    );
                                    let status = if ch.hidden {
                                        "Hidden"
                                    } else if ch.muted {
                                        "Muted"
                                    } else {
                                        "Active"
                                    };
                                    ui.label(
                                        RichText::new(status)
                                            .color(if ch.muted || ch.hidden {
                                                TEXT_MUTED
                                            } else {
                                                STATE_EMERALD
                                            })
                                            .size(11.5),
                                    );
                                    let mut pct = (ch.volume * 100.0).round();
                                    ui.horizontal(|ui| {
                                        if ui
                                            .add(
                                                egui::DragValue::new(&mut pct)
                                                    .range(0.0..=200.0)
                                                    .suffix("%"),
                                            )
                                            .changed()
                                        {
                                            ch.volume = (pct / 100.0).clamp(0.0, 2.0);
                                            ch_mod = true;
                                        }
                                        ui.label(
                                            RichText::new(linear_gain_to_db_label(
                                                ch.volume, ch.muted,
                                            ))
                                            .color(TEXT_MUTED)
                                            .size(10.5),
                                        );
                                    });
                                    ch_mod |= ui.checkbox(&mut ch.mono, "").changed();
                                    ch_mod |= ui
                                        .add(
                                            egui::Slider::new(&mut ch.balance, -1.0..=1.0)
                                                .fixed_decimals(2)
                                                .show_value(true),
                                        )
                                        .changed();
                                    ch_mod |= ui
                                        .add(
                                            egui::DragValue::new(&mut ch.sync_offset_ms)
                                                .range(0..=2000)
                                                .suffix(" ms"),
                                        )
                                        .changed();

                                    let mon_lbl = match ch.monitor_type {
                                        2 => "Monitor Only (mute output)",
                                        3 => "Monitor and Output",
                                        _ => "Monitor Off",
                                    };
                                    egui::ComboBox::from_id_salt(("adv_mon_combo", &ch.id))
                                        .selected_text(mon_lbl)
                                        .width(168.0)
                                        .show_ui(ui, |ui| {
                                            for (val, txt) in [
                                                (1, "Monitor Off"),
                                                (2, "Monitor Only (mute output)"),
                                                (3, "Monitor and Output"),
                                            ] {
                                                ch_mod |= ui
                                                    .selectable_value(
                                                        &mut ch.monitor_type,
                                                        val,
                                                        txt,
                                                    )
                                                    .changed();
                                            }
                                        });
                                    ui.end_row();
                                    if ch_mod {
                                        updated_indices.push(idx);
                                    }
                                }
                            });
                    });
            },
        );

        if !updated_indices.is_empty() {
            for idx in updated_indices {
                if let Some(ch) = self.profile.audio_channels.get(idx).cloned() {
                    self.push_single_audio_channel(&ch);
                }
            }
            self.save_profile();
        }
        self.show_advanced_audio_modal = open;
    }
}
