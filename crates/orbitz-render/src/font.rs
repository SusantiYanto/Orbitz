use orbitz_core::ColorRgba;
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Mutex, OnceLock};
use tiny_skia::{LineCap, LineJoin, Paint, PathBuilder, Pixmap, Stroke, Transform};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TextAlign {
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FontFace {
    /// Clean modern geometric/humanist bold sans (static crafted TTF — never thin variable fonts!)
    Display,
    /// Calm readable semibold UI sans for controls and titles
    UiBold,
    /// Clean regular sans for quiet secondary descriptions
    UiRegular,
    /// Technical monospace bold for shortcuts, degrees, and telemetry badges
    Mono,
    /// Dynamic bold-italic for Solar-Ink (Persona 5 / ZZZ aesthetic)
    KineticItalic,
}

static FONT_DISPLAY: OnceLock<Option<fontdue::Font>> = OnceLock::new();
static FONT_UI_BOLD: OnceLock<Option<fontdue::Font>> = OnceLock::new();
static FONT_UI_REGULAR: OnceLock<Option<fontdue::Font>> = OnceLock::new();
static FONT_MONO: OnceLock<Option<fontdue::Font>> = OnceLock::new();
static FONT_KINETIC: OnceLock<Option<fontdue::Font>> = OnceLock::new();
static GLYPH_CACHE: OnceLock<Mutex<HashMap<GlyphKey, CachedGlyph>>> = OnceLock::new();

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct GlyphKey {
    face: FontFace,
    ch: char,
    px_x4: u16,
}

struct CachedGlyph {
    metrics: fontdue::Metrics,
    bitmap: Vec<u8>,
}

/// Exact sRGB gamma-compensated coverage curve (exponent ~0.78) for crisp DirectWrite-like
/// font stems on both dark and light surfaces without mushy thin gray edges.
static GAMMA_LUT: OnceLock<[u8; 256]> = OnceLock::new();

fn coverage_lut() -> &'static [u8; 256] {
    GAMMA_LUT.get_or_init(|| {
        let mut lut = [0u8; 256];
        for (i, slot) in lut.iter_mut().enumerate() {
            let n = i as f32 / 255.0;
            // Subtle stem contrast curve: keeps antialiasing silky while eliminating fuzzy thin gray stems.
            let boosted = n.powf(0.76);
            *slot = (boosted * 255.0).round().clamp(0.0, 255.0) as u8;
        }
        lut
    })
}

fn load_first_font(candidates: &[&str]) -> Option<fontdue::Font> {
    let settings = fontdue::FontSettings {
        scale: 64.0,
        ..Default::default()
    };
    for path_str in candidates {
        let p = Path::new(path_str);
        if p.exists()
            && let Ok(bytes) = std::fs::read(p)
            && let Ok(font) = fontdue::Font::from_bytes(bytes, settings)
        {
            return Some(font);
        }
    }
    None
}

#[cfg(target_os = "linux")]
fn load_fontconfig_match(pattern: &str) -> Option<fontdue::Font> {
    let out = std::process::Command::new("fc-match")
        .args(["-f", "%{file}", pattern])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let path_str = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if path_str.is_empty() {
        return None;
    }
    load_first_font(&[path_str.as_str()])
}

fn load_display_font() -> &'static Option<fontdue::Font> {
    FONT_DISPLAY.get_or_init(|| {
        #[cfg(target_os = "windows")]
        let candidates = &[
            r"C:\Windows\Fonts\segoeuib.ttf",
            r"C:\Windows\Fonts\segoeuisb.ttf",
            r"C:\Windows\Fonts\arialbd.ttf",
        ][..];
        #[cfg(target_os = "macos")]
        let candidates = &[
            "/System/Library/Fonts/Supplemental/DIN Alternate Bold.ttf",
            "/System/Library/Fonts/Supplemental/Arial Bold.ttf",
            "/System/Library/Fonts/SFNS.ttf",
        ][..];
        #[cfg(target_os = "linux")]
        let candidates = &[
            "/usr/share/fonts/truetype/noto/NotoSans-Bold.ttf",
            "/usr/share/fonts/noto/NotoSans-Bold.ttf",
            "/usr/share/fonts/google-noto/NotoSans-Bold.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
            "/usr/share/fonts/TTF/DejaVuSans-Bold.ttf",
            "/usr/share/fonts/dejavu-sans-fonts/DejaVuSans-Bold.ttf",
            "/usr/share/fonts/liberation/LiberationSans-Bold.ttf",
            "/usr/share/fonts/liberation-sans/LiberationSans-Bold.ttf",
            "/usr/share/fonts/truetype/liberation/LiberationSans-Bold.ttf",
        ][..];
        #[cfg(target_os = "linux")]
        {
            load_first_font(candidates).or_else(|| load_fontconfig_match("sans-serif:bold"))
        }
        #[cfg(not(target_os = "linux"))]
        {
            load_first_font(candidates)
        }
    })
}

