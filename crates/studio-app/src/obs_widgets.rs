use crate::obs_icons::{ObsIcon, paint_icon};
use crate::obs_model::{
    AudioChannelKind, LayerKind, ObsAudioChannel, db_to_meter_fraction, fader_value_from_x,
    linear_peak_to_db,
};
use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2,
};

pub const OBS_BLUE_ACCENT: Color32 = Color32::from_rgb(58, 102, 214); // #3A66D6
pub const OBS_BLUE_SELECTED: Color32 = Color32::from_rgb(47, 84, 184); // #2F54B8

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioMenuAction {
    ToggleLockVolume,
    UnhideAll,
    Hide,
    Rename,
    CopyFilters,
    PasteFilters,
    ToggleVerticalLayout,
    OpenFilters,
    OpenProperties,
    OpenAdvancedAudioProperties,
    Remove,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AddSourceChoice {
    Layer(LayerKind),
    Audio(AudioChannelKind),
}

pub fn sources_add_popup_menu(
    ui: &mut egui::Ui,
    available: impl Fn(LayerKind) -> bool,
) -> Option<AddSourceChoice> {
    use AddSourceChoice::{Audio, Layer};
    use LayerKind::*;
    const GROUPS: &[(&str, &[AddSourceChoice])] = &[
        (
            "CAPTURE",
            &[
                Layer(Monitor),
                Layer(Game),
                Layer(Window),
                Layer(Camera),
                Layer(MobileCast),
            ],
        ),
        (
            "MEDIA",
            &[
                Layer(Browser),
                Layer(Image),
                Layer(ImageSlideshow),
                Layer(Media),
                Layer(Text),
                Layer(Color),
            ],
        ),
        ("LIVE WIDGETS", &[Layer(AlertBox), Layer(ViewerWishes)]),
        (
            "AUDIO",
            &[
                Audio(AudioChannelKind::Mic),
                Audio(AudioChannelKind::Speaker),
                Audio(AudioChannelKind::App),
            ],
        ),
        ("ORGANIZE", &[Layer(Group), Layer(NestedScene)]),
    ];
    let id = ui.make_persistent_id("source_search");
    let frame = ui.ctx().cumulative_pass_nr();
    let (last, mut query) = ui
        .data_mut(|d| d.remove_temp::<(u64, String)>(id))
        .unwrap_or_default();
    if last + 1 < frame {
        query.clear();
    }
    ui.set_width(258.0);
    ui.spacing_mut().item_spacing.y = 1.0;
    ui.add(
        egui::TextEdit::singleline(&mut query)
            .hint_text("Search sources...")
            .desired_width(f32::INFINITY),
    );
    let mut picked = None;
    let filter = query.trim().to_ascii_lowercase();
    egui::ScrollArea::vertical()
        .max_height(370.0)
        .min_scrolled_height(370.0)
        .show(ui, |ui| {
            let mut any = false;
            for &(section, items) in GROUPS {
                let mut header = false;
                for &choice in items {
                    if let Layer(kind) = choice
                        && !available(kind)
                    {
                        continue;
                    }
                    let (icon, label) = match choice {
                        Layer(k) => (ObsIcon::for_layer(k), k.obs_name()),
                        Audio(AudioChannelKind::Mic) => {
                            (ObsIcon::Mic, "Audio Input Capture (Microphone)")
                        }
                        Audio(AudioChannelKind::Speaker) => {
                            (ObsIcon::SpeakerOn, "Audio Output Capture (Desktop)")
                        }
                        Audio(AudioChannelKind::App) => (ObsIcon::AppAudio, "App Audio Capture"),
                    };
                    if !filter.is_empty()
                        && !label.to_ascii_lowercase().contains(&filter)
                        && !section.to_ascii_lowercase().contains(&filter)
                    {
                        continue;
                    }
                    if !header {
                        ui.add_space(5.0);
                        ui.label(
                            egui::RichText::new(section)
                                .size(10.5)
                                .strong()
                                .color(Color32::from_rgb(151, 175, 218)),
                        );
                        header = true;
                        any = true;
                    }
                    let (r, resp) = ui
                        .allocate_exact_size(Vec2::new(ui.available_width(), 24.0), Sense::click());
                    if resp.hovered() || resp.has_focus() {
                        ui.painter()
                            .rect_filled(r, CornerRadius::same(3), OBS_BLUE_SELECTED);
                    }
                    let fg = Color32::from_gray(236);
                    paint_icon(
                        ui.painter(),
                        Rect::from_center_size(
                            Pos2::new(r.left() + 14.0, r.center().y),
                            Vec2::splat(16.0),
                        ),
                        icon,
                        fg,
                    );
                    ui.painter().text(
                        Pos2::new(r.left() + 30.0, r.center().y),
                        Align2::LEFT_CENTER,
                        label,
                        FontId::proportional(12.5),
                        fg,
                    );
                    if resp.clicked() {
                        picked = Some(choice);
                        ui.close_menu();
                    }
                }
            }
            if !any {
                ui.add_space(8.0);
                ui.weak("No matching sources");
            }
        });
    if picked.is_none() {
        ui.data_mut(|d| d.insert_temp(id, (frame, query)));
    }
    picked
}

/// Renders the OBS Audio Mixer `⋮` context menu matching the reference screenshot.
pub fn audio_dots_menu_items(
    ui: &mut egui::Ui,
    ch: &ObsAudioChannel,
    has_filter_clipboard: bool,
    hidden_count: usize,
    vertical_layout: bool,
) -> Option<AudioMenuAction> {
    ui.set_min_width(188.0);
    let mut picked = None;

    let item = |ui: &mut egui::Ui, label: &str, enabled: bool, checked: Option<bool>| -> bool {
        let clicked = if let Some(mut on) = checked {
            ui.add_enabled(enabled, egui::Checkbox::new(&mut on, label))
                .changed()
        } else {
            let btn = egui::Button::new(egui::RichText::new(label).size(12.0))
                .min_size(Vec2::new(ui.available_width(), 24.0));
            ui.add_enabled(enabled, btn).clicked()
        };
        if clicked {
            ui.close_menu();
        }
        clicked
    };

    if item(ui, "Lock Volume", true, Some(ch.locked)) {
        picked = Some(AudioMenuAction::ToggleLockVolume);
    }
    ui.separator();
    if item(ui, "Unhide All", hidden_count > 0, None) {
        picked = Some(AudioMenuAction::UnhideAll);
    }
    if item(ui, "Hide", true, None) {
        picked = Some(AudioMenuAction::Hide);
    }
    if item(ui, "Rename...", true, None) {
        picked = Some(AudioMenuAction::Rename);
    }
    ui.separator();
    if item(ui, "Copy Filters", true, None) {
        picked = Some(AudioMenuAction::CopyFilters);
    }
    if item(ui, "Paste Filters", has_filter_clipboard, None) {
        picked = Some(AudioMenuAction::PasteFilters);
    }
    ui.separator();
    if item(ui, "Vertical Layout", true, Some(vertical_layout)) {
        picked = Some(AudioMenuAction::ToggleVerticalLayout);
    }
    ui.separator();
    if item(ui, "Filters", true, None) {
        picked = Some(AudioMenuAction::OpenFilters);
    }
    if item(ui, "Properties", true, None) {
        picked = Some(AudioMenuAction::OpenProperties);
    }
    if item(ui, "Advanced Audio Properties", true, None) {
        picked = Some(AudioMenuAction::OpenAdvancedAudioProperties);
    }
    ui.separator();
    if item(ui, "Remove", true, None) {
        picked = Some(AudioMenuAction::Remove);
    }

    picked
}

/// Calibrated OBS stereo peak meter (-60 dB .. 0 dB) with green / amber / red zones and dB ruler.
pub fn paint_obs_db_meter_horizontal(
    ui: &mut egui::Ui,
    left_peak: f32,
    right_peak: f32,
    muted: bool,
) {
    let w = ui.available_width().max(80.0);
    let total_h = 22.0_f32;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, total_h), Sense::hover());
    let painter = ui.painter();

    let bar_h = 4.0_f32;
    let l_rect = Rect::from_min_max(
        Pos2::new(rect.min.x, rect.min.y + 1.0),
        Pos2::new(rect.max.x, rect.min.y + 1.0 + bar_h),
    );
    let r_rect = Rect::from_min_max(
        Pos2::new(rect.min.x, rect.min.y + 6.0),
        Pos2::new(rect.max.x, rect.min.y + 6.0 + bar_h),
    );

    let l_frac = if muted {
        0.0
    } else {
        db_to_meter_fraction(linear_peak_to_db(left_peak))
    };
    let r_frac = if muted {
        0.0
    } else {
        db_to_meter_fraction(linear_peak_to_db(right_peak))
    };

    // OBS dB band boundaries: -60..-20 (0..0.667) green, -20..-9 (0.667..0.85) amber, -9..0 (0.85..1.0) red
    let bands: [(f32, f32, Color32, Color32); 3] = [
        (
            0.0,
            40.0 / 60.0,
            Color32::from_rgb(38, 127, 60),
            Color32::from_rgb(20, 56, 30),
        ),
        (
            40.0 / 60.0,
            51.0 / 60.0,
            Color32::from_rgb(176, 134, 24),
            Color32::from_rgb(66, 54, 18),
        ),
        (
            51.0 / 60.0,
            1.0,
            Color32::from_rgb(186, 40, 44),
            Color32::from_rgb(70, 22, 26),
        ),
    ];

    for (bar_rect, frac) in [(l_rect, l_frac), (r_rect, r_frac)] {
        let bw = bar_rect.width();
        for (b0, b1, lit, dim) in bands {
            let x0 = bar_rect.min.x + bw * b0;
            let x1 = bar_rect.min.x + bw * b1;
            painter.rect_filled(
                Rect::from_min_max(Pos2::new(x0, bar_rect.min.y), Pos2::new(x1, bar_rect.max.y)),
                CornerRadius::ZERO,
                dim,
            );
            if frac > b0 {
                let fill_end = bar_rect.min.x + bw * frac.min(b1);
                painter.rect_filled(
                    Rect::from_min_max(
                        Pos2::new(x0, bar_rect.min.y),
                        Pos2::new(fill_end, bar_rect.max.y),
                    ),
                    CornerRadius::ZERO,
                    lit,
                );
            }
        }
    }

    // Calibrated numeric dB ruler underneath (-60 to 0)
    let tick_y = rect.min.y + 11.0;
    let label_y = rect.min.y + 17.5;
    let ticks: &[i32] = if w >= 210.0 {
        &[-60, -55, -50, -45, -40, -35, -30, -25, -20, -15, -10, -5, 0]
    } else if w >= 130.0 {
        &[-60, -50, -40, -30, -20, -10, 0]
    } else {
        &[-60, -40, -20, 0]
    };
    let tick_col = Color32::from_rgb(110, 122, 142);
    for &db in ticks {
        let t = ((db + 60) as f32) / 60.0;
        let x = rect.min.x + w * t;
        painter.line_segment(
            [Pos2::new(x, tick_y), Pos2::new(x, tick_y + 2.5)],
            Stroke::new(1.0_f32, tick_col),
        );
        let align = if db == -60 {
            Align2::LEFT_CENTER
        } else if db == 0 {
            Align2::RIGHT_CENTER
        } else {
            Align2::CENTER_CENTER
        };
        painter.text(
            Pos2::new(x, label_y),
            align,
            db.to_string(),
            FontId::proportional(8.5),
            tick_col,
        );
    }
}

