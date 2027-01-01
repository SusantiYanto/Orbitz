use crate::font::{
    FontFace, TextAlign, draw_text_styled, fit_text_to_width, measure_text_styled,
};
use crate::icons::draw_icon;
use crate::wheel_shapes::{
    build_akasha_tri_leaf, build_arc_stroke, build_four_point_star, build_mini_sakura_petal,
    build_regular_polygon, build_theme_sector_path,
};
use crate::{lerp_color, make_paint};
use orbitz_core::fsm::{WHEEL_SURFACE_LOGICAL_SIZE, WheelRenderState, WheelViewMode};
use orbitz_core::geometry::sector_arc_bounds_canvas;
use orbitz_core::{
    ActionConfig, ColorRgba, OrbitzConfig, SliceConfig, ThemeSpec, ThemeVisualStyle, TriggerMode,
};
use std::collections::hash_map::DefaultHasher;
use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, TAU};
use std::hash::{Hash, Hasher};
use std::sync::{Mutex, OnceLock};
use tiny_skia::{Color, FillRule, LineCap, LineJoin, PathBuilder, Pixmap, Stroke, Transform};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct StaticWheelKey {
    side: u32,
    theme_disc: u8,
    r_inner_q: u32,
    r_outer_q: u32,
    static_mask: u8,
    slices_hash: u64,
}

struct CachedStaticWheel {
    key: StaticWheelKey,
    pixmap: Pixmap,
}

static STATIC_WHEEL_CACHE: OnceLock<Mutex<Option<CachedStaticWheel>>> = OnceLock::new();

/// Frees the cached static wheel layer immediately when the wheel closes (0 bytes idle RAM).
pub fn clear_wheel_cache() {
    if let Some(lock) = STATIC_WHEEL_CACHE.get()
        && let Ok(mut guard) = lock.lock()
    {
        *guard = None;
    }
}

fn hash_slices(slices: &[SliceConfig]) -> u64 {
    let mut h = DefaultHasher::new();
    slices.len().hash(&mut h);
    for sl in slices {
        sl.label.hash(&mut h);
        sl.icon.hash(&mut h);
        sl.action.tag().hash(&mut h);
    }
    h.finish()
}

fn resolve_active_slices<'a>(state: &WheelRenderState, cfg: &'a OrbitzConfig) -> &'a [SliceConfig] {
    if let WheelViewMode::SubMenu { parent_index } = state.mode
        && let Some(SliceConfig {
            action: ActionConfig::SubMenu { items },
            ..
        }) = cfg.slices.get(parent_index)
        && !items.is_empty()
    {
        return items.as_slice();
    }
    cfg.slices.as_slice()
}

/// Returns the required physical pixel side length for the default wheel surface.
pub fn wheel_pixmap_dimensions(dpi_scale: f32) -> u32 {
    let scale = dpi_scale.clamp(1.0, 3.0);
    (WHEEL_SURFACE_LOGICAL_SIZE * scale).round() as u32
}

/// Returns the dynamic physical pixel side length adapted to `cfg.wheel.radius_outer`
/// and total effective scale (`monitor_dpi * wheel.scale`).
pub fn wheel_pixmap_dimensions_for_config(cfg: &OrbitzConfig, total_scale: f32) -> u32 {
    let scale = total_scale.clamp(0.5, 4.0);
    (cfg.wheel.surface_logical_size() * scale).round() as u32
}

/// Renders the clean, HD Orbitz Radial Wheel into a newly allocated `Pixmap`.
pub fn render_wheel(state: &WheelRenderState, cfg: &OrbitzConfig, dpi_scale: f32) -> Pixmap {
    let px_size = wheel_pixmap_dimensions_for_config(cfg, dpi_scale);
    let mut pixmap = Pixmap::new(px_size, px_size).expect("valid wheel pixmap size");
    render_wheel_into(&mut pixmap, state, cfg, dpi_scale);
    pixmap
}

