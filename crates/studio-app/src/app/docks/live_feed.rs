use super::*;

struct LiveFeedCardPalette {
    ribbon_top: Color32,
    ribbon_bot: Color32,
    ribbon_tail: Color32,
    frame_outer: Color32,
    frame_corner_dark: Color32,
    avatar_bg: Color32,
    avatar_fg: Color32,
    role_tag: Option<&'static str>,
}

fn live_feed_card_palette(item: &crate::obs_model::LiveFeedItem) -> LiveFeedCardPalette {
    match item.kind {
        LiveFeedKind::Follow => LiveFeedCardPalette {
            ribbon_top: Color32::from_rgb(146, 212, 34),
            ribbon_bot: Color32::from_rgb(86, 138, 10),
            ribbon_tail: Color32::from_rgb(62, 104, 8),
            frame_outer: Color32::from_rgb(118, 178, 20),
            frame_corner_dark: Color32::from_rgb(76, 122, 12),
            avatar_bg: Color32::from_rgb(28, 48, 20),
            avatar_fg: Color32::from_rgb(224, 252, 168),
            role_tag: Some("FOLLOW"),
        },
        LiveFeedKind::Like => LiveFeedCardPalette {
            ribbon_top: Color32::from_rgb(244, 72, 114),
            ribbon_bot: Color32::from_rgb(180, 24, 66),
            ribbon_tail: Color32::from_rgb(132, 16, 48),
            frame_outer: Color32::from_rgb(218, 44, 88),
            frame_corner_dark: Color32::from_rgb(148, 22, 58),
            avatar_bg: Color32::from_rgb(56, 20, 34),
            avatar_fg: Color32::from_rgb(255, 214, 224),
            role_tag: Some("LIKE"),
        },
        LiveFeedKind::Join => LiveFeedCardPalette {
            ribbon_top: Color32::from_rgb(58, 146, 184),
            ribbon_bot: Color32::from_rgb(30, 88, 122),
            ribbon_tail: Color32::from_rgb(20, 62, 88),
            frame_outer: Color32::from_rgb(46, 118, 154),
            frame_corner_dark: Color32::from_rgb(26, 74, 102),
            avatar_bg: Color32::from_rgb(18, 38, 52),
            avatar_fg: Color32::from_rgb(186, 234, 252),
            role_tag: Some("JOIN"),
        },
        LiveFeedKind::Chat if item.is_follower => LiveFeedCardPalette {
            ribbon_top: Color32::from_rgb(138, 198, 30),
            ribbon_bot: Color32::from_rgb(88, 136, 10),
            ribbon_tail: Color32::from_rgb(64, 102, 8),
            frame_outer: Color32::from_rgb(112, 168, 18),
            frame_corner_dark: Color32::from_rgb(76, 118, 12),
            avatar_bg: Color32::from_rgb(30, 48, 22),
            avatar_fg: Color32::from_rgb(217, 249, 157),
            role_tag: None,
        },
        LiveFeedKind::Gift => LiveFeedCardPalette {
            ribbon_top: Color32::from_rgb(232, 162, 28),
            ribbon_bot: Color32::from_rgb(168, 98, 10),
            ribbon_tail: Color32::from_rgb(124, 70, 6),
            frame_outer: Color32::from_rgb(198, 124, 16),
            frame_corner_dark: Color32::from_rgb(138, 82, 10),
            avatar_bg: Color32::from_rgb(54, 34, 14),
            avatar_fg: Color32::from_rgb(254, 240, 138),
            role_tag: None,
        },
        LiveFeedKind::Share => LiveFeedCardPalette {
            ribbon_top: Color32::from_rgb(36, 174, 206),
            ribbon_bot: Color32::from_rgb(18, 114, 142),
            ribbon_tail: Color32::from_rgb(12, 82, 106),
            frame_outer: Color32::from_rgb(26, 142, 174),
            frame_corner_dark: Color32::from_rgb(16, 94, 120),
            avatar_bg: Color32::from_rgb(16, 42, 56),
            avatar_fg: Color32::from_rgb(186, 230, 253),
            role_tag: Some("SHARE"),
        },
        LiveFeedKind::Subscribe => LiveFeedCardPalette {
            ribbon_top: Color32::from_rgb(148, 98, 250),
            ribbon_bot: Color32::from_rgb(94, 44, 198),
            ribbon_tail: Color32::from_rgb(66, 28, 148),
            frame_outer: Color32::from_rgb(124, 68, 232),
            frame_corner_dark: Color32::from_rgb(80, 38, 168),
            avatar_bg: Color32::from_rgb(38, 22, 68),
            avatar_fg: Color32::from_rgb(233, 213, 255),
            role_tag: Some("SUB"),
        },
        LiveFeedKind::HostChat => LiveFeedCardPalette {
            ribbon_top: Color32::from_rgb(254, 52, 92),
            ribbon_bot: Color32::from_rgb(184, 22, 58),
            ribbon_tail: Color32::from_rgb(134, 14, 42),
            frame_outer: Color32::from_rgb(225, 34, 76),
            frame_corner_dark: Color32::from_rgb(154, 18, 50),
            avatar_bg: Color32::from_rgb(58, 18, 32),
            avatar_fg: Color32::from_rgb(255, 228, 230),
            role_tag: Some("HOST"),
        },
        _ => LiveFeedCardPalette {
            ribbon_top: Color32::from_rgb(80, 84, 92),
            ribbon_bot: Color32::from_rgb(44, 47, 54),
            ribbon_tail: Color32::from_rgb(30, 33, 38),
            frame_outer: Color32::from_rgb(64, 67, 74),
            frame_corner_dark: Color32::from_rgb(44, 46, 52),
            avatar_bg: Color32::from_rgb(42, 47, 58),
            avatar_fg: Color32::from_rgb(226, 232, 240),
            role_tag: None,
        },
    }
}

