use eframe::egui::{Color32, ColorImage, IconData};

/// Signed distance to a rounded box centered at `(0, 0)` with half-size `(bx, by)` and corner radius `r`.
fn sd_rounded_box(px: f32, py: f32, bx: f32, by: f32, r: f32) -> f32 {
    let qx = px.abs() - bx + r;
    let qy = py.abs() - by + r;
    let outside = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
    let inside = qx.max(qy).min(0.0);
    outside + inside - r
}

/// Signed distance to a capsule segment from `(ax, ay)` to `(bx, by)` with radius `r`.
fn sd_capsule(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32, r: f32) -> f32 {
    let pax = px - ax;
    let pay = py - ay;
    let bax = bx - ax;
    let bay = by - ay;
    let denom = (bax * bax + bay * bay).max(1e-6);
    let h = ((pax * bax + pay * bay) / denom).clamp(0.0, 1.0);
    let dx = pax - bax * h;
    let dy = pay - bay * h;
    (dx * dx + dy * dy).sqrt() - r
}

/// Signed distance to the iconic TikTok musical note in normalized `[-1, 1]` coordinates.
fn sd_tiktok_note(x: f32, y: f32) -> f32 {
    // Vertical stem on the right side of the loop
    let stem = sd_capsule(x, y, 0.08, -0.50, 0.08, 0.24, 0.115);

    // Lower circular note loop (thick ring cut open at top-right where it joins the stem)
    let lx = x - (-0.17);
    let ly = y - 0.24;
    let dist_l = (lx * lx + ly * ly).sqrt();
    let ang_l = ly.atan2(lx); // radians, -PI..PI; 0 is +x, -PI/2 is -y (up)
    // Keep ring everywhere except the open top-right wedge (-1.15..-0.05 rad)
    let in_loop_arc = !(-1.15..=-0.05).contains(&ang_l);
    let loop_d = if in_loop_arc {
        (dist_l - 0.25).abs() - 0.115
    } else {
        // Distance to the two open arc endpoints so caps are smooth
        let p1x = -0.17 + 0.25 * (-1.15_f32).cos();
        let p1y = 0.24 + 0.25 * (-1.15_f32).sin();
        let p2x = -0.17 + 0.25 * (-0.05_f32).cos();
        let p2y = 0.24 + 0.25 * (-0.05_f32).sin();
        let d1 = ((x - p1x).powi(2) + (y - p1y).powi(2)).sqrt() - 0.115;
        let d2 = ((x - p2x).powi(2) + (y - p2y).powi(2)).sqrt() - 0.115;
        d1.min(d2)
    };

    // Upper right curved flag (quarter-arc from top of stem curving right and slightly down)
    let fx = x - 0.42;
    let fy = y - (-0.50);
    let dist_f = (fx * fx + fy * fy).sqrt();
    let ang_f = fy.atan2(fx); // bottom-left quadrant is PI/2..PI
    let in_flag_arc = (1.52..=std::f32::consts::PI).contains(&ang_f);
    let flag_d = if in_flag_arc {
        (dist_f - 0.34).abs() - 0.115
    } else {
        let p1x = 0.42 + 0.34 * 1.52_f32.cos();
        let p1y = -0.50 + 0.34 * 1.52_f32.sin();
        let p2x = 0.42 - 0.34;
        let p2y = -0.50;
        let d1 = ((x - p1x).powi(2) + (y - p1y).powi(2)).sqrt() - 0.115;
        let d2 = ((x - p2x).powi(2) + (y - p2y).powi(2)).sqrt() - 0.115;
        d1.min(d2)
    };

    stem.min(loop_d).min(flag_d)
}