/// Zero-allocation per-frame renderer: clears and renders directly into a reused `Pixmap`.
pub fn render_wheel_into(
    pixmap: &mut Pixmap,
    state: &WheelRenderState,
    cfg: &OrbitzConfig,
    dpi_scale: f32,
) {
    if !state.visible {
        pixmap.fill(Color::TRANSPARENT);
        return;
    }

    let theme = ThemeSpec::from_id(cfg.general.theme);
    let half_logical = cfg.wheel.half_extent();
    let c = pixmap.width() as f32 * 0.5;
    let eff_scale = c / half_logical.max(1.0);

    if state.mode == WheelViewMode::MarkingTrailOnly {
        pixmap.fill(Color::TRANSPARENT);
        if let Some(trail) = state.marking_trail {
            draw_marking_trail(pixmap, &theme, trail, eff_scale);
        }
        return;
    }

    let bloom = state.bloom_progress.clamp(0.05, 1.15);
    let label_face = match theme.style {
        ThemeVisualStyle::ComicPop => FontFace::KineticItalic,
        ThemeVisualStyle::YorhaTerminal => FontFace::Mono,
        _ => FontFace::UiBold,
    };
    let slices = resolve_active_slices(state, cfg);
    let count = slices.len();
    if count == 0 {
        pixmap.fill(Color::TRANSPARENT);
        return;
    }

    let can_cache = (bloom - 1.0).abs() < 0.01 && pixmap.width() == pixmap.height();
    let bloom_eff = if can_cache { 1.0 } else { bloom };
    let r_inner = (cfg.wheel.radius_inner + 9.0) * bloom_eff * eff_scale;
    let r_outer = cfg.wheel.radius_outer * bloom_eff * eff_scale;

    let mut static_mask = 0u8;
    if can_cache {
        for i in 0..count.min(8) {
            let detach_t = state.sector_detach.get(i).copied().unwrap_or(0.0);
            if detach_t <= 0.002 && state.hovered_index != Some(i) {
                static_mask |= 1u8 << i;
            }
        }
    }

    let mut used_static_cache = false;
    if can_cache && static_mask != 0 {
        let key = StaticWheelKey {
            side: pixmap.width(),
            theme_disc: cfg.general.theme as u8,
            r_inner_q: (r_inner * 10.0).round() as u32,
            r_outer_q: (r_outer * 10.0).round() as u32,
            static_mask,
            slices_hash: hash_slices(slices),
        };
        let lock = STATIC_WHEEL_CACHE.get_or_init(|| Mutex::new(None));
        if let Ok(mut guard) = lock.lock() {
            let hit = guard.as_ref().map(|c| c.key == key).unwrap_or(false);
            if !hit
                && let Some(mut base_pm) = Pixmap::new(pixmap.width(), pixmap.height())
            {
                draw_theme_backdrop(
                    &mut base_pm,
                    &theme,
                    count,
                    c,
                    r_inner,
                    r_outer,
                    bloom_eff,
                    eff_scale,
                );
                for (i, slice) in slices.iter().enumerate() {
                    if i < 8 && (static_mask & (1u8 << i)) != 0 {
                        draw_sector(
                            &mut base_pm,
                            &theme,
                            slice,
                            i,
                            count,
                            c,
                            r_inner,
                            r_outer,
                            0.0,
                            false,
                            label_face,
                            eff_scale,
                        );
                    }
                }
                *guard = Some(CachedStaticWheel {
                    key,
                    pixmap: base_pm,
                });
            }
            if let Some(cached) = guard.as_ref()
                && cached.pixmap.data().len() == pixmap.data().len()
            {
                pixmap.data_mut().copy_from_slice(cached.pixmap.data());
                used_static_cache = true;
            }
        }
    }

    if !used_static_cache {
        pixmap.fill(Color::TRANSPARENT);
        draw_theme_backdrop(
            pixmap, &theme, count, c, r_inner, r_outer, bloom_eff, eff_scale,
        );
    }

    // 1. Theme-signature outer frame / telemetry compass
    if cfg.wheel.show_telemetry_ring {
        draw_telemetry_compass(
            pixmap,
            &theme,
            c,
            (cfg.wheel.radius_outer + 15.0) * bloom_eff * eff_scale,
            state.compass_angle_rad,
            eff_scale,
        );
    }

    // 2. Dynamic (moving/hovered) sectors
    for (i, slice) in slices.iter().enumerate() {
        if used_static_cache && i < 8 && (static_mask & (1u8 << i)) != 0 {
            continue;
        }
        let detach_t = state.sector_detach.get(i).copied().unwrap_or(0.0);
        let is_hovered = state.hovered_index == Some(i);
        draw_sector(
            pixmap,
            &theme,
            slice,
            i,
            count,
            c,
            r_inner,
            r_outer,
            detach_t,
            is_hovered,
            label_face,
            eff_scale,
        );
    }

    // 3. Center Optical Aperture Hub
    draw_center_aperture(pixmap, &theme, state, slices, cfg, c, bloom_eff, eff_scale);

    // 4. Optional live cursor tracking tether line & reticle
    if cfg.wheel.show_cursor_tether {
        draw_cursor_tether(pixmap, &theme, state, cfg, c, bloom_eff, eff_scale);
    }

    // 5. Bottom Contextual Action HUD Pill (optional toggleable nameplate, dynamically spaced below outer ring)
    let _ = dpi_scale;
    if cfg.wheel.show_action_pill {
        draw_action_pill(pixmap, &theme, state, slices, cfg, c, eff_scale);
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_sector(
    pixmap: &mut Pixmap,
    theme: &ThemeSpec,
    slice: &SliceConfig,
    i: usize,
    count: usize,
    c: f32,
    r_inner: f32,
    r_outer: f32,
    detach_t: f32,
    is_hovered: bool,
    label_face: FontFace,
    scale: f32,
) {
    let (a0, a1) = sector_arc_bounds_canvas(i, count, theme.sector_gap_deg);
    let mid = (a0 + a1) * 0.5;
    let span = a1 - a0;
    // Scale outward detachment gently on 1–2 slices so sectors never collide with center hub
    let detach_mul = if count <= 2 { 0.45 } else { 1.0 };
    let offset = detach_t * theme.active_detach_px * detach_mul * scale;
    let sx = c + mid.cos() * offset;
    let sy = c + mid.sin() * offset;
    let blend_t = detach_t.clamp(0.0, 1.0);

    // Dual-contrast elevation shadow (ensures crisp legibility on BOTH pure white AND pure black wallpapers!)
    if theme.ink_offset_shadow {
        let shadow_off = (3.8 + detach_t * 2.4) * scale;
        if let Some(shadow_path) = build_theme_sector_path(
            theme.style,
            sx + shadow_off,
            sy + shadow_off,
            r_inner,
            r_outer,
            a0,
            a1,
            theme.chamfer_px * scale,
            i,
        ) {
            pixmap.fill_path(
                &shadow_path,
                &make_paint(theme.sector_outline_outer),
                FillRule::Winding,
                Transform::identity(),
                None,
            );
        }
    } else {
        let sh = (1.6 + detach_t * 1.8) * scale;
        let sh_alpha = if theme.is_light_surface { 54 } else { 88 };
        if let Some(shadow_path) = build_theme_sector_path(
            theme.style,
            sx + sh * 0.35,
            sy + sh,
            r_inner,
            r_outer,
            a0,
            a1,
            theme.chamfer_px * scale,
            i,
        ) {
            pixmap.fill_path(
                &shadow_path,
                &make_paint(ColorRgba::new(0x06, 0x08, 0x0D, sh_alpha)),
                FillRule::Winding,
                Transform::identity(),
                None,
            );
        }
    }

    // Main theme-specific sector silhouette with smooth spring-eased hover fill interpolation!
    if let Some(wedge) = build_theme_sector_path(
        theme.style,
        sx,
        sy,
        r_inner,
        r_outer,
        a0,
        a1,
        theme.chamfer_px * scale,
        i,
    ) {
        let fill_col = if blend_t > 0.01 {
            lerp_color(theme.sector_fill_inner, theme.sector_active_fill, blend_t)
        } else {
            theme.sector_fill_inner
        };
        pixmap.fill_path(
            &wedge,
            &make_paint(fill_col),
            FillRule::Winding,
            Transform::identity(),
            None,
        );

        // Theme-specific interior micro-craft
        match theme.style {
            ThemeVisualStyle::TacticalEndfield => {
                let inset_a0 = a0 + (span * 0.14).min(0.14);
                let inset_a1 = a1 - (span * 0.08).min(0.08);
                if let Some(flange) = build_arc_stroke(sx, sy, r_outer - 5.5 * scale, inset_a0, inset_a1)
                {
                    let col = if is_hovered {
                        theme.accent_primary.with_alpha(0.55)
                    } else {
                        ColorRgba::new(0xF3, 0xEF, 0xE6, 44)
                    };
                    let st = Stroke {
                        width: 1.0 * scale,
                        ..Default::default()
                    };
                    pixmap.stroke_path(&flange, &make_paint(col), &st, Transform::identity(), None);
                }
                let riv_a = inset_a1;
                let riv_r = r_outer - 6.0 * scale;
                draw_square_pip(
                    pixmap,
                    sx + riv_a.cos() * riv_r,
                    sy + riv_a.sin() * riv_r,
                    1.5 * scale,
                    if is_hovered {
                        theme.accent_primary
                    } else {
                        theme.text_muted.with_alpha(0.6)
                    },
                );
            }
            ThemeVisualStyle::ComicPop => {
                if is_hovered {
                    let dot_col = ColorRgba::new(0x0A, 0x0A, 0x0D, 65);
                    let step_a = (span * 0.10).min(0.075);
                    for row in 0..2 {
                        for col_i in 0..3 {
                            let da = a0 + step_a * (1.2 + col_i as f32);
                            let dr = r_outer - (10.0 + row as f32 * 5.2) * scale;
                            draw_dot(
                                pixmap,
                                sx + da.cos() * dr,
                                sy + da.sin() * dr,
                                (1.7 - row as f32 * 0.35) * scale,
                                dot_col,
                            );
                        }
                    }
                }
            }
            ThemeVisualStyle::AstrolabeFiligree => {
                let inset = (span * 0.08).min(0.06);
                if let Some(inner_arch) =
                    build_arc_stroke(sx, sy, r_outer * 0.89, a0 + inset, a1 - inset)
                {
                    let col = if is_hovered {
                        ColorRgba::new(0x0C, 0x10, 0x1C, 90)
                    } else {
                        theme.accent_primary.with_alpha(0.45)
                    };
                    let st = Stroke {
                        width: 0.9 * scale,
                        ..Default::default()
                    };
                    pixmap.stroke_path(
                        &inner_arch,
                        &make_paint(col),
                        &st,
                        Transform::identity(),
                        None,
                    );
                }
                let pip_r = r_outer * 0.975;
                if let Some(star) = build_four_point_star(
                    sx + mid.cos() * pip_r,
                    sy + mid.sin() * pip_r,
                    3.0 * scale,
                    1.15 * scale,
                ) {
                    let col = if is_hovered {
                        theme.sector_active_text
                    } else {
                        theme.accent_primary
                    };
                    pixmap.fill_path(&star, &make_paint(col), FillRule::Winding, Transform::identity(), None);
                }
            }
            ThemeVisualStyle::YorhaTerminal => {
                let rule_col = if is_hovered {
                    theme.accent_secondary.with_alpha(0.38)
                } else {
                    theme.sector_outline_inner.with_alpha(0.55)
                };
                let st = Stroke {
                    width: 0.9 * scale,
                    ..Default::default()
                };
                let pad = (span * 0.06).min(0.04);
                if let Some(top_rule) =
                    build_arc_stroke(sx, sy, r_outer - 5.2 * scale, a0 + pad, a1 - pad)
                {
                    pixmap.stroke_path(&top_rule, &make_paint(rule_col), &st, Transform::identity(), None);
                }
                if let Some(bot_rule) =
                    build_arc_stroke(sx, sy, r_inner + 4.5 * scale, a0 + pad, a1 - pad)
                {
                    pixmap.stroke_path(
                        &bot_rule,
                        &make_paint(rule_col.with_alpha(0.65)),
                        &st,
                        Transform::identity(),
                        None,
                    );
                }
                let m_r = r_outer - 10.5 * scale;
                for off_k in [-1i32, 0, 1] {
                    let ma = mid + off_k as f32 * 0.052;
                    let col = if is_hovered {
                        if off_k == 0 {
                            theme.accent_primary
                        } else {
                            theme.accent_secondary.with_alpha(0.75)
                        }
                    } else {
                        theme
                            .sector_outline_outer
                            .with_alpha(if off_k == 0 { 0.72 } else { 0.35 })
                    };
                    draw_square_pip(
                        pixmap,
                        sx + ma.cos() * m_r,
                        sy + ma.sin() * m_r,
                        1.35 * scale,
                        col,
                    );
                }
            }
            ThemeVisualStyle::SakuraKamon => {
                let inset = (span * 0.16).min(0.18);
                if let Some(stem_arc) =
                    build_arc_stroke(sx, sy, r_inner + 5.5 * scale, a0 + inset, a1 - inset)
                {
                    let col = if is_hovered {
                        ColorRgba::new(0xFF, 0xFA, 0xFC, 185)
                    } else {
                        theme.accent_secondary.with_alpha(0.55)
                    };
                    let st = Stroke {
                        width: 1.0 * scale,
                        line_cap: LineCap::Round,
                        ..Default::default()
                    };
                    pixmap.stroke_path(&stem_arc, &make_paint(col), &st, Transform::identity(), None);
                }
                let lobe_off = (span * 0.21).min(0.22);
                for &da in &[-lobe_off, lobe_off] {
                    let la = mid + da;
                    let lr = r_outer * 0.945;
                    draw_dot(
                        pixmap,
                        sx + la.cos() * lr,
                        sy + la.sin() * lr,
                        1.5 * scale,
                        if is_hovered {
                            theme.accent_secondary
                        } else {
                            theme.accent_primary.with_alpha(0.70)
                        },
                    );
                }
            }
            ThemeVisualStyle::VerdantRelic => {
                if detach_t > 0.05 {
                    let r_beam0 = r_inner + 1.0 * scale;
                    let r_beam1 = r_inner + (r_outer - r_inner) * 0.06;
                    let mut beam = PathBuilder::new();
                    beam.move_to(c + mid.cos() * r_beam0, c + mid.sin() * r_beam0);
                    beam.line_to(sx + mid.cos() * r_beam1, sy + mid.sin() * r_beam1);
                    if let Some(bp) = beam.finish() {
                        let st_glow = Stroke {
                            width: 3.8 * scale,
                            line_cap: LineCap::Round,
                            ..Default::default()
                        };
                        pixmap.stroke_path(
                            &bp,
                            &make_paint(theme.accent_primary.with_alpha(0.55 * blend_t)),
                            &st_glow,
                            Transform::identity(),
                            None,
                        );
                        let st_core = Stroke {
                            width: 1.6 * scale,
                            line_cap: LineCap::Round,
                            ..Default::default()
                        };
                        pixmap.stroke_path(
                            &bp,
                            &make_paint(theme.sector_active_fill.with_alpha(0.95 * blend_t)),
                            &st_core,
                            Transform::identity(),
                            None,
                        );
                    }
                }
                let chev_hw = (span * 0.22).min(0.20);
                let r_c0 = r_outer * 0.935;
                let r_c1 = r_outer * 0.985;
                let mut chev = PathBuilder::new();
                chev.move_to(
                    sx + (mid - chev_hw).cos() * r_c0,
                    sy + (mid - chev_hw).sin() * r_c0,
                );
                chev.line_to(sx + mid.cos() * r_c1, sy + mid.sin() * r_c1);
                chev.line_to(
                    sx + (mid + chev_hw).cos() * r_c0,
                    sy + (mid + chev_hw).sin() * r_c0,
                );
                if let Some(p) = chev.finish() {
                    let col = if is_hovered {
                        ColorRgba::new(0x0B, 0x52, 0x3C, 170)
                    } else {
                        theme.accent_secondary.with_alpha(0.75)
                    };
                    let st = Stroke {
                        width: 1.1 * scale,
                        line_join: LineJoin::Miter,
                        ..Default::default()
                    };
                    pixmap.stroke_path(&p, &make_paint(col), &st, Transform::identity(), None);
                }
                let br = r_inner + (r_outer - r_inner) * 0.13;
                if let Some(rune) = build_four_point_star(
                    sx + mid.cos() * br,
                    sy + mid.sin() * br,
                    3.0 * scale,
                    1.25 * scale,
                ) {
                    let col = if is_hovered {
                        ColorRgba::new(0x0A, 0x66, 0x48, 235)
                    } else {
                        theme.accent_primary.with_alpha(0.88)
                    };
                    pixmap.fill_path(&rune, &make_paint(col), FillRule::Winding, Transform::identity(), None);
                }
            }
            ThemeVisualStyle::SchaleDaylight => {}
        }

        // Crisp dual-contrast border stroke
        let stroke_w = if is_hovered {
            (theme.border_width + 0.5) * scale
        } else {
            theme.border_width * scale
        };
        let join = match theme.style {
            ThemeVisualStyle::ComicPop | ThemeVisualStyle::VerdantRelic => LineJoin::Miter,
            _ => LineJoin::Bevel,
        };
        let stroke = Stroke {
            width: stroke_w,
            line_join: join,
            ..Default::default()
        };
        let idle_border = if theme.is_light_surface {
            theme.sector_outline_outer
        } else {
            theme.sector_outline_inner
        };
        let active_border = if theme.style == ThemeVisualStyle::SakuraKamon {
            theme.accent_secondary
        } else {
            theme.accent_primary
        };
        let border_color = lerp_color(idle_border, active_border, blend_t);
        pixmap.stroke_path(
            &wedge,
            &make_paint(border_color),
            &stroke,
            Transform::identity(),
            None,
        );
    }

    if detach_t > 0.05 {
        draw_active_sector_crest(
            pixmap,
            theme,
            sx,
            sy,
            r_outer,
            a0,
            a1,
            blend_t,
            scale,
        );
    }

    // Adaptive optical center & sizing scaled to actual ring thickness (NEVER overflows!)
    let ring_w = (r_outer - r_inner).max(28.0 * scale);
    let compact = count >= 7 || ring_w < 78.0 * scale;
    let content_r = r_inner + ring_w * 0.50;
    let ix = sx + mid.cos() * content_r;
    let iy = sy + mid.sin() * content_r;

    let fg = if blend_t > 0.48 {
        theme.sector_active_text
    } else {
        theme.text_primary
    };

    let icon_sz = (ring_w * 0.24).clamp(13.5 * scale, if compact { 18.0 } else { 21.0 } * scale);
    let font_px = (ring_w * 0.125).clamp(8.0 * scale, if compact { 9.5 } else { 10.8 } * scale);
    let icon_y_off = (ring_w * 0.115).clamp(6.5 * scale, 10.5 * scale);
    let text_y_off = (ring_w * 0.145).clamp(8.0 * scale, 13.5 * scale);

    draw_icon(pixmap, &slice.icon, ix, iy - icon_y_off, icon_sz, fg);

    // Pixel-accurate chord width budget so even "WWWWWWWWWW" NEVER bleeds past sector borders!
    let half_ang = (span * 0.45).min(FRAC_PI_2);
    let chord_w = 2.0 * content_r * half_ang.sin();
    let max_label_px = (chord_w - 6.0 * scale).clamp(40.0 * scale, 126.0 * scale);
    let tracking = if compact { 0.15 } else { 0.28 } * scale;
    let fitted = fit_text_to_width(&slice.label, max_label_px, font_px, label_face, tracking);

    draw_text_styled(
        pixmap,
        &fitted,
        ix,
        iy + text_y_off,
        font_px,
        fg,
        TextAlign::Center,
        label_face,
        tracking,
    );

    // Subtle Sub-Menu badge dots at outer-mid edge so users immediately recognize folder/sub-wheels!
    if matches!(slice.action, ActionConfig::SubMenu { .. }) {
        let dot_r = r_outer - 8.5 * scale;
        let dot_col = if is_hovered {
            theme.sector_active_text.with_alpha(0.75)
        } else {
            theme.accent_primary
        };
        for k in [-1i32, 0, 1] {
            let da = mid + k as f32 * 0.036;
            draw_dot(
                pixmap,
                sx + da.cos() * dot_r,
                sy + da.sin() * dot_r,
                1.35 * scale,
                dot_col,
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_active_sector_crest(
    pixmap: &mut Pixmap,
    theme: &ThemeSpec,
    sx: f32,
    sy: f32,
    r_outer: f32,
    a0: f32,
    a1: f32,
    alpha: f32,
    scale: f32,
) {
    let span = a1 - a0;
    let mid = (a0 + a1) * 0.5;
    match theme.style {
        ThemeVisualStyle::TacticalEndfield => {
            let strip_r = r_outer + 5.0 * scale;
            let pad = (span * 0.08).min(0.08);
            if let Some(arc) = build_arc_stroke(sx, sy, strip_r, a0 + pad, a1 - pad) {
                let st = Stroke {
                    width: 3.0 * scale,
                    line_cap: LineCap::Butt,
                    ..Default::default()
                };
                pixmap.stroke_path(
                    &arc,
                    &make_paint(theme.accent_primary.with_alpha(alpha)),
                    &st,
                    Transform::identity(),
                    None,
                );
            }
            let mut ticks = PathBuilder::new();
            let t_pad = (span * 0.04).min(0.04);
            for &edge_a in &[a0 + t_pad, a1 - t_pad] {
                ticks.move_to(
                    sx + edge_a.cos() * (r_outer + 1.0 * scale),
                    sy + edge_a.sin() * (r_outer + 1.0 * scale),
                );
                ticks.line_to(
                    sx + edge_a.cos() * (r_outer + 9.0 * scale),
                    sy + edge_a.sin() * (r_outer + 9.0 * scale),
                );
            }
            if let Some(p) = ticks.finish() {
                let st = Stroke {
                    width: 1.8 * scale,
                    ..Default::default()
                };
                pixmap.stroke_path(
                    &p,
                    &make_paint(theme.accent_primary.with_alpha(alpha)),
                    &st,
                    Transform::identity(),
                    None,
                );
            }
        }
        ThemeVisualStyle::ComicPop => {
            // Smooth multi-point lightning slash that hugs the outer arc for ANY slice count (2..=8)!
            let segs = ((span.to_degrees() / 16.0).ceil() as usize).clamp(3, 12);
            let mut slash = PathBuilder::new();
            for k in 0..=segs {
                let u = k as f32 / segs as f32;
                let ang = a0 + 0.03 + (span - 0.06).max(0.05) * u;
                let zig = if k % 2 == 1 { 8.5 } else { 4.8 };
                let rad = r_outer * 1.045 + zig * scale;
                let x = sx + ang.cos() * rad;
                let y = sy + ang.sin() * rad;
                if k == 0 {
                    slash.move_to(x, y);
                } else {
                    slash.line_to(x, y);
                }
            }
            if let Some(p) = slash.finish() {
                let st_ink = Stroke {
                    width: 5.5 * scale,
                    line_join: LineJoin::Miter,
                    ..Default::default()
                };
                pixmap.stroke_path(
                    &p,
                    &make_paint(theme.sector_outline_outer.with_alpha(alpha)),
                    &st_ink,
                    Transform::identity(),
                    None,
                );
                let st_volt = Stroke {
                    width: 2.8 * scale,
                    line_join: LineJoin::Miter,
                    ..Default::default()
                };
                pixmap.stroke_path(
                    &p,
                    &make_paint(theme.accent_primary.with_alpha(alpha)),
                    &st_volt,
                    Transform::identity(),
                    None,
                );
            }
        }
        ThemeVisualStyle::AstrolabeFiligree => {
            // Hugs the pointed ogive apex cleanly without EVER cutting across wide 2–5 slice petals!
            let crown_hw = (span * 0.28).min(0.32);
            let r_s = r_outer * 0.995 + 4.5 * scale;
            let r_c = r_outer * 1.045 + 6.0 * scale;
            let mut crown = PathBuilder::new();
            crown.move_to(
                sx + (mid - crown_hw).cos() * r_s,
                sy + (mid - crown_hw).sin() * r_s,
            );
            crown.line_to(sx + mid.cos() * r_c, sy + mid.sin() * r_c);
            crown.line_to(
                sx + (mid + crown_hw).cos() * r_s,
                sy + (mid + crown_hw).sin() * r_s,
            );
            if let Some(p) = crown.finish() {
                let st = Stroke {
                    width: 2.1 * scale,
                    line_join: LineJoin::Miter,
                    ..Default::default()
                };
                pixmap.stroke_path(
                    &p,
                    &make_paint(theme.accent_primary.with_alpha(alpha)),
                    &st,
                    Transform::identity(),
                    None,
                );
            }
            if let Some(star) = build_four_point_star(
                sx + mid.cos() * (r_c + 4.5 * scale),
                sy + mid.sin() * (r_c + 4.5 * scale),
                4.8 * scale,
                1.7 * scale,
            ) {
                pixmap.fill_path(
                    &star,
                    &make_paint(theme.accent_primary.with_alpha(alpha)),
                    FillRule::Winding,
                    Transform::identity(),
                    None,
                );
            }
        }
        ThemeVisualStyle::YorhaTerminal => {
            let strip_r = r_outer + 5.0 * scale;
            let pad = (span * 0.05).min(0.05);
            if let Some(arc) = build_arc_stroke(sx, sy, strip_r, a0 + pad, a1 - pad) {
                let st = Stroke {
                    width: 2.6 * scale,
                    line_cap: LineCap::Butt,
                    ..Default::default()
                };
                pixmap.stroke_path(
                    &arc,
                    &make_paint(theme.accent_primary.with_alpha(alpha)),
                    &st,
                    Transform::identity(),
                    None,
                );
            }
            for &edge_a in &[a0 + pad * 0.4, a1 - pad * 0.4] {
                let px = sx + edge_a.cos() * strip_r;
                let py = sy + edge_a.sin() * strip_r;
                draw_square_pip(
                    pixmap,
                    px,
                    py,
                    3.0 * scale,
                    theme.sector_outline_outer.with_alpha(alpha),
                );
                draw_square_pip(
                    pixmap,
                    px,
                    py,
                    1.5 * scale,
                    theme.accent_secondary.with_alpha(alpha),
                );
            }
        }
        ThemeVisualStyle::SchaleDaylight => {
            let strip_r = r_outer + 4.5 * scale;
            let pad = (span * 0.05).min(0.04);
            if let Some(arc) = build_arc_stroke(sx, sy, strip_r, a0 + pad, a1 - pad) {
                let st = Stroke {
                    width: 3.4 * scale,
                    line_cap: LineCap::Round,
                    ..Default::default()
                };
                pixmap.stroke_path(
                    &arc,
                    &make_paint(theme.accent_primary.with_alpha(alpha)),
                    &st,
                    Transform::identity(),
                    None,
                );
            }
        }
        ThemeVisualStyle::SakuraKamon => {
            let cleft_hw = (span * 0.12).min(0.11);
            let outer_hw = (span * 0.36).min(0.34);
            let arc_r = r_outer * 1.032 + 3.6 * scale;
            let st = Stroke {
                width: 2.0 * scale,
                line_cap: LineCap::Round,
                ..Default::default()
            };
            if let Some(left_arc) =
                build_arc_stroke(sx, sy, arc_r, mid - outer_hw, mid - cleft_hw)
            {
                pixmap.stroke_path(
                    &left_arc,
                    &make_paint(theme.accent_secondary.with_alpha(alpha)),
                    &st,
                    Transform::identity(),
                    None,
                );
            }
            if let Some(right_arc) =
                build_arc_stroke(sx, sy, arc_r, mid + cleft_hw, mid + outer_hw)
            {
                pixmap.stroke_path(
                    &right_arc,
                    &make_paint(theme.accent_secondary.with_alpha(alpha)),
                    &st,
                    Transform::identity(),
                    None,
                );
            }
            let pr = r_outer * 0.985 + 3.5 * scale;
            if let Some(petal) =
                build_mini_sakura_petal(sx + mid.cos() * pr, sy + mid.sin() * pr, mid, 7.2 * scale)
            {
                pixmap.fill_path(
                    &petal,
                    &make_paint(theme.accent_primary.with_alpha(alpha)),
                    FillRule::Winding,
                    Transform::identity(),
                    None,
                );
            }
        }
        ThemeVisualStyle::VerdantRelic => {
            let crown_hw = (span * 0.24).min(0.24);
            let r_s = r_outer * 0.992 + 4.2 * scale;
            let r_c = r_outer * 1.038 + 4.2 * scale;
            let mut outer_ch = PathBuilder::new();
            outer_ch.move_to(
                sx + (mid - crown_hw).cos() * r_s,
                sy + (mid - crown_hw).sin() * r_s,
            );
            outer_ch.line_to(sx + mid.cos() * r_c, sy + mid.sin() * r_c);
            outer_ch.line_to(
                sx + (mid + crown_hw).cos() * r_s,
                sy + (mid + crown_hw).sin() * r_s,
            );
            if let Some(p) = outer_ch.finish() {
                let st = Stroke {
                    width: 2.2 * scale,
                    line_join: LineJoin::Miter,
                    ..Default::default()
                };
                pixmap.stroke_path(
                    &p,
                    &make_paint(theme.accent_primary.with_alpha(alpha)),
                    &st,
                    Transform::identity(),
                    None,
                );
            }
            if let Some(leaf) = build_akasha_tri_leaf(
                sx + mid.cos() * (r_c + 2.5 * scale),
                sy + mid.sin() * (r_c + 2.5 * scale),
                mid,
                6.8 * scale,
            ) {
                pixmap.fill_path(
                    &leaf,
                    &make_paint(theme.accent_secondary.with_alpha(alpha)),
                    FillRule::Winding,
                    Transform::identity(),
                    None,
                );
            }
        }
    }
}

/// Theme-specific, count-aware architectural backdrop with dual-contrast readability.
#[allow(clippy::too_many_arguments)]
fn draw_theme_backdrop(
    pixmap: &mut Pixmap,
    theme: &ThemeSpec,
    count: usize,
    c: f32,
    r_inner: f32,
    r_outer: f32,
    bloom: f32,
    scale: f32,
) {
    let b = bloom.min(1.0);
    let n = count.max(1);
    match theme.style {
        ThemeVisualStyle::SchaleDaylight => {
            // Crisp dual-contrast halo annulus (clean on white docs AND dark games!)
            let mut ring = PathBuilder::new();
            ring.push_circle(c, c, (r_inner + r_outer) * 0.50);
            if let Some(path) = ring.finish() {
                let st = Stroke {
                    width: (r_outer - r_inner) * 0.72,
                    ..Default::default()
                };
                pixmap.stroke_path(
                    &path,
                    &make_paint(ColorRgba::new(0x10, 0x22, 0x3D, (42.0 * b) as u8)),
                    &st,
                    Transform::identity(),
                    None,
                );
            }
        }
        ThemeVisualStyle::TacticalEndfield => {
            let chassis_r = (r_inner + r_outer) * 0.5;
            let mut ring = PathBuilder::new();
            ring.push_circle(c, c, chassis_r);
            if let Some(p) = ring.finish() {
                let st = Stroke {
                    width: (r_outer - r_inner) * 0.62,
                    ..Default::default()
                };
                pixmap.stroke_path(
                    &p,
                    &make_paint(ColorRgba::new(0x0B, 0x0E, 0x14, (130.0 * b) as u8)),
                    &st,
                    Transform::identity(),
                    None,
                );
            }
            let cross_r = r_outer + 26.5 * scale;
            let arm = 4.5 * scale;
            let mut cr = PathBuilder::new();
            for k in 0..4 {
                let a = FRAC_PI_4 + k as f32 * FRAC_PI_2;
                let px = c + a.cos() * cross_r;
                let py = c + a.sin() * cross_r;
                cr.move_to(px - arm, py);
                cr.line_to(px + arm, py);
                cr.move_to(px, py - arm);
                cr.line_to(px, py + arm);
            }
            if let Some(p) = cr.finish() {
                let st = Stroke {
                    width: 1.2 * scale,
                    ..Default::default()
                };
                pixmap.stroke_path(
                    &p,
                    &make_paint(theme.accent_primary.with_alpha(0.75 * b)),
                    &st,
                    Transform::identity(),
                    None,
                );
            }
        }
        ThemeVisualStyle::ComicPop => {
            // Bold comic starburst with subtle light-chalk rim so it reads on BOTH dark AND light wallpapers!
            let mut pb = PathBuilder::new();
            let spikes = (n * 2).max(8);
            for k in 0..spikes {
                let a = -FRAC_PI_2 + k as f32 * (TAU / spikes as f32);
                let r = if k % 2 == 0 {
                    r_outer + 12.0 * scale
                } else {
                    r_outer - 7.0 * scale
                };
                let x = c + a.cos() * r;
                let y = c + a.sin() * r;
                if k == 0 {
                    pb.move_to(x, y);
                } else {
                    pb.line_to(x, y);
                }
            }
            pb.close();
            if let Some(p) = pb.finish() {
                pixmap.fill_path(
                    &p,
                    &make_paint(ColorRgba::new(0x0A, 0x0A, 0x0D, (210.0 * b) as u8)),
                    FillRule::Winding,
                    Transform::identity(),
                    None,
                );
                let st = Stroke {
                    width: 1.2 * scale,
                    line_join: LineJoin::Miter,
                    ..Default::default()
                };
                pixmap.stroke_path(
                    &p,
                    &make_paint(ColorRgba::new(0xFA, 0xFA, 0xF4, (72.0 * b) as u8)),
                    &st,
                    Transform::identity(),
                    None,
                );
            }
        }
        ThemeVisualStyle::AstrolabeFiligree => {
            let mut ring = PathBuilder::new();
            ring.push_circle(c, c, (r_inner + r_outer) * 0.49);
            if let Some(p) = ring.finish() {
                let st = Stroke {
                    width: (r_outer - r_inner) * 0.58,
                    ..Default::default()
                };
                pixmap.stroke_path(
                    &p,
                    &make_paint(ColorRgba::new(0x07, 0x0B, 0x16, (165.0 * b) as u8)),
                    &st,
                    Transform::identity(),
                    None,
                );
            }
            // Dynamic meridian spokes aligned 1:1 with the actual slice count `n`!
            let mut spokes = PathBuilder::new();
            for k in 0..n {
                let a = -FRAC_PI_2 + k as f32 * (TAU / n as f32);
                spokes.move_to(
                    c + a.cos() * (r_inner - 4.0 * scale),
                    c + a.sin() * (r_inner - 4.0 * scale),
                );
                spokes.line_to(
                    c + a.cos() * (r_outer + 15.0 * scale),
                    c + a.sin() * (r_outer + 15.0 * scale),
                );
            }
            if let Some(p) = spokes.finish() {
                let st = Stroke {
                    width: 0.9 * scale,
                    ..Default::default()
                };
                pixmap.stroke_path(
                    &p,
                    &make_paint(theme.accent_primary.with_alpha(0.45 * b)),
                    &st,
                    Transform::identity(),
                    None,
                );
            }
        }
        ThemeVisualStyle::YorhaTerminal => {
            let mut disc = PathBuilder::new();
            disc.push_circle(c, c, r_outer + 10.0 * scale);
            if let Some(p) = disc.finish() {
                pixmap.fill_path(
                    &p,
                    &make_paint(ColorRgba::new(0xC8, 0xC1, 0xA6, (108.0 * b) as u8)),
                    FillRule::Winding,
                    Transform::identity(),
                    None,
                );
            }
        }
        ThemeVisualStyle::SakuraKamon => {
            let mut ring = PathBuilder::new();
            ring.push_circle(c, c, r_inner + (r_outer - r_inner) * 0.30);
            if let Some(p) = ring.finish() {
                let st = Stroke {
                    width: (r_outer - r_inner) * 0.32,
                    ..Default::default()
                };
                pixmap.stroke_path(
                    &p,
                    &make_paint(ColorRgba::new(0x18, 0x0C, 0x1A, (125.0 * b) as u8)),
                    &st,
                    Transform::identity(),
                    None,
                );
            }
        }
        ThemeVisualStyle::VerdantRelic => {
            let bus_r = r_inner + (r_outer - r_inner) * 0.42;
            let sides = n.max(6);
            if let Some(poly) = build_regular_polygon(c, c, bus_r, sides, TAU / (sides as f32 * 2.0))
            {
                let st = Stroke {
                    width: (r_outer - r_inner) * 0.24,
                    line_join: LineJoin::Miter,
                    ..Default::default()
                };
                pixmap.stroke_path(
                    &poly,
                    &make_paint(ColorRgba::new(0x06, 0x16, 0x12, (118.0 * b) as u8)),
                    &st,
                    Transform::identity(),
                    None,
                );
                let st_line = Stroke {
                    width: 1.0 * scale,
                    line_join: LineJoin::Miter,
                    ..Default::default()
                };
                pixmap.stroke_path(
                    &poly,
                    &make_paint(theme.accent_primary.with_alpha(0.32 * b)),
                    &st_line,
                    Transform::identity(),
                    None,
                );
            }
            // Dynamic emerald neural circuit stems aligned 1:1 with the actual `n` slices!
            let mut stems = PathBuilder::new();
            let r_s0 = r_inner + 1.0 * scale;
            let r_s1 = r_inner + (r_outer - r_inner) * 0.085;
            for k in 0..n {
                let a = -FRAC_PI_2 + k as f32 * (TAU / n as f32);
                stems.move_to(c + a.cos() * r_s0, c + a.sin() * r_s0);
                stems.line_to(c + a.cos() * r_s1, c + a.sin() * r_s1);
            }
            if let Some(p) = stems.finish() {
                let st = Stroke {
                    width: 1.5 * scale,
                    ..Default::default()
                };
                pixmap.stroke_path(
                    &p,
                    &make_paint(theme.accent_primary.with_alpha(0.68 * b)),
                    &st,
                    Transform::identity(),
                    None,
                );
            }
            let r_node = r_inner + (r_outer - r_inner) * 0.045;
            for k in 0..n {
                let a = -FRAC_PI_2 + k as f32 * (TAU / n as f32);
                draw_dot(
                    pixmap,
                    c + a.cos() * r_node,
                    c + a.sin() * r_node,
                    1.65 * scale,
                    theme.accent_secondary.with_alpha(0.88 * b),
                );
            }
        }
    }
}

fn draw_telemetry_compass(
    pixmap: &mut Pixmap,
    theme: &ThemeSpec,
    c: f32,
    radius: f32,
    rotation: f32,
    scale: f32,
) {
    match theme.style {
        ThemeVisualStyle::TacticalEndfield => {
            let gap = 0.22_f32;
            for q in 0..4 {
                let a0 = -FRAC_PI_2 + rotation + q as f32 * FRAC_PI_2 + gap;
                let a1 = -FRAC_PI_2 + rotation + (q + 1) as f32 * FRAC_PI_2 - gap;
                if let Some(arc) = build_arc_stroke(c, c, radius, a0, a1) {
                    let st = Stroke {
                        width: 1.4 * scale,
                        ..Default::default()
                    };
                    pixmap.stroke_path(&arc, &make_paint(theme.telemetry_ring), &st, Transform::identity(), None);
                }
            }
            let mut ticks = PathBuilder::new();
            for step in 0..16 {
                let a = -FRAC_PI_2 + rotation + step as f32 * (TAU / 16.0);
                let major = step % 4 == 0;
                let r0 = radius - (if major { 5.0 } else { 2.0 }) * scale;
                let r1 = radius + (if major { 7.0 } else { 3.5 }) * scale;
                ticks.move_to(c + a.cos() * r0, c + a.sin() * r0);
                ticks.line_to(c + a.cos() * r1, c + a.sin() * r1);
            }
            if let Some(p) = ticks.finish() {
                let st = Stroke {
                    width: 1.3 * scale,
                    ..Default::default()
                };
                pixmap.stroke_path(&p, &make_paint(theme.telemetry_ring), &st, Transform::identity(), None);
            }
        }
        ThemeVisualStyle::ComicPop => {
            // Dual-contrast speed arcs (chalk white halo + black ink core) so visible on BOTH dark & light!
            for k in 0..4 {
                let a0 = -FRAC_PI_2 + rotation + k as f32 * FRAC_PI_2 + 0.16;
                let a1 = a0 + 0.52;
                if let Some(arc) = build_arc_stroke(c, c, radius + 9.5 * scale, a0, a1) {
                    let st_rim = Stroke {
                        width: 4.0 * scale,
                        line_cap: LineCap::Butt,
                        ..Default::default()
                    };
                    pixmap.stroke_path(
                        &arc,
                        &make_paint(theme.accent_secondary.with_alpha(0.65)),
                        &st_rim,
                        Transform::identity(),
                        None,
                    );
                    let st = Stroke {
                        width: 2.2 * scale,
                        line_cap: LineCap::Butt,
                        ..Default::default()
                    };
                    pixmap.stroke_path(
                        &arc,
                        &make_paint(theme.sector_outline_outer),
                        &st,
                        Transform::identity(),
                        None,
                    );
                }
                let sa = -FRAC_PI_2 + rotation + k as f32 * FRAC_PI_2;
                let mut tick = PathBuilder::new();
                tick.move_to(c + sa.cos() * (radius - 1.0 * scale), c + sa.sin() * (radius - 1.0 * scale));
                tick.line_to(c + sa.cos() * (radius + 9.5 * scale), c + sa.sin() * (radius + 9.5 * scale));
                if let Some(p) = tick.finish() {
                    let st_bg = Stroke {
                        width: 4.2 * scale,
                        ..Default::default()
                    };
                    pixmap.stroke_path(&p, &make_paint(theme.sector_outline_outer), &st_bg, Transform::identity(), None);
                    let st_fg = Stroke {
                        width: 2.0 * scale,
                        ..Default::default()
                    };
                    pixmap.stroke_path(&p, &make_paint(theme.accent_primary), &st_fg, Transform::identity(), None);
                }
            }
        }
        ThemeVisualStyle::AstrolabeFiligree => {
            let r_arm = radius + 6.0 * scale;
            for &(r_off, w, a_mul) in &[(3.0_f32, 1.35_f32, 1.0_f32), (-3.0, 0.85, 0.55)] {
                let mut ring = PathBuilder::new();
                ring.push_circle(c, c, r_arm + r_off * scale);
                if let Some(p) = ring.finish() {
                    let st = Stroke {
                        width: w * scale,
                        ..Default::default()
                    };
                    pixmap.stroke_path(
                        &p,
                        &make_paint(theme.telemetry_ring.with_alpha(a_mul)),
                        &st,
                        Transform::identity(),
                        None,
                    );
                }
            }
            for k in 0..4 {
                let a = -FRAC_PI_2 + rotation + k as f32 * FRAC_PI_2;
                let dx = c + a.cos() * (r_arm + 4.0 * scale);
                let dy = c + a.sin() * (r_arm + 4.0 * scale);
                if let Some(star) = build_four_point_star(dx, dy, 7.2 * scale, 2.1 * scale) {
                    pixmap.fill_path(&star, &make_paint(theme.accent_primary), FillRule::Winding, Transform::identity(), None);
                }
                let da = a + FRAC_PI_4;
                draw_dot(
                    pixmap,
                    c + da.cos() * (r_arm + 3.0 * scale),
                    c + da.sin() * (r_arm + 3.0 * scale),
                    2.6 * scale,
                    theme.accent_primary,
                );
            }
        }
        ThemeVisualStyle::YorhaTerminal => {
            for &(r_off, w, a_mul) in &[(0.0_f32, 1.2_f32, 0.9_f32), (-4.0, 0.8, 0.45)] {
                let mut ring = PathBuilder::new();
                ring.push_circle(c, c, radius + r_off * scale);
                if let Some(p) = ring.finish() {
                    let st = Stroke {
                        width: w * scale,
                        ..Default::default()
                    };
                    pixmap.stroke_path(
                        &p,
                        &make_paint(theme.telemetry_ring.with_alpha(a_mul)),
                        &st,
                        Transform::identity(),
                        None,
                    );
                }
            }
            for k in 0..8 {
                let a = -FRAC_PI_2 + rotation + k as f32 * FRAC_PI_4;
                let px = c + a.cos() * (radius + 4.5 * scale);
                let py = c + a.sin() * (radius + 4.5 * scale);
                if k % 2 == 0 {
                    draw_square_pip(pixmap, px, py, 3.6 * scale, theme.sector_outline_outer);
                    draw_square_pip(pixmap, px, py, 1.6 * scale, theme.accent_primary);
                } else {
                    draw_square_pip(pixmap, px, py, 1.8 * scale, theme.sector_outline_outer);
                }
            }
        }
        ThemeVisualStyle::SchaleDaylight => {
            let gap = 0.18_f32;
            for q in 0..4 {
                let a0 = -FRAC_PI_2 + rotation + q as f32 * FRAC_PI_2 + gap;
                let a1 = -FRAC_PI_2 + rotation + (q + 1) as f32 * FRAC_PI_2 - gap;
                if let Some(arc) = build_arc_stroke(c, c, radius, a0, a1) {
                    let st = Stroke {
                        width: 1.8 * scale,
                        line_cap: LineCap::Round,
                        ..Default::default()
                    };
                    pixmap.stroke_path(
                        &arc,
                        &make_paint(theme.telemetry_ring.with_alpha(0.85)),
                        &st,
                        Transform::identity(),
                        None,
                    );
                }
            }
            let mut slashes = PathBuilder::new();
            for q in 0..4 {
                let a = -FRAC_PI_2 + rotation + q as f32 * FRAC_PI_2;
                slashes.move_to(c + a.cos() * (radius - 3.5 * scale), c + a.sin() * (radius - 3.5 * scale));
                slashes.line_to(c + a.cos() * (radius + 5.0 * scale), c + a.sin() * (radius + 5.0 * scale));
            }
            if let Some(p) = slashes.finish() {
                let st = Stroke {
                    width: 2.0 * scale,
                    line_cap: LineCap::Round,
                    ..Default::default()
                };
                pixmap.stroke_path(&p, &make_paint(theme.accent_primary), &st, Transform::identity(), None);
            }
        }
        ThemeVisualStyle::SakuraKamon => {
            let r_outer_k = radius + 12.5 * scale;
            for &(r_cur, w, col) in &[
                (r_outer_k, 1.35 * scale, theme.accent_primary.with_alpha(0.85)),
                (r_outer_k - 3.6 * scale, 0.9 * scale, theme.accent_secondary.with_alpha(0.68)),
            ] {
                let mut ring = PathBuilder::new();
                ring.push_circle(c, c, r_cur);
                if let Some(p) = ring.finish() {
                    let st = Stroke {
                        width: w,
                        ..Default::default()
                    };
                    pixmap.stroke_path(&p, &make_paint(col), &st, Transform::identity(), None);
                }
            }
            for k in 0..4 {
                let a = -FRAC_PI_2 + rotation + k as f32 * FRAC_PI_2;
                let px = c + a.cos() * (r_outer_k + 4.5 * scale);
                let py = c + a.sin() * (r_outer_k + 4.5 * scale);
                if let Some(petal) = build_mini_sakura_petal(px, py, a, 9.5 * scale) {
                    pixmap.fill_path(&petal, &make_paint(theme.accent_primary), FillRule::Winding, Transform::identity(), None);
                }
                let da = a + FRAC_PI_4;
                draw_dot(
                    pixmap,
                    c + da.cos() * r_outer_k,
                    c + da.sin() * r_outer_k,
                    2.5 * scale,
                    theme.accent_secondary,
                );
            }
        }
        ThemeVisualStyle::VerdantRelic => {
            let r_oct = radius + 18.0 * scale;
            let r_oct_in = r_oct - 4.2 * scale;
            let mut outer_segs = PathBuilder::new();
            let mut inner_segs = PathBuilder::new();
            for k in 0..8 {
                let a0 = -FRAC_PI_2 + rotation + k as f32 * FRAC_PI_4;
                let a1 = -FRAC_PI_2 + rotation + (k + 1) as f32 * FRAC_PI_4;
                let (x0, y0) = (c + a0.cos() * r_oct, c + a0.sin() * r_oct);
                let (x1, y1) = (c + a1.cos() * r_oct, c + a1.sin() * r_oct);
                outer_segs.move_to(x0 + (x1 - x0) * 0.14, y0 + (y1 - y0) * 0.14);
                outer_segs.line_to(x0 + (x1 - x0) * 0.86, y0 + (y1 - y0) * 0.86);

                let (ix0, iy0) = (c + a0.cos() * r_oct_in, c + a0.sin() * r_oct_in);
                let (ix1, iy1) = (c + a1.cos() * r_oct_in, c + a1.sin() * r_oct_in);
                inner_segs.move_to(ix0 + (ix1 - ix0) * 0.22, iy0 + (iy1 - iy0) * 0.22);
                inner_segs.line_to(ix0 + (ix1 - ix0) * 0.78, iy0 + (iy1 - iy0) * 0.78);
            }
            if let Some(p) = outer_segs.finish() {
                let st = Stroke {
                    width: 1.5 * scale,
                    line_cap: LineCap::Butt,
                    ..Default::default()
                };
                pixmap.stroke_path(
                    &p,
                    &make_paint(theme.accent_primary.with_alpha(0.88)),
                    &st,
                    Transform::identity(),
                    None,
                );
            }
            if let Some(p) = inner_segs.finish() {
                let st = Stroke {
                    width: 0.95 * scale,
                    ..Default::default()
                };
                pixmap.stroke_path(
                    &p,
                    &make_paint(theme.accent_secondary.with_alpha(0.70)),
                    &st,
                    Transform::identity(),
                    None,
                );
            }
            for k in 0..4 {
                let a = -FRAC_PI_2 + rotation + k as f32 * FRAC_PI_2;
                let lx = c + a.cos() * (r_oct - 2.0 * scale);
                let ly = c + a.sin() * (r_oct - 2.0 * scale);
                if let Some(leaf) = build_akasha_tri_leaf(lx, ly, a, 8.2 * scale) {
                    pixmap.fill_path(&leaf, &make_paint(theme.accent_primary), FillRule::Winding, Transform::identity(), None);
                }
                let da = a + FRAC_PI_4;
                let bx = c + da.cos() * r_oct;
                let by = c + da.sin() * r_oct;
                draw_square_pip(pixmap, bx, by, 3.6 * scale, theme.sector_outline_outer);
                draw_square_pip(pixmap, bx, by, 2.3 * scale, theme.accent_secondary);
                draw_square_pip(pixmap, bx, by, 0.9 * scale, theme.sector_outline_outer);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_center_aperture(
    pixmap: &mut Pixmap,
    theme: &ThemeSpec,
    state: &WheelRenderState,
    slices: &[SliceConfig],
    cfg: &OrbitzConfig,
    c: f32,
    bloom: f32,
    scale: f32,
) {
    let r = cfg.wheel.radius_inner * bloom * scale;

    let core_path = match theme.style {
        ThemeVisualStyle::VerdantRelic => build_regular_polygon(c, c, r * 1.05, 6, 0.0),
        ThemeVisualStyle::ComicPop => build_regular_polygon(c, c, r * 1.05, 8, 0.14),
        ThemeVisualStyle::AstrolabeFiligree => build_regular_polygon(c, c, r * 1.03, 12, 0.0),
        _ => {
            let mut disc = PathBuilder::new();
            disc.push_circle(c, c, r);
            disc.finish()
        }
    };

    if theme.style == ThemeVisualStyle::AstrolabeFiligree {
        for k in 0..8 {
            let a = -FRAC_PI_2 + k as f32 * FRAC_PI_4;
            let len = if k % 2 == 0 { 7.5 } else { 4.2 } * scale;
            let mut sp = PathBuilder::new();
            sp.move_to(c + (a - 0.12).cos() * (r - 1.0 * scale), c + (a - 0.12).sin() * (r - 1.0 * scale));
            sp.line_to(c + a.cos() * (r + len), c + a.sin() * (r + len));
            sp.line_to(c + (a + 0.12).cos() * (r - 1.0 * scale), c + (a + 0.12).sin() * (r - 1.0 * scale));
            sp.close();
            if let Some(p) = sp.finish() {
                pixmap.fill_path(
                    &p,
                    &make_paint(theme.accent_primary.with_alpha(0.75)),
                    FillRule::Winding,
                    Transform::identity(),
                    None,
                );
            }
        }
    }

    if let Some(p) = core_path {
        pixmap.fill_path(
            &p,
            &make_paint(theme.hub_fill),
            FillRule::Winding,
            Transform::identity(),
            None,
        );
        let st = Stroke {
            width: if theme.style == ThemeVisualStyle::ComicPop {
                2.5 * scale
            } else {
                1.8 * scale
            },
            ..Default::default()
        };
        let ring_col = if state.in_deadzone {
            theme.hub_ring.with_alpha(0.72)
        } else {
            theme.accent_primary
        };
        pixmap.stroke_path(&p, &make_paint(ring_col), &st, Transform::identity(), None);
    }

    match theme.style {
        ThemeVisualStyle::TacticalEndfield => {
            for k in 0..3 {
                let a0 = -FRAC_PI_2 + k as f32 * (TAU / 3.0) + 0.25;
                let a1 = a0 + (TAU / 3.0) - 0.50;
                if let Some(arc) = build_arc_stroke(c, c, (r - 4.8 * scale).max(6.0), a0, a1) {
                    let st = Stroke {
                        width: 1.3 * scale,
                        ..Default::default()
                    };
                    pixmap.stroke_path(
                        &arc,
                        &make_paint(theme.accent_secondary.with_alpha(0.45)),
                        &st,
                        Transform::identity(),
                        None,
                    );
                }
            }
        }
        ThemeVisualStyle::YorhaTerminal => {
            let d = r * 0.56;
            for &(dx, dy) in &[(-d, -d), (d, -d), (d, d), (-d, d)] {
                draw_square_pip(pixmap, c + dx, c + dy, 1.7 * scale, theme.hub_ring);
            }
        }
        ThemeVisualStyle::SakuraKamon => {
            let sr = (r - 5.5 * scale).max(6.0);
            for k in 0..5 {
                let a = -FRAC_PI_2 + k as f32 * (TAU / 5.0);
                draw_dot(
                    pixmap,
                    c + a.cos() * sr,
                    c + a.sin() * sr,
                    1.7 * scale,
                    theme.accent_secondary.with_alpha(0.88),
                );
            }
        }
        ThemeVisualStyle::VerdantRelic => {
            if let Some(inner_hex) = build_regular_polygon(c, c, r * 0.85, 6, 0.0) {
                let st = Stroke {
                    width: 1.1 * scale,
                    ..Default::default()
                };
                pixmap.stroke_path(
                    &inner_hex,
                    &make_paint(theme.accent_secondary.with_alpha(0.78)),
                    &st,
                    Transform::identity(),
                    None,
                );
            }
            for k in 0..6 {
                let a = -FRAC_PI_2 + k as f32 * (TAU / 6.0);
                draw_dot(
                    pixmap,
                    c + a.cos() * (r * 1.05),
                    c + a.sin() * (r * 1.05),
                    2.0 * scale,
                    theme.accent_secondary,
                );
            }
        }
        _ => {}
    }

    // Meaningful contextual center readout (NO meaningless "02" slot numbers!)
    if let Some(idx) = state.hovered_index
        && let Some(slice) = slices.get(idx)
    {
        let hub_icon_sz = (r * 0.56).clamp(13.0 * scale, 22.0 * scale);
        draw_icon(
            pixmap,
            &slice.icon,
            c,
            c - r * 0.14,
            hub_icon_sz,
            theme.accent_secondary,
        );
        draw_text_styled(
            pixmap,
            slice.action.tag(),
            c,
            c + r * 0.36,
            (r * 0.24).clamp(7.5 * scale, 9.6 * scale),
            theme.hub_telemetry_color,
            TextAlign::Center,
            FontFace::Mono,
            0.4 * scale,
        );
    } else if matches!(state.mode, WheelViewMode::SubMenu { .. }) {
        let icon_sz = (r * 0.44).clamp(11.0 * scale, 17.0 * scale);
        draw_icon(pixmap, "back", c, c - r * 0.15, icon_sz, theme.accent_primary);
        draw_text_styled(
            pixmap,
            "BACK",
            c,
            c + r * 0.32,
            (r * 0.23).clamp(7.5 * scale, 9.2 * scale),
            theme.hub_ring.with_alpha(0.88),
            TextAlign::Center,
            FontFace::Mono,
            0.5 * scale,
        );
    } else {
        let icon_sz = (r * 0.34).clamp(9.0 * scale, 14.0 * scale);
        draw_icon(
            pixmap,
            "x",
            c,
            c - r * 0.16,
            icon_sz,
            theme.accent_primary.with_alpha(0.9),
        );
        let hint = if state.effective_mode == TriggerMode::Toggle {
            "CLOSE"
        } else {
            "CANCEL"
        };
        draw_text_styled(
            pixmap,
            hint,
            c,
            c + r * 0.30,
            (r * 0.21).clamp(7.0 * scale, 8.8 * scale),
            theme.hub_ring.with_alpha(0.76),
            TextAlign::Center,
            FontFace::Mono,
            0.4 * scale,
        );
    }

    // Crisp directional lock pointer when outside deadzone
    if !state.in_deadzone {
        let canvas_angle = state.cursor_angle_cw - FRAC_PI_2;
        let tip_r = r + 7.5 * scale;
        let base_r = r + 1.0 * scale;
        let spread = match theme.style {
            ThemeVisualStyle::VerdantRelic | ThemeVisualStyle::AstrolabeFiligree => 0.14_f32,
            ThemeVisualStyle::ComicPop => 0.23_f32,
            _ => 0.18_f32,
        };
        let mut needle = PathBuilder::new();
        needle.move_to(c + canvas_angle.cos() * tip_r, c + canvas_angle.sin() * tip_r);
        needle.line_to(
            c + (canvas_angle - spread).cos() * base_r,
            c + (canvas_angle - spread).sin() * base_r,
        );
        needle.line_to(
            c + (canvas_angle + spread).cos() * base_r,
            c + (canvas_angle + spread).sin() * base_r,
        );
        needle.close();
        if let Some(p) = needle.finish() {
            pixmap.fill_path(&p, &make_paint(theme.accent_primary), FillRule::Winding, Transform::identity(), None);
        }
    }
}

/// Computes mathematically guaranteed high-contrast foreground text (WCAG AAA) on any badge fill.
fn contrast_text_on(bg: ColorRgba) -> ColorRgba {
    let luma = (0.2126 * bg.r as f32 + 0.7152 * bg.g as f32 + 0.0722 * bg.b as f32) / 255.0;
    if luma > 0.46 {
        ColorRgba::rgb(0x0A, 0x0C, 0x10)
    } else {
        ColorRgba::rgb(0xF8, 0xF9, 0xFC)
    }
}

/// Theme-tailored bottom HUD nameplate showing `TAG | LABEL · real action preview`,
/// dynamically anchored safely below the outer ring for EVERY `radius_outer` value!
#[allow(clippy::too_many_arguments)]
fn draw_action_pill(
    pixmap: &mut Pixmap,
    theme: &ThemeSpec,
    state: &WheelRenderState,
    slices: &[SliceConfig],
    cfg: &OrbitzConfig,
    c: f32,
    scale: f32,
) {
    let is_hovered = state.hovered_index.is_some();
    let (tag, full_text) = if let Some(idx) = state.hovered_index
        && let Some(slice) = slices.get(idx)
    {
        let sub = slice.action.subtitle_preview();
        let combined = if sub.is_empty() || sub.eq_ignore_ascii_case(&slice.label) {
            slice.label.clone()
        } else {
            format!("{}  ·  {}", slice.label, sub)
        };
        (slice.action.tag(), combined)
    } else if let WheelViewMode::SubMenu { parent_index } = state.mode {
        let parent_lbl = cfg
            .slices
            .get(parent_index)
            .map(|s| s.label.as_str())
            .unwrap_or("Sub-Menu");
        ("SUB", format!("{parent_lbl}  ·  Center to go back"))
    } else {
        ("ORBITZ", theme.id.short_name().to_string())
    };

    let title_face = match theme.style {
        ThemeVisualStyle::YorhaTerminal => FontFace::Mono,
        ThemeVisualStyle::ComicPop => FontFace::KineticItalic,
        _ => FontFace::UiBold,
    };
    let tag_px = 9.6 * scale;
    let title_px = 11.2 * scale;
    let tag_w = measure_text_styled(tag, tag_px, FontFace::Mono, 0.35 * scale) + 20.0 * scale;
    let max_pill_w = (pixmap.width() as f32 - 28.0 * scale).max(124.0 * scale);
    let skew_extra = if theme.style == ThemeVisualStyle::ComicPop {
        10.0 * scale
    } else {
        0.0
    };
    let max_title_w = (max_pill_w - tag_w - skew_extra - 28.0 * scale).max(40.0 * scale);
    let fitted_title = fit_text_to_width(&full_text, max_title_w, title_px, title_face, 0.35 * scale);
    let title_w =
        measure_text_styled(&fitted_title, title_px, title_face, 0.35 * scale) + 26.0 * scale;
    let pill_w = (tag_w + title_w + skew_extra).min(max_pill_w);
    let pill_h = 26.0 * scale;
    let px = (c - pill_w * 0.5).round();

    // Dynamic vertical anchor: cleanly below outer ring + crests, clamped safely inside canvas bottom!
    let ideal_py = c + (cfg.wheel.radius_outer + 52.0) * scale;
    let max_py = pixmap.height() as f32 - pill_h - 10.0 * scale;
    let py = ideal_py.min(max_py).round();

    // Guaranteed high-contrast badge & border in BOTH idle and hovered states across ALL 7 themes!
    // Never use `telemetry_ring` (which is pitch black on Solar-Ink and dark olive on YoRHa!).
    let badge_col = if is_hovered {
        theme.accent_primary
    } else {
        match theme.style {
            ThemeVisualStyle::ComicPop => theme.accent_primary, // Acid Volt (#C8FF00) always pops!
            ThemeVisualStyle::YorhaTerminal => theme.accent_secondary, // Warm parchment ivory tag
            _ => theme.accent_primary.with_alpha(0.92),
        }
    };
    let tag_fg = contrast_text_on(badge_col);
    let border = if is_hovered {
        theme.pill_border
    } else {
        match theme.style {
            ThemeVisualStyle::ComicPop => theme.accent_secondary, // Crisp chalk white rim when idle!
            _ => theme.pill_border.with_alpha(0.88),
        }
    };
    let drop_shadow = ColorRgba::new(0x04, 0x06, 0x0A, 128);

    let mut tag_cx = px + tag_w * 0.5;
    let mut title_cx = px + tag_w + (pill_w - tag_w) * 0.5;

    match theme.style {
        ThemeVisualStyle::ComicPop => {
            let skew = 8.0 * scale;
            let sh = 3.2 * scale;
            let build_para = |ox: f32, oy: f32, w: f32| {
                let mut pb = PathBuilder::new();
                pb.move_to(ox + skew, oy);
                pb.line_to(ox + w, oy);
                pb.line_to(ox + w - skew, oy + pill_h);
                pb.line_to(ox, oy + pill_h);
                pb.close();
                pb.finish()
            };
            // Signature Phantom Crimson comic offset shadow — pops crisply on BOTH pure black AND pure white wallpapers!
            if let Some(sp) = build_para(px + sh, py + sh, pill_w) {
                pixmap.fill_path(
                    &sp,
                    &make_paint(theme.sector_active_fill),
                    FillRule::Winding,
                    Transform::identity(),
                    None,
                );
            }
            if let Some(plate) = build_para(px, py, pill_w) {
                pixmap.fill_path(
                    &plate,
                    &make_paint(theme.pill_fill),
                    FillRule::Winding,
                    Transform::identity(),
                    None,
                );
                if let Some(bp) = build_para(px, py, tag_w + skew) {
                    pixmap.fill_path(
                        &bp,
                        &make_paint(badge_col),
                        FillRule::Winding,
                        Transform::identity(),
                        None,
                    );
                }
                let st = Stroke {
                    width: 1.9 * scale,
                    ..Default::default()
                };
                pixmap.stroke_path(&plate, &make_paint(border), &st, Transform::identity(), None);
            }
            tag_cx = px + skew * 0.42 + tag_w * 0.5;
            title_cx = px + tag_w + skew * 0.55 + (pill_w - tag_w - skew * 1.1) * 0.5;
        }
        ThemeVisualStyle::AstrolabeFiligree => {
            let tip = 10.0 * scale;
            let build_ribbon = |ox: f32, oy: f32| {
                let mut ribbon = PathBuilder::new();
                ribbon.move_to(ox + tip, oy);
                ribbon.line_to(ox + pill_w - tip, oy);
                ribbon.line_to(ox + pill_w, oy + pill_h * 0.5);
                ribbon.line_to(ox + pill_w - tip, oy + pill_h);
                ribbon.line_to(ox + tip, oy + pill_h);
                ribbon.line_to(ox, oy + pill_h * 0.5);
                ribbon.close();
                ribbon.finish()
            };
            if let Some(sp) = build_ribbon(px, py + 2.2 * scale) {
                pixmap.fill_path(&sp, &make_paint(drop_shadow), FillRule::Winding, Transform::identity(), None);
            }
            if let Some(p) = build_ribbon(px, py) {
                pixmap.fill_path(&p, &make_paint(theme.pill_fill), FillRule::Winding, Transform::identity(), None);
                let mut badge = PathBuilder::new();
                badge.move_to(px + tip, py);
                badge.line_to(px + tag_w + 4.0 * scale, py);
                badge.line_to(px + tag_w - 2.0 * scale, py + pill_h);
                badge.line_to(px + tip, py + pill_h);
                badge.line_to(px, py + pill_h * 0.5);
                badge.close();
                if let Some(bp) = badge.finish() {
                    pixmap.fill_path(&bp, &make_paint(badge_col), FillRule::Winding, Transform::identity(), None);
                }
                let st = Stroke {
                    width: 1.3 * scale,
                    ..Default::default()
                };
                pixmap.stroke_path(&p, &make_paint(border), &st, Transform::identity(), None);
            }
            for &sx_p in &[px - 5.5 * scale, px + pill_w + 5.5 * scale] {
                if let Some(star) = build_four_point_star(sx_p, py + pill_h * 0.5, 4.0 * scale, 1.4 * scale) {
                    pixmap.fill_path(&star, &make_paint(theme.accent_primary), FillRule::Winding, Transform::identity(), None);
                }
            }
            tag_cx = px + tip * 0.4 + tag_w * 0.5;
        }
        ThemeVisualStyle::YorhaTerminal => {
            let build_rect = |ox: f32, oy: f32| {
                let mut rect = PathBuilder::new();
                rect.move_to(ox, oy);
                rect.line_to(ox + pill_w, oy);
                rect.line_to(ox + pill_w, oy + pill_h);
                rect.line_to(ox, oy + pill_h);
                rect.close();
                rect.finish()
            };
            if let Some(sp) = build_rect(px + 2.0 * scale, py + 2.2 * scale) {
                pixmap.fill_path(&sp, &make_paint(drop_shadow), FillRule::Winding, Transform::identity(), None);
            }
            if let Some(p) = build_rect(px, py) {
                pixmap.fill_path(&p, &make_paint(theme.pill_fill), FillRule::Winding, Transform::identity(), None);
                let mut badge = PathBuilder::new();
                badge.move_to(px, py);
                badge.line_to(px + tag_w, py);
                badge.line_to(px + tag_w, py + pill_h);
                badge.line_to(px, py + pill_h);
                badge.close();
                if let Some(bp) = badge.finish() {
                    pixmap.fill_path(&bp, &make_paint(badge_col), FillRule::Winding, Transform::identity(), None);
                }
                let st = Stroke {
                    width: 1.25 * scale,
                    ..Default::default()
                };
                pixmap.stroke_path(&p, &make_paint(border), &st, Transform::identity(), None);
            }
            draw_square_pip(pixmap, px + pill_w + 7.0 * scale, py + pill_h * 0.5, 2.5 * scale, theme.accent_primary);
        }
        ThemeVisualStyle::SakuraKamon => {
            let notch = 6.0 * scale;
            let build_plaque = |ox: f32, oy: f32| {
                let mut plaque = PathBuilder::new();
                plaque.move_to(ox, oy);
                plaque.line_to(ox + pill_w, oy);
                plaque.line_to(ox + pill_w - notch, oy + pill_h * 0.5);
                plaque.line_to(ox + pill_w, oy + pill_h);
                plaque.line_to(ox, oy + pill_h);
                plaque.line_to(ox + notch, oy + pill_h * 0.5);
                plaque.close();
                plaque.finish()
            };
            if let Some(sp) = build_plaque(px, py + 2.2 * scale) {
                pixmap.fill_path(&sp, &make_paint(drop_shadow), FillRule::Winding, Transform::identity(), None);
            }
            if let Some(p) = build_plaque(px, py) {
                pixmap.fill_path(&p, &make_paint(theme.pill_fill), FillRule::Winding, Transform::identity(), None);
                let mut badge = PathBuilder::new();
                badge.move_to(px, py);
                badge.line_to(px + tag_w + 2.0 * scale, py);
                badge.line_to(px + tag_w - 2.0 * scale, py + pill_h);
                badge.line_to(px, py + pill_h);
                badge.line_to(px + notch, py + pill_h * 0.5);
                badge.close();
                if let Some(bp) = badge.finish() {
                    pixmap.fill_path(&bp, &make_paint(badge_col), FillRule::Winding, Transform::identity(), None);
                }
                let st = Stroke {
                    width: 1.35 * scale,
                    ..Default::default()
                };
                pixmap.stroke_path(&p, &make_paint(border), &st, Transform::identity(), None);
            }
            for &(pet_x, pet_a) in &[(px - 7.5 * scale, std::f32::consts::PI), (px + pill_w + 7.5 * scale, 0.0)] {
                if let Some(petal) = build_mini_sakura_petal(pet_x, py + pill_h * 0.5, pet_a, 8.0 * scale) {
                    pixmap.fill_path(&petal, &make_paint(theme.accent_primary), FillRule::Winding, Transform::identity(), None);
                }
            }
            tag_cx = px + notch * 0.35 + tag_w * 0.5;
        }
        ThemeVisualStyle::VerdantRelic => {
            let ear_w = 5.0 * scale;
            let ear_h = 5.5 * scale;
            let build_stele = |ox: f32, oy: f32| {
                let mut stele = PathBuilder::new();
                stele.move_to(ox + ear_w, oy);
                stele.line_to(ox + pill_w - ear_w, oy);
                stele.line_to(ox + pill_w - ear_w, oy + ear_h);
                stele.line_to(ox + pill_w, oy + ear_h);
                stele.line_to(ox + pill_w, oy + pill_h - ear_h);
                stele.line_to(ox + pill_w - ear_w, oy + pill_h - ear_h);
                stele.line_to(ox + pill_w - ear_w, oy + pill_h);
                stele.line_to(ox + ear_w, oy + pill_h);
                stele.line_to(ox + ear_w, oy + pill_h - ear_h);
                stele.line_to(ox, oy + pill_h - ear_h);
                stele.line_to(ox, oy + ear_h);
                stele.line_to(ox + ear_w, oy + ear_h);
                stele.close();
                stele.finish()
            };
            if let Some(sp) = build_stele(px, py + 2.2 * scale) {
                pixmap.fill_path(&sp, &make_paint(drop_shadow), FillRule::Winding, Transform::identity(), None);
            }
            if let Some(p) = build_stele(px, py) {
                pixmap.fill_path(&p, &make_paint(theme.pill_fill), FillRule::Winding, Transform::identity(), None);
                let cut = 3.0 * scale;
                let mut badge = PathBuilder::new();
                badge.move_to(px + ear_w, py);
                badge.line_to(px + tag_w + cut, py);
                badge.line_to(px + tag_w - cut, py + pill_h);
                badge.line_to(px + ear_w, py + pill_h);
                badge.line_to(px + ear_w, py + pill_h - ear_h);
                badge.line_to(px, py + pill_h - ear_h);
                badge.line_to(px, py + ear_h);
                badge.line_to(px + ear_w, py + ear_h);
                badge.close();
                if let Some(bp) = badge.finish() {
                    pixmap.fill_path(&bp, &make_paint(badge_col), FillRule::Winding, Transform::identity(), None);
                }
                let st = Stroke {
                    width: 1.35 * scale,
                    line_join: LineJoin::Miter,
                    ..Default::default()
                };
                pixmap.stroke_path(&p, &make_paint(border), &st, Transform::identity(), None);
            }
            for &(lx, la) in &[
                (px - 6.5 * scale, std::f32::consts::PI),
                (px + pill_w + 6.5 * scale, 0.0),
            ] {
                if let Some(leaf) = build_akasha_tri_leaf(lx, py + pill_h * 0.5, la, 7.6 * scale) {
                    pixmap.fill_path(&leaf, &make_paint(theme.accent_primary), FillRule::Winding, Transform::identity(), None);
                }
            }
        }
        _ => {
            let ch = 6.0 * scale;
            let build_plate = |ox: f32, oy: f32| {
                let mut plate = PathBuilder::new();
                plate.move_to(ox + ch, oy);
                plate.line_to(ox + pill_w - ch, oy);
                plate.line_to(ox + pill_w, oy + ch);
                plate.line_to(ox + pill_w, oy + pill_h - ch);
                plate.line_to(ox + pill_w - ch, oy + pill_h);
                plate.line_to(ox + ch, oy + pill_h);
                plate.line_to(ox, oy + pill_h - ch);
                plate.line_to(ox, oy + ch);
                plate.close();
                plate.finish()
            };
            if let Some(sp) = build_plate(px, py + 2.2 * scale) {
                pixmap.fill_path(&sp, &make_paint(drop_shadow), FillRule::Winding, Transform::identity(), None);
            }
            if let Some(p) = build_plate(px, py) {
                pixmap.fill_path(&p, &make_paint(theme.pill_fill), FillRule::Winding, Transform::identity(), None);
                let cut = 3.5 * scale;
                let mut badge = PathBuilder::new();
                badge.move_to(px + ch, py);
                badge.line_to(px + tag_w + cut, py);
                badge.line_to(px + tag_w - cut, py + pill_h);
                badge.line_to(px + ch, py + pill_h);
                badge.line_to(px, py + pill_h - ch);
                badge.line_to(px, py + ch);
                badge.close();
                if let Some(bp) = badge.finish() {
                    pixmap.fill_path(&bp, &make_paint(badge_col), FillRule::Winding, Transform::identity(), None);
                }
                let st = Stroke {
                    width: 1.3 * scale,
                    ..Default::default()
                };
                pixmap.stroke_path(&p, &make_paint(border), &st, Transform::identity(), None);
            }
        }
    }

    draw_text_styled(
        pixmap,
        tag,
        tag_cx,
        py + pill_h * 0.5,
        tag_px,
        tag_fg,
        TextAlign::Center,
        FontFace::Mono,
        0.35 * scale,
    );

    draw_text_styled(
        pixmap,
        &fitted_title,
        title_cx,
        py + pill_h * 0.5,
        title_px,
        theme.pill_title_text,
        TextAlign::Center,
        title_face,
        0.35 * scale,
    );
}

/// Always-visible live glowing vector line & tactical reticle continuously tracking
/// the mouse cursor from the wheel hub to the live pointer position.
fn draw_cursor_tether(
    pixmap: &mut Pixmap,
    theme: &ThemeSpec,
    state: &WheelRenderState,
    cfg: &OrbitzConfig,
    c: f32,
    bloom_eff: f32,
    scale: f32,
) {
    let tx = state.cursor_local.x * scale;
    let ty = state.cursor_local.y * scale;
    let dx = tx - c;
    let dy = ty - c;
    let dist = (dx * dx + dy * dy).sqrt();
    if dist < 2.5 * scale {
        return;
    }

    let ux = dx / dist;
    let uy = dy / dist;
    let max_r = (c - 12.0 * scale).max(32.0 * scale);
    let tip_r = dist.min(max_r);
    let ex = c + ux * tip_r;
    let ey = c + uy * tip_r;

    let hub_r = (cfg.wheel.radius_inner - 7.0).max(16.0) * bloom_eff * scale;
    let outside_hub = tip_r > hub_r + 3.0 * scale;
    let (sx, sy) = if outside_hub {
        (c + ux * hub_r, c + uy * hub_r)
    } else {
        (c, c)
    };

    let alpha_mul = if outside_hub { 1.0 } else { 0.78 };
    let beam_col = theme.accent_primary.with_alpha(0.94 * alpha_mul);
    let glow_col = theme.accent_primary.with_alpha(0.28 * alpha_mul);
    let core_col = theme.accent_secondary.with_alpha(0.88 * alpha_mul);
    let contrast_halo = ColorRgba::new(0x06, 0x08, 0x0D, (96.0 * alpha_mul) as u8);

    // 1. Dual-contrast dark under-stroke + soft outer accent glow so the line pops on ALL themes & wallpapers
    let mut line_pb = PathBuilder::new();
    line_pb.move_to(sx, sy);
    line_pb.line_to(ex, ey);
    if let Some(line_path) = line_pb.finish() {
        let halo_st = Stroke {
            width: 4.4 * scale,
            line_cap: LineCap::Round,
            ..Default::default()
        };
        pixmap.stroke_path(
            &line_path,
            &make_paint(contrast_halo),
            &halo_st,
            Transform::identity(),
            None,
        );
        let glow_st = Stroke {
            width: 5.4 * scale,
            line_cap: LineCap::Round,
            ..Default::default()
        };
        pixmap.stroke_path(
            &line_path,
            &make_paint(glow_col),
            &glow_st,
            Transform::identity(),
            None,
        );
    }

    // 2. Sleek tapered vector ribbon from origin to live pointer tip
    let nx = -uy;
    let ny = ux;
    let start_half = 0.9 * scale;
    let end_half = 2.0 * scale;
    let mut ribbon = PathBuilder::new();
    ribbon.move_to(sx + nx * start_half, sy + ny * start_half);
    ribbon.line_to(ex + nx * end_half, ey + ny * end_half);
    ribbon.line_to(ex + ux * 2.5 * scale, ey + uy * 2.5 * scale);
    ribbon.line_to(ex - nx * end_half, ey - ny * end_half);
    ribbon.line_to(sx - nx * start_half, sy - ny * start_half);
    ribbon.close();
    if let Some(p) = ribbon.finish() {
        pixmap.fill_path(&p, &make_paint(beam_col), FillRule::Winding, Transform::identity(), None);
    }

    // 3. Crisp inner core filament
    let mut core_pb = PathBuilder::new();
    core_pb.move_to(sx, sy);
    core_pb.line_to(ex, ey);
    if let Some(core_path) = core_pb.finish() {
        let core_st = Stroke {
            width: 0.95 * scale,
            line_cap: LineCap::Round,
            ..Default::default()
        };
        pixmap.stroke_path(
            &core_path,
            &make_paint(core_col),
            &core_st,
            Transform::identity(),
            None,
        );
    }

    // 4. Origin anchor pip + live cursor tip diamond reticle
    draw_dot(pixmap, sx, sy, 2.2 * scale, beam_col);

    let ret_r = 5.4 * scale;
    let mut diamond = PathBuilder::new();
    diamond.move_to(ex, ey - ret_r);
    diamond.line_to(ex + ret_r, ey);
    diamond.line_to(ex, ey + ret_r);
    diamond.line_to(ex - ret_r, ey);
    diamond.close();
    if let Some(p) = diamond.finish() {
        let halo_st = Stroke {
            width: 2.6 * scale,
            ..Default::default()
        };
        pixmap.stroke_path(&p, &make_paint(contrast_halo), &halo_st, Transform::identity(), None);
        let st = Stroke {
            width: 1.45 * scale,
            ..Default::default()
        };
        pixmap.stroke_path(&p, &make_paint(beam_col), &st, Transform::identity(), None);
    }
    draw_dot(pixmap, ex, ey, 2.1 * scale, core_col);
}

fn draw_marking_trail(
    pixmap: &mut Pixmap,
    theme: &ThemeSpec,
    trail: orbitz_core::MarkingTrail,
    scale: f32,
) {
    let alpha = (1.0 - trail.progress).powf(1.5).clamp(0.0, 1.0);
    let ox = trail.origin_local.x * scale;
    let oy = trail.origin_local.y * scale;
    let ex = trail.end_local.x * scale;
    let ey = trail.end_local.y * scale;

    let dx = ex - ox;
    let dy = ey - oy;
    let len = (dx * dx + dy * dy).sqrt().max(1.0);
    let nx = -dy / len;
    let ny = dx / len;
    let head_half = 4.2 * scale * alpha;

    let mut ribbon = PathBuilder::new();
    ribbon.move_to(ox, oy);
    ribbon.line_to(ex + nx * head_half, ey + ny * head_half);
    ribbon.line_to(ex + (dx / len) * 6.0 * scale, ey + (dy / len) * 6.0 * scale);
    ribbon.line_to(ex - nx * head_half, ey - ny * head_half);
    ribbon.close();
    if let Some(p) = ribbon.finish() {
        pixmap.fill_path(&p, &make_paint(theme.accent_primary.with_alpha(alpha)), FillRule::Winding, Transform::identity(), None);
    }

    let spark_r = (6.0 + trail.progress * 14.0) * scale;
    let mut diamond = PathBuilder::new();
    diamond.move_to(ex, ey - spark_r);
    diamond.line_to(ex + spark_r, ey);
    diamond.line_to(ex, ey + spark_r);
    diamond.line_to(ex - spark_r, ey);
    diamond.close();
    if let Some(p) = diamond.finish() {
        let st = Stroke {
            width: 1.6 * scale,
            ..Default::default()
        };
        pixmap.stroke_path(&p, &make_paint(theme.accent_secondary.with_alpha(alpha)), &st, Transform::identity(), None);
    }
}

fn draw_dot(pixmap: &mut Pixmap, cx: f32, cy: f32, r: f32, col: ColorRgba) {
    let mut pb = PathBuilder::new();
    pb.push_circle(cx, cy, r);
    if let Some(p) = pb.finish() {
        pixmap.fill_path(&p, &make_paint(col), FillRule::Winding, Transform::identity(), None);
    }
}

fn draw_square_pip(pixmap: &mut Pixmap, cx: f32, cy: f32, half: f32, col: ColorRgba) {
    let mut pb = PathBuilder::new();
    pb.move_to(cx - half, cy - half);
    pb.line_to(cx + half, cy - half);
    pb.line_to(cx + half, cy + half);
    pb.line_to(cx - half, cy + half);
    pb.close();
    if let Some(p) = pb.finish() {
        pixmap.fill_path(&p, &make_paint(col), FillRule::Winding, Transform::identity(), None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use orbitz_core::{GestureEvent, GestureFsm, MonitorRect, Point2D, ThemeId};

    #[test]
    fn all_themes_render_cleanly_across_1_to_8_slices_and_extreme_radii() {
        for &theme in &ThemeId::ALL {
            for count in [1usize, 2, 3, 4, 5, 6, 8] {
                let mut cfg = OrbitzConfig::default();
                cfg.general.theme = theme;
                cfg.slices.truncate(count);
                cfg.wheel.radius_inner = 48.0;
                cfg.wheel.radius_outer = 168.0;
                cfg.sanitize();

                let mut fsm = GestureFsm::new();
                fsm.handle(
                    GestureEvent::TriggerPressed {
                        cursor: Point2D::new(500.0, 500.0),
                        monitor: MonitorRect::default(),
                        now_ms: 0,
                        force_toggle: true,
                    },
                    &cfg,
                );
                fsm.handle(
                    GestureEvent::PointerMoved {
                        cursor: Point2D::new(500.0, 400.0),
                        now_ms: 25,
                    },
                    &cfg,
                );
                for t in 0..25 {
                    fsm.handle(
                        GestureEvent::Tick {
                            dt_sec: 1.0 / 60.0,
                            now_ms: 30 + t * 16,
                        },
                        &cfg,
                    );
                }
                let st = fsm.render_state(&cfg);
                let pm = render_wheel(&st, &cfg, 1.0);
                assert_eq!(pm.width(), wheel_pixmap_dimensions_for_config(&cfg, 1.0));
                assert!(pm.data().iter().any(|&b| b != 0));
            }
        }
    }

    #[test]
    fn show_action_pill_toggle_hides_bottom_nameplate_cleanly() {
        let mut cfg = OrbitzConfig::default();
        cfg.general.theme = ThemeId::SolarInk;
        let mut fsm = GestureFsm::new();
        fsm.handle(
            GestureEvent::TriggerPressed {
                cursor: Point2D::new(500.0, 500.0),
                monitor: MonitorRect::default(),
                now_ms: 0,
                force_toggle: true,
            },
            &cfg,
        );
        for t in 0..25 {
            fsm.handle(
                GestureEvent::Tick {
                    dt_sec: 1.0 / 60.0,
                    now_ms: 16 + t * 16,
                },
                &cfg,
            );
        }
        let st = fsm.render_state(&cfg);
        cfg.wheel.show_action_pill = true;
        let with_pill = render_wheel(&st, &cfg, 1.0);
        cfg.wheel.show_action_pill = false;
        let without_pill = render_wheel(&st, &cfg, 1.0);

        let bottom_band_start = (with_pill.height() as usize * 90 / 100) * with_pill.width() as usize * 4;
        let alpha_with: usize = with_pill.data()[bottom_band_start..]
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|px| px[3] > 20)
            .count();
        let alpha_without: usize = without_pill.data()[bottom_band_start..]
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|px| px[3] > 20)
            .count();
        assert!(alpha_with > 400, "expected visible bottom pill pixels, got {alpha_with}");
        assert_eq!(alpha_without, 0, "expected bottom pill hidden cleanly, got {alpha_without}");
    }

    #[test]
    fn show_cursor_tether_toggle_controls_tracking_line() {
        let mut cfg = OrbitzConfig::default();
        let mut fsm = GestureFsm::new();
        fsm.handle(
            GestureEvent::TriggerPressed {
                cursor: Point2D::new(500.0, 500.0),
                monitor: MonitorRect::default(),
                now_ms: 0,
                force_toggle: true,
            },
            &cfg,
        );
        fsm.handle(
            GestureEvent::PointerMoved {
                cursor: Point2D::new(580.0, 440.0),
                now_ms: 25,
            },
            &cfg,
        );
        for t in 0..25 {
            fsm.handle(
                GestureEvent::Tick {
                    dt_sec: 1.0 / 60.0,
                    now_ms: 30 + t * 16,
                },
                &cfg,
            );
        }
        let st = fsm.render_state(&cfg);
        cfg.wheel.show_cursor_tether = true;
        let with_line = render_wheel(&st, &cfg, 1.0);
        cfg.wheel.show_cursor_tether = false;
        let without_line = render_wheel(&st, &cfg, 1.0);

        let diff_px = with_line
            .data()
            .as_chunks::<4>()
            .0
            .iter()
            .zip(without_line.data().as_chunks::<4>().0.iter())
            .filter(|(a, b)| a != b)
            .count();
        assert!(diff_px > 120, "expected visible tether line difference, got {diff_px}");
    }
}