fn load_ui_bold_font() -> &'static Option<fontdue::Font> {
    FONT_UI_BOLD.get_or_init(|| {
        #[cfg(target_os = "windows")]
        let candidates = &[
            r"C:\Windows\Fonts\segoeuisb.ttf",
            r"C:\Windows\Fonts\segoeuib.ttf",
            r"C:\Windows\Fonts\segoeui.ttf",
        ][..];
        #[cfg(target_os = "macos")]
        let candidates = &[
            "/System/Library/Fonts/Supplemental/Arial Bold.ttf",
            "/System/Library/Fonts/SFNS.ttf",
        ][..];
        #[cfg(target_os = "linux")]
        let candidates = &[
            "/usr/share/fonts/truetype/noto/NotoSans-SemiBold.ttf",
            "/usr/share/fonts/noto/NotoSans-SemiBold.ttf",
            "/usr/share/fonts/google-noto/NotoSans-SemiBold.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
            "/usr/share/fonts/TTF/DejaVuSans-Bold.ttf",
            "/usr/share/fonts/dejavu-sans-fonts/DejaVuSans-Bold.ttf",
            "/usr/share/fonts/liberation/LiberationSans-Bold.ttf",
            "/usr/share/fonts/liberation-sans/LiberationSans-Bold.ttf",
        ][..];
        #[cfg(target_os = "linux")]
        {
            load_first_font(candidates).or_else(|| load_fontconfig_match("sans-serif:weight=semibold"))
        }
        #[cfg(not(target_os = "linux"))]
        {
            load_first_font(candidates)
        }
    })
}

fn load_ui_regular_font() -> &'static Option<fontdue::Font> {
    FONT_UI_REGULAR.get_or_init(|| {
        #[cfg(target_os = "windows")]
        let candidates = &[r"C:\Windows\Fonts\segoeui.ttf", r"C:\Windows\Fonts\arial.ttf"][..];
        #[cfg(target_os = "macos")]
        let candidates = &[
            "/System/Library/Fonts/Supplemental/Arial.ttf",
            "/System/Library/Fonts/SFNS.ttf",
        ][..];
        #[cfg(target_os = "linux")]
        let candidates = &[
            "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
            "/usr/share/fonts/noto/NotoSans-Regular.ttf",
            "/usr/share/fonts/google-noto/NotoSans-Regular.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
            "/usr/share/fonts/TTF/DejaVuSans.ttf",
            "/usr/share/fonts/dejavu-sans-fonts/DejaVuSans.ttf",
            "/usr/share/fonts/liberation/LiberationSans-Regular.ttf",
            "/usr/share/fonts/liberation-sans/LiberationSans-Regular.ttf",
            "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
        ][..];
        #[cfg(target_os = "linux")]
        {
            load_first_font(candidates).or_else(|| load_fontconfig_match("sans-serif"))
        }
        #[cfg(not(target_os = "linux"))]
        {
            load_first_font(candidates)
        }
    })
}

fn load_mono_font() -> &'static Option<fontdue::Font> {
    FONT_MONO.get_or_init(|| {
        #[cfg(target_os = "windows")]
        let candidates = &[
            r"C:\Windows\Fonts\consolab.ttf",
            r"C:\Windows\Fonts\consola.ttf",
            r"C:\Windows\Fonts\courbd.ttf",
        ][..];
        #[cfg(target_os = "macos")]
        let candidates = &[
            "/System/Library/Fonts/Supplemental/Courier New Bold.ttf",
            "/System/Library/Fonts/Supplemental/Andale Mono.ttf",
        ][..];
        #[cfg(target_os = "linux")]
        let candidates = &[
            "/usr/share/fonts/truetype/dejavu/DejaVuSansMono-Bold.ttf",
            "/usr/share/fonts/TTF/DejaVuSansMono-Bold.ttf",
            "/usr/share/fonts/dejavu-sans-mono-fonts/DejaVuSansMono-Bold.ttf",
            "/usr/share/fonts/liberation/LiberationMono-Bold.ttf",
            "/usr/share/fonts/liberation-mono/LiberationMono-Bold.ttf",
            "/usr/share/fonts/truetype/liberation/LiberationMono-Bold.ttf",
            "/usr/share/fonts/noto/NotoSansMono-Bold.ttf",
        ][..];
        #[cfg(target_os = "linux")]
        {
            load_first_font(candidates).or_else(|| load_fontconfig_match("monospace:bold"))
        }
        #[cfg(not(target_os = "linux"))]
        {
            load_first_font(candidates)
        }
    })
}

