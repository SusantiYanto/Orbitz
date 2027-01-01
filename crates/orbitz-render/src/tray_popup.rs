use crate::font::{FontFace, TextAlign, draw_text_styled, fit_text_to_width};
use crate::icons::draw_icon;
use crate::logo::render_app_logo_pixmap;
use crate::make_paint;
use orbitz_core::{ColorRgba, OrbitzConfig, ThemeId, ThemeSpec, TriggerMode};
use std::sync::{Mutex, OnceLock};
use tiny_skia::{Color, FillRule, Path, PathBuilder, Pixmap, Stroke, Transform};

static POPUP_LOGO_CACHE: OnceLock<Mutex<Option<(u32, Pixmap)>>> = OnceLock::new();

pub const TRAY_POPUP_MARGIN: f32 = 10.0;
pub const TRAY_POPUP_CARD_W: f32 = 264.0;
pub const TRAY_POPUP_CARD_H: f32 = 324.0;
pub const TRAY_POPUP_LOGICAL_W: f32 = TRAY_POPUP_CARD_W + TRAY_POPUP_MARGIN * 2.0;
pub const TRAY_POPUP_LOGICAL_H: f32 = TRAY_POPUP_CARD_H + TRAY_POPUP_MARGIN * 2.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayPopupAction {
    OpenStudio,
    TriggerWheel,
    ToggleMode,
    TogglePause,
    SelectTheme(ThemeId),
    Quit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayPopupHit {
    Action(TrayPopupAction),
    InsideCard,
    OutsideCard,
}

#[derive(Debug, Clone, Copy)]
pub struct TrayPopupState {
    pub paused: bool,
    pub hovered: Option<TrayPopupAction>,
}

pub fn tray_popup_dimensions(dpi_scale: f32) -> (u32, u32) {
    let s = dpi_scale.clamp(1.0, 3.0);
    (
        (TRAY_POPUP_LOGICAL_W * s).round() as u32,
        (TRAY_POPUP_LOGICAL_H * s).round() as u32,
    )
}

/// Detailed hit-test distinguishing clickable actions, neutral card area, and shadow margin outside the card.
pub fn hit_test_tray_popup_detailed(lx: f32, ly: f32) -> TrayPopupHit {
    let cx = lx - TRAY_POPUP_MARGIN;
    let cy = ly - TRAY_POPUP_MARGIN;
    if !(0.0..=TRAY_POPUP_CARD_W).contains(&cx) || !(0.0..=TRAY_POPUP_CARD_H).contains(&cy) {
        return TrayPopupHit::OutsideCard;
    }

    let rows = [
        (68.0_f32, 32.0_f32, TrayPopupAction::OpenStudio),
        (102.0, 32.0, TrayPopupAction::TriggerWheel),
        (136.0, 32.0, TrayPopupAction::ToggleMode),
        (170.0, 32.0, TrayPopupAction::TogglePause),
    ];
    for (ry, rh, act) in rows {
        if (8.0..=TRAY_POPUP_CARD_W - 8.0).contains(&cx) && (ry..=ry + rh).contains(&cy) {
            return TrayPopupHit::Action(act);
        }
    }

    if (234.0..=268.0).contains(&cy) {
        let start_x = 24.0;
        let step_x = (TRAY_POPUP_CARD_W - 48.0) / 6.0;
        for (i, &theme_id) in ThemeId::ALL.iter().enumerate() {
            let dx = cx - (start_x + i as f32 * step_x);
            let dy = cy - 251.0;
            if dx * dx + dy * dy <= 14.0 * 14.0 {
                return TrayPopupHit::Action(TrayPopupAction::SelectTheme(theme_id));
            }
        }
    }

    if (8.0..=TRAY_POPUP_CARD_W - 8.0).contains(&cx) && (282.0..=314.0).contains(&cy) {
        return TrayPopupHit::Action(TrayPopupAction::Quit);
    }

    TrayPopupHit::InsideCard
}

pub fn hit_test_tray_popup(lx: f32, ly: f32) -> Option<TrayPopupAction> {
    match hit_test_tray_popup_detailed(lx, ly) {
        TrayPopupHit::Action(a) => Some(a),
        _ => None,
    }
}

pub fn render_tray_popup(cfg: &OrbitzConfig, state: TrayPopupState, dpi_scale: f32) -> Pixmap {
    let (pw, ph) = tray_popup_dimensions(dpi_scale);
    let mut pm = Pixmap::new(pw, ph).expect("valid tray popup pixmap size");
    render_tray_popup_into(&mut pm, cfg, state, dpi_scale);
    pm
}

pub fn render_tray_popup_into(
    pm: &mut Pixmap,
    cfg: &OrbitzConfig,
    state: TrayPopupState,
    dpi_scale: f32,
) {
    pm.fill(Color::TRANSPARENT);
    let s = dpi_scale.clamp(1.0, 3.0);
    let theme = ThemeSpec::from_id(cfg.general.theme);
    let accent = theme.accent_primary;

    let bg_card = ColorRgba::rgb(0x10, 0x13, 0x1A);
    let bg_hover = ColorRgba::rgb(0x1A, 0x20, 0x2D);
    let border_col = ColorRgba::rgb(0x28, 0x30, 0x42);
    let divider_col = ColorRgba::rgb(0x1D, 0x23, 0x30);
    let text_pri = ColorRgba::rgb(0xF3, 0xF5, 0xF9);
    let text_sec = ColorRgba::rgb(0x94, 0x9E, 0xB0);
    let text_muted = ColorRgba::rgb(0x63, 0x6D, 0x80);

    let ox = TRAY_POPUP_MARGIN;
    let oy = TRAY_POPUP_MARGIN;
    let cw = TRAY_POPUP_CARD_W;
    let ch = TRAY_POPUP_CARD_H;

    // 1. Clean subtle floating shadow
    for &(expand, dy, alpha) in &[(5.0_f32, 3.0_f32, 20u8), (2.5, 1.5, 40u8), (1.0, 1.0, 65u8)] {
        if let Some(p) = build_rounded_rect(
            (ox - expand) * s,
            (oy - expand + dy) * s,
            (cw + expand * 2.0) * s,
            (ch + expand * 2.0) * s,
            (11.0 + expand * 0.5) * s,
        ) {
            pm.fill_path(
                &p,
                &make_paint(ColorRgba::new(0x04, 0x06, 0x0A, alpha)),
                FillRule::Winding,
                Transform::identity(),
                None,
            );
        }
    }

    // 2. Main card + crisp border
    if let Some(card) = build_rounded_rect(ox * s, oy * s, cw * s, ch * s, 11.0 * s) {
        pm.fill_path(
            &card,
            &make_paint(bg_card),
            FillRule::Winding,
            Transform::identity(),
            None,
        );
        let st = Stroke {
            width: 1.1 * s,
            ..Default::default()
        };
        pm.stroke_path(
            &card,
            &make_paint(border_col),
            &st,
            Transform::identity(),
            None,
        );
    }

    // 3. Header: Logo + Brand + Pixel-fitted Trigger summary (NEVER collides with status pill!)
    let logo_px = (28.0 * s).round().max(16.0) as u32;
    let logo_lock = POPUP_LOGO_CACHE.get_or_init(|| Mutex::new(None));
    if let Ok(mut guard) = logo_lock.lock() {
        let needs_new = guard.as_ref().map(|(sz, _)| *sz != logo_px).unwrap_or(true);
        if needs_new {
            *guard = Some((logo_px, render_app_logo_pixmap(logo_px)));
        }
        if let Some((_, logo)) = guard.as_ref() {
            blit_over(
                pm,
                logo,
                ((ox + 14.0) * s).round() as i32,
                ((oy + 15.0) * s).round() as i32,
            );
        }
    }

    draw_text_styled(
        pm,
        "Orbitz",
        (ox + 50.0) * s,
        (oy + 22.0) * s,
        13.6 * s,
        text_pri,
        TextAlign::Left,
        FontFace::Display,
        0.15 * s,
    );

    let trig_a = cfg.general.trigger.trim();
    let trig_b = cfg.general.fallback_trigger.trim();
    let raw_trigger_line = match (trig_a.is_empty(), trig_b.is_empty() || trig_b.eq_ignore_ascii_case(trig_a)) {
        (true, true) => "NO TRIGGER".to_string(),
        (false, true) => trig_a.to_uppercase(),
        (true, false) => trig_b.to_uppercase(),
        (false, false) => format!("{} / {}", trig_a.to_uppercase(), trig_b.to_uppercase()),
    };
    let fitted_trigger = fit_text_to_width(
        &raw_trigger_line,
        122.0 * s,
        9.2 * s,
        FontFace::Mono,
        0.1 * s,
    );
    draw_text_styled(
        pm,
        &fitted_trigger,
        (ox + 50.0) * s,
        (oy + 39.0) * s,
        9.2 * s,
        text_muted,
        TextAlign::Left,
        FontFace::Mono,
        0.1 * s,
    );

    // Live status pill (top right)
    let (status_txt, status_col) = if state.paused {
        ("Paused", ColorRgba::rgb(0xFF, 0xB8, 0x2E))
    } else {
        ("Active", ColorRgba::rgb(0x2E, 0xCC, 0x8F))
    };
    let pill_w = 64.0;
    let pill_h = 20.0;
    let px = ox + cw - pill_w - 14.0;
    let py = oy + 18.0;
    if let Some(p) = build_rounded_rect(px * s, py * s, pill_w * s, pill_h * s, 10.0 * s) {
        pm.fill_path(
            &p,
            &make_paint(status_col.with_alpha(0.14)),
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    }
    draw_dot(pm, (px + 10.0) * s, (py + pill_h * 0.5) * s, 2.8 * s, status_col);
    draw_text_styled(
        pm,
        status_txt,
        (px + 18.0) * s,
        (py + pill_h * 0.5) * s,
        9.4 * s,
        status_col,
        TextAlign::Left,
        FontFace::UiBold,
        0.1 * s,
    );

    draw_divider(pm, ox + 12.0, oy + 59.0, cw - 24.0, divider_col, s);

    // 4. Primary Action Rows (meaningful, high-frequency controls!)
    let mode_hint = match cfg.general.mode {
        TriggerMode::Hold => "Hold",
        TriggerMode::Toggle => "Toggle",
    };
    let hooks_icon = if state.paused { "play" } else { "pause" };
    let rows = [
        (68.0_f32, "sliders", "Open Orbitz Studio", Some("Studio"), TrayPopupAction::OpenStudio),
        (102.0, "wheel", "Trigger Wheel", Some("Open"), TrayPopupAction::TriggerWheel),
        (136.0, "bolt", "Trigger Mode", Some(mode_hint), TrayPopupAction::ToggleMode),
        (170.0, hooks_icon, "Global Hooks", None, TrayPopupAction::TogglePause),
    ];

    for (ry, icon_name, label, right_hint, action) in rows {
        let hovered = state.hovered == Some(action);
        if hovered
            && let Some(p) = build_rounded_rect(
                (ox + 8.0) * s,
                (oy + ry) * s,
                (cw - 16.0) * s,
                32.0 * s,
                7.0 * s,
            )
        {
            pm.fill_path(
                &p,
                &make_paint(bg_hover),
                FillRule::Winding,
                Transform::identity(),
                None,
            );
        }

        draw_icon(
            pm,
            icon_name,
            (ox + 26.0) * s,
            (oy + ry + 16.0) * s,
            14.5 * s,
            if hovered { accent } else { text_sec },
        );
        draw_text_styled(
            pm,
            label,
            (ox + 44.0) * s,
            (oy + ry + 16.0) * s,
            11.5 * s,
            if hovered {
                text_pri
            } else {
                ColorRgba::rgb(0xE2, 0xE6, 0xEF)
            },
            TextAlign::Left,
            FontFace::UiRegular,
            0.05 * s,
        );

        if action == TrayPopupAction::TogglePause {
            let sw_x = ox + cw - 44.0;
            let sw_y = oy + ry + 8.0;
            let active_hooks = !state.paused;
            if let Some(p) = build_rounded_rect(sw_x * s, sw_y * s, 28.0 * s, 16.0 * s, 8.0 * s) {
                pm.fill_path(
                    &p,
                    &make_paint(if active_hooks {
                        accent
                    } else {
                        ColorRgba::rgb(0x26, 0x2D, 0x3C)
                    }),
                    FillRule::Winding,
                    Transform::identity(),
                    None,
                );
            }
            let kx = if active_hooks { sw_x + 20.0 } else { sw_x + 8.0 };
            draw_dot(
                pm,
                kx * s,
                (sw_y + 8.0) * s,
                5.4 * s,
                if active_hooks {
                    ColorRgba::rgb(0x0B, 0x0D, 0x11)
                } else {
                    text_sec
                },
            );
        } else if let Some(hint) = right_hint {
            draw_text_styled(
                pm,
                hint,
                (ox + cw - 16.0) * s,
                (oy + ry + 16.0) * s,
                9.5 * s,
                if hovered { accent } else { text_muted },
                TextAlign::Right,
                FontFace::Mono,
                0.1 * s,
            );
        }
    }

    draw_divider(pm, ox + 12.0, oy + 212.0, cw - 24.0, divider_col, s);

    // 5. Instant 7-Theme Swatch Strip (shows hovered theme name live!)
    let previewed_theme = match state.hovered {
        Some(TrayPopupAction::SelectTheme(tid)) => tid,
        _ => cfg.general.theme,
    };
    let preview_accent = ThemeSpec::from_id(previewed_theme).accent_primary;
    draw_text_styled(
        pm,
        "THEME",
        (ox + 16.0) * s,
        (oy + 228.0) * s,
        9.0 * s,
        text_muted,
        TextAlign::Left,
        FontFace::UiBold,
        0.5 * s,
    );
    draw_text_styled(
        pm,
        previewed_theme.short_name(),
        (ox + cw - 16.0) * s,
        (oy + 228.0) * s,
        9.4 * s,
        preview_accent,
        TextAlign::Right,
        FontFace::Mono,
        0.2 * s,
    );

    let start_x = ox + 24.0;
    let step_x = (cw - 48.0) / 6.0;
    for (i, &theme_id) in ThemeId::ALL.iter().enumerate() {
        let dcx = (start_x + i as f32 * step_x) * s;
        let dcy = (oy + 251.0) * s;
        let is_active = cfg.general.theme == theme_id;
        let is_hovered = state.hovered == Some(TrayPopupAction::SelectTheme(theme_id));
        let sw = theme_id.preview_swatches();

        if is_active || is_hovered {
            let mut ring = PathBuilder::new();
            ring.push_circle(dcx, dcy, 10.5 * s);
            if let Some(p) = ring.finish() {
                let st = Stroke {
                    width: (if is_active { 1.7 } else { 1.1 }) * s,
                    ..Default::default()
                };
                pm.stroke_path(
                    &p,
                    &make_paint(if is_active { sw[2] } else { text_sec }),
                    &st,
                    Transform::identity(),
                    None,
                );
            }
        }

        draw_dot(pm, dcx, dcy, 8.0 * s, ColorRgba::rgb(0x2A, 0x32, 0x42));
        draw_dot(pm, dcx, dcy, 7.0 * s, sw[0]);
        draw_dot(pm, dcx, dcy, 3.2 * s, sw[2]);
    }

    draw_divider(pm, ox + 12.0, oy + 273.0, cw - 24.0, divider_col, s);

    // 6. Quit Orbitz Footer Action Row
    let quit_hover = state.hovered == Some(TrayPopupAction::Quit);
    let danger_col = ColorRgba::rgb(0xF2, 0x6B, 0x6B);
    if quit_hover
        && let Some(p) = build_rounded_rect(
            (ox + 8.0) * s,
            (oy + 282.0) * s,
            (cw - 16.0) * s,
            32.0 * s,
            7.0 * s,
        )
    {
        pm.fill_path(
            &p,
            &make_paint(danger_col.with_alpha(0.14)),
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    }
    draw_power_icon(
        pm,
        (ox + 26.0) * s,
        (oy + 298.0) * s,
        13.5 * s,
        if quit_hover { danger_col } else { text_sec },
    );
    draw_text_styled(
        pm,
        "Quit Orbitz",
        (ox + 44.0) * s,
        (oy + 298.0) * s,
        11.5 * s,
        if quit_hover { danger_col } else { text_sec },
        TextAlign::Left,
        FontFace::UiRegular,
        0.05 * s,
    );
}

fn draw_power_icon(pm: &mut Pixmap, cx: f32, cy: f32, size: f32, col: ColorRgba) {
    let r = size * 0.38;
    let mut pb = PathBuilder::new();
    let start = -std::f32::consts::FRAC_PI_2 + 0.55;
    let end = start + std::f32::consts::TAU - 1.10;
    for step in 0..=20 {
        let a = start + (end - start) * (step as f32 / 20.0);
        let x = cx + a.cos() * r;
        let y = cy + a.sin() * r;
        if step == 0 {
            pb.move_to(x, y);
        } else {
            pb.line_to(x, y);
        }
    }
    pb.move_to(cx, cy - r * 1.12);
    pb.line_to(cx, cy - r * 0.10);
    if let Some(p) = pb.finish() {
        let st = Stroke {
            width: (size * 0.11).clamp(1.4, 3.0),
            line_cap: tiny_skia::LineCap::Round,
            ..Default::default()
        };
        pm.stroke_path(&p, &make_paint(col), &st, Transform::identity(), None);
    }
}

fn draw_divider(pm: &mut Pixmap, x: f32, y: f32, w: f32, col: ColorRgba, s: f32) {
    if let Some(r) = tiny_skia::Rect::from_xywh(
        (x * s).round(),
        (y * s).round(),
        (w * s).round().max(1.0),
        (1.0 * s).round().max(1.0),
    ) {
        pm.fill_rect(r, &make_paint(col), Transform::identity(), None);
    }
}

fn draw_dot(pm: &mut Pixmap, cx: f32, cy: f32, r: f32, col: ColorRgba) {
    let mut pb = PathBuilder::new();
    pb.push_circle(cx, cy, r);
    if let Some(p) = pb.finish() {
        pm.fill_path(&p, &make_paint(col), FillRule::Winding, Transform::identity(), None);
    }
}

fn build_rounded_rect(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<Path> {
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

fn blit_over(dst: &mut Pixmap, src: &Pixmap, ox: i32, oy: i32) {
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
                dst_data[di] =
                    (src_data[si] as u32 + (dst_data[di] as u32 * inv + 127) / 255).min(255) as u8;
                dst_data[di + 1] =
                    (src_data[si + 1] as u32 + (dst_data[di + 1] as u32 * inv + 127) / 255).min(255)
                        as u8;
                dst_data[di + 2] =
                    (src_data[si + 2] as u32 + (dst_data[di + 2] as u32 * inv + 127) / 255).min(255)
                        as u8;
                dst_data[di + 3] =
                    (sa + (dst_data[di + 3] as u32 * inv + 127) / 255).min(255) as u8;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hit_tests_all_tray_popup_regions() {
        let m = TRAY_POPUP_MARGIN;
        assert_eq!(hit_test_tray_popup(m + 80.0, m + 82.0), Some(TrayPopupAction::OpenStudio));
        assert_eq!(hit_test_tray_popup(m + 80.0, m + 116.0), Some(TrayPopupAction::TriggerWheel));
        assert_eq!(hit_test_tray_popup(m + 80.0, m + 150.0), Some(TrayPopupAction::ToggleMode));
        assert_eq!(hit_test_tray_popup(m + 80.0, m + 184.0), Some(TrayPopupAction::TogglePause));
        assert_eq!(
            hit_test_tray_popup(m + 24.0, m + 251.0),
            Some(TrayPopupAction::SelectTheme(ThemeId::Astral01))
        );
        assert_eq!(hit_test_tray_popup(m + 80.0, m + 298.0), Some(TrayPopupAction::Quit));
        assert_eq!(hit_test_tray_popup_detailed(2.0, 2.0), TrayPopupHit::OutsideCard);
    }

    #[test]
    fn renders_long_triggers_cleanly_without_panic() {
        let mut cfg = OrbitzConfig::default();
        cfg.general.trigger = "Ctrl+Shift+Space".into();
        cfg.general.fallback_trigger = "Alt+Shift+Q".into();
        let pm = render_tray_popup(
            &cfg,
            TrayPopupState {
                paused: false,
                hovered: Some(TrayPopupAction::SelectTheme(ThemeId::Yorha02)),
            },
            2.0,
        );
        assert!(pm.width() > 400 && pm.height() > 500);
    }
}