pub(in crate::app) fn paint_faceted_gold_diamond(painter: &egui::Painter, center: Pos2, r: f32) {
    painter.add(egui::Shape::convex_polygon(
        vec![
            Pos2::new(center.x, center.y - r),
            Pos2::new(center.x + r * 0.88, center.y),
            Pos2::new(center.x, center.y + r),
            Pos2::new(center.x - r * 0.88, center.y),
        ],
        Color32::from_rgb(245, 158, 11),
        Stroke::new(0.8_f32, Color32::from_rgb(254, 240, 138)),
    ));
    painter.add(egui::Shape::convex_polygon(
        vec![
            Pos2::new(center.x, center.y - r * 0.92),
            Pos2::new(center.x + r * 0.2, center.y - r * 0.05),
            Pos2::new(center.x - r * 0.78, center.y - r * 0.05),
        ],
        Color32::from_rgb(254, 243, 199),
        Stroke::NONE,
    ));
    painter.add(egui::Shape::convex_polygon(
        vec![
            Pos2::new(center.x, center.y + r * 0.92),
            Pos2::new(center.x + r * 0.78, center.y + r * 0.05),
            Pos2::new(center.x - r * 0.1, center.y + r * 0.05),
        ],
        Color32::from_rgb(180, 83, 9),
        Stroke::NONE,
    ));
}

pub(in crate::app) fn paint_faceted_gem_diamond(painter: &egui::Painter, center: Pos2, r: f32) {
    // Outer indigo-violet facet matching the RPG diamond icon
    painter.add(egui::Shape::convex_polygon(
        vec![
            Pos2::new(center.x, center.y - r),
            Pos2::new(center.x + r * 0.88, center.y),
            Pos2::new(center.x, center.y + r),
            Pos2::new(center.x - r * 0.88, center.y),
        ],
        Color32::from_rgb(108, 116, 236),
        Stroke::new(0.7_f32, Color32::from_rgb(206, 212, 255)),
    ));
    // Upper-left bright specular facet
    painter.add(egui::Shape::convex_polygon(
        vec![
            Pos2::new(center.x, center.y - r * 0.92),
            Pos2::new(center.x + r * 0.2, center.y - r * 0.05),
            Pos2::new(center.x - r * 0.78, center.y - r * 0.05),
        ],
        Color32::from_rgb(186, 196, 255),
        Stroke::NONE,
    ));
    // Lower-right deep sapphire facet
    painter.add(egui::Shape::convex_polygon(
        vec![
            Pos2::new(center.x, center.y + r * 0.92),
            Pos2::new(center.x + r * 0.78, center.y + r * 0.05),
            Pos2::new(center.x - r * 0.1, center.y + r * 0.05),
        ],
        Color32::from_rgb(72, 78, 198),
        Stroke::NONE,
    ));
}

pub(in crate::app) fn paint_faceted_gem_heart(painter: &egui::Painter, center: Pos2, r: f32) {
    let base = Color32::from_rgb(236, 72, 88);
    let hl = Color32::from_rgb(255, 168, 162);
    painter.circle_filled(
        Pos2::new(center.x - r * 0.42, center.y - r * 0.24),
        r * 0.48,
        base,
    );
    painter.circle_filled(
        Pos2::new(center.x + r * 0.42, center.y - r * 0.24),
        r * 0.48,
        base,
    );
    painter.add(egui::Shape::convex_polygon(
        vec![
            Pos2::new(center.x - r * 0.86, center.y - r * 0.06),
            Pos2::new(center.x + r * 0.86, center.y - r * 0.06),
            Pos2::new(center.x, center.y + r * 0.92),
        ],
        base,
        Stroke::NONE,
    ));
    painter.circle_filled(
        Pos2::new(center.x - r * 0.38, center.y - r * 0.34),
        r * 0.2,
        hl,
    );
}

fn paint_tactical_avatar_frame(
    painter: &egui::Painter,
    av_rect: Rect,
    _pin_top_y: f32,
    pal: &LiveFeedCardPalette,
    monogram: &str,
    avatar_tex: Option<&TextureHandle>,
) {
    // Snap avatar box to integer coordinates so borders & monogram glyphs never shimmer on scroll
    let av_rect = Rect::from_min_size(
        Pos2::new(av_rect.min.x.round(), av_rect.min.y.round()),
        Vec2::new(av_rect.width().round(), av_rect.height().round()),
    );

    // 4 clean L-shaped corner brackets framing the avatar square
    let b = av_rect.expand(3.0);
    let arm = 6.0_f32;
    let bs = Stroke::new(2.0_f32, pal.frame_outer);
    // Top-left
    painter.line_segment([b.min, Pos2::new(b.min.x + arm, b.min.y)], bs);
    painter.line_segment([b.min, Pos2::new(b.min.x, b.min.y + arm)], bs);
    // Top-right
    let tr = Pos2::new(b.max.x, b.min.y);
    painter.line_segment([tr, Pos2::new(tr.x - arm, tr.y)], bs);
    painter.line_segment([tr, Pos2::new(tr.x, tr.y + arm)], bs);
    // Bottom-left
    let bl = Pos2::new(b.min.x, b.max.y);
    painter.line_segment([bl, Pos2::new(bl.x + arm, bl.y)], bs);
    painter.line_segment([bl, Pos2::new(bl.x, bl.y - arm)], bs);
    // Bottom-right
    painter.line_segment([b.max, Pos2::new(b.max.x - arm, b.max.y)], bs);
    painter.line_segment([b.max, Pos2::new(b.max.x, b.max.y - arm)], bs);

    // Metallic gold outer bezel + real TikTok profile photo (or clean centered monogram fallback)
    let inner_clip = av_rect.shrink(2.0);
    painter.rect_filled(av_rect, CornerRadius::ZERO, pal.avatar_bg);
    if let Some(tex) = avatar_tex {
        painter.image(
            tex.id(),
            inner_clip,
            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
            Color32::WHITE,
        );
    } else {
        let av_painter = painter.with_clip_rect(inner_clip);
        av_painter.text(
            Pos2::new(av_rect.center().x.round(), av_rect.center().y.round()),
            egui::Align2::CENTER_CENTER,
            monogram,
            FontId::proportional(13.0),
            pal.avatar_fg,
        );
    }
    painter.rect_stroke(
        av_rect,
        CornerRadius::ZERO,
        Stroke::new(2.0_f32, Color32::from_rgb(206, 166, 56)),
        StrokeKind::Inside,
    );
    painter.rect_stroke(
        inner_clip,
        CornerRadius::ZERO,
        Stroke::new(1.0_f32, Color32::from_rgb(12, 15, 22)),
        StrokeKind::Inside,
    );
}