fn load_kinetic_font() -> &'static Option<fontdue::Font> {
    FONT_KINETIC.get_or_init(|| {
        #[cfg(target_os = "windows")]
        let candidates = &[
            r"C:\Windows\Fonts\segoeuiz.ttf",
            r"C:\Windows\Fonts\arialbi.ttf",
            r"C:\Windows\Fonts\segoeuib.ttf",
        ][..];
        #[cfg(target_os = "macos")]
        let candidates = &[
            "/System/Library/Fonts/Supplemental/Arial Bold Italic.ttf",
            "/System/Library/Fonts/Supplemental/DIN Alternate Bold.ttf",
        ][..];
        #[cfg(target_os = "linux")]
        let candidates = &[
            "/usr/share/fonts/truetype/dejavu/DejaVuSans-BoldOblique.ttf",
            "/usr/share/fonts/TTF/DejaVuSans-BoldOblique.ttf",
            "/usr/share/fonts/dejavu-sans-fonts/DejaVuSans-BoldOblique.ttf",
            "/usr/share/fonts/noto/NotoSans-BoldItalic.ttf",
            "/usr/share/fonts/truetype/noto/NotoSans-BoldItalic.ttf",
            "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
        ][..];
        #[cfg(target_os = "linux")]
        {
            load_first_font(candidates).or_else(|| load_fontconfig_match("sans-serif:bold:italic"))
        }
        #[cfg(not(target_os = "linux"))]
        {
            load_first_font(candidates)
        }
    })
}

/// Lazily loads ONLY the exact requested TTF face so idle/daemon RAM never pays for unused fonts!
fn select_font(face: FontFace) -> Option<&'static fontdue::Font> {
    match face {
        FontFace::Display => load_display_font().as_ref().or_else(|| load_ui_bold_font().as_ref()),
        FontFace::UiBold => load_ui_bold_font().as_ref().or_else(|| load_display_font().as_ref()),
        FontFace::UiRegular => load_ui_regular_font().as_ref().or_else(|| load_ui_bold_font().as_ref()),
        FontFace::Mono => load_mono_font().as_ref().or_else(|| load_ui_bold_font().as_ref()),
        FontFace::KineticItalic => load_kinetic_font().as_ref().or_else(|| load_display_font().as_ref()),
    }
}

fn cache() -> &'static Mutex<HashMap<GlyphKey, CachedGlyph>> {
    GLYPH_CACHE.get_or_init(|| Mutex::new(HashMap::with_capacity(128)))
}

/// Measures text width using the real filled font (with optional extra letter tracking).
pub fn measure_text_styled(text: &str, px: f32, face: FontFace, tracking: f32) -> f32 {
    if text.is_empty() || px <= 0.5 {
        return 0.0;
    }
    let Some(font) = select_font(face) else {
        return measure_fallback(text, px * 0.72);
    };
    let quant_px = (px * 4.0).round().clamp(4.0, 2000.0) * 0.25;
    let mut w = 0.0_f32;
    let mut count = 0usize;
    for ch in text.chars() {
        let m = font.metrics(ch, quant_px);
        w += m.advance_width;
        count += 1;
    }
    if count > 1 {
        w += (count - 1) as f32 * tracking;
    }
    w
}

