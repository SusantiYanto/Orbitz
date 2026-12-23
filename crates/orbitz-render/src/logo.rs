use crate::{make_paint, rgba_premul_to_straight, to_skia_color};
use orbitz_core::ColorRgba;
use std::f32::consts::{FRAC_PI_2, FRAC_PI_4};
use std::path::Path as FsPath;
use tiny_skia::{
    FillRule, GradientStop, LineCap, LineJoin, Paint, Path, PathBuilder, Pixmap, Point,
    RadialGradient, SpreadMode, Stroke, Transform,
};

/// Renders the signature Orbitz tactical aperture application logo at any square resolution.
/// Designed to read cleanly from 16px taskbar/tray icons all the way up to 512px hi-res art.
pub fn render_app_logo_pixmap(size: u32) -> Pixmap {
    let mut pm = Pixmap::new(size, size).expect("valid logo pixmap size");
    let s = size as f32;
    let c = s * 0.5;
    let compact = size <= 36;

    // 1. Chamfered obsidian tactical badge backing (high contrast on light & dark taskbars)
    let pad = s * 0.045;
    let badge_w = s - pad * 2.0;
    let ch = badge_w * 0.16;
    if let Some(badge) = build_chamfered_square(pad, pad, badge_w, ch) {
        let mut grad = Paint {
            anti_alias: true,
            ..Default::default()
        };
        if let Some(shader) = RadialGradient::new(
            Point::from_xy(s * 0.34, s * 0.28),
            Point::from_xy(c, c),
            s * 0.68,
            vec![
                GradientStop::new(0.0, to_skia_color(ColorRgba::rgb(0x1E, 0x26, 0x35))),
                GradientStop::new(0.55, to_skia_color(ColorRgba::rgb(0x10, 0x14, 0x1D))),
                GradientStop::new(1.0, to_skia_color(ColorRgba::rgb(0x09, 0x0C, 0x12))),
            ],
            SpreadMode::Pad,
            Transform::identity(),
        ) {
            grad.shader = shader;
        } else {
            grad.set_color(to_skia_color(ColorRgba::rgb(0x0D, 0x10, 0x18)));
        }
        pm.fill_path(&badge, &grad, FillRule::Winding, Transform::identity(), None);

        // Crisp dual-contrast titanium bevel border
        let st_outer = Stroke {
            width: (s * 0.022).max(1.2),
            line_join: LineJoin::Bevel,
            ..Default::default()
        };
        pm.stroke_path(
            &badge,
            &make_paint(ColorRgba::new(0xF3, 0xEF, 0xE6, 72)),
            &st_outer,
            Transform::identity(),
            None,
        );
    }

    // Subtle precision telemetry ring on larger icon sizes (> 36px)
    if !compact {
        let mut ring = PathBuilder::new();
        ring.push_circle(c, c, s * 0.405);
        if let Some(p) = ring.finish() {
            let st = Stroke {
                width: (s * 0.008).max(1.0),
                ..Default::default()
            };
            pm.stroke_path(
                &p,
                &make_paint(ColorRgba::new(0x88, 0x94, 0xA8, 70)),
                &st,
                Transform::identity(),
                None,
            );
        }
    }

    // 2. Signature 4-sector Orbital Wheel (3 Warm Alabaster wedges + 1 popped Signal Vermilion hero wedge!)
    let r_in = s * 0.175;
    let r_out = s * 0.365;
    let gap = if compact { 0.14_f32 } else { 0.11_f32 };
    let wedge_ch = s * 0.026;
    let vermilion = ColorRgba::rgb(0xFF, 0x3D, 0x1F);
    let alabaster = ColorRgba::rgb(0xF3, 0xEF, 0xE6);

    for k in 0..4 {
        // Quadrant 0 = Top-Right (NE, -90°..0°): the iconic popped-out Vermilion active sector!
        let a0 = -FRAC_PI_2 + k as f32 * FRAC_PI_2 + gap;
        let a1 = -FRAC_PI_2 + (k + 1) as f32 * FRAC_PI_2 - gap;
        let mid = (a0 + a1) * 0.5;
        let is_hero = k == 0;
        let detach = if is_hero { s * 0.048 } else { 0.0 };
        let sx = c + mid.cos() * detach;
        let sy = c + mid.sin() * detach;

        if let Some(wedge) = build_logo_wedge(sx, sy, r_in, r_out, a0, a1, wedge_ch) {
            let fill = if is_hero { vermilion } else { alabaster };
            pm.fill_path(
                &wedge,
                &make_paint(fill),
                FillRule::Winding,
                Transform::identity(),
                None,
            );
        }

        // High-energy accent crest arc outside the hero NE wedge (on medium/large icons)
        if is_hero
            && !compact
            && let Some(arc) = build_arc_path(sx, sy, r_out + s * 0.032, a0 + 0.04, a1 - 0.04)
        {
            let st = Stroke {
                width: (s * 0.022).max(1.5),
                line_cap: LineCap::Butt,
                ..Default::default()
            };
            pm.stroke_path(
                &arc,
                &make_paint(ColorRgba::new(0xFF, 0x7A, 0x59, 235)),
                &st,
                Transform::identity(),
                None,
            );
        }
    }

    // 3. Center Optical Aperture Core + Directional Pointer Triangle toward Hero NE Sector
    let hub_r = s * 0.135;
    let mut hub = PathBuilder::new();
    hub.push_circle(c, c, hub_r);
    if let Some(p) = hub.finish() {
        pm.fill_path(
            &p,
            &make_paint(ColorRgba::rgb(0x0B, 0x0E, 0x14)),
            FillRule::Winding,
            Transform::identity(),
            None,
        );
        let st = Stroke {
            width: (s * 0.018).max(1.1),
            ..Default::default()
        };
        pm.stroke_path(&p, &make_paint(vermilion), &st, Transform::identity(), None);
    }

    // Directional lock needle pointing at -45 deg (into the popped-out NE Vermilion sector)
    let needle_a = -FRAC_PI_4;
    let tip_r = hub_r + s * 0.055;
    let base_r = hub_r + s * 0.005;
    let spread = 0.28_f32;
    let mut needle = PathBuilder::new();
    needle.move_to(c + needle_a.cos() * tip_r, c + needle_a.sin() * tip_r);
    needle.line_to(
        c + (needle_a - spread).cos() * base_r,
        c + (needle_a - spread).sin() * base_r,
    );
    needle.line_to(
        c + (needle_a + spread).cos() * base_r,
        c + (needle_a + spread).sin() * base_r,
    );
    needle.close();
    if let Some(p) = needle.finish() {
        pm.fill_path(&p, &make_paint(vermilion), FillRule::Winding, Transform::identity(), None);
    }

    // Center luminous aperture dot
    let mut dot = PathBuilder::new();
    dot.push_circle(c, c, s * 0.052);
    if let Some(p) = dot.finish() {
        pm.fill_path(&p, &make_paint(alabaster), FillRule::Winding, Transform::identity(), None);
    }

    pm
}