/// Calibrated OBS vertical stereo meter (-60..0 dB) for Vertical Mixer Layout.
pub fn paint_obs_db_meter_vertical(
    ui: &mut egui::Ui,
    height: f32,
    left_peak: f32,
    right_peak: f32,
    muted: bool,
) {
    let w = 16.0_f32;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, height.max(48.0)), Sense::hover());
    let painter = ui.painter();

    let l_rect = Rect::from_min_max(
        Pos2::new(rect.min.x + 1.0, rect.min.y),
        Pos2::new(rect.min.x + 7.0, rect.max.y),
    );
    let r_rect = Rect::from_min_max(
        Pos2::new(rect.min.x + 9.0, rect.min.y),
        Pos2::new(rect.min.x + 15.0, rect.max.y),
    );
    let l_frac = if muted {
        0.0
    } else {
        db_to_meter_fraction(linear_peak_to_db(left_peak))
    };
    let r_frac = if muted {
        0.0
    } else {
        db_to_meter_fraction(linear_peak_to_db(right_peak))
    };

    let bands: [(f32, f32, Color32, Color32); 3] = [
        (
            0.0,
            40.0 / 60.0,
            Color32::from_rgb(38, 127, 60),
            Color32::from_rgb(20, 56, 30),
        ),
        (
            40.0 / 60.0,
            51.0 / 60.0,
            Color32::from_rgb(176, 134, 24),
            Color32::from_rgb(66, 54, 18),
        ),
        (
            51.0 / 60.0,
            1.0,
            Color32::from_rgb(186, 40, 44),
            Color32::from_rgb(70, 22, 26),
        ),
    ];

    for (bar_rect, frac) in [(l_rect, l_frac), (r_rect, r_frac)] {
        let bh = bar_rect.height();
        for (b0, b1, lit, dim) in bands {
            let y_bot = bar_rect.max.y - bh * b0;
            let y_top = bar_rect.max.y - bh * b1;
            painter.rect_filled(
                Rect::from_min_max(
                    Pos2::new(bar_rect.min.x, y_top),
                    Pos2::new(bar_rect.max.x, y_bot),
                ),
                CornerRadius::ZERO,
                dim,
            );
            if frac > b0 {
                let y_lit_top = bar_rect.max.y - bh * frac.min(b1);
                painter.rect_filled(
                    Rect::from_min_max(
                        Pos2::new(bar_rect.min.x, y_lit_top),
                        Pos2::new(bar_rect.max.x, y_bot),
                    ),
                    CornerRadius::ZERO,
                    lit,
                );
            }
        }
    }
}