/// Draws crisp anti-aliased **filled** typography using `fontdue` + pre-cached glyph alpha masks
/// with gamma-compensated stem contrast and integer physical-pixel snapping.
#[allow(clippy::too_many_arguments)]
pub fn draw_text_styled(
    pixmap: &mut Pixmap,
    text: &str,
    x: f32,
    y_center: f32,
    px: f32,
    color: ColorRgba,
    align: TextAlign,
    face: FontFace,
    tracking: f32,
) {
    if text.is_empty() || px <= 0.5 || color.a == 0 {
        return;
    }
    let Some(font) = select_font(face) else {
        draw_fallback_vector(
            pixmap,
            text,
            x,
            y_center,
            px * 0.70,
            (px * 0.11).max(1.1),
            color,
            align,
        );
        return;
    };

    let total_w = measure_text_styled(text, px, face, tracking);
    let mut pen_x = match align {
        TextAlign::Left => x.round(),
        TextAlign::Center => (x - total_w * 0.5).round(),
        TextAlign::Right => (x - total_w).round(),
    };

    // Vertical optical centering based on capital 'H' metric so labels sit dead-center inside pills & cards!
    let px_x4 = (px * 4.0).round().clamp(4.0, 2000.0) as u16;
    let quant_px = px_x4 as f32 * 0.25;
    let cap_h = font.metrics('H', quant_px).height as f32;
    let baseline_y = (y_center + cap_h * 0.48).round();

    let pw = pixmap.width() as i32;
    let ph = pixmap.height() as i32;
    let dst = pixmap.data_mut();
    let color_a = color.a as u32;
    let lut = coverage_lut();

    let mut guard = cache().lock().unwrap_or_else(|e| e.into_inner());
    if guard.len() > 1024 {
        guard.clear();
    }

    for ch in text.chars() {
        let key = GlyphKey { face, ch, px_x4 };
        let entry = guard.entry(key).or_insert_with(|| {
            let (metrics, bitmap) = font.rasterize(ch, quant_px);
            CachedGlyph { metrics, bitmap }
        });

        let m = entry.metrics;
        if m.width > 0 && m.height > 0 {
            let gx0 = (pen_x + m.xmin as f32).round() as i32;
            let gy0 = (baseline_y - m.height as f32 - m.ymin as f32).round() as i32;
            let gw = m.width as i32;
            let gh = m.height as i32;

            for row in 0..gh {
                let dy = gy0 + row;
                if dy < 0 || dy >= ph {
                    continue;
                }
                let row_off = (row * gw) as usize;
                for col in 0..gw {
                    let dx = gx0 + col;
                    if dx < 0 || dx >= pw {
                        continue;
                    }
                    let raw_cov = entry.bitmap[row_off + col as usize];
                    if raw_cov == 0 {
                        continue;
                    }
                    let cov = lut[raw_cov as usize] as u32;
                    let sa = if color_a == 255 {
                        cov
                    } else {
                        (cov * color_a + 127) / 255
                    };
                    if sa == 0 {
                        continue;
                    }
                    let di = ((dy * pw + dx) * 4) as usize;
                    // Exact division-free premultiplied source-over blend (`div255(x) == (x + 1 + (x >> 8)) >> 8`)
                    let sr = div255(color.r as u32 * sa);
                    let sg = div255(color.g as u32 * sa);
                    let sb = div255(color.b as u32 * sa);
                    if sa == 255 {
                        dst[di] = sr as u8;
                        dst[di + 1] = sg as u8;
                        dst[di + 2] = sb as u8;
                        dst[di + 3] = 255;
                    } else {
                        let inv = 255 - sa;
                        dst[di] = (sr + div255(dst[di] as u32 * inv)).min(255) as u8;
                        dst[di + 1] = (sg + div255(dst[di + 1] as u32 * inv)).min(255) as u8;
                        dst[di + 2] = (sb + div255(dst[di + 2] as u32 * inv)).min(255) as u8;
                        dst[di + 3] = (sa + div255(dst[di + 3] as u32 * inv)).min(255) as u8;
                    }
                }
            }
        }
        pen_x += m.advance_width + tracking;
    }
}

#[inline(always)]
fn div255(x: u32) -> u32 {
    let t = x + 128;
    (t + (t >> 8)) >> 8
}

// --- Minimal fallback vector renderer (used only on headless OS containers without TTF fonts) ---

fn measure_fallback(text: &str, height: f32) -> f32 {
    let count = text.chars().count();
    if count == 0 {
        return 0.0;
    }
    count as f32 * (height * 0.62) + (count.saturating_sub(1) as f32) * (height * 0.18)
}

#[allow(clippy::too_many_arguments)]
fn draw_fallback_vector(
    pixmap: &mut Pixmap,
    text: &str,
    x: f32,
    y_center: f32,
    height: f32,
    weight: f32,
    color: ColorRgba,
    align: TextAlign,
) {
    let total_w = measure_fallback(text, height);
    let mut ox = match align {
        TextAlign::Left => x,
        TextAlign::Center => x - total_w * 0.5,
        TextAlign::Right => x - total_w,
    };
    let oy = y_center - height * 0.5;
    let gw = height * 0.62;
    let adv = gw + height * 0.18;
    let mut pb = PathBuilder::new();
    for ch in text.chars() {
        if !ch.is_whitespace() {
            pb.move_to(ox, oy);
            pb.line_to(ox + gw, oy);
            pb.line_to(ox + gw, oy + height);
            pb.line_to(ox, oy + height);
            pb.close();
        }
        ox += adv;
    }
    if let Some(path) = pb.finish() {
        let mut paint = Paint::default();
        paint.set_color(tiny_skia::Color::from_rgba8(color.r, color.g, color.b, color.a));
        paint.anti_alias = true;
        let stroke = Stroke {
            width: weight,
            line_cap: LineCap::Square,
            line_join: LineJoin::Bevel,
            ..Default::default()
        };
        pixmap.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
    }
}
