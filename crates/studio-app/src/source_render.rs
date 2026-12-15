use image::{Rgba, RgbaImage};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlertKind {
    Follow,
    Gift,
    Share,
}

#[derive(Debug, Clone)]
pub struct AlertCardSpec<'a> {
    pub kind: AlertKind,
    pub username: &'a str,
    pub body_text: &'a str,
    pub count: u64,
    pub diamonds: u64,
    pub light_card: bool,
    pub avatar: Option<&'a RgbaImage>,
    pub theme: Option<&'a crate::obs_model::CompiledFeedTheme>,
    pub bg_override_rgba: Option<[u8; 4]>,
    pub bg_image: Option<&'a RgbaImage>,
}

pub const ALERT_BOX_DEFAULT_W: u32 = 760;
pub const ALERT_BOX_DEFAULT_H: u32 = 148;

#[derive(Debug, Clone)]
pub struct TextRenderSpec {
    pub text: String,
    pub font_family: String,
    pub font_size: u32,
    pub bold: bool,
    pub italic: bool,
    pub color: [u8; 4],
    pub bg_color: [u8; 4],
    pub outline: bool,
    pub outline_color: [u8; 4],
}

fn sanitize_id(raw: &str) -> String {
    let clean: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if clean.is_empty() {
        "layer".into()
    } else {
        clean
    }
}

/// Generates a solid-color PNG backed by MediaSDK image_visual_source.
pub fn render_color_source_png(
    gen_dir: &Path,
    layer_id: &str,
    rgba: [u8; 4],
    width: u32,
    height: u32,
) -> Result<(PathBuf, u32, u32), String> {
    std::fs::create_dir_all(gen_dir).map_err(|e| format!("Failed to create generated dir: {e}"))?;
    let w = width.clamp(16, 1920);
    let h = height.clamp(16, 1920);
    // Use compact 64x64 texture for pure solid color unless small; aspect/transform scales cleanly in GPU.
    let tex_w = w.clamp(16, 128);
    let tex_h = h.clamp(16, 128);
    let img = RgbaImage::from_pixel(tex_w, tex_h, Rgba(rgba));
    let out = gen_dir.join(format!("color_{}.png", sanitize_id(layer_id)));
    img.save(&out)
        .map_err(|e| format!("Failed to save color source PNG: {e}"))?;
    Ok((out, w, h))
}

/// Renders crisp transparent multi-line Text (GDI+) PNG via Windows GDI DrawTextW.
pub fn render_text_gdi_png(
    gen_dir: &Path,
    layer_id: &str,
    spec: &TextRenderSpec,
) -> Result<(PathBuf, u32, u32), String> {
    std::fs::create_dir_all(gen_dir).map_err(|e| format!("Failed to create generated dir: {e}"))?;
    let text = if spec.text.trim().is_empty() {
        "Text".to_string()
    } else {
        spec.text.clone()
    };
    #[cfg(target_os = "windows")]
    let (img, w, h) = win32_text::rasterize_text_rgba(&text, spec)
        .unwrap_or_else(|| fallback_text_box(spec.bg_color));
    #[cfg(not(target_os = "windows"))]
    let (img, w, h) = {
        let _ = text;
        fallback_text_box(spec.bg_color)
    };

    let out = gen_dir.join(format!("text_{}.png", sanitize_id(layer_id)));
    img.save(&out)
        .map_err(|e| format!("Failed to save Text (GDI+) PNG: {e}"))?;
    Ok((out, w, h))
}

fn fallback_text_box(bg: [u8; 4]) -> (RgbaImage, u32, u32) {
    let rgba = if bg[3] > 0 { bg } else { [20, 24, 34, 220] };
    (RgbaImage::from_pixel(320, 96, Rgba(rgba)), 320, 96)
}

/// Writes a fully transparent placeholder PNG for an idle Alert Box source.
pub fn render_transparent_alert_png(out_path: &Path) -> Result<(u32, u32), String> {
    if let Some(parent) = out_path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("Failed to create alert dir: {e}"))?;
    }
    let img = RgbaImage::from_pixel(ALERT_BOX_DEFAULT_W, ALERT_BOX_DEFAULT_H, Rgba([0, 0, 0, 0]));
    img.save(out_path)
        .map_err(|e| format!("Failed to save transparent alert PNG: {e}"))?;
    Ok((ALERT_BOX_DEFAULT_W, ALERT_BOX_DEFAULT_H))
}

struct AlertPalette {
    ribbon_top: [u8; 3],
    ribbon_bot: [u8; 3],
    ribbon_tail: [u8; 3],
    frame_outer: [u8; 3],
    frame_corner_dark: [u8; 3],
    avatar_bg: [u8; 3],
    avatar_fg: [u8; 3],
}

fn alert_palette(kind: AlertKind) -> AlertPalette {
    // Exact RGB palettes from Live Feed tactical cards (docks.rs::live_feed_card_palette)
    match kind {
        AlertKind::Follow => AlertPalette {
            ribbon_top: [146, 212, 34],
            ribbon_bot: [86, 138, 10],
            ribbon_tail: [62, 104, 8],
            frame_outer: [118, 178, 20],
            frame_corner_dark: [76, 122, 12],
            avatar_bg: [28, 48, 20],
            avatar_fg: [224, 252, 168],
        },
        AlertKind::Gift => AlertPalette {
            ribbon_top: [232, 162, 28],
            ribbon_bot: [168, 98, 10],
            ribbon_tail: [124, 70, 6],
            frame_outer: [198, 124, 16],
            frame_corner_dark: [138, 82, 10],
            avatar_bg: [54, 34, 14],
            avatar_fg: [254, 240, 138],
        },
        AlertKind::Share => AlertPalette {
            ribbon_top: [36, 174, 206],
            ribbon_bot: [18, 114, 142],
            ribbon_tail: [12, 82, 106],
            frame_outer: [26, 142, 174],
            frame_corner_dark: [16, 94, 120],
            avatar_bg: [16, 42, 56],
            avatar_fg: [186, 230, 253],
        },
    }
}

fn blend_rgba(img: &mut RgbaImage, x: i32, y: i32, rgba: [u8; 4]) {
    if x < 0 || y < 0 || x >= img.width() as i32 || y >= img.height() as i32 || rgba[3] == 0 {
        return;
    }
    let dst = img.get_pixel_mut(x as u32, y as u32);
    let sa = rgba[3] as f32 / 255.0;
    let da = dst.0[3] as f32 / 255.0;
    let out_a = sa + da * (1.0 - sa);
    if out_a <= 1e-5 {
        *dst = Rgba([0, 0, 0, 0]);
        return;
    }
    let out_r = (rgba[0] as f32 * sa + dst.0[0] as f32 * da * (1.0 - sa)) / out_a;
    let out_g = (rgba[1] as f32 * sa + dst.0[1] as f32 * da * (1.0 - sa)) / out_a;
    let out_b = (rgba[2] as f32 * sa + dst.0[2] as f32 * da * (1.0 - sa)) / out_a;
    *dst = Rgba([
        out_r.round().clamp(0.0, 255.0) as u8,
        out_g.round().clamp(0.0, 255.0) as u8,
        out_b.round().clamp(0.0, 255.0) as u8,
        (out_a * 255.0).round().clamp(0.0, 255.0) as u8,
    ]);
}

fn fill_rect(img: &mut RgbaImage, x: i32, y: i32, w: i32, h: i32, rgba: [u8; 4]) {
    if w <= 0 || h <= 0 {
        return;
    }
    let x0 = x.max(0);
    let y0 = y.max(0);
    let x1 = (x + w).min(img.width() as i32);
    let y1 = (y + h).min(img.height() as i32);
    for py in y0..y1 {
        for px in x0..x1 {
            blend_rgba(img, px, py, rgba);
        }
    }
}