/// Rasterizes a razor-sharp 4x4 SSAA TikTok LIVE Studio rounded-square logo as RGBA bytes.
pub fn render_tiktok_logo_rgba(size: u32) -> Vec<u8> {
    let s = size.max(16) as usize;
    let mut out = vec![0u8; s * s * 4];
    let inv = 2.0 / (s as f32);
    let offsets = [0.125_f32, 0.375, 0.625, 0.875];

    for py in 0..s {
        for px in 0..s {
            let mut acc_r = 0.0_f32;
            let mut acc_g = 0.0_f32;
            let mut acc_b = 0.0_f32;
            let mut acc_a = 0.0_f32;

            for &oy in &offsets {
                let ny = (py as f32 + oy) * inv - 1.0;
                for &ox in &offsets {
                    let nx = (px as f32 + ox) * inv - 1.0;

                    let bg_d = sd_rounded_box(nx, ny, 0.92, 0.92, 0.36);
                    if bg_d > 0.0 {
                        continue;
                    }

                    // Subtle obsidian card with crisp chromatic rim highlight
                    let t = ((nx + ny) * 0.5 + 0.5).clamp(0.0, 1.0);
                    let mut r = 14.0 + t * 8.0;
                    let mut g = 16.0 + t * 6.0;
                    let mut b = 22.0 + t * 10.0;

                    if bg_d > -0.055 {
                        // Subtle cyan-to-rose rim border
                        r = 37.0 * (1.0 - t) + 254.0 * t;
                        g = 244.0 * (1.0 - t) + 44.0 * t;
                        b = 238.0 * (1.0 - t) + 85.0 * t;
                        // Blend softly into dark badge
                        r = 16.0 * 0.45 + r * 0.55;
                        g = 18.0 * 0.45 + g * 0.55;
                        b = 24.0 * 0.45 + b * 0.55;
                    }

                    // Chromatic TikTok note layers: Cyan (-0.065, -0.05), Rose (+0.065, +0.05), White overlap
                    let d_cyan = sd_tiktok_note(nx + 0.065, ny + 0.05);
                    let d_rose = sd_tiktok_note(nx - 0.065, ny - 0.05);
                    let d_white = sd_tiktok_note(nx, ny);

                    let in_cyan = d_cyan <= 0.0;
                    let in_rose = d_rose <= 0.0;
                    let in_white = d_white <= 0.0 || (in_cyan && in_rose);

                    if in_white {
                        r = 255.0;
                        g = 255.0;
                        b = 255.0;
                    } else if in_rose {
                        r = 254.0;
                        g = 44.0;
                        b = 85.0;
                    } else if in_cyan {
                        r = 37.0;
                        g = 244.0;
                        b = 238.0;
                    }

                    acc_r += r;
                    acc_g += g;
                    acc_b += b;
                    acc_a += 255.0;
                }
            }

            let idx = (py * s + px) * 4;
            if acc_a > 0.0 {
                let samples = acc_a / 255.0;
                out[idx] = (acc_r / samples).round().clamp(0.0, 255.0) as u8;
                out[idx + 1] = (acc_g / samples).round().clamp(0.0, 255.0) as u8;
                out[idx + 2] = (acc_b / samples).round().clamp(0.0, 255.0) as u8;
                out[idx + 3] = (acc_a / 16.0).round().clamp(0.0, 255.0) as u8;
            }
        }
    }

    out
}

pub fn make_window_icon() -> IconData {
    let size = 64u32;
    IconData {
        rgba: render_tiktok_logo_rgba(size),
        width: size,
        height: size,
    }
}

pub fn make_header_logo_image(size: u32) -> ColorImage {
    let rgba = render_tiktok_logo_rgba(size);
    let mut pixels = Vec::with_capacity((size * size) as usize);
    for px in rgba.as_chunks::<4>().0 {
        pixels.push(Color32::from_rgba_unmultiplied(px[0], px[1], px[2], px[3]));
    }
    ColorImage {
        size: [size as usize, size as usize],
        pixels,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiktok_logo_renders_cyan_rose_white_and_transparent_corners() {
        let rgba = render_tiktok_logo_rgba(64);
        assert_eq!(rgba.len(), 64 * 64 * 4);
        // Corner (0,0) outside rounded squircle must be transparent
        assert_eq!(rgba[3], 0);
        let mut has_white = false;
        let mut has_rose = false;
        let mut has_cyan = false;
        for px in rgba.as_chunks::<4>().0 {
            if px[3] > 200 {
                if px[0] > 240 && px[1] > 240 && px[2] > 240 {
                    has_white = true;
                }
                if px[0] > 220 && px[1] < 90 && px[2] < 120 {
                    has_rose = true;
                }
                if px[0] < 90 && px[1] > 210 && px[2] > 210 {
                    has_cyan = true;
                }
            }
        }
        assert!(has_white && has_rose && has_cyan);
    }
}