pub(in crate::app) fn paint_live_feed_row(
    ui: &mut egui::Ui,
    item: &crate::obs_model::LiveFeedItem,
    light_cards: bool,
    avatar_tex: Option<&TextureHandle>,
) {
    let row_w = ui.available_width().max(200.0);

    // Compact system notices only; all user events (Chat, Follow, Like, Join, Gift, Share, Sub, Host)
    // render as full RPG/HUD tactical framed cards with real profile pictures.
    if item.kind == LiveFeedKind::System {
        egui::Frame::new()
            .fill(Color32::from_rgb(20, 24, 34))
            .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
            .corner_radius(CornerRadius::same(4))
            .inner_margin(Margin::symmetric(8, 4))
            .show(ui, |ui| {
                ui.set_min_width((row_w - 18.0).max(120.0));
                ui.add(
                    egui::Label::new(RichText::new(&item.text).color(TEXT_MUTED).size(10.5)).wrap(),
                );
            });
        return;
    }

    // RPG/HUD Tactical Framed Card (Avatar brackets + overlapping swallowtail ribbon + inner gold frame)
    let pal = live_feed_card_palette(item);
    let body_bg = if light_cards {
        Color32::from_rgb(244, 246, 249)
    } else {
        Color32::from_rgb(20, 24, 33)
    };
    let body_fg = if light_cards {
        Color32::from_rgb(30, 36, 44)
    } else {
        Color32::from_rgb(238, 242, 248)
    };
    let inner_gold = if light_cards {
        Color32::from_rgb(186, 158, 108)
    } else {
        Color32::from_rgb(148, 124, 82)
    };

    let body_text = match item.kind {
        LiveFeedKind::Gift => {
            if item.diamonds > 0 {
                format!(
                    "Sent {} x{} ({} diamonds)",
                    item.gift_name, item.count, item.diamonds
                )
            } else {
                format!("Sent {} x{}", item.gift_name, item.count)
            }
        }
        LiveFeedKind::Follow => "New follower! Followed your channel".to_string(),
        LiveFeedKind::Share => "Shared the LIVE stream!".to_string(),
        LiveFeedKind::Like => {
            if item.count > 1 {
                format!("Sent {} likes to the LIVE!", item.count)
            } else {
                "Liked the LIVE stream!".to_string()
            }
        }
        LiveFeedKind::Join => "Joined the LIVE room!".to_string(),
        _ => item.text.clone(),
    };

    let avatar_col_w = 40.0_f32;
    let card_left_offset = avatar_col_w + 6.0;
    let card_w = (row_w - card_left_offset - 2.0).max(148.0);
    let ribbon_h = 20.5_f32;
    let ribbon_above_body = 8.5_f32;
    let text_wrap_w = (card_w - 28.0).max(96.0);

    let text_galley =
        ui.painter()
            .layout(body_text, FontId::proportional(11.5), body_fg, text_wrap_w);
    let body_h = (text_galley.size().y + 24.0).max(38.0);
    let total_h = (ribbon_above_body + body_h + 2.0).max(48.0);

    let (full_rect, _) = ui.allocate_exact_size(Vec2::new(row_w, total_h), Sense::hover());
    let painter = ui.painter();

    // 1. Left tactical avatar frame (28x28) with antenna pin, 4 corner brackets, and real user photo
    let av_size = 28.0_f32;
    let av_x = full_rect.min.x + 4.0;
    let av_y = full_rect.min.y + 9.0;
    let av_rect = Rect::from_min_size(Pos2::new(av_x, av_y), Vec2::splat(av_size));
    // Prefer first ASCII alphanumeric char so emoji/symbol usernames never render tofu glyphs
    let monogram = item
        .username
        .chars()
        .find(|c| c.is_ascii_alphanumeric())
        .or_else(|| item.username.chars().find(|c| c.is_alphanumeric()))
        .map(|c| c.to_uppercase().to_string())
        .unwrap_or_else(|| "U".to_string());
    paint_tactical_avatar_frame(
        painter,
        av_rect,
        full_rect.min.y + 1.0,
        &pal,
        &monogram,
        avatar_tex,
    );

    // 2. Message body box with thick themed outer frame, bottom reinforcement bars,
    //    warm gold inner hairline, 4 inner corner diamonds, and left/right midpoint dot-ticks
    let body_rect = Rect::from_min_size(
        Pos2::new(
            full_rect.min.x + card_left_offset,
            full_rect.min.y + ribbon_above_body,
        ),
        Vec2::new(card_w, body_h),
    );
    painter.rect_filled(body_rect, CornerRadius::ZERO, body_bg);
    painter.rect_stroke(
        body_rect,
        CornerRadius::ZERO,
        Stroke::new(2.8_f32, pal.frame_outer),
        StrokeKind::Inside,
    );
    // Dual-tone bottom-left & bottom-right frame accents
    let corner_bar_w = (card_w * 0.14).clamp(16.0, 28.0);
    painter.rect_filled(
        Rect::from_min_size(
            Pos2::new(body_rect.min.x + 2.5, body_rect.max.y - 4.8),
            Vec2::new(corner_bar_w, 2.4),
        ),
        CornerRadius::ZERO,
        pal.frame_corner_dark,
    );
    painter.rect_filled(
        Rect::from_min_size(
            Pos2::new(body_rect.max.x - 2.5 - corner_bar_w, body_rect.max.y - 4.8),
            Vec2::new(corner_bar_w, 2.4),
        ),
        CornerRadius::ZERO,
        pal.frame_corner_dark,
    );

    // Inner champagne-gold hairline rectangle
    let inner_rect = body_rect.shrink(5.0);
    painter.rect_stroke(
        inner_rect,
        CornerRadius::ZERO,
        Stroke::new(1.0_f32, inner_gold),
        StrokeKind::Inside,
    );

    // 3. Wrapped message body text
    painter.galley(
        Pos2::new(body_rect.min.x + 14.0, body_rect.min.y + 13.5),
        text_galley,
        body_fg,
    );

    // 4. Overlapping swallowtail header ribbon (username + faceted diamond + heart/tier badge)
    let display_name: String = item
        .username
        .trim()
        .to_uppercase()
        .chars()
        .take(18)
        .collect();
    let name_galley =
        painter.layout_no_wrap(display_name, FontId::proportional(10.5), Color32::WHITE);

    let gem_val = if item.diamonds > 0 {
        Some(item.diamonds)
    } else if item.badge_level > 0 {
        Some(item.badge_level as u64)
    } else {
        None
    };
    let gem_galley = gem_val.map(|v| {
        painter.layout_no_wrap(
            v.to_string(),
            FontId::proportional(10.0),
            Color32::from_rgb(232, 238, 248),
        )
    });

    let heart_label = if !item.fan_tier.is_empty() {
        Some(item.fan_tier.clone())
    } else if item.kind == LiveFeedKind::Follow {
        Some("NEW".to_string())
    } else if item.kind == LiveFeedKind::Like {
        Some(format!("x{}", item.count.max(1)))
    } else if item.kind == LiveFeedKind::Subscribe {
        Some(format!("{}M", item.count.max(1)))
    } else {
        None
    };
    let heart_galley = heart_label.map(|t| {
        painter.layout_no_wrap(
            t,
            FontId::proportional(10.0),
            Color32::from_rgb(245, 248, 235),
        )
    });

    let combo_galley = if item.kind == LiveFeedKind::Gift {
        Some(painter.layout_no_wrap(
            format!("x{}", item.count),
            FontId::proportional(10.5),
            Color32::from_rgb(255, 251, 235),
        ))
    } else {
        pal.role_tag.filter(|_| heart_galley.is_none()).map(|tag| {
            painter.layout_no_wrap(
                tag.to_string(),
                FontId::proportional(9.0),
                Color32::from_rgb(240, 245, 255),
            )
        })
    };

    let mut content_w = 10.0 + name_galley.size().x + 10.0;
    if let Some(ref g) = gem_galley {
        content_w += 15.0 + g.size().x + 6.0;
    }
    if let Some(ref h) = heart_galley {
        content_w += 15.0 + h.size().x + 5.0;
    }
    if let Some(ref c) = combo_galley {
        content_w += c.size().x + 8.0;
    }

    let ribbon_x0 = body_rect.min.x + 7.0;
    let max_ribbon_w = (card_w - 6.0).max(100.0);
    let ribbon_w = content_w.clamp((card_w * 0.52).min(max_ribbon_w), max_ribbon_w);
    let ribbon_rect = Rect::from_min_size(
        Pos2::new(ribbon_x0, full_rect.min.y),
        Vec2::new(ribbon_w, ribbon_h),
    );

    // Swallowtail ribbon tail on the left + dark fold crease triangle beneath
    let tail_x = ribbon_rect.min.x - 6.5;
    let tail_top = ribbon_rect.min.y + 1.5;
    let tail_bot = ribbon_rect.max.y + 2.5;
    let tail_mid = (tail_top + tail_bot) * 0.5;
    painter.add(egui::Shape::convex_polygon(
        vec![
            Pos2::new(tail_x, tail_top),
            Pos2::new(ribbon_rect.min.x + 1.0, tail_top),
            Pos2::new(ribbon_rect.min.x + 1.0, tail_mid),
            Pos2::new(tail_x + 3.0, tail_mid),
        ],
        pal.ribbon_tail,
        Stroke::NONE,
    ));
    painter.add(egui::Shape::convex_polygon(
        vec![
            Pos2::new(tail_x + 3.0, tail_mid),
            Pos2::new(ribbon_rect.min.x + 1.0, tail_mid),
            Pos2::new(ribbon_rect.min.x + 1.0, tail_bot),
            Pos2::new(tail_x, tail_bot),
        ],
        pal.ribbon_tail,
        Stroke::NONE,
    ));
    // Dark fold crease triangle under ribbon left corner
    painter.add(egui::Shape::convex_polygon(
        vec![
            Pos2::new(ribbon_rect.min.x, ribbon_rect.max.y),
            Pos2::new(ribbon_rect.min.x + 5.5, ribbon_rect.max.y),
            Pos2::new(ribbon_rect.min.x + 5.5, ribbon_rect.max.y + 4.5),
        ],
        Color32::from_rgba_unmultiplied(8, 10, 14, 210),
        Stroke::NONE,
    ));

    // Drop shadow beneath ribbon onto card body
    painter.rect_filled(
        Rect::from_min_size(
            Pos2::new(ribbon_rect.min.x + 1.0, ribbon_rect.max.y),
            Vec2::new(ribbon_rect.width(), 2.2),
        ),
        CornerRadius::ZERO,
        Color32::from_rgba_unmultiplied(0, 0, 0, 85),
    );

    // 2-band shaded ribbon body (upper specular band + lower rich base)
    let split_y = ribbon_rect.min.y + ribbon_h * 0.48;
    painter.rect_filled(
        Rect::from_min_max(ribbon_rect.min, Pos2::new(ribbon_rect.max.x, split_y)),
        CornerRadius::ZERO,
        pal.ribbon_top,
    );
    painter.rect_filled(
        Rect::from_min_max(Pos2::new(ribbon_rect.min.x, split_y), ribbon_rect.max),
        CornerRadius::ZERO,
        pal.ribbon_bot,
    );

    // Paint ribbon contents (clipped safely to ribbon_rect)
    let r_painter = painter.with_clip_rect(ribbon_rect);
    let mut cx = ribbon_rect.min.x + 9.0;
    let cy = ribbon_rect.center().y;
    let name_y = cy - name_galley.size().y * 0.5;
    let name_w = name_galley.size().x;
    r_painter.galley(Pos2::new(cx, name_y), name_galley, Color32::WHITE);
    cx += name_w + 8.0;

    if let Some(g) = gem_galley {
        paint_faceted_gem_diamond(&r_painter, Pos2::new(cx + 5.0, cy), 5.4);
        cx += 13.5;
        let gy = cy - g.size().y * 0.5;
        let gw = g.size().x;
        r_painter.galley(Pos2::new(cx, gy), g, Color32::from_rgb(232, 238, 248));
        cx += gw + 7.0;
    }

    if let Some(h) = heart_galley {
        paint_faceted_gem_heart(&r_painter, Pos2::new(cx + 5.0, cy), 5.2);
        cx += 13.5;
        let hy = cy - h.size().y * 0.5;
        let hw = h.size().x;
        r_painter.galley(Pos2::new(cx, hy), h, Color32::from_rgb(245, 248, 235));
        cx += hw + 6.0;
    }

    if let Some(c) = combo_galley {
        let cy_txt = cy - c.size().y * 0.5;
        r_painter.galley(Pos2::new(cx, cy_txt), c, Color32::from_rgb(255, 251, 235));
    }
}