fn stroke_rect_inside(
    img: &mut RgbaImage,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    thickness: i32,
    rgba: [u8; 4],
) {
    let t = thickness.max(1);
    fill_rect(img, x, y, w, t, rgba);
    fill_rect(img, x, y + h - t, w, t, rgba);
    fill_rect(img, x, y + t, t, (h - 2 * t).max(0), rgba);
    fill_rect(img, x + w - t, y + t, t, (h - 2 * t).max(0), rgba);
}

fn rounded_box_sdf(px: f32, py: f32, x: f32, y: f32, w: f32, h: f32, r: f32) -> f32 {
    let cx = x + w * 0.5;
    let cy = y + h * 0.5;
    let hx = (w * 0.5 - r).max(0.0);
    let hy = (h * 0.5 - r).max(0.0);
    let qx = (px - cx).abs() - hx;
    let qy = (py - cy).abs() - hy;
    qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r
}

#[allow(clippy::too_many_arguments)]
fn draw_rounded_body(
    img: &mut RgbaImage,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    radius: f32,
    border_px: f32,
    fill_rgba: [u8; 4],
    border_rgba: [u8; 4],
    bg_image: Option<&RgbaImage>,
) {
    let r = radius.clamp(0.0, (h as f32 * 0.5) - 1.0);
    let resized_bg = bg_image.map(|src| {
        // Cover-crop background image so any aspect ratio fills the alert card cleanly without distortion
        let sw = src.width().max(1) as f32;
        let sh = src.height().max(1) as f32;
        let target_aspect = (w as f32) / (h.max(1) as f32);
        let src_aspect = sw / sh;
        let (cx, cy, cw, ch) = if src_aspect > target_aspect {
            let new_w = (sh * target_aspect).round().clamp(1.0, sw) as u32;
            (((src.width() - new_w) / 2), 0, new_w, src.height())
        } else {
            let new_h = (sw / target_aspect).round().clamp(1.0, sh) as u32;
            (0, ((src.height() - new_h) / 2), src.width(), new_h)
        };
        let cropped = image::imageops::crop_imm(src, cx, cy, cw.max(1), ch.max(1)).to_image();
        image::imageops::resize(
            &cropped,
            w.max(1) as u32,
            h.max(1) as u32,
            image::imageops::FilterType::CatmullRom,
        )
    });

    for py in y..(y + h) {
        for px in x..(x + w) {
            let d = rounded_box_sdf(
                px as f32 + 0.5,
                py as f32 + 0.5,
                x as f32,
                y as f32,
                w as f32,
                h as f32,
                r,
            );
            let outer_cov = (0.5 - d).clamp(0.0, 1.0);
            if outer_cov <= 0.0 {
                continue;
            }
            if let Some(bg) = &resized_bg {
                let mut bp = bg.get_pixel((px - x) as u32, (py - y) as u32).0;
                bp[3] = ((bp[3] as f32) * outer_cov).round() as u8;
                blend_rgba(img, px, py, bp);
                // If user also set a translucent tint color, blend subtle tint on top for text legibility
                if fill_rgba[3] > 0 && fill_rgba[3] < 240 {
                    let mut tint = fill_rgba;
                    tint[3] = ((tint[3] as f32) * outer_cov).round() as u8;
                    blend_rgba(img, px, py, tint);
                }
            } else {
                let mut fc = fill_rgba;
                fc[3] = ((fc[3] as f32) * outer_cov).round() as u8;
                blend_rgba(img, px, py, fc);
            }

            if border_px > 0.05 && border_rgba[3] > 0 {
                let inner_d = d + border_px;
                let border_cov = outer_cov * (0.5 + inner_d).clamp(0.0, 1.0);
                if border_cov > 0.0 {
                    let mut bc = border_rgba;
                    bc[3] = ((bc[3] as f32) * border_cov).round() as u8;
                    blend_rgba(img, px, py, bc);
                }
            }
        }
    }
}

fn fill_triangle(
    img: &mut RgbaImage,
    p0: (f32, f32),
    p1: (f32, f32),
    p2: (f32, f32),
    rgba: [u8; 4],
) {
    let min_x = p0.0.min(p1.0).min(p2.0).floor().max(0.0) as i32;
    let max_x =
        p0.0.max(p1.0)
            .max(p2.0)
            .ceil()
            .min(img.width() as f32 - 1.0) as i32;
    let min_y = p0.1.min(p1.1).min(p2.1).floor().max(0.0) as i32;
    let max_y =
        p0.1.max(p1.1)
            .max(p2.1)
            .ceil()
            .min(img.height() as f32 - 1.0) as i32;
    let edge = |a: (f32, f32), b: (f32, f32), c: (f32, f32)| -> f32 {
        (c.0 - a.0) * (b.1 - a.1) - (c.1 - a.1) * (b.0 - a.0)
    };
    let area = edge(p0, p1, p2);
    if area.abs() < 1e-4 {
        return;
    }
    let sign = if area > 0.0 { 1.0 } else { -1.0 };
    for py in min_y..=max_y {
        for px in min_x..=max_x {
            let p = (px as f32 + 0.5, py as f32 + 0.5);
            if edge(p0, p1, p) * sign >= 0.0
                && edge(p1, p2, p) * sign >= 0.0
                && edge(p2, p0, p) * sign >= 0.0
            {
                blend_rgba(img, px, py, rgba);
            }
        }
    }
}

fn draw_diamond_icon(img: &mut RgbaImage, cx: f32, cy: f32, r: f32, gold: bool) {
    let top = (cx, cy - r);
    let right = (cx + r * 0.88, cy);
    let bot = (cx, cy + r);
    let left = (cx - r * 0.88, cy);
    let base = if gold {
        [245, 158, 11, 255]
    } else {
        [108, 116, 236, 255]
    };
    let hi = if gold {
        [254, 243, 199, 255]
    } else {
        [186, 196, 255, 255]
    };
    let lo = if gold {
        [180, 83, 9, 255]
    } else {
        [72, 78, 198, 255]
    };
    fill_triangle(img, top, right, bot, base);
    fill_triangle(img, top, bot, left, base);
    fill_triangle(img, top, (cx + r * 0.2, cy - r * 0.05), left, hi);
    fill_triangle(img, bot, right, (cx - r * 0.1, cy + r * 0.05), lo);
}

fn draw_heart_icon(img: &mut RgbaImage, cx: f32, cy: f32, r: f32) {
    let base = [236, 72, 88, 255];
    let min_x = (cx - r - 1.0).floor().max(0.0) as i32;
    let max_x = (cx + r + 1.0).ceil().min(img.width() as f32 - 1.0) as i32;
    let min_y = (cy - r - 1.0).floor().max(0.0) as i32;
    let max_y = (cy + r + 1.0).ceil().min(img.height() as f32 - 1.0) as i32;
    let r_lobe = r * 0.48;
    let l_c = (cx - r * 0.42, cy - r * 0.24);
    let r_c = (cx + r * 0.42, cy - r * 0.24);
    for py in min_y..=max_y {
        for px in min_x..=max_x {
            let fx = px as f32 + 0.5;
            let fy = py as f32 + 0.5;
            let d1 = (fx - l_c.0).hypot(fy - l_c.1);
            let d2 = (fx - r_c.0).hypot(fy - r_c.1);
            if d1 <= r_lobe || d2 <= r_lobe {
                blend_rgba(img, px, py, base);
            }
        }
    }
    fill_triangle(
        img,
        (cx - r * 0.86, cy - r * 0.06),
        (cx + r * 0.86, cy - r * 0.06),
        (cx, cy + r * 0.92),
        base,
    );
}