/// OBS-style horizontal volume fader with royal-blue active track, tick marks, and rounded pill thumb.
pub fn obs_horizontal_fader(
    ui: &mut egui::Ui,
    volume: &mut f32,
    muted: bool,
    locked: bool,
) -> bool {
    let sense = if locked {
        Sense::hover()
    } else {
        Sense::click_and_drag()
    };
    let (rect, resp) =
        ui.allocate_exact_size(Vec2::new(ui.available_width().max(48.0), 18.0), sense);
    let thumb_w = 14.0_f32;
    let thumb_h = 9.0_f32;
    let x0 = rect.min.x + thumb_w * 0.5;
    let x1 = (rect.max.x - thumb_w * 0.5).max(x0 + 12.0);
    let mut changed = false;

    if !locked {
        if resp.double_clicked() {
            changed = (*volume - 1.0).abs() > f32::EPSILON;
            *volume = 1.0;
        } else if (resp.dragged() || resp.clicked() || resp.drag_started())
            && let Some(p) = resp.interact_pointer_pos()
        {
            let v = fader_value_from_x(p.x, x0, x1);
            if (v - *volume).abs() > f32::EPSILON {
                *volume = v;
                changed = true;
            }
        }
    }

    let painter = ui.painter();
    let cy = rect.center().y;
    // Subtle tick marks matching OBS fader rail
    let tick_col = Color32::from_rgb(76, 88, 110);
    for i in 0..=8 {
        let tx = x0 + (x1 - x0) * (i as f32 / 8.0);
        let th = if i == 4 { 5.5 } else { 3.5 };
        painter.line_segment(
            [Pos2::new(tx, cy - th), Pos2::new(tx, cy + th)],
            Stroke::new(1.0_f32, tick_col),
        );
    }

    let rail = Rect::from_min_max(Pos2::new(x0, cy - 1.75), Pos2::new(x1, cy + 1.75));
    painter.rect_filled(rail, CornerRadius::same(2), Color32::from_rgb(48, 57, 74));

    let t = (*volume / 2.0).clamp(0.0, 1.0);
    let kx = x0 + (x1 - x0) * t;
    let fill_col = if muted || locked {
        Color32::from_rgb(90, 102, 122)
    } else {
        OBS_BLUE_ACCENT
    };
    painter.rect_filled(
        Rect::from_min_max(rail.min, Pos2::new(kx, rail.max.y)),
        CornerRadius::same(2),
        fill_col,
    );

    let thumb_rect = Rect::from_center_size(Pos2::new(kx, cy), Vec2::new(thumb_w, thumb_h));
    let thumb_fill = if locked {
        Color32::from_rgb(120, 130, 146)
    } else if resp.hovered() || resp.dragged() {
        Color32::WHITE
    } else {
        Color32::from_rgb(232, 237, 245)
    };
    painter.rect(
        thumb_rect,
        CornerRadius::same(4),
        thumb_fill,
        Stroke::new(1.0_f32, Color32::from_rgb(20, 24, 34)),
        StrokeKind::Outside,
    );

    if locked {
        resp.on_hover_text("Volume locked");
    } else {
        resp.on_hover_text(format!(
            "{}% (double-click: 100%)",
            (*volume * 100.0).round() as i32
        ));
    }
    changed
}