/// Returns straight (un-premultiplied) RGBA8 bytes for `winit::window::Icon` and `tray-icon::Icon`.
pub fn render_app_logo_rgba(size: u32) -> (Vec<u8>, u32, u32) {
    let pm = render_app_logo_pixmap(size);
    (rgba_premul_to_straight(&pm), size, size)
}

/// Exports both `orbitz-logo.png` (512x512) and a multi-resolution Windows `orbitz.ico`
/// (16, 24, 32, 48, 64, 128, 256 px PNG-in-ICO frames) into `out_dir`.
pub fn export_logo_assets(out_dir: &FsPath) -> Result<(), String> {
    std::fs::create_dir_all(out_dir).map_err(|e| e.to_string())?;

    // 1. High-resolution 512x512 PNG logo
    let hi_res = render_app_logo_pixmap(512);
    hi_res
        .save_png(out_dir.join("orbitz-logo.png"))
        .map_err(|e| e.to_string())?;

    // 2. Multi-resolution PNG-compressed Windows ICO (supported natively since Windows Vista)
    let sizes: [u32; 7] = [16, 24, 32, 48, 64, 128, 256];
    let mut png_blobs: Vec<(u32, Vec<u8>)> = Vec::with_capacity(sizes.len());
    for sz in sizes {
        let pm = render_app_logo_pixmap(sz);
        let bytes = pm.encode_png().map_err(|e| e.to_string())?;
        png_blobs.push((sz, bytes));
    }

    let count = png_blobs.len() as u16;
    let header_len = 6 + 16 * png_blobs.len();
    let total_len: usize = header_len + png_blobs.iter().map(|(_, b)| b.len()).sum::<usize>();
    let mut ico = Vec::with_capacity(total_len);

    // ICONDIR header (6 bytes)
    ico.extend_from_slice(&0u16.to_le_bytes()); // Reserved
    ico.extend_from_slice(&1u16.to_le_bytes()); // Type = 1 (ICO)
    ico.extend_from_slice(&count.to_le_bytes());

    // ICONDIRENTRY table (16 bytes each)
    let mut offset = header_len as u32;
    for (sz, blob) in &png_blobs {
        let dim = if *sz >= 256 { 0u8 } else { *sz as u8 };
        ico.push(dim); // Width
        ico.push(dim); // Height
        ico.push(0); // Color palette count
        ico.push(0); // Reserved
        ico.extend_from_slice(&1u16.to_le_bytes()); // Color planes
        ico.extend_from_slice(&32u16.to_le_bytes()); // Bits per pixel
        ico.extend_from_slice(&(blob.len() as u32).to_le_bytes());
        ico.extend_from_slice(&offset.to_le_bytes());
        offset += blob.len() as u32;
    }

    for (_, blob) in &png_blobs {
        ico.extend_from_slice(blob);
    }

    std::fs::write(out_dir.join("orbitz.ico"), ico).map_err(|e| e.to_string())?;
    Ok(())
}