/// Renders a Follow / Gift / Share alert card PNG matching the Live Feed tactical card design.
pub fn render_alert_box_png(
    out_path: &Path,
    spec: &AlertCardSpec<'_>,
) -> Result<(u32, u32), String> {
    if let Some(parent) = out_path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("Failed to create alert dir: {e}"))?;
    }
    let w = ALERT_BOX_DEFAULT_W;
    let h = ALERT_BOX_DEFAULT_H;
    let mut img = RgbaImage::from_pixel(w, h, Rgba([0, 0, 0, 0]));
    let default_theme = crate::obs_model::CompiledFeedTheme::default_for(spec.light_card);
    let theme = spec.theme.unwrap_or(&default_theme);
    let ev_cols = match spec.kind {
        AlertKind::Follow => theme.follow,
        AlertKind::Gift => theme.gift,
        AlertKind::Share => theme.share,
    };
    let pal = AlertPalette {
        ribbon_top: ev_cols.ribbon_top,
        ribbon_bot: ev_cols.ribbon_bot,
        ribbon_tail: ev_cols.ribbon_tail,
        frame_outer: ev_cols.frame_outer,
        frame_corner_dark: ev_cols.frame_corner_dark,
        avatar_bg: ev_cols.avatar_bg,
        avatar_fg: ev_cols.avatar_fg,
    };
    let _ = alert_palette;

    let body_bg = spec.bg_override_rgba.unwrap_or(theme.card_bg);
    let body_fg = theme.card_text;
    let inner_gold_opt = theme.inner_border;
    let radius_2x = (theme.corner_radius as f32) * 2.0;
    let border_2x = (theme.border_width * 2.0).clamp(0.0, 14.0);

    // Full-card custom image mode: replaces the entire tactical frame/ribbon with the user's
    // imported PNG/JPG/WEBP/GIF artwork and renders only clean dynamic placeholders on top
    // (circular profile avatar, uppercase username + event tag, and alert message text).
    if let Some(bg_src) = spec.bg_image {
        let tint_rgba = spec.bg_override_rgba.unwrap_or([0, 0, 0, 0]);
        draw_rounded_body(
            &mut img,
            0,
            0,
            w as i32,
            h as i32,
            radius_2x,
            0.0,
            tint_rgba,
            [0, 0, 0, 0],
            Some(bg_src),
        );

        // 1. Clean circular profile photo (or monogram) placeholder on the left
        let av_sz = 84_i32;
        let av_x = 28_i32;
        let av_y = ((h as i32) - av_sz) / 2;
        let av_cx = av_x as f32 + av_sz as f32 * 0.5;
        let av_cy = av_y as f32 + av_sz as f32 * 0.5;
        let av_r = av_sz as f32 * 0.5;
        let ring_col = [
            pal.frame_outer[0],
            pal.frame_outer[1],
            pal.frame_outer[2],
            235,
        ];

        if let Some(av) = spec.avatar {
            let resized = image::imageops::resize(
                av,
                av_sz as u32,
                av_sz as u32,
                image::imageops::FilterType::CatmullRom,
            );
            for py in 0..av_sz {
                for px in 0..av_sz {
                    let dx = (av_x + px) as f32 + 0.5 - av_cx;
                    let dy = (av_y + py) as f32 + 0.5 - av_cy;
                    let dist = dx.hypot(dy);
                    let cov = (av_r - dist + 0.5).clamp(0.0, 1.0);
                    if cov > 0.0 {
                        let mut p = resized.get_pixel(px as u32, py as u32).0;
                        p[3] = ((p[3] as f32) * cov).round() as u8;
                        blend_rgba(&mut img, av_x + px, av_y + py, p);
                    }
                }
            }
        } else {
            for py in 0..av_sz {
                for px in 0..av_sz {
                    let dx = (av_x + px) as f32 + 0.5 - av_cx;
                    let dy = (av_y + py) as f32 + 0.5 - av_cy;
                    let dist = dx.hypot(dy);
                    let cov = (av_r - dist + 0.5).clamp(0.0, 1.0);
                    if cov > 0.0 {
                        let a = (235.0 * cov).round() as u8;
                        blend_rgba(
                            &mut img,
                            av_x + px,
                            av_y + py,
                            [pal.avatar_bg[0], pal.avatar_bg[1], pal.avatar_bg[2], a],
                        );
                    }
                }
            }
            let monogram: String = spec
                .username
                .chars()
                .find(|c| c.is_ascii_alphanumeric())
                .or_else(|| spec.username.chars().find(|c| c.is_alphanumeric()))
                .map(|c| c.to_uppercase().to_string())
                .unwrap_or_else(|| "U".to_string());
            #[cfg(target_os = "windows")]
            win32_text::draw_text_onto(
                &mut img,
                &monogram,
                "Segoe UI",
                36,
                true,
                [pal.avatar_fg[0], pal.avatar_fg[1], pal.avatar_fg[2], 255],
                av_x,
                av_y,
                av_sz,
                av_sz,
                true,
            );
        }
        // Crisp 3px circular accent ring around avatar
        for py in (av_y - 3)..=(av_y + av_sz + 3) {
            for px in (av_x - 3)..=(av_x + av_sz + 3) {
                let dist = (px as f32 + 0.5 - av_cx).hypot(py as f32 + 0.5 - av_cy);
                let ring_d = (dist - (av_r - 1.5)).abs();
                let cov = (2.0 - ring_d).clamp(0.0, 1.0);
                if cov > 0.0 {
                    let mut rc = ring_col;
                    rc[3] = ((rc[3] as f32) * cov).round() as u8;
                    blend_rgba(&mut img, px, py, rc);
                }
            }
        }

        // 2. Clean username + event label + body message placeholders with drop shadow
        let display_name: String = spec.username.trim().chars().take(22).collect();
        let display_name = if display_name.is_empty() {
            "Viewer".to_string()
        } else {
            display_name
        };
        let event_tag = match spec.kind {
            AlertKind::Follow => "FOLLOW".to_string(),
            AlertKind::Gift => format!("GIFT x{}", spec.count.max(1)),
            AlertKind::Share => "SHARE".to_string(),
        };
        let header_line = format!("{display_name}  •  {event_tag}");
        let text_x = av_x + av_sz + 24;
        let text_w = (w as i32) - text_x - 24;
        let body_font_px = (theme.font_size * 2.1).round().clamp(18.0, 36.0) as i32;

        #[cfg(target_os = "windows")]
        {
            // Drop shadow + crisp header (Username • EVENT)
            win32_text::draw_text_onto(
                &mut img,
                &header_line,
                "Segoe UI",
                28,
                true,
                [0, 0, 0, 210],
                text_x + 2,
                30 + 2,
                text_w,
                40,
                false,
            );
            win32_text::draw_text_onto(
                &mut img,
                &header_line,
                "Segoe UI",
                28,
                true,
                [255, 255, 255, 255],
                text_x,
                30,
                text_w,
                40,
                false,
            );
            // Drop shadow + crisp body message (Follow / Gift / Share details)
            win32_text::draw_text_onto(
                &mut img,
                spec.body_text,
                "Segoe UI",
                body_font_px,
                false,
                [0, 0, 0, 210],
                text_x + 2,
                74 + 2,
                text_w,
                56,
                false,
            );
            win32_text::draw_text_onto(
                &mut img,
                spec.body_text,
                "Segoe UI",
                body_font_px,
                false,
                body_fg,
                text_x,
                74,
                text_w,
                56,
                false,
            );
        }

        img.save(out_path)
            .map_err(|e| format!("Failed to save Alert Box PNG: {e}"))?;
        return Ok((w, h));
    }

    // 1. Left tactical avatar frame (64x64) with optional 4 L-shaped corner brackets + gold bezel
    let av_x = 18_i32;
    let av_y = 32_i32;
    let av_sz = 64_i32;
    let bx0 = av_x - 7;
    let by0 = av_y - 7;
    let bx1 = av_x + av_sz + 7;
    let by1 = av_y + av_sz + 7;
    let arm = 14_i32;
    let bt = 4_i32;
    let frame_col = [
        pal.frame_outer[0],
        pal.frame_outer[1],
        pal.frame_outer[2],
        255,
    ];
    if theme.avatar_brackets {
        // Top-left
        fill_rect(&mut img, bx0, by0, arm, bt, frame_col);
        fill_rect(&mut img, bx0, by0, bt, arm, frame_col);
        // Top-right
        fill_rect(&mut img, bx1 - arm, by0, arm, bt, frame_col);
        fill_rect(&mut img, bx1 - bt, by0, bt, arm, frame_col);
        // Bottom-left
        fill_rect(&mut img, bx0, by1 - bt, arm, bt, frame_col);
        fill_rect(&mut img, bx0, by1 - arm, bt, arm, frame_col);
        // Bottom-right
        fill_rect(&mut img, bx1 - arm, by1 - bt, arm, bt, frame_col);
        fill_rect(&mut img, bx1 - bt, by1 - arm, bt, arm, frame_col);
    }

    fill_rect(
        &mut img,
        av_x,
        av_y,
        av_sz,
        av_sz,
        [pal.avatar_bg[0], pal.avatar_bg[1], pal.avatar_bg[2], 255],
    );
    let inner_av_x = av_x + 4;
    let inner_av_y = av_y + 4;
    let inner_av_sz = (av_sz - 8) as u32;
    if let Some(av) = spec.avatar {
        let resized = image::imageops::resize(
            av,
            inner_av_sz,
            inner_av_sz,
            image::imageops::FilterType::CatmullRom,
        );
        for py in 0..inner_av_sz {
            for px in 0..inner_av_sz {
                blend_rgba(
                    &mut img,
                    inner_av_x + px as i32,
                    inner_av_y + py as i32,
                    resized.get_pixel(px, py).0,
                );
            }
        }
    } else {
        let monogram: String = spec
            .username
            .chars()
            .find(|c| c.is_ascii_alphanumeric())
            .or_else(|| spec.username.chars().find(|c| c.is_alphanumeric()))
            .map(|c| c.to_uppercase().to_string())
            .unwrap_or_else(|| "U".to_string());
        #[cfg(target_os = "windows")]
        win32_text::draw_text_onto(
            &mut img,
            &monogram,
            "Segoe UI",
            30,
            true,
            [pal.avatar_fg[0], pal.avatar_fg[1], pal.avatar_fg[2], 255],
            av_x,
            av_y,
            av_sz,
            av_sz,
            true,
        );
    }
    stroke_rect_inside(&mut img, av_x, av_y, av_sz, av_sz, 4, [206, 166, 56, 255]);
    stroke_rect_inside(
        &mut img,
        av_x + 4,
        av_y + 4,
        av_sz - 8,
        av_sz - 8,
        2,
        [12, 15, 22, 255],
    );

    // 2. Message body box (supports custom background image, rounded corners, custom border & inner frame)
    let body_x = 104_i32;
    let body_y = 26_i32;
    let body_w = (w as i32) - body_x - 10;
    let body_h = (h as i32) - body_y - 10;
    draw_rounded_body(
        &mut img,
        body_x,
        body_y,
        body_w,
        body_h,
        radius_2x,
        border_2x,
        body_bg,
        frame_col,
        spec.bg_image,
    );

    if theme.corner_bars && radius_2x < 2.0 {
        let corner_bar_w = ((body_w as f32) * 0.14).clamp(36.0, 64.0) as i32;
        let dark_col = [
            pal.frame_corner_dark[0],
            pal.frame_corner_dark[1],
            pal.frame_corner_dark[2],
            255,
        ];
        fill_rect(
            &mut img,
            body_x + 6,
            body_y + body_h - 10,
            corner_bar_w,
            5,
            dark_col,
        );
        fill_rect(
            &mut img,
            body_x + body_w - 6 - corner_bar_w,
            body_y + body_h - 10,
            corner_bar_w,
            5,
            dark_col,
        );
    }
    if let Some(inner_gold) = inner_gold_opt {
        stroke_rect_inside(
            &mut img,
            body_x + 11,
            body_y + 11,
            body_w - 22,
            body_h - 22,
            2,
            inner_gold,
        );
    }

    // 3. Body message text
    let body_font_px = (theme.font_size * 2.1).round().clamp(18.0, 36.0) as i32;
    #[cfg(target_os = "windows")]
    win32_text::draw_text_onto(
        &mut img,
        spec.body_text,
        "Segoe UI",
        body_font_px,
        false,
        body_fg,
        body_x + 28,
        body_y + 38,
        body_w - 52,
        body_h - 48,
        false,
    );

    // 4. Overlapping swallowtail header ribbon
    let display_name: String = spec
        .username
        .trim()
        .to_uppercase()
        .chars()
        .take(20)
        .collect();
    let display_name = if display_name.is_empty() {
        "VIEWER".to_string()
    } else {
        display_name
    };
    let badge_text = match spec.kind {
        AlertKind::Follow => "NEW".to_string(),
        AlertKind::Gift => {
            if spec.diamonds > 0 {
                format!("{}  x{}", spec.diamonds, spec.count.max(1))
            } else {
                format!("x{}", spec.count.max(1))
            }
        }
        AlertKind::Share => "SHARE".to_string(),
    };

    let ribbon_x = body_x + 16;
    let ribbon_y = 6_i32;
    let ribbon_h = 42_i32;
    let est_w = 48
        + (display_name.chars().count() as i32) * 14
        + (badge_text.chars().count() as i32) * 13
        + 52;
    let ribbon_w = est_w.clamp(320, body_w - 20);

    // Swallowtail left tail + fold crease shadow
    let tail_col = [
        pal.ribbon_tail[0],
        pal.ribbon_tail[1],
        pal.ribbon_tail[2],
        255,
    ];
    let tx = (ribbon_x - 14) as f32;
    let tt = (ribbon_y + 4) as f32;
    let tb = (ribbon_y + ribbon_h + 4) as f32;
    let tm = (tt + tb) * 0.5;
    fill_triangle(
        &mut img,
        (tx, tt),
        (ribbon_x as f32 + 2.0, tt),
        (tx + 6.0, tm),
        tail_col,
    );
    fill_triangle(
        &mut img,
        (ribbon_x as f32 + 2.0, tt),
        (ribbon_x as f32 + 2.0, tm),
        (tx + 6.0, tm),
        tail_col,
    );
    fill_triangle(
        &mut img,
        (tx + 6.0, tm),
        (ribbon_x as f32 + 2.0, tm),
        (ribbon_x as f32 + 2.0, tb),
        tail_col,
    );
    fill_triangle(
        &mut img,
        (tx + 6.0, tm),
        (ribbon_x as f32 + 2.0, tb),
        (tx, tb),
        tail_col,
    );
    fill_triangle(
        &mut img,
        (ribbon_x as f32, (ribbon_y + ribbon_h) as f32),
        ((ribbon_x + 11) as f32, (ribbon_y + ribbon_h) as f32),
        ((ribbon_x + 11) as f32, (ribbon_y + ribbon_h + 9) as f32),
        [8, 10, 14, 210],
    );
    // Drop shadow under ribbon
    fill_rect(
        &mut img,
        ribbon_x + 4,
        ribbon_y + ribbon_h,
        ribbon_w,
        5,
        [0, 0, 0, 95],
    );

    // Two-tone vertical ribbon fill
    let half_h = ribbon_h / 2;
    fill_rect(
        &mut img,
        ribbon_x,
        ribbon_y,
        ribbon_w,
        half_h,
        [pal.ribbon_top[0], pal.ribbon_top[1], pal.ribbon_top[2], 255],
    );
    fill_rect(
        &mut img,
        ribbon_x,
        ribbon_y + half_h,
        ribbon_w,
        ribbon_h - half_h,
        [pal.ribbon_bot[0], pal.ribbon_bot[1], pal.ribbon_bot[2], 255],
    );
    fill_rect(
        &mut img,
        ribbon_x,
        ribbon_y,
        ribbon_w,
        2,
        [255, 255, 255, 70],
    );

    // Username + badge icon + badge text on ribbon
    #[cfg(target_os = "windows")]
    let name_w = win32_text::draw_text_onto(
        &mut img,
        &display_name,
        "Segoe UI",
        22,
        true,
        [255, 255, 255, 255],
        ribbon_x + 18,
        ribbon_y + 7,
        ribbon_w - 140,
        ribbon_h - 10,
        false,
    );
    #[cfg(not(target_os = "windows"))]
    let name_w = (display_name.chars().count() as i32) * 12;

    let badge_x = (ribbon_x + 18 + name_w + 18).min(ribbon_x + ribbon_w - 110);
    let icon_cy = (ribbon_y + ribbon_h / 2) as f32;
    match spec.kind {
        AlertKind::Follow => draw_heart_icon(&mut img, (badge_x + 9) as f32, icon_cy, 9.0),
        AlertKind::Gift => draw_diamond_icon(&mut img, (badge_x + 9) as f32, icon_cy, 9.5, true),
        AlertKind::Share => draw_diamond_icon(&mut img, (badge_x + 9) as f32, icon_cy, 9.0, false),
    }
    #[cfg(target_os = "windows")]
    win32_text::draw_text_onto(
        &mut img,
        &badge_text,
        "Segoe UI",
        20,
        true,
        [250, 252, 240, 255],
        badge_x + 26,
        ribbon_y + 9,
        (ribbon_x + ribbon_w - (badge_x + 30)).max(40),
        ribbon_h - 10,
        false,
    );

    img.save(out_path)
        .map_err(|e| format!("Failed to save Alert Box PNG: {e}"))?;
    Ok((w, h))
}

