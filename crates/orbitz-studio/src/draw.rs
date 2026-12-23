use orbitz_core::ColorRgba;
use orbitz_render::{FontFace, Pixmap, TextAlign, draw_text_styled};
use tiny_skia::{Color, FillRule, Paint, Path, PathBuilder, Rect, Stroke, Transform};

/// Builds a crisp cubic-bezier rounded rectangle path snapped cleanly to physical pixels.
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

/// Draws a clean, calm rounded container with crisp physical-pixel 1px border.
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

/// Quiet Linear-style section title (no neon stripes or noisy rules).
pub(crate) fn draw_section_label(pm: &mut Pixmap, x: f32, y: f32, title: &str, s: f32) {
    draw_text_styled(
        pm,
        title,
        x * s,
        y * s,
        10.5 * s,
        ColorRgba::rgb(0x88, 0x92, 0xA6),
        TextAlign::Left,
        FontFace::UiBold,
        0.7 * s,
    );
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
    draw_rounded_box(pm, x, y, w, h, 4.5 * s, bg, ColorRgba::new(0, 0, 0, 0), 0.0);
    draw_text_styled(
        pm,
        text,
        x + w * 0.5,
        y + h * 0.5,
        9.4 * s,
        fg,
        TextAlign::Center,
        FontFace::Mono,
        0.3 * s,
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

pub(crate) fn blit_pixmap_over(dst: &mut Pixmap, src: &Pixmap, ox: i32, oy: i32) {
    let dw = dst.width() as i32;
    let dh = dst.height() as i32;
    let sw = src.width() as i32;
    let sh = src.height() as i32;

    // Pre-clip source rectangle once so the inner pixel loop has ZERO bounds branches!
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
