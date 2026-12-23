pub mod font;
pub mod icons;
pub mod logo;
pub mod tray_popup;
pub mod wheel;
mod wheel_shapes;

pub use font::{FontFace, TextAlign, draw_text_styled, measure_text_styled};
pub use icons::{AVAILABLE_ICONS, draw_icon};
pub use logo::{export_logo_assets, render_app_logo_pixmap, render_app_logo_rgba};
pub use tiny_skia::Pixmap;
pub use tray_popup::{
    TRAY_POPUP_CARD_H, TRAY_POPUP_CARD_W, TRAY_POPUP_LOGICAL_H, TRAY_POPUP_LOGICAL_W,
    TRAY_POPUP_MARGIN, TrayPopupAction, TrayPopupState, hit_test_tray_popup, render_tray_popup,
    render_tray_popup_into, tray_popup_dimensions,
};
pub use wheel::{clear_wheel_cache, render_wheel, render_wheel_into, wheel_pixmap_dimensions};

use orbitz_core::ColorRgba;
use tiny_skia::{Color, Paint};

pub(crate) fn to_skia_color(c: ColorRgba) -> Color {
    Color::from_rgba8(c.r, c.g, c.b, c.a)
}

pub(crate) fn make_paint(c: ColorRgba) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color(to_skia_color(c));
    p.anti_alias = true;
    p
}

/// Converts a `tiny-skia` premultiplied RGBA pixmap into premultiplied BGRA bytes
/// (required by Windows `UpdateLayeredWindow` and Wayland/X11 `ARGB8888` little-endian).
pub fn rgba_premul_to_bgra(pixmap: &Pixmap) -> Vec<u8> {
    let src = pixmap.data();
    let mut out = vec![0u8; src.len()];
    let (dst_chunks, _) = out.as_chunks_mut::<4>();
    let (src_chunks, _) = src.as_chunks::<4>();
    for (dst, chunk) in dst_chunks.iter_mut().zip(src_chunks.iter()) {
        dst[0] = chunk[2]; // B
        dst[1] = chunk[1]; // G
        dst[2] = chunk[0]; // R
        dst[3] = chunk[3]; // A
    }
    out
}

/// Un-premultiplies a `tiny-skia` RGBA pixmap into straight RGBA bytes (for `tray-icon` or `winit` icons).
pub fn rgba_premul_to_straight(pixmap: &Pixmap) -> Vec<u8> {
    let src = pixmap.data();
    let mut out = vec![0u8; src.len()];
    let (dst_chunks, _) = out.as_chunks_mut::<4>();
    let (src_chunks, _) = src.as_chunks::<4>();
    for (dst, chunk) in dst_chunks.iter_mut().zip(src_chunks.iter()) {
        let a = chunk[3];
        if a == 0 {
            *dst = [0, 0, 0, 0];
        } else if a == 255 {
            *dst = *chunk;
        } else {
            let af = a as f32 / 255.0;
            dst[0] = ((chunk[0] as f32 / af).min(255.0)) as u8;
            dst[1] = ((chunk[1] as f32 / af).min(255.0)) as u8;
            dst[2] = ((chunk[2] as f32 / af).min(255.0)) as u8;
            dst[3] = a;
        }
    }
    out
}

/// Generates the signature Orbitz Aperture tray icon procedurally (straight RGBA).
pub fn render_tray_icon(size: u32) -> (Vec<u8>, u32, u32) {
    render_app_logo_rgba(size)
}