impl StudioLiteApp {
    pub(in crate::app) fn ui_live_feed_dock(&mut self, ctx: &egui::Context) {
        if !self.profile.show_live_feed {
            return;
        }

        if self.live_feed_popped_out {
            const POPOUT_TITLE: &str = "Live Feed - TikTok LIVE Studio Lite";
            let mut builder = egui::ViewportBuilder::default()
                .with_title(POPOUT_TITLE)
                .with_inner_size([360.0, 620.0])
                .with_min_inner_size([280.0, 320.0]);
            if self.live_feed_always_on_top {
                builder = builder.with_always_on_top();
            }
            let vp_id = egui::ViewportId::from_hash_of("tiktok_live_feed_popout_v1");
            ctx.show_viewport_immediate(vp_id, builder, |vp_ctx, _class| {
                if self.live_feed_applied_transparency.is_none() {
                    vp_ctx.send_viewport_cmd(egui::ViewportCommand::SetTheme(
                        egui::SystemTheme::Dark,
                    ));
                }
                if vp_ctx.input(|i| i.viewport().close_requested()) {
                    // Closing the detached window cleanly re-docks Live Feed into the main window
                    self.live_feed_popped_out = false;
                    self.live_feed_settings_open = false;
                    self.live_feed_applied_transparency = None;
                    self.live_feed_popout_icon_applied = false;
                    return;
                }
                if !self.live_feed_popout_icon_applied
                    && let Some(icons) = &self.win32_window_icons
                {
                    self.live_feed_popout_icon_applied = icons.apply_to_window_titled(POPOUT_TITLE);
                }
                let desired_trans = (
                    self.profile.live_feed_settings.popout_transparent,
                    self.profile
                        .live_feed_settings
                        .popout_opacity_pct
                        .clamp(25, 100),
                    self.profile.live_feed_settings.popout_clear_bg,
                );
                if self.live_feed_applied_transparency != Some(desired_trans)
                    && apply_window_transparency_titled(
                        POPOUT_TITLE,
                        desired_trans.0,
                        desired_trans.1,
                        desired_trans.2,
                    )
                {
                    self.live_feed_applied_transparency = Some(desired_trans);
                }
                let panel_bg = if desired_trans.0 && desired_trans.2 {
                    Color32::from_rgb(
                        POPOUT_COLORKEY_RGB[0],
                        POPOUT_COLORKEY_RGB[1],
                        POPOUT_COLORKEY_RGB[2],
                    )
                } else {
                    BG_DOCK
                };
                egui::CentralPanel::default()
                    .frame(
                        egui::Frame::new()
                            .fill(panel_bg)
                            .inner_margin(Margin::symmetric(10, 8)),
                    )
                    .show(vp_ctx, |ui| {
                        self.ui_live_feed_body(vp_ctx, ui, true);
                    });
            });
            return;
        }

        egui::SidePanel::right("obs_live_feed_panel")
            .resizable(true)
            .default_width(326.0)
            .width_range(268.0..=450.0)
            .frame(
                egui::Frame::new()
                    .fill(BG_DOCK)
                    .inner_margin(Margin::symmetric(10, 8))
                    .stroke(Stroke::new(1.0_f32, BORDER_DOCK)),
            )
            .show(ctx, |ui| {
                self.ui_live_feed_body(ctx, ui, false);
            });
    }

