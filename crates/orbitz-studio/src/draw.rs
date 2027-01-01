use orbitz_core::ColorRgba;
use orbitz_render::{FontFace, Pixmap, TextAlign, draw_text_styled, measure_text_styled};
use tiny_skia::{
    Color, FillRule, GradientStop, Paint, Path, PathBuilder, Point, RadialGradient, Rect,
    SpreadMode, Stroke, Transform,
};

pub(crate) fn build_rounded_rect(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<Path> {
    if w <= 0.0 || h <= 0.0 {
        return None;
    }
    let r = r.min(w * 0.5).min(h * 0.5).max(0.0);
    let k = r * 0.552_284_8;
    let x0 = x.round();
    let y0 = y.round();
    let x1 = (x + w).round();
    let y1 = (y + h).round();

    let mut pb = PathBuilder::new();
    pb.move_to(x0 + r, y0);
    pb.line_to(x1 - r, y0);
    if r > 0.0 {
        pb.cubic_to(x1 - r + k, y0, x1, y0 + r - k, x1, y0 + r);
    }
    pb.line_to(x1, y1 - r);
    if r > 0.0 {
        pb.cubic_to(x1, y1 - r + k, x1 - r + k, y1, x1 - r, y1);
    }
    pb.line_to(x0 + r, y1);
    if r > 0.0 {
        pb.cubic_to(x0 + r - k, y1, x0, y1 - r + k, x0, y1 - r);
    }
    pb.line_to(x0, y0 + r);
    if r > 0.0 {
        pb.cubic_to(x0, y0 + r - k, x0 + r - k, y0, x0 + r, y0);
    }
    pb.close();
    pb.finish()
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_rounded_box(
    pm: &mut Pixmap,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    r: f32,
    fill: ColorRgba,
    border: ColorRgba,
    border_w: f32,
) {
    if let Some(path) = build_rounded_rect(x, y, w, h, r) {
        if fill.a > 0 {
            let mut fp = Paint::default();
            fp.set_color(Color::from_rgba8(fill.r, fill.g, fill.b, fill.a));
            fp.anti_alias = true;
            pm.fill_path(&path, &fp, FillRule::Winding, Transform::identity(), None);
        }
        if border_w > 0.0 && border.a > 0 {
            let mut sp = Paint::default();
            sp.set_color(Color::from_rgba8(border.r, border.g, border.b, border.a));
            sp.anti_alias = true;
            let st = Stroke {
                width: border_w,
                ..Default::default()
            };
            pm.stroke_path(&path, &sp, &st, Transform::identity(), None);
        }
    }
}

/// Tactile machined keycap / elevated surface with a razor-thin top specular highlight edge.
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_machined_box(
    pm: &mut Pixmap,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    r: f32,
    fill: ColorRgba,
    border: ColorRgba,
    border_w: f32,
    top_highlight: bool,
    s: f32,
) {
    draw_rounded_box(pm, x, y, w, h, r, fill, border, border_w);
    if top_highlight && w > 12.0 * s {
        let inset = (r * 0.85).max(3.0 * s);
        fill_rect(
            pm,
            x + inset,
            y + 1.0 * s,
            (w - inset * 2.0).max(2.0),
            1.0 * s,
            ColorRgba::new(0xFF, 0xFF, 0xFF, 18),
        );
    }
}

/// Industrial instrument section header: `01 // SECTION TITLE ───────────────`
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_section_header(
    pm: &mut Pixmap,
    x: f32,
    y: f32,
    rule_end_x: f32,
    index_tag: &str,
    title: &str,
    accent: ColorRgba,
    s: f32,
) {
    let idx_px = 9.4 * s;
    let title_px = 9.8 * s;
    draw_text_styled(
        pm,
        index_tag,
        x * s,
        y * s,
        idx_px,
        accent,
        TextAlign::Left,
        FontFace::Mono,
        0.3 * s,
    );
    let idx_w = measure_text_styled(index_tag, idx_px, FontFace::Mono, 0.3 * s) / s;
    let sep_x = x + idx_w + 5.0;
    draw_text_styled(
        pm,
        "//",
        sep_x * s,
        y * s,
        idx_px,
        ColorRgba::rgb(0x45, 0x4A, 0x54),
        TextAlign::Left,
        FontFace::Mono,
        0.1 * s,
    );
    let title_x = sep_x + 15.0;
    draw_text_styled(
        pm,
        title,
        title_x * s,
        y * s,
        title_px,
        ColorRgba::rgb(0x9A, 0x9F, 0xA9),
        TextAlign::Left,
        FontFace::UiBold,
        0.75 * s,
    );
    let title_w = measure_text_styled(title, title_px, FontFace::UiBold, 0.75 * s) / s;
    let rule_x = title_x + title_w + 10.0;
    if rule_end_x > rule_x + 12.0 {
        fill_rect(
            pm,
            rule_x * s,
            (y - 0.5) * s,
            (rule_end_x - rule_x) * s,
            1.0 * s,
            ColorRgba::rgb(0x22, 0x25, 0x2C),
        );
    }
}

/// Renders the precision calibration viewport backdrop: engineered dot-grid,
/// subtle center crosshair, corner viewfinder brackets, and atmospheric theme aura.
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_viewport_backdrop(
    pm: &mut Pixmap,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    cx: f32,
    cy: f32,
    light: bool,
    accent: ColorRgba,
    s: f32,
) {
    let bg = if light {
        ColorRgba::rgb(0xEA, 0xEC, 0xF0)
    } else {
        ColorRgba::rgb(0x0B, 0x0C, 0x0F)
    };
    fill_rect(pm, x * s, y * s, w * s, h * s, bg);

    // 1. Subtle atmospheric radial aura centered behind the wheel (no cheap neon smear!)
    let aura_r = (w.min(h) * 0.52).max(120.0) * s;
    let aura_alpha = if light { 16 } else { 22 };
    if let Some(shader) = RadialGradient::new(
        Point::from_xy(cx * s, cy * s),
        Point::from_xy(cx * s, cy * s),
        aura_r,
        vec![
            GradientStop::new(
                0.0,
                Color::from_rgba8(accent.r, accent.g, accent.b, aura_alpha),
            ),
            GradientStop::new(
                0.55,
                Color::from_rgba8(accent.r, accent.g, accent.b, aura_alpha / 3),
            ),
            GradientStop::new(1.0, Color::from_rgba8(accent.r, accent.g, accent.b, 0)),
        ],
        SpreadMode::Pad,
        Transform::identity(),
    ) && let Some(rect) = Rect::from_xywh(x * s, y * s, w * s, h * s)
    {
        let mut p = Paint {
            shader,
            anti_alias: false,
            ..Default::default()
        };
        p.anti_alias = true;
        pm.fill_rect(rect, &p, Transform::identity(), None);
    }

    // 2. Crisp calibration dot-matrix (22px logical pitch)
    let pitch = 22.0;
    let dot_col = if light {
        ColorRgba::new(0x18, 0x1E, 0x2A, 34)
    } else {
        ColorRgba::new(0xFF, 0xFF, 0xFF, 20)
    };
    let mut dot_paint = Paint::default();
    dot_paint.set_color(Color::from_rgba8(dot_col.r, dot_col.g, dot_col.b, dot_col.a));
    let dot_sz = (1.35 * s).max(1.0).round();

    let start_gx = x + ((cx - x) % pitch);
    let start_gy = y + ((cy - y) % pitch);
    let mut gy = start_gy;
    while gy < y + h - 4.0 {
        let mut gx = start_gx;
        while gx < x + w - 4.0 {
            if let Some(r) = Rect::from_xywh((gx * s).round(), (gy * s).round(), dot_sz, dot_sz) {
                pm.fill_rect(r, &dot_paint, Transform::identity(), None);
            }
            gx += pitch;
        }
        gy += pitch;
    }

    // 3. Subtle optical axis hairlines passing through the wheel origin
    let axis_col = if light {
        ColorRgba::new(0x18, 0x1E, 0x2A, 18)
    } else {
        ColorRgba::new(0xFF, 0xFF, 0xFF, 11)
    };
    fill_rect(pm, (x + 14.0) * s, cy * s, (w - 28.0) * s, 1.0 * s, axis_col);
    fill_rect(pm, cx * s, (y + 14.0) * s, 1.0 * s, (h - 28.0) * s, axis_col);

    // 4. Precision corner viewfinder brackets (`┌ ┐ └ ┘`)
    let br_col = if light {
        ColorRgba::new(0x28, 0x30, 0x40, 88)
    } else {
        ColorRgba::new(0x88, 0x90, 0x9E, 72)
    };
    let arm = 10.0;
    let m = 10.0;
    let t = 1.2;
    let x0 = x + m;
    let y0 = y + m;
    let x1 = x + w - m;
    let y1 = y + h - m;
    // Top-left
    fill_rect(pm, x0 * s, y0 * s, arm * s, t * s, br_col);
    fill_rect(pm, x0 * s, y0 * s, t * s, arm * s, br_col);
    // Top-right
    fill_rect(pm, (x1 - arm) * s, y0 * s, arm * s, t * s, br_col);
    fill_rect(pm, (x1 - t) * s, y0 * s, t * s, arm * s, br_col);
    // Bottom-left
    fill_rect(pm, x0 * s, (y1 - t) * s, arm * s, t * s, br_col);
    fill_rect(pm, x0 * s, (y1 - arm) * s, t * s, arm * s, br_col);
    // Bottom-right
    fill_rect(pm, (x1 - arm) * s, (y1 - t) * s, arm * s, t * s, br_col);
    fill_rect(pm, (x1 - t) * s, (y1 - arm) * s, t * s, arm * s, br_col);
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_tag_pill(
    pm: &mut Pixmap,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    bg: ColorRgba,
    text: &str,
    fg: ColorRgba,
    s: f32,
) {
    draw_rounded_box(pm, x, y, w, h, 3.5 * s, bg, ColorRgba::new(0, 0, 0, 0), 0.0);
    draw_text_styled(
        pm,
        text,
        x + w * 0.5,
        y + h * 0.5,
        8.6 * s,
        fg,
        TextAlign::Center,
        FontFace::Mono,
        0.28 * s,
    );
}

pub(crate) fn draw_dot(pm: &mut Pixmap, cx: f32, cy: f32, r: f32, col: ColorRgba) {
    let mut pb = PathBuilder::new();
    pb.push_circle(cx, cy, r);
    if let Some(p) = pb.finish() {
        let mut paint = Paint::default();
        paint.set_color(Color::from_rgba8(col.r, col.g, col.b, col.a));
        paint.anti_alias = true;
        pm.fill_path(&p, &paint, FillRule::Winding, Transform::identity(), None);
    }
}

pub(crate) fn fill_rect(pm: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, col: ColorRgba) {
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    if let Some(r) = Rect::from_xywh(x.round(), y.round(), w.round().max(1.0), h.round().max(1.0)) {
        let mut p = Paint::default();
        p.set_color(Color::from_rgba8(col.r, col.g, col.b, col.a));
        pm.fill_rect(r, &p, Transform::identity(), None);
    }
}

#[inline(always)]
fn div255(x: u32) -> u32 {
    let t = x + 128;
    (t + (t >> 8)) >> 8
}

/// Ultra-fast row-by-row `memcpy` copy of an opaque rectangular region from `src` into `dst`.
/// Eliminates per-pixel alpha blending when restoring static viewport backgrounds at 60 FPS!
#[allow(clippy::too_many_arguments)]
pub(crate) fn copy_opaque_subrect(
    dst: &mut Pixmap,
    src: &Pixmap,
    src_x: i32,
    src_y: i32,
    dst_x: i32,
    dst_y: i32,
    w: i32,
    h: i32,
) {
    let dw = dst.width() as i32;
    let dh = dst.height() as i32;
    let sw = src.width() as i32;
    let sh = src.height() as i32;

    let mut x0 = 0;
    let mut y0 = 0;
    let mut cw = w;
    let mut ch = h;

    if src_x < 0 {
        x0 = x0.max(-src_x);
    }
    if dst_x < 0 {
        x0 = x0.max(-dst_x);
    }
    if src_y < 0 {
        y0 = y0.max(-src_y);
    }
    if dst_y < 0 {
        y0 = y0.max(-dst_y);
    }
    cw = cw.min(sw - src_x).min(dw - dst_x) - x0;
    ch = ch.min(sh - src_y).min(dh - dst_y) - y0;
    if cw <= 0 || ch <= 0 {
        return;
    }

    let row_bytes = (cw as usize) * 4;
    let src_stride = (sw as usize) * 4;
    let dst_stride = (dw as usize) * 4;
    let src_data = src.data();
    let dst_data = dst.data_mut();

    for row in 0..ch {
        let sy = (src_y + y0 + row) as usize;
        let dy = (dst_y + y0 + row) as usize;
        let sx = (src_x + x0) as usize * 4;
        let dx = (dst_x + x0) as usize * 4;
        let s_off = sy * src_stride + sx;
        let d_off = dy * dst_stride + dx;
        dst_data[d_off..d_off + row_bytes].copy_from_slice(&src_data[s_off..s_off + row_bytes]);
    }
}

pub(crate) fn blit_pixmap_over(dst: &mut Pixmap, src: &Pixmap, ox: i32, oy: i32) {
    let dw = dst.width() as i32;
    let dh = dst.height() as i32;
    let sw = src.width() as i32;
    let sh = src.height() as i32;

    let sy0 = (-oy).max(0).min(sh);
    let sy1 = (dh - oy).max(0).min(sh);
    let sx0 = (-ox).max(0).min(sw);
    let sx1 = (dw - ox).max(0).min(sw);
    if sy0 >= sy1 || sx0 >= sx1 {
        return;
    }

    let src_data = src.data();
    let dst_data = dst.data_mut();
    let sw_u = sw as usize;
    let dw_u = dw as usize;

    for sy in sy0..sy1 {
        let dy_row = (oy + sy) as usize * dw_u;
        let sy_row = sy as usize * sw_u;
        for sx in sx0..sx1 {
            let si = (sy_row + sx as usize) * 4;
            let sa = src_data[si + 3] as u32;
            if sa == 0 {
                continue;
            }
            let di = (dy_row + (ox + sx) as usize) * 4;
            if sa == 255 {
                dst_data[di..di + 4].copy_from_slice(&src_data[si..si + 4]);
            } else {
                let inv = 255 - sa;
                dst_data[di] = (src_data[si] as u32 + div255(dst_data[di] as u32 * inv)).min(255) as u8;
                dst_data[di + 1] =
                    (src_data[si + 1] as u32 + div255(dst_data[di + 1] as u32 * inv)).min(255) as u8;
                dst_data[di + 2] =
                    (src_data[si + 2] as u32 + div255(dst_data[di + 2] as u32 * inv)).min(255) as u8;
                dst_data[di + 3] = (sa + div255(dst_data[di + 3] as u32 * inv)).min(255) as u8;
            }
        }
    }
}