fn build_chamfered_square(x: f32, y: f32, w: f32, ch: f32) -> Option<Path> {
    let mut pb = PathBuilder::new();
    pb.move_to(x + ch, y);
    pb.line_to(x + w - ch, y);
    pb.line_to(x + w, y + ch);
    pb.line_to(x + w, y + w - ch);
    pb.line_to(x + w - ch, y + w);
    pb.line_to(x + ch, y + w);
    pb.line_to(x, y + w - ch);
    pb.line_to(x, y + ch);
    pb.close();
    pb.finish()
}

fn build_logo_wedge(
    cx: f32,
    cy: f32,
    r_in: f32,
    r_out: f32,
    a0: f32,
    a1: f32,
    chamfer: f32,
) -> Option<Path> {
    let ch_r = chamfer.min((r_out - r_in) * 0.28);
    let ch_ang = (chamfer / r_out.max(1.0)).min((a1 - a0) * 0.16);
    let mut pb = PathBuilder::new();
    pb.move_to(cx + a0.cos() * r_in, cy + a0.sin() * r_in);
    pb.line_to(cx + a0.cos() * (r_out - ch_r), cy + a0.sin() * (r_out - ch_r));
    pb.line_to(cx + (a0 + ch_ang).cos() * r_out, cy + (a0 + ch_ang).sin() * r_out);

    let steps = 20;
    let outer_start = a0 + ch_ang;
    let outer_end = a1 - ch_ang;
    for s in 1..=steps {
        let t = outer_start + (outer_end - outer_start) * (s as f32 / steps as f32);
        pb.line_to(cx + t.cos() * r_out, cy + t.sin() * r_out);
    }

    pb.line_to(cx + a1.cos() * (r_out - ch_r), cy + a1.sin() * (r_out - ch_r));
    pb.line_to(cx + a1.cos() * r_in, cy + a1.sin() * r_in);

    for s in 1..=steps {
        let t = a1 - (a1 - a0) * (s as f32 / steps as f32);
        pb.line_to(cx + t.cos() * r_in, cy + t.sin() * r_in);
    }

    pb.close();
    pb.finish()
}

fn build_arc_path(cx: f32, cy: f32, r: f32, a0: f32, a1: f32) -> Option<Path> {
    let mut pb = PathBuilder::new();
    let steps = 20;
    for s in 0..=steps {
        let t = a0 + (a1 - a0) * (s as f32 / steps as f32);
        let x = cx + t.cos() * r;
        let y = cy + t.sin() * r;
        if s == 0 {
            pb.move_to(x, y);
        } else {
            pb.line_to(x, y);
        }
    }
    pb.finish()
}