    pub(in crate::app) fn ui_live_feed_body(
        &mut self,
        ctx: &egui::Context,
        ui: &mut egui::Ui,
        is_popout: bool,
    ) {
        let mut send_now = false;
        let mut clear_now = false;
        let mut settings_changed = false;
        let mut toggle_popout = false;
        let mut toggle_pin = false;
        let mut gear_btn_rect = Rect::NOTHING;
        let mut avatars_to_fetch: Vec<(String, Vec<String>)> = Vec::new();
        {
            let inner_w = ui.available_width();

            // Clean header row: status dot + title + compact counters + Gear Settings button
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let dot_col = if self.live_feed.connected {
                    STATE_EMERALD
                } else if self.is_live {
                    STATE_AMBER
                } else {
                    TEXT_MUTED
                };
                let (dot_rect, dot_resp) = ui.allocate_exact_size(Vec2::splat(8.0), Sense::hover());
                ui.painter().circle_filled(dot_rect.center(), 3.5, dot_col);
                let status_tip = if self.live_feed.connected {
                    if self.live_feed.transport == "ws" {
                        "Connected (WebSocket)"
                    } else {
                        "Connected (Polling)"
                    }
                } else if self.is_live {
                    "Connecting to LIVE feed"
                } else {
                    "Offline"
                };
                dot_resp.on_hover_text(status_tip);

                ui.label(
                    RichText::new("Live Feed")
                        .color(TEXT_PRIMARY)
                        .strong()
                        .size(12.5),
                );

                if self.profile.live_feed_settings.filter != LiveFeedFilter::All {
                    egui::Frame::new()
                        .fill(Color32::from_rgb(28, 38, 62))
                        .stroke(Stroke::new(1.0_f32, OBS_BLUE_ACCENT))
                        .corner_radius(CornerRadius::same(3))
                        .inner_margin(Margin::symmetric(5, 1))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(self.profile.live_feed_settings.filter.label())
                                    .color(Color32::from_rgb(191, 219, 254))
                                    .size(9.5),
                            );
                        });
                }

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;

                    // Collapsible Gear Settings icon button
                    let gear_fg = if self.live_feed_settings_open {
                        Color32::WHITE
                    } else {
                        ICON_IDLE
                    };
                    let gear_resp = icon_button(
                        ui,
                        ObsIcon::Gear,
                        26.0,
                        gear_fg,
                        BG_SURFACE,
                        "Live Feed Settings",
                    );
                    gear_btn_rect = gear_resp.rect;
                    if self.live_feed_settings_open {
                        ui.painter().rect_stroke(
                            gear_resp.rect,
                            CornerRadius::same(4),
                            Stroke::new(1.0_f32, OBS_BLUE_ACCENT),
                            StrokeKind::Inside,
                        );
                    }
                    if self.profile.live_feed_settings.is_filtered() {
                        ui.painter().circle_filled(
                            Pos2::new(gear_resp.rect.max.x - 3.5, gear_resp.rect.min.y + 3.5),
                            2.4,
                            Color32::from_rgb(56, 189, 248),
                        );
                    }
                    if gear_resp.clicked() {
                        self.live_feed_settings_open = !self.live_feed_settings_open;
                    }

                    // Pop Out (detach to separate OS window) / Dock (re-attach to main window)
                    if is_popout {
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new("Dock").color(TEXT_PRIMARY).size(10.5),
                                )
                                .fill(BG_SURFACE)
                                .stroke(Stroke::new(1.0_f32, BORDER_CONTROL))
                                .corner_radius(CornerRadius::same(4)),
                            )
                            .on_hover_text("Dock Live Feed back into main window")
                            .clicked()
                        {
                            toggle_popout = true;
                        }
                        let pin_btn = egui::Button::new(
                            RichText::new("Pin")
                                .color(if self.live_feed_always_on_top {
                                    Color32::WHITE
                                } else {
                                    TEXT_SECONDARY
                                })
                                .size(10.5),
                        )
                        .fill(if self.live_feed_always_on_top {
                            OBS_BLUE_SELECTED
                        } else {
                            BG_SURFACE
                        })
                        .stroke(Stroke::new(
                            1.0_f32,
                            if self.live_feed_always_on_top {
                                OBS_BLUE_ACCENT
                            } else {
                                BORDER_CONTROL
                            },
                        ))
                        .corner_radius(CornerRadius::same(4));
                        if ui
                            .add(pin_btn)
                            .on_hover_text("Keep Live Feed floating above other windows")
                            .clicked()
                        {
                            toggle_pin = true;
                        }
                        let glass_on = self.profile.live_feed_settings.popout_transparent;
                        let glass_btn = egui::Button::new(
                            RichText::new("Glass")
                                .color(if glass_on {
                                    Color32::WHITE
                                } else {
                                    TEXT_SECONDARY
                                })
                                .size(10.5),
                        )
                        .fill(if glass_on {
                            OBS_BLUE_SELECTED
                        } else {
                            BG_SURFACE
                        })
                        .stroke(Stroke::new(
                            1.0_f32,
                            if glass_on {
                                OBS_BLUE_ACCENT
                            } else {
                                BORDER_CONTROL
                            },
                        ))
                        .corner_radius(CornerRadius::same(4));
                        if ui
                            .add(glass_btn)
                            .on_hover_text("Make pop-out Live Feed window transparent")
                            .clicked()
                        {
                            self.profile.live_feed_settings.popout_transparent = !glass_on;
                            if self.profile.live_feed_settings.popout_transparent
                                && self.profile.live_feed_settings.popout_opacity_pct >= 100
                                && !self.profile.live_feed_settings.popout_clear_bg
                            {
                                self.profile.live_feed_settings.popout_opacity_pct = 75;
                            }
                            settings_changed = true;
                        }
                    } else if icon_button(
                        ui,
                        ObsIcon::Window,
                        24.0,
                        ICON_IDLE,
                        BG_SURFACE,
                        "Pop out Live Feed into a separate window",
                    )
                    .clicked()
                    {
                        toggle_popout = true;
                    }

                    // Diamonds counter
                    let dia_txt = format_compact_count(self.live_feed.total_diamonds);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        let (dr, dresp) = ui.allocate_exact_size(Vec2::splat(15.0), Sense::hover());
                        paint_faceted_gold_diamond(ui.painter(), dr.center(), 6.0);
                        ui.label(
                            RichText::new(dia_txt)
                                .color(Color32::from_rgb(252, 211, 77))
                                .size(11.5),
                        )
                        .on_hover_text("Diamonds");
                        dresp.on_hover_text("Diamonds");
                    });

                    // Likes counter
                    let like_txt = format_compact_count(self.live_feed.total_likes);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        let (hr, hresp) = ui.allocate_exact_size(Vec2::splat(15.0), Sense::hover());
                        paint_faceted_gem_heart(ui.painter(), hr.center(), 5.8);
                        ui.label(
                            RichText::new(like_txt)
                                .color(Color32::from_rgb(253, 164, 175))
                                .size(11.5),
                        )
                        .on_hover_text("Likes");
                        hresp.on_hover_text("Likes");
                    });

                    // Viewers counter
                    let view_txt = format_compact_count(self.live_feed.viewer_count);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        let (er, eresp) = ui.allocate_exact_size(Vec2::splat(15.5), Sense::hover());
                        paint_icon(ui.painter(), er, ObsIcon::EyeOpen, ICON_IDLE);
                        ui.label(RichText::new(view_txt).color(TEXT_PRIMARY).size(11.5))
                            .on_hover_text("Viewers");
                        eresp.on_hover_text("Viewers");
                    });
                });
            });

            if is_popout && self.profile.live_feed_settings.popout_transparent {
                ui.add_space(4.0);
                egui::Frame::new()
                    .fill(BG_SURFACE)
                    .stroke(Stroke::new(1.0_f32, BORDER_CONTROL))
                    .corner_radius(CornerRadius::same(4))
                    .inner_margin(Margin::symmetric(8, 4))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            ui.label(RichText::new("Opacity").color(TEXT_SECONDARY).size(10.5));
                            let mut pct = self
                                .profile
                                .live_feed_settings
                                .popout_opacity_pct
                                .clamp(25, 100);
                            if ui
                                .add(
                                    egui::Slider::new(&mut pct, 25..=100)
                                        .suffix("%")
                                        .show_value(true),
                                )
                                .changed()
                            {
                                self.profile.live_feed_settings.popout_opacity_pct = pct;
                                settings_changed = true;
                            }
                            if ui
                                .checkbox(
                                    &mut self.profile.live_feed_settings.popout_clear_bg,
                                    RichText::new("Clear BG").size(10.5),
                                )
                                .on_hover_text(
                                    "Hide empty background so only Live Feed cards float over windows",
                                )
                                .changed()
                            {
                                settings_changed = true;
                            }
                        });
                    });
            }

            ui.add_space(6.0);

            // Scrollable live feed body (reserves bottom 40px for Host chat input bar)
            let feed_h = (ui.available_height() - 40.0).max(90.0);
            let feed_settings = self.profile.live_feed_settings.clone();
            let clear_feed_bg =
                is_popout && feed_settings.popout_transparent && feed_settings.popout_clear_bg;
            let feed_fill = if clear_feed_bg {
                Color32::from_rgb(
                    POPOUT_COLORKEY_RGB[0],
                    POPOUT_COLORKEY_RGB[1],
                    POPOUT_COLORKEY_RGB[2],
                )
            } else {
                BG_STAGE
            };
            let feed_stroke = if clear_feed_bg {
                Stroke::NONE
            } else {
                Stroke::new(1.0_f32, BORDER_SUBTLE)
            };
            egui::Frame::new()
                .fill(feed_fill)
                .stroke(feed_stroke)
                .corner_radius(CornerRadius::same(6))
                .inner_margin(Margin::symmetric(8, 8))
                .show(ui, |ui| {
                    ui.set_min_size(Vec2::new((inner_w - 18.0).max(160.0), feed_h - 18.0));
                    ui.set_max_height(feed_h - 18.0);

                    let matching_count = self
                        .live_feed
                        .items
                        .iter()
                        .filter(|it| feed_settings.matches(it.kind))
                        .count();

                    if matching_count == 0 {
                        ui.centered_and_justified(|ui| {
                            let empty_txt = if self.is_live {
                                "Waiting for activity..."
                            } else {
                                "Go live to see comments, follows, gifts, and shares."
                            };
                            ui.label(RichText::new(empty_txt).color(TEXT_MUTED).size(11.5));
                        });
                    } else {
                        egui::ScrollArea::vertical()
                            .id_salt("live_feed_scroll")
                            .auto_shrink([false, false])
                            .stick_to_bottom(feed_settings.auto_scroll)
                            .show(ui, |ui| {
                                ui.spacing_mut().item_spacing.y = 8.0;
                                for item in &self.live_feed.items {
                                    if !feed_settings.matches(item.kind) {
                                        continue;
                                    }
                                    let avatar_tex = if item.avatar_url.is_empty() {
                                        None
                                    } else if let Some(tex) =
                                        self.avatar_textures.get(&item.avatar_url)
                                    {
                                        Some(tex)
                                    } else {
                                        let retry_blocked = self
                                            .avatar_failed
                                            .get(&item.avatar_url)
                                            .is_some_and(|(at, tries)| {
                                                *tries >= 3
                                                    || at.elapsed() < Duration::from_secs(15)
                                            });
                                        if !self.avatar_pending.contains(&item.avatar_url)
                                            && !retry_blocked
                                            && !avatars_to_fetch
                                                .iter()
                                                .any(|(u, _)| u == &item.avatar_url)
                                        {
                                            avatars_to_fetch.push((
                                                item.avatar_url.clone(),
                                                item.avatar_fallback_urls.clone(),
                                            ));
                                        }
                                        None
                                    };
                                    paint_live_feed_row(
                                        ui,
                                        item,
                                        feed_settings.light_cards,
                                        avatar_tex,
                                    );
                                }
                            });
                    }
                });

            ui.add_space(6.0);

            // Bottom Host Chat Input Bar (POST /webcast/room/chat/)
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let input_w = (inner_w - 60.0).max(120.0);
                let resp = ui.add_enabled(
                    self.is_live && !self.live_chat_sending,
                    egui::TextEdit::singleline(&mut self.live_chat_draft)
                        .desired_width(input_w)
                        .margin(Margin::symmetric(8, 5))
                        .hint_text(if self.is_live {
                            "Say something..."
                        } else {
                            "Go live to chat"
                        }),
                );
                let can_send = self.is_live
                    && !self.live_chat_sending
                    && !self.live_chat_draft.trim().is_empty();
                if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) && can_send {
                    send_now = true;
                }
                let send_btn = egui::Button::new(
                    RichText::new("Send")
                        .size(11.5)
                        .strong()
                        .color(if can_send { Color32::WHITE } else { TEXT_MUTED }),
                )
                .fill(if can_send {
                    OBS_BLUE_SELECTED
                } else {
                    BG_SURFACE
                })
                .stroke(Stroke::new(
                    1.0_f32,
                    if can_send {
                        OBS_BLUE_ACCENT
                    } else {
                        BORDER_SUBTLE
                    },
                ))
                .corner_radius(CornerRadius::same(5));
                if ui.add_enabled(can_send, send_btn).clicked() {
                    send_now = true;
                }
            });
        }

        // Floating Gear Settings Popover anchored directly beneath the Gear button
        if self.live_feed_settings_open && gear_btn_rect != Rect::NOTHING {
            let pop_w = 244.0_f32;
            let pop_pos = Pos2::new(
                (gear_btn_rect.max.x - pop_w).max(8.0),
                gear_btn_rect.max.y + 6.0,
            );
            let mut close_pop = false;
            let has_items = !self.live_feed.items.is_empty();
            let area_resp = egui::Area::new(Id::new("live_feed_settings_popover"))
                .order(egui::Order::Foreground)
                .fixed_pos(pop_pos)
                .show(ctx, |ui| {
                    egui::Frame::new()
                        .fill(Color32::from_rgb(22, 26, 36))
                        .stroke(Stroke::new(1.0_f32, BORDER_CONTROL))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::same(10))
                        .shadow(egui::Shadow {
                            offset: [0, 6],
                            blur: 18,
                            spread: 2,
                            color: Color32::from_black_alpha(150),
                        })
                        .show(ui, |ui| {
                            ui.set_width(pop_w - 22.0);
                            ui.spacing_mut().item_spacing.y = 6.0;

                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new("Live Feed Settings")
                                        .color(TEXT_PRIMARY)
                                        .strong()
                                        .size(11.5),
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if icon_button(
                                        ui,
                                        ObsIcon::Close,
                                        22.0,
                                        ICON_IDLE,
                                        BG_SURFACE,
                                        "Close",
                                    )
                                    .clicked()
                                    {
                                        close_pop = true;
                                    }
                                });
                            });
                            ui.separator();

                            ui.label(RichText::new("Filter").color(TEXT_MUTED).size(10.5));
                            egui::Frame::new()
                                .fill(BG_STAGE)
                                .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                                .corner_radius(CornerRadius::same(5))
                                .inner_margin(Margin::same(2))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 2.0;
                                        let seg_w = ((pop_w - 38.0) / 4.0).floor().max(42.0);
                                        for filter in LiveFeedFilter::ALL {
                                            let active =
                                                self.profile.live_feed_settings.filter == filter;
                                            let btn = egui::Button::new(
                                                RichText::new(filter.label()).size(10.5).color(
                                                    if active {
                                                        Color32::WHITE
                                                    } else {
                                                        TEXT_MUTED
                                                    },
                                                ),
                                            )
                                            .fill(if active {
                                                OBS_BLUE_SELECTED
                                            } else {
                                                Color32::TRANSPARENT
                                            })
                                            .stroke(Stroke::NONE)
                                            .corner_radius(CornerRadius::same(4));
                                            if ui.add_sized([seg_w, 22.0], btn).clicked() {
                                                self.profile.live_feed_settings.filter = filter;
                                                settings_changed = true;
                                            }
                                        }
                                    });
                                });

                            ui.label(RichText::new("Show Events").color(TEXT_MUTED).size(10.5));
                            let s = &mut self.profile.live_feed_settings;
                            settings_changed |= ui.checkbox(&mut s.show_chat, "Comments").changed();
                            settings_changed |= ui.checkbox(&mut s.show_gifts, "Gifts").changed();
                            settings_changed |= ui
                                .checkbox(&mut s.show_follows_shares, "Follows, Shares & Subs")
                                .changed();
                            settings_changed |= ui.checkbox(&mut s.show_likes, "Likes").changed();
                            settings_changed |= ui.checkbox(&mut s.show_joins, "Joins").changed();

                            ui.separator();
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("Card Theme").color(TEXT_MUTED).size(10.5));
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.spacing_mut().item_spacing.x = 4.0;
                                    let is_light = self.profile.live_feed_settings.light_cards;
                                    if ui
                                        .add_sized(
                                            [48.0, 22.0],
                                            egui::Button::new(
                                                RichText::new("Light").size(10.5).color(
                                                    if is_light {
                                                        Color32::WHITE
                                                    } else {
                                                        TEXT_MUTED
                                                    },
                                                ),
                                            )
                                            .fill(if is_light {
                                                OBS_BLUE_SELECTED
                                            } else {
                                                BG_STAGE
                                            })
                                            .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                                            .corner_radius(CornerRadius::same(4)),
                                        )
                                        .clicked()
                                    {
                                        self.profile.live_feed_settings.light_cards = true;
                                        settings_changed = true;
                                    }
                                    if ui
                                        .add_sized(
                                            [48.0, 22.0],
                                            egui::Button::new(
                                                RichText::new("Dark").size(10.5).color(
                                                    if !is_light {
                                                        Color32::WHITE
                                                    } else {
                                                        TEXT_MUTED
                                                    },
                                                ),
                                            )
                                            .fill(if !is_light {
                                                OBS_BLUE_SELECTED
                                            } else {
                                                BG_STAGE
                                            })
                                            .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                                            .corner_radius(CornerRadius::same(4)),
                                        )
                                        .clicked()
                                    {
                                        self.profile.live_feed_settings.light_cards = false;
                                        settings_changed = true;
                                    }
                                });
                            });
                            settings_changed |= ui
                                .checkbox(
                                    &mut self.profile.live_feed_settings.auto_scroll,
                                    "Auto-scroll to latest",
                                )
                                .changed();

                            ui.separator();
                            let clear_btn = egui::Button::new(
                                RichText::new("Clear Feed").size(11.0).color(if has_items {
                                    Color32::from_rgb(254, 202, 202)
                                } else {
                                    TEXT_MUTED
                                }),
                            )
                            .fill(if has_items {
                                Color32::from_rgb(56, 22, 30)
                            } else {
                                BG_STAGE
                            })
                            .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                            .corner_radius(CornerRadius::same(5));
                            if ui
                                .add_enabled(has_items, clear_btn)
                                .on_hover_text("Clear messages in this panel")
                                .clicked()
                            {
                                clear_now = true;
                                close_pop = true;
                            }
                        });
                });

            // Close popover cleanly on click outside (ignore clicks on the Gear button itself)
            if ctx.input(|i| i.pointer.any_pressed())
                && let Some(pos) = ctx.input(|i| i.pointer.interact_pos())
                && !area_resp.response.rect.contains(pos)
                && !gear_btn_rect.contains(pos)
            {
                close_pop = true;
            }
            if close_pop {
                self.live_feed_settings_open = false;
            }
        }

        if !avatars_to_fetch.is_empty()
            && let Some(client) = self.bridge.clone()
        {
            for (url, fallbacks) in avatars_to_fetch {
                if self.avatar_pending.insert(url.clone())
                    && self
                        .avatar_worker_tx
                        .try_send(ImageRequest {
                            client: Some(Arc::clone(&client)),
                            url: url.clone(),
                            fallbacks,
                            gift_cache: None,
                        })
                        .is_err()
                {
                    self.avatar_pending.remove(&url);
                }
            }
        }
        if settings_changed {
            self.save_profile();
        }
        if clear_now {
            self.live_feed.clear_messages();
        }
        if send_now {
            self.send_live_chat_message();
        }
        if toggle_pin {
            self.live_feed_always_on_top = !self.live_feed_always_on_top;
            ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(
                if self.live_feed_always_on_top {
                    egui::WindowLevel::AlwaysOnTop
                } else {
                    egui::WindowLevel::Normal
                },
            ));
        }
        if toggle_popout {
            self.toggle_feed_popout();
        }
    }
}