pub(crate) fn wish_dimensions(count: usize, horizontal: bool) -> (u32, u32) {
    if horizontal {
        (256 * count as u32, 136)
    } else {
        (640, 80 * count as u32)
    }
}

/// Transparent gift bar. The action remains readable over bright games.
pub fn render_wishes(
    path: &Path,
    rows: &[crate::obs_model::ViewerWish],
    points: &[u64; 6],
    labels: &[&str; 6],
    icons: &[Option<&RgbaImage>],
    horizontal: bool,
) -> Result<(), String> {
    let (w, h) = wish_dimensions(rows.len(), horizontal);
    let mut img = RgbaImage::new(w, h);
    let high = points.iter().copied().max().unwrap_or_default();
    for (i, row) in rows.iter().enumerate() {
        let (x, y) = if horizontal {
            ((i * 256) as i32, 0)
        } else {
            (0, (i * 80) as i32)
        };
        let active = high > 0 && points[i] == high;
        fill_rect(
            &mut img,
            x,
            y + 4,
            if horizontal { 250 } else { 640 },
            if horizontal { 128 } else { 72 },
            if active {
                [6, 143, 83, 190]
            } else {
                [12, 15, 22, 148]
            },
        );
        let local = if row.icon.trim().is_empty() {
            None
        } else {
            let file = Path::new(row.icon.trim());
            let (w, h) =
                image::image_dimensions(file).map_err(|e| format!("Icon {}: {e}", i + 1))?;
            if w.max(h) > 4096 {
                return Err("Icon must be at most 4096 pixels per side".into());
            }
            Some(
                image::open(file)
                    .map_err(|e| e.to_string())?
                    .thumbnail(64, 64)
                    .into_rgba8(),
            )
        };
        let icon = local.as_ref().or(icons[i]);
        if let Some(icon) = icon {
            let small = image::imageops::thumbnail(icon, 64, 64);
            image::imageops::overlay(
                &mut img,
                &small,
                i64::from(
                    x + if !horizontal {
                        8
                    } else if points[i] == 0 {
                        93
                    } else {
                        58
                    },
                ),
                i64::from(y + 8),
            );
        }
        #[cfg(target_os = "windows")]
        {
            if horizontal {
                if icon.is_none() {
                    win32_text::draw_text_onto(
                        &mut img,
                        labels[i],
                        "Segoe UI",
                        20,
                        true,
                        [106, 245, 226, 255],
                        x + 4,
                        8,
                        if points[i] == 0 { 242 } else { 145 },
                        64,
                        true,
                    );
                }
                if points[i] > 0 {
                    win32_text::draw_text_onto(
                        &mut img,
                        &crate::obs_model::format_compact_count(points[i]),
                        "Segoe UI",
                        24,
                        true,
                        [255; 4],
                        x + 132,
                        8,
                        106,
                        64,
                        true,
                    );
                }
                win32_text::draw_text_onto(
                    &mut img,
                    row.action.trim(),
                    "Segoe UI",
                    22,
                    true,
                    [255; 4],
                    x + 6,
                    76,
                    238,
                    48,
                    true,
                );
                continue;
            }
            let left = if icon.is_some() { 84 } else { 16 };
            if icon.is_none() {
                win32_text::draw_text_onto(
                    &mut img,
                    labels[i],
                    "Segoe UI",
                    20,
                    true,
                    [106, 245, 226, 255],
                    left,
                    y + 5,
                    500,
                    26,
                    false,
                );
            }
            win32_text::draw_text_onto(
                &mut img,
                row.action.trim(),
                "Segoe UI",
                28,
                true,
                [255; 4],
                left,
                y + if icon.is_some() { 21 } else { 31 },
                if points[i] == 0 {
                    624 - left
                } else {
                    534 - left
                },
                40,
                false,
            );
            if points[i] > 0 {
                win32_text::draw_text_onto(
                    &mut img,
                    &crate::obs_model::format_compact_count(points[i]),
                    "Segoe UI",
                    24,
                    true,
                    [255; 4],
                    540,
                    y + 4,
                    94,
                    72,
                    true,
                );
            }
        }
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    img.save(path).map_err(|e| e.to_string())
}
#[cfg(target_os = "windows")]
mod win32_text {
    use super::TextRenderSpec;
    use image::{Rgba, RgbaImage};
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;
    use std::ptr;

    type Hdc = isize;
    type Hbitmap = isize;
    type Hfont = isize;
    type HgdioBJ = isize;
    type Bool = i32;

    const BI_RGB: u32 = 0;
    const DIB_RGB_COLORS: u32 = 0;
    const TRANSPARENT: i32 = 1;
    const ANTIALIASED_QUALITY: u32 = 4;
    const FW_NORMAL: i32 = 400;
    const FW_BOLD: i32 = 700;
    const DEFAULT_CHARSET: u32 = 1;
    const OUT_DEFAULT_PRECIS: u32 = 0;
    const CLIP_DEFAULT_PRECIS: u32 = 0;
    const DEFAULT_PITCH: u32 = 0;
    const DT_LEFT: u32 = 0x0000_0000;
    const DT_CENTER: u32 = 0x0000_0001;
    const DT_TOP: u32 = 0x0000_0000;
    const DT_VCENTER: u32 = 0x0000_0004;
    const DT_WORDBREAK: u32 = 0x0000_0010;
    const DT_SINGLELINE: u32 = 0x0000_0020;
    const DT_CALCRECT: u32 = 0x0000_0400;
    const DT_NOPREFIX: u32 = 0x0000_0800;
    const DT_END_ELLIPSIS: u32 = 0x0000_8000;

    #[repr(C)]
    #[derive(Default)]
    struct WinRect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }

    #[repr(C)]
    struct BitmapInfoHeader {
        bi_size: u32,
        bi_width: i32,
        bi_height: i32,
        bi_planes: u16,
        bi_bit_count: u16,
        bi_compression: u32,
        bi_size_image: u32,
        bi_x_pels_per_meter: i32,
        bi_y_pels_per_meter: i32,
        bi_clr_used: u32,
        bi_clr_important: u32,
    }

    #[repr(C)]
    struct BitmapInfo {
        bmi_header: BitmapInfoHeader,
        bmi_colors: [u32; 1],
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetDC(hwnd: isize) -> Hdc;
        fn ReleaseDC(hwnd: isize, hdc: Hdc) -> i32;
        fn DrawTextW(
            hdc: Hdc,
            lpch_text: *const u16,
            cch_text: i32,
            lprc: *mut WinRect,
            format: u32,
        ) -> i32;
    }

    #[link(name = "gdi32")]
    unsafe extern "system" {
        fn CreateCompatibleDC(hdc: Hdc) -> Hdc;
        fn DeleteDC(hdc: Hdc) -> Bool;
        fn CreateDIBSection(
            hdc: Hdc,
            pbmi: *const BitmapInfo,
            usage: u32,
            ppv_bits: *mut *mut u8,
            hsection: *mut c_void,
            offset: u32,
        ) -> Hbitmap;
        fn SelectObject(hdc: Hdc, h: HgdioBJ) -> HgdioBJ;
        fn DeleteObject(ho: HgdioBJ) -> Bool;
        fn SetBkMode(hdc: Hdc, mode: i32) -> i32;
        fn SetTextColor(hdc: Hdc, color: u32) -> u32;
        fn CreateFontW(
            c_height: i32,
            c_width: i32,
            c_escapement: i32,
            c_orientation: i32,
            c_weight: i32,
            b_italic: u32,
            b_underline: u32,
            b_strike_out: u32,
            i_char_set: u32,
            i_out_precision: u32,
            i_clip_precision: u32,
            i_quality: u32,
            i_pitch_and_family: u32,
            psz_face_name: *const u16,
        ) -> Hfont;
    }

    struct ScreenDcGuard(Hdc);
    impl ScreenDcGuard {
        fn acquire() -> Option<Self> {
            // SAFETY: `GetDC(0)` queries the desktop display device context and returns `0` on
            // failure; non-zero handles are released once via `ReleaseDC(0, hdc)` in `Drop`.
            let hdc = unsafe { GetDC(0) };
            (hdc != 0).then_some(Self(hdc))
        }
    }
    impl Drop for ScreenDcGuard {
        fn drop(&mut self) {
            // SAFETY: `self.0` is a non-zero screen DC acquired from `GetDC(0)` and released once.
            unsafe {
                ReleaseDC(0, self.0);
            }
        }
    }

    struct MemDcGuard(Hdc);
    impl MemDcGuard {
        fn new_compatible(screen_dc: &ScreenDcGuard) -> Option<Self> {
            // SAFETY: `screen_dc.0` is a live display DC; returned compatible memory DC is owned
            // and deleted once via `DeleteDC` in `Drop`.
            let hdc = unsafe { CreateCompatibleDC(screen_dc.0) };
            (hdc != 0).then_some(Self(hdc))
        }
    }
    impl Drop for MemDcGuard {
        fn drop(&mut self) {
            // SAFETY: `self.0` is a valid owned memory DC with all temporary objects unselected
            // before `MemDcGuard` drops (enforced by lexical guard order).
            unsafe {
                DeleteDC(self.0);
            }
        }
    }

    struct GdiObjectGuard(HgdioBJ);
    impl Drop for GdiObjectGuard {
        fn drop(&mut self) {
            if self.0 != 0 {
                // SAFETY: `self.0` is an owned GDI object (`HFONT` or `HBITMAP`) that is no longer
                // selected into any DC when dropped.
                unsafe {
                    DeleteObject(self.0);
                }
            }
        }
    }

    struct SelectedGdiGuard {
        dc: Hdc,
        prev: HgdioBJ,
    }
    impl SelectedGdiGuard {
        fn select(dc: Hdc, obj: HgdioBJ) -> Self {
            // SAFETY: `dc` is an active memory DC and `obj` is a valid compatible GDI object
            // whose lifetime strictly outlives this `SelectedGdiGuard`.
            let prev = unsafe { SelectObject(dc, obj) };
            Self { dc, prev }
        }
    }
    impl Drop for SelectedGdiGuard {
        fn drop(&mut self) {
            if self.prev != 0 {
                // SAFETY: Restores the original GDI object before the temporary object or DC drops.
                unsafe {
                    SelectObject(self.dc, self.prev);
                }
            }
        }
    }

    /// Renders white anti-aliased glyphs onto a black 32-bit DIB and reads luminance as crisp alpha mask.
    fn render_alpha_mask(
        dc: Hdc,
        font: Hfont,
        wide_text: &[u16],
        w: i32,
        h: i32,
        pad_x: i32,
        pad_y: i32,
    ) -> Option<Vec<u8>> {
        if w <= 0 || h <= 0 {
            return None;
        }
        let bmi = BitmapInfo {
            bmi_header: BitmapInfoHeader {
                bi_size: std::mem::size_of::<BitmapInfoHeader>() as u32,
                bi_width: w,
                bi_height: -h,
                bi_planes: 1,
                bi_bit_count: 32,
                bi_compression: BI_RGB,
                bi_size_image: 0,
                bi_x_pels_per_meter: 0,
                bi_y_pels_per_meter: 0,
                bi_clr_used: 0,
                bi_clr_important: 0,
            },
            bmi_colors: [0],
        };
        let mut bits: *mut u8 = ptr::null_mut();
        // SAFETY: `dc` is a valid compatible DC, `bmi` has exact `BitmapInfoHeader` size and
        // positive top-down dimensions `(w, -h)`, and `&mut bits` receives the system-allocated
        // `w * h * 4` byte pixel buffer owned by `dib`.
        let dib_raw =
            unsafe { CreateDIBSection(dc, &bmi, DIB_RGB_COLORS, &mut bits, ptr::null_mut(), 0) };
        let _dib = GdiObjectGuard(dib_raw);
        if dib_raw == 0 || bits.is_null() {
            return None;
        }
        let total_bytes = (w as usize).checked_mul(h as usize)?.checked_mul(4)?;
        let _sel_bmp = SelectedGdiGuard::select(dc, dib_raw);
        let _sel_font = SelectedGdiGuard::select(dc, font);

        // SAFETY: `bits` points to `total_bytes` writable bytes owned by the live `dib_raw`
        // section; `wide_text` is a valid UTF-16 slice whose length fits `i32`.
        let mask = unsafe {
            ptr::write_bytes(bits, 0, total_bytes);
            SetBkMode(dc, TRANSPARENT);
            SetTextColor(dc, 0x00FF_FFFF); // pure white on black

            let mut rc = WinRect {
                left: pad_x,
                top: pad_y,
                right: w - pad_x,
                bottom: h - pad_y,
            };
            DrawTextW(
                dc,
                wide_text.as_ptr(),
                wide_text.len() as i32,
                &mut rc,
                DT_LEFT | DT_TOP | DT_NOPREFIX,
            );

            let slice = std::slice::from_raw_parts(bits, total_bytes);
            let mut mask = vec![0u8; (w as usize) * (h as usize)];
            for (i, px) in slice.as_chunks::<4>().0.iter().enumerate() {
                // Max channel from anti-aliased white-on-black text gives crisp coverage alpha
                mask[i] = px[0].max(px[1]).max(px[2]);
            }
            mask
        };
        Some(mask)
    }

    pub fn rasterize_text_rgba(text: &str, spec: &TextRenderSpec) -> Option<(RgbaImage, u32, u32)> {
        let normalized = text.replace("\r\n", "\n").replace('\n', "\r\n");
        let wide_text: Vec<u16> = std::ffi::OsStr::new(&normalized).encode_wide().collect();
        if wide_text.is_empty() {
            return None;
        }
        let face_name = if spec.font_family.trim().is_empty() {
            "Segoe UI"
        } else {
            spec.font_family.trim()
        };
        let wide_face = studio_core::win32_util::wide_null_str(face_name);
        let font_px = spec.font_size.clamp(12, 240) as i32;

        let screen_dc = ScreenDcGuard::acquire()?;
        let mem_dc = MemDcGuard::new_compatible(&screen_dc)?;
        // SAFETY: `wide_face` is NUL-terminated UTF-16; returned `HFONT` is wrapped in
        // `GdiObjectGuard` so it is deleted after being deselected from `mem_dc`.
        let font_raw = unsafe {
            CreateFontW(
                -font_px,
                0,
                0,
                0,
                if spec.bold { FW_BOLD } else { FW_NORMAL },
                u32::from(spec.italic),
                0,
                0,
                DEFAULT_CHARSET,
                OUT_DEFAULT_PRECIS,
                CLIP_DEFAULT_PRECIS,
                ANTIALIASED_QUALITY,
                DEFAULT_PITCH,
                wide_face.as_ptr(),
            )
        };
        if font_raw == 0 {
            return None;
        }
        let font = GdiObjectGuard(font_raw);

        let mut calc_rc = WinRect::default();
        {
            let _sel_font = SelectedGdiGuard::select(mem_dc.0, font.0);
            // SAFETY: `mem_dc.0` has `font` selected, `wide_text` is valid for its length, and
            // `DT_CALCRECT` only writes bounding coordinates into `calc_rc`.
            unsafe {
                DrawTextW(
                    mem_dc.0,
                    wide_text.as_ptr(),
                    wide_text.len() as i32,
                    &mut calc_rc,
                    DT_LEFT | DT_TOP | DT_CALCRECT | DT_NOPREFIX,
                );
            }
        }

        let outline_px = if spec.outline {
            (font_px / 18).clamp(2, 5)
        } else {
            0
        };
        let pad = (outline_px + 12).max(14);
        let w = (calc_rc.right - calc_rc.left + pad * 2).clamp(32, 1920);
        let h = (calc_rc.bottom - calc_rc.top + pad * 2).clamp(32, 1080);

        let mask = render_alpha_mask(mem_dc.0, font.0, &wide_text, w, h, pad, pad)?;
        drop(font);
        drop(mem_dc);
        drop(screen_dc);

        let wu = w as usize;
        let hu = h as usize;
        let mut img = RgbaImage::from_pixel(w as u32, h as u32, Rgba(spec.bg_color));

        // Optional crisp outline pass by dilating glyph alpha mask
        if outline_px > 0 && spec.outline_color[3] > 0 {
            let rad = outline_px;
            let or = spec.outline_color[0] as f32;
            let og = spec.outline_color[1] as f32;
            let ob = spec.outline_color[2] as f32;
            let oa_max = (spec.outline_color[3] as f32) / 255.0;
            for y in 0..hu {
                for x in 0..wu {
                    let mut best = 0u8;
                    let y0 = (y as i32 - rad).max(0) as usize;
                    let y1 = (y as i32 + rad).min(hu as i32 - 1) as usize;
                    let x0 = (x as i32 - rad).max(0) as usize;
                    let x1 = (x as i32 + rad).min(wu as i32 - 1) as usize;
                    for ny in y0..=y1 {
                        let dy = ny as i32 - y as i32;
                        for nx in x0..=x1 {
                            let dx = nx as i32 - x as i32;
                            if dx * dx + dy * dy <= rad * rad + 1 {
                                let v = mask[ny * wu + nx];
                                if v > best {
                                    best = v;
                                }
                            }
                        }
                    }
                    if best > 0 {
                        let sa = (best as f32 / 255.0) * oa_max;
                        blend_pixel(img.get_pixel_mut(x as u32, y as u32), or, og, ob, sa);
                    }
                }
            }
        }

        // Foreground text glyphs
        let fr = spec.color[0] as f32;
        let fg = spec.color[1] as f32;
        let fb = spec.color[2] as f32;
        let fa_max = (spec.color[3] as f32) / 255.0;
        for y in 0..hu {
            for x in 0..wu {
                let cov = mask[y * wu + x];
                if cov > 0 {
                    let sa = (cov as f32 / 255.0) * fa_max;
                    blend_pixel(img.get_pixel_mut(x as u32, y as u32), fr, fg, fb, sa);
                }
            }
        }

        Some((img, w as u32, h as u32))
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_text_onto(
        dst: &mut RgbaImage,
        text: &str,
        face_name: &str,
        font_px: i32,
        bold: bool,
        color: [u8; 4],
        x: i32,
        y: i32,
        max_w: i32,
        max_h: i32,
        center: bool,
    ) -> i32 {
        let wide_text: Vec<u16> = std::ffi::OsStr::new(text).encode_wide().collect();
        if wide_text.is_empty() || max_w <= 4 || max_h <= 4 {
            return 0;
        }
        let wide_face = studio_core::win32_util::wide_null_str(face_name);
        let Some(screen_dc) = ScreenDcGuard::acquire() else {
            return 0;
        };
        let Some(mem_dc) = MemDcGuard::new_compatible(&screen_dc) else {
            return 0;
        };
        // SAFETY: `wide_face` is NUL-terminated UTF-16; returned `HFONT` is guarded by
        // `GdiObjectGuard` and outlives `_sel_font`.
        let font_raw = unsafe {
            CreateFontW(
                -font_px.clamp(10, 120),
                0,
                0,
                0,
                if bold { FW_BOLD } else { FW_NORMAL },
                0,
                0,
                0,
                DEFAULT_CHARSET,
                OUT_DEFAULT_PRECIS,
                CLIP_DEFAULT_PRECIS,
                ANTIALIASED_QUALITY,
                DEFAULT_PITCH,
                wide_face.as_ptr(),
            )
        };
        if font_raw == 0 {
            return 0;
        }
        let font = GdiObjectGuard(font_raw);

        let bmi = BitmapInfo {
            bmi_header: BitmapInfoHeader {
                bi_size: std::mem::size_of::<BitmapInfoHeader>() as u32,
                bi_width: max_w,
                bi_height: -max_h,
                bi_planes: 1,
                bi_bit_count: 32,
                bi_compression: BI_RGB,
                bi_size_image: 0,
                bi_x_pels_per_meter: 0,
                bi_y_pels_per_meter: 0,
                bi_clr_used: 0,
                bi_clr_important: 0,
            },
            bmi_colors: [0],
        };
        let mut bits: *mut u8 = ptr::null_mut();
        // SAFETY: `mem_dc.0` is a valid compatible DC, `bmi` defines a positive top-down 32-bpp
        // DIB (`max_w > 4`, `max_h > 4`), and `dib_raw` owns the `bits` buffer until `dib` drops.
        let dib_raw = unsafe {
            CreateDIBSection(
                mem_dc.0,
                &bmi,
                DIB_RGB_COLORS,
                &mut bits,
                ptr::null_mut(),
                0,
            )
        };
        let dib = GdiObjectGuard(dib_raw);
        if dib.0 == 0 || bits.is_null() {
            return 0;
        }
        let Some(total_bytes) = (max_w as usize)
            .checked_mul(max_h as usize)
            .and_then(|px| px.checked_mul(4))
        else {
            return 0;
        };

        let _sel_bmp = SelectedGdiGuard::select(mem_dc.0, dib.0);
        let _sel_font = SelectedGdiGuard::select(mem_dc.0, font.0);

        let flags = if center {
            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX
        } else {
            DT_LEFT | DT_TOP | DT_WORDBREAK | DT_NOPREFIX | DT_END_ELLIPSIS
        };

        // SAFETY: `bits` points to `total_bytes` initialized/writable bytes inside the active
        // DIB section (`dib` outlives `slice`), and `wide_text` is valid for its length.
        unsafe {
            ptr::write_bytes(bits, 0, total_bytes);
            SetBkMode(mem_dc.0, TRANSPARENT);
            SetTextColor(mem_dc.0, 0x00FF_FFFF);

            let mut calc_rc = WinRect {
                left: 0,
                top: 0,
                right: max_w,
                bottom: max_h,
            };
            DrawTextW(
                mem_dc.0,
                wide_text.as_ptr(),
                wide_text.len() as i32,
                &mut calc_rc,
                flags | DT_CALCRECT,
            );
            let measured_w = (calc_rc.right - calc_rc.left).clamp(0, max_w);

            let mut draw_rc = WinRect {
                left: 0,
                top: 0,
                right: max_w,
                bottom: max_h,
            };
            DrawTextW(
                mem_dc.0,
                wide_text.as_ptr(),
                wide_text.len() as i32,
                &mut draw_rc,
                flags,
            );

            let slice = std::slice::from_raw_parts(bits, total_bytes);
            let fr = color[0] as f32;
            let fg = color[1] as f32;
            let fb = color[2] as f32;
            let fa_max = color[3] as f32 / 255.0;
            for py in 0..max_h {
                let dy = y + py;
                if dy < 0 || dy >= dst.height() as i32 {
                    continue;
                }
                for px in 0..max_w {
                    let dx = x + px;
                    if dx < 0 || dx >= dst.width() as i32 {
                        continue;
                    }
                    let idx = ((py as usize) * (max_w as usize) + (px as usize)) * 4;
                    let cov = slice[idx].max(slice[idx + 1]).max(slice[idx + 2]);
                    if cov > 0 {
                        let sa = (cov as f32 / 255.0) * fa_max;
                        blend_pixel(dst.get_pixel_mut(dx as u32, dy as u32), fr, fg, fb, sa);
                    }
                }
            }
            measured_w
        }
    }

    fn blend_pixel(dst: &mut Rgba<u8>, sr: f32, sg: f32, sb: f32, sa: f32) {
        let da = (dst.0[3] as f32) / 255.0;
        let out_a = sa + da * (1.0 - sa);
        if out_a <= 1e-5 {
            *dst = Rgba([0, 0, 0, 0]);
            return;
        }
        let dr = dst.0[0] as f32;
        let dg = dst.0[1] as f32;
        let db = dst.0[2] as f32;
        let out_r = (sr * sa + dr * da * (1.0 - sa)) / out_a;
        let out_g = (sg * sa + dg * da * (1.0 - sa)) / out_a;
        let out_b = (sb * sa + db * da * (1.0 - sa)) / out_a;
        *dst = Rgba([
            out_r.round().clamp(0.0, 255.0) as u8,
            out_g.round().clamp(0.0, 255.0) as u8,
            out_b.round().clamp(0.0, 255.0) as u8,
            (out_a * 255.0).round().clamp(0.0, 255.0) as u8,
        ]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "windows")]
    #[test]
    fn wishes_hide_empty_counts_and_show_received_gifts_in_both_layouts() {
        let path = std::env::temp_dir().join(format!("ttl_wish_counts_{}.png", std::process::id()));
        let rows = ["creeper", "wither"].map(|name| crate::obs_model::ViewerWish {
            action: name.into(),
            ..Default::default()
        });
        let icon = RgbaImage::from_pixel(64, 64, image::Rgba([240, 60, 20, 255]));
        for horizontal in [true, false] {
            for count in [0, 5, 0] {
                render_wishes(
                    &path,
                    &rows,
                    &[count, 0, 0, 0, 0, 0],
                    &[""; 6],
                    &[Some(&icon); 2],
                    horizontal,
                )
                .unwrap();
                let img = image::open(&path).unwrap().to_rgba8();
                let has_digits = |i: u32| {
                    use image::GenericImageView;
                    let (x, y) = if horizontal {
                        (162 + i * 256, 8)
                    } else {
                        (540, 4 + i * 80)
                    };
                    image::imageops::crop_imm(&img, x, y, 72, 64)
                        .pixels()
                        .any(|(_, _, pixel)| pixel.0[0] > 180 && pixel.0[1] > 180)
                };
                assert_eq!(has_digits(0), count > 0);
                assert!(!has_digits(1));
            }
        }
        std::fs::remove_file(path).unwrap();
    }
    #[test]
    fn color_and_gdi_text_renderers_produce_valid_non_empty_png_files() {
        let tmp = std::env::temp_dir().join(format!("ttl_src_render_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);

        let (color_path, cw, ch) =
            render_color_source_png(&tmp, "col_1", [225, 29, 72, 255], 640, 360)
                .expect("render color");
        assert_eq!((cw, ch), (640, 360));
        assert!(color_path.is_file());
        let decoded_color = image::open(&color_path).expect("open color").to_rgba8();
        assert_eq!(decoded_color.get_pixel(0, 0).0, [225, 29, 72, 255]);

        let (text_path, tw, th) = render_text_gdi_png(
            &tmp,
            "txt_1",
            &TextRenderSpec {
                text: "LIVE NOW".into(),
                font_family: "Segoe UI".into(),
                font_size: 48,
                bold: true,
                italic: false,
                color: [255, 255, 255, 255],
                bg_color: [0, 0, 0, 0],
                outline: true,
                outline_color: [0, 0, 0, 220],
            },
        )
        .expect("render gdi text");
        assert!(tw >= 64 && th >= 32);
        assert!(text_path.is_file());
        let decoded_text = image::open(&text_path).expect("open text").to_rgba8();
        let opaque_pixels = decoded_text.pixels().filter(|p| p.0[3] > 200).count();
        assert!(opaque_pixels > 50, "expected crisp rasterized text pixels");

        let alert_path = tmp.join("alert_follow.png");
        let (aw, ah) = render_alert_box_png(
            &alert_path,
            &AlertCardSpec {
                kind: AlertKind::Follow,
                username: "ZallGaming",
                body_text: "New follower! Followed your channel",
                count: 1,
                diamonds: 0,
                light_card: false,
                avatar: None,
                theme: None,
                bg_override_rgba: None,
                bg_image: None,
            },
        )
        .expect("render alert follow");
        assert_eq!((aw, ah), (ALERT_BOX_DEFAULT_W, ALERT_BOX_DEFAULT_H));
        let decoded_alert = image::open(&alert_path).expect("open alert").to_rgba8();
        assert_eq!(
            decoded_alert.get_pixel(0, 0).0[3],
            0,
            "outer margin must be transparent"
        );
        assert!(
            decoded_alert.pixels().filter(|p| p.0[3] > 200).count() > 5000,
            "expected visible tactical alert card"
        );

        let neon_theme = crate::obs_model::compile_feed_theme_css(
            "--card-radius: 10px; --follow-color: #00f2ea; --avatar-brackets: false;",
            false,
        );
        let custom_bg = RgbaImage::from_pixel(160, 80, Rgba([40, 12, 88, 255]));
        let custom_alert_path = tmp.join("alert_custom.png");
        render_alert_box_png(
            &custom_alert_path,
            &AlertCardSpec {
                kind: AlertKind::Follow,
                username: "NeonUser",
                body_text: "New follower!",
                count: 1,
                diamonds: 0,
                light_card: false,
                avatar: None,
                theme: Some(&neon_theme),
                bg_override_rgba: Some([10, 12, 18, 110]),
                bg_image: Some(&custom_bg),
            },
        )
        .expect("render custom alert");
        assert!(custom_alert_path.is_file());

        let empty_path = tmp.join("alert_empty.png");
        render_transparent_alert_png(&empty_path).expect("render empty alert");
        let decoded_empty = image::open(&empty_path).expect("open empty").to_rgba8();
        assert!(decoded_empty.pixels().all(|p| p.0[3] == 0));

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