/// Vertical volume fader for OBS Vertical Mixer Layout.
pub fn obs_vertical_fader(
    ui: &mut egui::Ui,
    height: f32,
    volume: &mut f32,
    muted: bool,
    locked: bool,
) -> bool {
    let sense = if locked {
        Sense::hover()
    } else {
        Sense::click_and_drag()
    };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(20.0, height.max(48.0)), sense);
    let y_top = rect.min.y + 6.0;
    let y_bot = (rect.max.y - 6.0).max(y_top + 12.0);
    let mut changed = false;

    if !locked {
        if resp.double_clicked() {
            changed = (*volume - 1.0).abs() > f32::EPSILON;
            *volume = 1.0;
        } else if (resp.dragged() || resp.clicked() || resp.drag_started())
            && let Some(p) = resp.interact_pointer_pos()
        {
            let t = ((y_bot - p.y) / (y_bot - y_top)).clamp(0.0, 1.0);
            let v = (t * 2.0).clamp(0.0, 2.0);
            if (v - *volume).abs() > f32::EPSILON {
                *volume = v;
                changed = true;
            }
        }
    }

    let painter = ui.painter();
    let cx = rect.center().x;
    let rail = Rect::from_min_max(Pos2::new(cx - 1.75, y_top), Pos2::new(cx + 1.75, y_bot));
    painter.rect_filled(rail, CornerRadius::same(2), Color32::from_rgb(48, 57, 74));
    let t = (*volume / 2.0).clamp(0.0, 1.0);
    let ky = y_bot - (y_bot - y_top) * t;
    let fill_col = if muted || locked {
        Color32::from_rgb(90, 102, 122)
    } else {
        OBS_BLUE_ACCENT
    };
    painter.rect_filled(
        Rect::from_min_max(Pos2::new(rail.min.x, ky), rail.max),
        CornerRadius::same(2),
        fill_col,
    );
    let thumb = Rect::from_center_size(Pos2::new(cx, ky), Vec2::new(14.0, 8.0));
    painter.rect(
        thumb,
        CornerRadius::same(3),
        if locked {
            Color32::from_rgb(120, 130, 146)
        } else {
            Color32::from_rgb(236, 240, 248)
        },
        Stroke::new(1.0_f32, Color32::from_rgb(20, 24, 34)),
        StrokeKind::Outside,
    );
    changed
}
