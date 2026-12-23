use crate::font::{FontFace, TextAlign, draw_text_styled, measure_text_styled};
use crate::icons::draw_icon;
use crate::make_paint;
use crate::wheel_shapes::{
    build_akasha_tri_leaf, build_arc_stroke, build_chamfered_arc_wedge, build_four_point_star,
    build_mini_sakura_petal, build_regular_polygon, build_theme_sector_path,
};
use orbitz_core::fsm::{WHEEL_HALF_EXTENT, WHEEL_SURFACE_LOGICAL_SIZE, WheelRenderState, WheelViewMode};
use orbitz_core::geometry::sector_arc_bounds_canvas;
use orbitz_core::{ColorRgba, OrbitzConfig, ThemeSpec, ThemeVisualStyle};
use std::collections::hash_map::DefaultHasher;
use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, TAU};
use std::hash::{Hash, Hasher};
use std::sync::{Mutex, OnceLock};
use tiny_skia::{
    Color, FillRule, LineCap, LineJoin, PathBuilder, Pixmap, Stroke, Transform,
};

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

fn hash_slices(cfg: &OrbitzConfig) -> u64 {
    let mut h = DefaultHasher::new();
    cfg.slices.len().hash(&mut h);
    for sl in &cfg.slices {
        sl.label.hash(&mut h);
        sl.icon.hash(&mut h);
    }
    h.finish()
}

/// Returns the required physical pixel side length for the compact radial wheel surface.
pub fn wheel_pixmap_dimensions(dpi_scale: f32) -> u32 {
    let scale = dpi_scale.clamp(1.0, 3.0);
    (WHEEL_SURFACE_LOGICAL_SIZE * scale).round() as u32
}

/// Renders the clean, HD Orbitz Radial Wheel into a newly allocated `Pixmap`.
pub fn render_wheel(state: &WheelRenderState, cfg: &OrbitzConfig, dpi_scale: f32) -> Pixmap {
    let px_size = wheel_pixmap_dimensions(dpi_scale);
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

    let scale = dpi_scale.clamp(1.0, 3.0);
    let theme = ThemeSpec::from_id(cfg.general.theme);
    let c = WHEEL_HALF_EXTENT * scale;

    if state.mode == WheelViewMode::MarkingTrailOnly {
        pixmap.fill(Color::TRANSPARENT);
        if let Some(trail) = state.marking_trail {
            draw_marking_trail(pixmap, &theme, trail, scale);
        }
        return;
    }

    let bloom = state.bloom_progress.clamp(0.05, 1.15);

    let label_face = match theme.style {
        ThemeVisualStyle::ComicPop => FontFace::KineticItalic,
        ThemeVisualStyle::YorhaTerminal => FontFace::Mono,
        _ => FontFace::UiBold,
    };
    let slices = &cfg.slices;
    let count = slices.len();

    // Fast static-layer cache once bloom is effectively settled (~1.0): caches backdrop + all
    // non-moving idle sectors so active hover/spring frames only redraw 1-2 dynamic sectors!
    let can_cache = (bloom - 1.0).abs() < 0.01 && pixmap.width() == pixmap.height();
    let bloom_eff = if can_cache { 1.0 } else { bloom };
    let r_inner = (cfg.wheel.radius_inner + 10.0) * bloom_eff * scale;
    let r_outer = cfg.wheel.radius_outer * bloom_eff * scale;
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
            slices_hash: hash_slices(cfg),
        };
        let lock = STATIC_WHEEL_CACHE.get_or_init(|| Mutex::new(None));
        if let Ok(mut guard) = lock.lock() {
            let hit = guard.as_ref().map(|c| c.key == key).unwrap_or(false);
            if !hit
                && let Some(mut base_pm) = Pixmap::new(pixmap.width(), pixmap.height())
            {
                draw_theme_backdrop(&mut base_pm, &theme, c, r_inner, r_outer, bloom_eff, scale);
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
                            scale,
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
        draw_theme_backdrop(pixmap, &theme, c, r_inner, r_outer, bloom_eff, scale);
    }

    // 1. Theme-signature outer frame / compass (rotates smoothly with compass inertia)
    if cfg.wheel.show_telemetry_ring {
        draw_telemetry_compass(
            pixmap,
            &theme,
            c,
            (cfg.wheel.radius_outer + 15.0) * bloom_eff * scale,
            state.compass_angle_rad,
            scale,
        );
    }

    // 2. Dynamic (moving/hovered) sectors — or all sectors during bloom intro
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
            scale,
        );
    }

    // 3. Theme-signature Center Optical Aperture Hub
    draw_center_aperture(pixmap, &theme, state, cfg, c, bloom_eff, scale);

    // 4. Theme-signature Bottom Action Nameplate Pill
    draw_action_pill(pixmap, &theme, state, cfg, c, scale);
}

#[allow(clippy::too_many_arguments)]
fn draw_sector(
    pixmap: &mut Pixmap,
    theme: &ThemeSpec,
    slice: &orbitz_core::SliceConfig,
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
    let offset = detach_t * theme.active_detach_px * scale;
    let sx = c + mid.cos() * offset;
    let sy = c + mid.sin() * offset;

    // Theme-specific directional drop shadow
    if theme.ink_offset_shadow {
        // Persona 5 / ZZZ bold hard comic-ink drop shadow!
        let shadow_off = (4.2 + detach_t * 2.8) * scale;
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
    } else if theme.style == ThemeVisualStyle::SchaleDaylight {
        // Preserved untouched for Schale!
        let shadow_off = (2.0 + detach_t * 1.6) * scale;
        if let Some(shadow_path) = build_chamfered_arc_wedge(
            sx + shadow_off * 0.55,
            sy + shadow_off,
            r_inner,
            r_outer,
            a0,
            a1,
            theme.chamfer_px * scale,
        ) {
            pixmap.fill_path(
                &shadow_path,
                &make_paint(ColorRgba::new(0x10, 0x24, 0x42, 58)),
                FillRule::Winding,
                Transform::identity(),
                None,
            );
        }
    } else if theme.style == ThemeVisualStyle::YorhaTerminal {
        // Subtle architectural parchment elevation shadow
        let sh = (1.8 + detach_t * 1.4) * scale;
        if let Some(shadow_path) = build_theme_sector_path(
            theme.style,
            sx + sh * 0.6,
            sy + sh,
            r_inner,
            r_outer,
            a0,
            a1,
            0.0,
            i,
        ) {
            pixmap.fill_path(
                &shadow_path,
                &make_paint(ColorRgba::new(0x20, 0x1D, 0x17, 68)),
                FillRule::Winding,
                Transform::identity(),
                None,
            );
        }
    }

    // Main theme-specific sector silhouette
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
        let fill_col = if is_hovered {
            theme.sector_active_fill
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

        // Theme-specific interior micro-craft (zero clutter, pure character!)
        match theme.style {
            ThemeVisualStyle::TacticalEndfield => {
                // Endfield recessed industrial top flange line + tiny corner rivet dot
                if let Some(flange) =
                    build_arc_stroke(sx, sy, r_outer - 5.5 * scale, a0 + 0.14, a1 - 0.08)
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
                let riv_a = a1 - 0.08;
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
                // Persona 5 / ZZZ retro halftone dot cluster tucked into active crimson shard!
                if is_hovered {
                    let dot_col = ColorRgba::new(0x0A, 0x0A, 0x0D, 65);
                    for row in 0..2 {
                        for col_i in 0..3 {
                            let da = a0 + 0.12 + col_i as f32 * 0.075;
                            let dr = r_outer - (8.0 + row as f32 * 5.2) * scale;
                            draw_dot(
                                pixmap,
                                sx + da.cos() * dr,
                                sy + da.sin() * dr,
                                (1.8 - row as f32 * 0.4) * scale,
                                dot_col,
                            );
                        }
                    }
                }
            }
            ThemeVisualStyle::AstrolabeFiligree => {
                // Star Rail / Metaphor delicate inset antique-brass filigree contour + apex diamond pip!
                if let Some(inner_arch) =
                    build_arc_stroke(sx, sy, r_outer * 0.89, a0 + 0.06, a1 - 0.06)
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
                let pip_r = r_outer * 0.985;
                if let Some(star) = build_four_point_star(
                    sx + mid.cos() * pip_r,
                    sy + mid.sin() * pip_r,
                    3.2 * scale,
                    1.2 * scale,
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
                // NieR: Automata double hairline rule + iconic 3-square mosaic micro-bar!
                let rule_col = if is_hovered {
                    theme.accent_secondary.with_alpha(0.38)
                } else {
                    theme.sector_outline_inner.with_alpha(0.55)
                };
                let st = Stroke {
                    width: 0.9 * scale,
                    ..Default::default()
                };
                if let Some(top_rule) =
                    build_arc_stroke(sx, sy, r_outer - 5.2 * scale, a0 + 0.04, a1 - 0.04)
                {
                    pixmap.stroke_path(
                        &top_rule,
                        &make_paint(rule_col),
                        &st,
                        Transform::identity(),
                        None,
                    );
                }
                if let Some(bot_rule) =
                    build_arc_stroke(sx, sy, r_inner + 4.5 * scale, a0 + 0.05, a1 - 0.05)
                {
                    pixmap.stroke_path(
                        &bot_rule,
                        &make_paint(rule_col.with_alpha(0.65)),
                        &st,
                        Transform::identity(),
                        None,
                    );
                }
                // Iconic YoRHa 3-square mosaic tick at outer midpoint
                let m_r = r_outer - 10.5 * scale;
                for off_k in [-1i32, 0, 1] {
                    let ma = mid + off_k as f32 * 0.055;
                    let col = if is_hovered {
                        if off_k == 0 {
                            theme.accent_primary
                        } else {
                            theme.accent_secondary.with_alpha(0.75)
                        }
                    } else {
                        theme.sector_outline_outer.with_alpha(if off_k == 0 { 0.72 } else { 0.35 })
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
                // Japanese Maki-e gold-leaf inner stem arc + twin lobe dewdrop pips (zero text interference!)
                let span = a1 - a0;
                if let Some(stem_arc) =
                    build_arc_stroke(sx, sy, r_inner + 5.5 * scale, a0 + span * 0.16, a1 - span * 0.16)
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
                for &da in &[-span * 0.21, span * 0.21] {
                    let la = mid + da;
                    let lr = r_outer * 0.945;
                    draw_dot(
                        pixmap,
                        sx + la.cos() * lr,
                        sy + la.sin() * lr,
                        1.55 * scale,
                        if is_hovered {
                            theme.accent_secondary
                        } else {
                            theme.accent_primary.with_alpha(0.70)
                        },
                    );
                }
            }
            ThemeVisualStyle::VerdantRelic => {
                // Active Akasha neural conduit beam plugging the hovered jade crystal straight into the hex core!
                if detach_t > 0.05 {
                    let r_beam0 = r_inner + 1.5 * scale;
                    let r_beam1 = r_inner + (r_outer - r_inner) * 0.065;
                    let mut beam = PathBuilder::new();
                    beam.move_to(c + mid.cos() * r_beam0, c + mid.sin() * r_beam0);
                    beam.line_to(sx + mid.cos() * r_beam1, sy + mid.sin() * r_beam1);
                    if let Some(bp) = beam.finish() {
                        let st_glow = Stroke {
                            width: 4.0 * scale,
                            line_cap: LineCap::Round,
                            ..Default::default()
                        };
                        pixmap.stroke_path(
                            &bp,
                            &make_paint(theme.accent_primary.with_alpha(0.55 * detach_t)),
                            &st_glow,
                            Transform::identity(),
                            None,
                        );
                        let st_core = Stroke {
                            width: 1.8 * scale,
                            line_cap: LineCap::Round,
                            ..Default::default()
                        };
                        pixmap.stroke_path(
                            &bp,
                            &make_paint(theme.sector_active_fill.with_alpha(0.95 * detach_t)),
                            &st_core,
                            Transform::identity(),
                            None,
                        );
                    }
                }
                // Sumeru Akasha / Zonai etched geometric crown chevron parallel to the faceted spire roof!
                let span = a1 - a0;
                let r_c0 = r_outer * 0.935;
                let r_c1 = r_outer * 0.992;
                let mut chev = PathBuilder::new();
                chev.move_to(sx + (mid - span * 0.22).cos() * r_c0, sy + (mid - span * 0.22).sin() * r_c0);
                chev.line_to(sx + mid.cos() * r_c1, sy + mid.sin() * r_c1);
                chev.line_to(sx + (mid + span * 0.22).cos() * r_c0, sy + (mid + span * 0.22).sin() * r_c0);
                if let Some(p) = chev.finish() {
                    let col = if is_hovered {
                        ColorRgba::new(0x0B, 0x52, 0x3C, 170)
                    } else {
                        theme.accent_secondary.with_alpha(0.75)
                    };
                    let st = Stroke {
                        width: 1.15 * scale,
                        line_join: LineJoin::Miter,
                        ..Default::default()
                    };
                    pixmap.stroke_path(&p, &make_paint(col), &st, Transform::identity(), None);
                }
                // Luminous diamond core rune nestled into the pointed inner crystal tail
                let br = r_inner + (r_outer - r_inner) * 0.145;
                if let Some(rune) = build_four_point_star(
                    sx + mid.cos() * br,
                    sy + mid.sin() * br,
                    3.2 * scale,
                    1.35 * scale,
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

        // Crisp signature border stroke
        let stroke_w = if is_hovered {
            (theme.border_width + 0.45) * scale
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
        let border_color = if is_hovered {
            if theme.style == ThemeVisualStyle::SakuraKamon {
                theme.accent_secondary
            } else {
                theme.accent_primary
            }
        } else if theme.is_light_surface {
            theme.sector_outline_outer
        } else {
            theme.sector_outline_inner
        };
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
            detach_t.clamp(0.0, 1.0),
            scale,
        );
    }

    // Optical center for icon + label inside the sector
    let compact = count >= 7;
    let content_r = r_inner + (r_outer - r_inner) * 0.50;
    let ix = sx + mid.cos() * content_r;
    let iy = sy + mid.sin() * content_r;

    let fg = if is_hovered {
        theme.sector_active_text
    } else {
        theme.text_primary
    };

    draw_icon(
        pixmap,
        &slice.icon,
        ix,
        iy - if compact { 8.5 } else { 10.0 } * scale,
        if compact { 18.5 } else { 21.0 } * scale,
        fg,
    );

    let short_label = truncate_str_chars(&slice.label, 10);
    draw_text_styled(
        pixmap,
        short_label,
        ix,
        iy + if compact { 11.5 } else { 13.0 } * scale,
        if compact { 9.5 } else { 10.8 } * scale,
        fg,
        TextAlign::Center,
        label_face,
        if compact { 0.18 } else { 0.32 } * scale,
    );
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
    match theme.style {
        ThemeVisualStyle::TacticalEndfield => {
            // Endfield Gestalt locking L-brackets clamping the active industrial plate!
            let strip_r = r_outer + 5.0 * scale;
            if let Some(arc) = build_arc_stroke(sx, sy, strip_r, a0 + 0.08, a1 - 0.08) {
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
            for &edge_a in &[a0 + 0.04, a1 - 0.04] {
                ticks.move_to(
                    sx + edge_a.cos() * (r_outer + 1.0 * scale),
                    sy + edge_a.sin() * (r_outer + 1.0 * scale),
                );
                ticks.line_to(
                    sx + edge_a.cos() * (r_outer + 9.5 * scale),
                    sy + edge_a.sin() * (r_outer + 9.5 * scale),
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
            // Persona 5 / ZZZ explosive Acid-Volt lightning slash + comic spark!
            let mid = (a0 + a1) * 0.5;
            let mut slash = PathBuilder::new();
            let pts = [
                (a0 + 0.03, r_outer * 1.02 + 5.0 * scale),
                (a0 + (a1 - a0) * 0.34, r_outer * 1.06 + 8.5 * scale),
                (mid + 0.03, r_outer * 1.04 + 4.5 * scale),
                (a1 - 0.04, r_outer * 1.05 + 9.5 * scale),
            ];
            slash.move_to(sx + pts[0].0.cos() * pts[0].1, sy + pts[0].0.sin() * pts[0].1);
            for &(ang, rad) in &pts[1..] {
                slash.line_to(sx + ang.cos() * rad, sy + ang.sin() * rad);
            }
            if let Some(p) = slash.finish() {
                // Black ink backing for maximum readability on white & dark wallpapers!
                let st_ink = Stroke {
                    width: 6.0 * scale,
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
                    width: 3.2 * scale,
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
            // Star Rail celestial crown chevron hugging the pointed petal apex + 4-point star!
            let mid = (a0 + a1) * 0.5;
            let r_s = r_outer * 0.94 + 5.0 * scale;
            let r_c = r_outer * 1.06 + 6.5 * scale;
            let mut crown = PathBuilder::new();
            crown.move_to(sx + (a0 + 0.05).cos() * r_s, sy + (a0 + 0.05).sin() * r_s);
            crown.line_to(sx + mid.cos() * r_c, sy + mid.sin() * r_c);
            crown.line_to(sx + (a1 - 0.05).cos() * r_s, sy + (a1 - 0.05).sin() * r_s);
            if let Some(p) = crown.finish() {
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
            if let Some(star) = build_four_point_star(
                sx + mid.cos() * (r_c + 4.5 * scale),
                sy + mid.sin() * (r_c + 4.5 * scale),
                5.2 * scale,
                1.8 * scale,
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
            if let Some(arc) = build_arc_stroke(sx, sy, strip_r, a0 + 0.05, a1 - 0.05) {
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
            for &edge_a in &[a0 + 0.02, a1 - 0.02] {
                let px = sx + edge_a.cos() * (r_outer + 5.0 * scale);
                let py = sy + edge_a.sin() * (r_outer + 5.0 * scale);
                draw_square_pip(
                    pixmap,
                    px,
                    py,
                    3.2 * scale,
                    theme.sector_outline_outer.with_alpha(alpha),
                );
                draw_square_pip(
                    pixmap,
                    px,
                    py,
                    1.6 * scale,
                    theme.accent_secondary.with_alpha(alpha),
                );
            }
        }
        ThemeVisualStyle::SchaleDaylight => {
            // Preserved untouched for Schale!
            let strip_r = r_outer + 4.5 * scale;
            if let Some(arc) = build_arc_stroke(sx, sy, strip_r, a0 + 0.04, a1 - 0.04) {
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
            // Gold-leaf twin blossom lobe arcs + floating notched mini-sakura petal nestled cleanly in the V-cleft!
            let mid = (a0 + a1) * 0.5;
            let span = a1 - a0;
            let arc_r = r_outer * 1.036 + 3.8 * scale;
            let st = Stroke {
                width: 2.1 * scale,
                line_cap: LineCap::Round,
                ..Default::default()
            };
            if let Some(left_arc) = build_arc_stroke(sx, sy, arc_r, a0 + span * 0.14, mid - span * 0.14) {
                pixmap.stroke_path(
                    &left_arc,
                    &make_paint(theme.accent_secondary.with_alpha(alpha)),
                    &st,
                    Transform::identity(),
                    None,
                );
            }
            if let Some(right_arc) = build_arc_stroke(sx, sy, arc_r, mid + span * 0.14, a1 - span * 0.14) {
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
                build_mini_sakura_petal(sx + mid.cos() * pr, sy + mid.sin() * pr, mid, 7.6 * scale)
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
            // Akasha / Zonai stepped emerald crown chevron parallel to the crystal spire + 3-leaf botanical crest!
            let mid = (a0 + a1) * 0.5;
            let span = a1 - a0;
            let r_s = r_outer * 0.992 + 4.4 * scale;
            let r_c = r_outer * 1.045 + 4.4 * scale;
            let mut outer_ch = PathBuilder::new();
            outer_ch.move_to(sx + (a0 + span * 0.24).cos() * r_s, sy + (a0 + span * 0.24).sin() * r_s);
            outer_ch.line_to(sx + mid.cos() * r_c, sy + mid.sin() * r_c);
            outer_ch.line_to(sx + (a1 - span * 0.24).cos() * r_s, sy + (a1 - span * 0.24).sin() * r_s);
            if let Some(p) = outer_ch.finish() {
                let st = Stroke {
                    width: 2.3 * scale,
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
                sx + mid.cos() * (r_c + 2.8 * scale),
                sy + mid.sin() * (r_c + 2.8 * scale),
                mid,
                7.2 * scale,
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

/// Theme-specific architectural backdrop — eliminates the generic flat gray saucer!
/// Cached inside `STATIC_WHEEL_CACHE` (zero per-frame cost once open!).
fn draw_theme_backdrop(
    pixmap: &mut Pixmap,
    theme: &ThemeSpec,
    c: f32,
    r_inner: f32,
    r_outer: f32,
    bloom: f32,
    scale: f32,
) {
    let b = bloom.min(1.0);
    match theme.style {
        ThemeVisualStyle::SchaleDaylight => {
            // Preserved untouched for Schale!
            let mut pb = PathBuilder::new();
            pb.push_circle(c, c, (r_outer + 30.0 * scale) * 0.92);
            if let Some(path) = pb.finish() {
                let a = (34.0 * b).round() as u8;
                pixmap.fill_path(
                    &path,
                    &make_paint(ColorRgba::new(8, 10, 14, a)),
                    FillRule::Winding,
                    Transform::identity(),
                    None,
                );
            }
        }
        ThemeVisualStyle::TacticalEndfield => {
            // Endfield dark blueprint chassis ring (hollow machined annulus, NOT a muddy flat plate!)
            let chassis_r = (r_inner + r_outer) * 0.5;
            let mut ring = PathBuilder::new();
            ring.push_circle(c, c, chassis_r);
            if let Some(p) = ring.finish() {
                let st = Stroke {
                    width: (r_outer - r_inner) * 0.65,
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
            // 4 diagonal CAD registration crosshairs (`+`) positioned cleanly outside active sweep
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
            // Persona 5 / ZZZ bold jagged black ink starburst backing — NO boring circle!
            let mut pb = PathBuilder::new();
            let spikes = 16;
            for k in 0..spikes {
                let a = -FRAC_PI_2 + k as f32 * (TAU / spikes as f32);
                let r = if k % 2 == 0 {
                    r_outer + 15.0 * scale
                } else {
                    r_outer - 8.0 * scale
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
                    &make_paint(ColorRgba::new(0x0A, 0x0A, 0x0D, (215.0 * b) as u8)),
                    FillRule::Winding,
                    Transform::identity(),
                    None,
                );
            }
        }
        ThemeVisualStyle::AstrolabeFiligree => {
            // Star Rail deep celestial inner chassis annulus + 8 fine brass meridian spokes
            // (leaves negative space around the pointed star-petal tips!)
            let mut ring = PathBuilder::new();
            ring.push_circle(c, c, (r_inner + r_outer) * 0.49);
            if let Some(p) = ring.finish() {
                let st = Stroke {
                    width: (r_outer - r_inner) * 0.62,
                    ..Default::default()
                };
                pixmap.stroke_path(
                    &p,
                    &make_paint(ColorRgba::new(0x07, 0x0B, 0x16, (175.0 * b) as u8)),
                    &st,
                    Transform::identity(),
                    None,
                );
            }
            let mut spokes = PathBuilder::new();
            for k in 0..8 {
                let a = -FRAC_PI_2 + k as f32 * FRAC_PI_4;
                spokes.move_to(c + a.cos() * (r_inner - 4.0 * scale), c + a.sin() * (r_inner - 4.0 * scale));
                spokes.line_to(c + a.cos() * (r_outer + 15.0 * scale), c + a.sin() * (r_outer + 15.0 * scale));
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
            // NieR: Automata warm parchment-tinted translucent OS disc with crisp thin dark frame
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
            // Tight inner Japanese lacquer Kamon stem-ring so outer notched blossom petals breathe cleanly!
            let mut ring = PathBuilder::new();
            ring.push_circle(c, c, r_inner + (r_outer - r_inner) * 0.30);
            if let Some(p) = ring.finish() {
                let st = Stroke {
                    width: (r_outer - r_inner) * 0.34,
                    ..Default::default()
                };
                pixmap.stroke_path(
                    &p,
                    &make_paint(ColorRgba::new(0x18, 0x0C, 0x1A, (120.0 * b) as u8)),
                    &st,
                    Transform::identity(),
                    None,
                );
            }
        }
        ThemeVisualStyle::VerdantRelic => {
            // Carved octagonal dark-jade Akasha circuit bus + 8 radial emerald neural stems linking hub -> crystal tails!
            let bus_r = r_inner + (r_outer - r_inner) * 0.42;
            if let Some(oct) = build_regular_polygon(c, c, bus_r, 8, FRAC_PI_4 * 0.5) {
                let st = Stroke {
                    width: (r_outer - r_inner) * 0.28,
                    line_join: LineJoin::Miter,
                    ..Default::default()
                };
                pixmap.stroke_path(
                    &oct,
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
                    &oct,
                    &make_paint(theme.accent_primary.with_alpha(0.32 * b)),
                    &st_line,
                    Transform::identity(),
                    None,
                );
            }
            // 8 neural Akasha circuit stems bridging the gap between the Hex Hub and every pointed jade crystal tail!
            let mut stems = PathBuilder::new();
            let r_s0 = r_inner + 1.5 * scale;
            let r_s1 = r_inner + (r_outer - r_inner) * 0.085;
            for k in 0..8 {
                let a = -FRAC_PI_2 + k as f32 * FRAC_PI_4;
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
            for k in 0..8 {
                let a = -FRAC_PI_2 + k as f32 * FRAC_PI_4;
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
            // Endfield 4 segmented industrial blueprint gauge arcs + degree scale ticks!
            let gap = 0.22_f32;
            for q in 0..4 {
                let a0 = -FRAC_PI_2 + rotation + q as f32 * FRAC_PI_2 + gap;
                let a1 = -FRAC_PI_2 + rotation + (q + 1) as f32 * FRAC_PI_2 - gap;
                if let Some(arc) = build_arc_stroke(c, c, radius, a0, a1) {
                    let st = Stroke {
                        width: 1.4 * scale,
                        ..Default::default()
                    };
                    pixmap.stroke_path(
                        &arc,
                        &make_paint(theme.telemetry_ring),
                        &st,
                        Transform::identity(),
                        None,
                    );
                }
            }
            // Bold cardinal tactical caliper ticks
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
                pixmap.stroke_path(
                    &p,
                    &make_paint(theme.telemetry_ring),
                    &st,
                    Transform::identity(),
                    None,
                );
            }
        }
        ThemeVisualStyle::ComicPop => {
            // Persona 5 / ZZZ kinetic broken comic speed arcs + Acid-Volt micro slashes!
            for k in 0..4 {
                let a0 = -FRAC_PI_2 + rotation + k as f32 * FRAC_PI_2 + 0.16;
                let a1 = a0 + 0.52;
                if let Some(arc) = build_arc_stroke(c, c, radius + 9.5 * scale, a0, a1) {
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
            // Star Rail / Metaphor double armillary brass ring + 4 sculpted 4-point North-Stars + 4 planetary dots!
            for &(r_off, w, a_mul) in &[(3.0_f32, 1.35_f32, 1.0_f32), (-3.0, 0.85, 0.55)] {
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
            for k in 0..4 {
                let a = -FRAC_PI_2 + rotation + k as f32 * FRAC_PI_2;
                let dx = c + a.cos() * (radius + 4.0 * scale);
                let dy = c + a.sin() * (radius + 4.0 * scale);
                if let Some(star) = build_four_point_star(dx, dy, 7.5 * scale, 2.2 * scale) {
                    pixmap.fill_path(
                        &star,
                        &make_paint(theme.accent_primary),
                        FillRule::Winding,
                        Transform::identity(),
                        None,
                    );
                }
                let da = a + FRAC_PI_4;
                draw_dot(
                    pixmap,
                    c + da.cos() * (radius + 3.0 * scale),
                    c + da.sin() * (radius + 3.0 * scale),
                    2.8 * scale,
                    theme.accent_primary,
                );
            }
        }
        ThemeVisualStyle::YorhaTerminal => {
            // NieR: Automata dual precision military OS rings + cardinal square-framed YoRHa markers!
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
            // Preserved untouched for Schale!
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
                pixmap.stroke_path(
                    &p,
                    &make_paint(theme.accent_primary),
                    &st,
                    Transform::identity(),
                    None,
                );
            }
        }
        ThemeVisualStyle::SakuraKamon => {
            // Japanese Sakura Kamon double crest ring with generous breathing room outside popped petals!
            let r_outer_k = radius + 11.5 * scale;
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
                if let Some(petal) = build_mini_sakura_petal(px, py, a, 10.0 * scale) {
                    pixmap.fill_path(
                        &petal,
                        &make_paint(theme.accent_primary),
                        FillRule::Winding,
                        Transform::identity(),
                        None,
                    );
                }
                let da = a + FRAC_PI_4;
                draw_dot(
                    pixmap,
                    c + da.cos() * r_outer_k,
                    c + da.sin() * r_outer_k,
                    2.6 * scale,
                    theme.accent_secondary,
                );
            }
        }
        ThemeVisualStyle::VerdantRelic => {
            // Sumeru Akasha x Zonai TRUE DOUBLE OCTAGONAL CIRCUIT FRAME (zero plain circle!)
            // The 8 sharp octagon vertices lock directly onto the 8 jade crystal spires!
            let r_oct = radius + 19.0 * scale;
            let r_oct_in = r_oct - 4.4 * scale;
            let mut outer_segs = PathBuilder::new();
            let mut inner_segs = PathBuilder::new();
            for k in 0..8 {
                let a0 = -FRAC_PI_2 + rotation + k as f32 * FRAC_PI_4;
                let a1 = -FRAC_PI_2 + rotation + (k + 1) as f32 * FRAC_PI_4;
                let (x0, y0) = (c + a0.cos() * r_oct, c + a0.sin() * r_oct);
                let (x1, y1) = (c + a1.cos() * r_oct, c + a1.sin() * r_oct);
                // Leave crisp architectural breaks around vertices for 3-leaf crests & Zonai key-glyphs
                let t0 = 0.14_f32;
                let t1 = 0.86_f32;
                outer_segs.move_to(x0 + (x1 - x0) * t0, y0 + (y1 - y0) * t0);
                outer_segs.line_to(x0 + (x1 - x0) * t1, y0 + (y1 - y0) * t1);

                let (ix0, iy0) = (c + a0.cos() * r_oct_in, c + a0.sin() * r_oct_in);
                let (ix1, iy1) = (c + a1.cos() * r_oct_in, c + a1.sin() * r_oct_in);
                let it0 = 0.22_f32;
                let it1 = 0.78_f32;
                inner_segs.move_to(ix0 + (ix1 - ix0) * it0, iy0 + (iy1 - iy0) * it0);
                inner_segs.line_to(ix0 + (ix1 - ix0) * it1, iy0 + (iy1 - iy0) * it1);
            }
            if let Some(p) = outer_segs.finish() {
                let st = Stroke {
                    width: 1.55 * scale,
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
            // 4 cardinal sculpted 3-leaf Akasha botanical crests + 4 diagonal Zonai bronze key-glyphs!
            for k in 0..4 {
                let a = -FRAC_PI_2 + rotation + k as f32 * FRAC_PI_2;
                let lx = c + a.cos() * (r_oct - 2.0 * scale);
                let ly = c + a.sin() * (r_oct - 2.0 * scale);
                if let Some(leaf) = build_akasha_tri_leaf(lx, ly, a, 8.8 * scale) {
                    pixmap.fill_path(
                        &leaf,
                        &make_paint(theme.accent_primary),
                        FillRule::Winding,
                        Transform::identity(),
                        None,
                    );
                }
                let da = a + FRAC_PI_4;
                let bx = c + da.cos() * r_oct;
                let by = c + da.sin() * r_oct;
                draw_square_pip(pixmap, bx, by, 3.8 * scale, theme.sector_outline_outer);
                draw_square_pip(pixmap, bx, by, 2.5 * scale, theme.accent_secondary);
                draw_square_pip(pixmap, bx, by, 1.0 * scale, theme.sector_outline_outer);
            }
        }
    }
}

fn draw_center_aperture(
    pixmap: &mut Pixmap,
    theme: &ThemeSpec,
    state: &WheelRenderState,
    cfg: &OrbitzConfig,
    c: f32,
    bloom: f32,
    scale: f32,
) {
    let r = cfg.wheel.radius_inner * bloom * scale;

    // Theme-specific hub silhouette
    let core_path = match theme.style {
        ThemeVisualStyle::VerdantRelic => build_regular_polygon(c, c, r * 1.07, 6, 0.0),
        ThemeVisualStyle::ComicPop => build_regular_polygon(c, c, r * 1.07, 8, 0.14),
        ThemeVisualStyle::AstrolabeFiligree => build_regular_polygon(c, c, r * 1.04, 12, 0.0),
        _ => {
            let mut disc = PathBuilder::new();
            disc.push_circle(c, c, r);
            disc.finish()
        }
    };

    // Astrolabe 8-point brass sun-compass spikes behind hub!
    if theme.style == ThemeVisualStyle::AstrolabeFiligree {
        for k in 0..8 {
            let a = -FRAC_PI_2 + k as f32 * FRAC_PI_4;
            let len = if k % 2 == 0 { 8.5 } else { 4.8 } * scale;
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
                2.6 * scale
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

    // Theme-specific interior hub ornament
    match theme.style {
        ThemeVisualStyle::TacticalEndfield => {
            // 3 segmented Orbitz Aperture clamps around the hub!
            for k in 0..3 {
                let a0 = -FRAC_PI_2 + k as f32 * (TAU / 3.0) + 0.25;
                let a1 = a0 + (TAU / 3.0) - 0.50;
                if let Some(arc) = build_arc_stroke(c, c, r - 4.8 * scale, a0, a1) {
                    let st = Stroke {
                        width: 1.4 * scale,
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
            // 4 crisp square corner ticks inside the YoRHa android hub
            let d = r * 0.58;
            for &(dx, dy) in &[(-d, -d), (d, -d), (d, d), (-d, d)] {
                draw_square_pip(pixmap, c + dx, c + dy, 1.8 * scale, theme.hub_ring);
            }
        }
        ThemeVisualStyle::SakuraKamon => {
            // 5 delicate gold-leaf Sakura stamen dots arranged in Gō-bana pentagonal symmetry!
            let sr = r - 6.0 * scale;
            for k in 0..5 {
                let a = -FRAC_PI_2 + k as f32 * (TAU / 5.0);
                draw_dot(
                    pixmap,
                    c + a.cos() * sr,
                    c + a.sin() * sr,
                    1.8 * scale,
                    theme.accent_secondary.with_alpha(0.88),
                );
            }
        }
        ThemeVisualStyle::VerdantRelic => {
            // Double-hex Akasha Construct Core: inner bronze-gold hexagon + 6 luminous emerald vertex nodes!
            if let Some(inner_hex) = build_regular_polygon(c, c, r * 0.87, 6, 0.0) {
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
                    c + a.cos() * (r * 1.07),
                    c + a.sin() * (r * 1.07),
                    2.1 * scale,
                    theme.accent_secondary,
                );
            }
        }
        _ => {}
    }

    // Calm contextual center readout
    if let Some(idx) = state.hovered_index {
        const TWO_DIGITS: [&str; 8] = ["01", "02", "03", "04", "05", "06", "07", "08"];
        let num_str = TWO_DIGITS.get(idx).copied().unwrap_or("01");
        let num_face = match theme.style {
            ThemeVisualStyle::YorhaTerminal => FontFace::Mono,
            ThemeVisualStyle::ComicPop => FontFace::KineticItalic,
            _ => FontFace::UiBold,
        };
        draw_text_styled(
            pixmap,
            num_str,
            c,
            c - 5.0 * scale,
            19.0 * scale,
            theme.accent_secondary,
            TextAlign::Center,
            num_face,
            0.4 * scale,
        );
        let tag = cfg
            .slices
            .get(idx)
            .map(|s| s.action.tag())
            .unwrap_or("RUN");
        draw_text_styled(
            pixmap,
            tag,
            c,
            c + 11.5 * scale,
            9.2 * scale,
            theme.hub_telemetry_color,
            TextAlign::Center,
            FontFace::Mono,
            0.5 * scale,
        );
    } else {
        draw_dot(pixmap, c, c - 6.0 * scale, 3.2 * scale, theme.accent_primary);
        draw_text_styled(
            pixmap,
            "ESC",
            c,
            c + 8.5 * scale,
            9.0 * scale,
            theme.hub_ring.with_alpha(0.75),
            TextAlign::Center,
            FontFace::Mono,
            0.6 * scale,
        );
    }

    // Crisp directional lock pointer when outside deadzone
    if !state.in_deadzone {
        let canvas_angle = state.cursor_angle_cw - FRAC_PI_2;
        let tip_r = r + 8.5 * scale;
        let base_r = r + 1.0 * scale;
        let spread = match theme.style {
            ThemeVisualStyle::VerdantRelic | ThemeVisualStyle::AstrolabeFiligree => 0.14_f32,
            ThemeVisualStyle::ComicPop => 0.24_f32,
            _ => 0.19_f32,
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
            pixmap.fill_path(
                &p,
                &make_paint(theme.accent_primary),
                FillRule::Winding,
                Transform::identity(),
                None,
            );
        }
    }
}

/// Theme-tailored bottom HUD nameplate pill (every theme gets its own silhouette!).
fn draw_action_pill(
    pixmap: &mut Pixmap,
    theme: &ThemeSpec,
    state: &WheelRenderState,
    cfg: &OrbitzConfig,
    c: f32,
    scale: f32,
) {
    let (tag, title) = if let Some(idx) = state.hovered_index
        && let Some(slice) = cfg.slices.get(idx)
    {
        (slice.action.tag(), slice.label.as_str())
    } else {
        ("READY", theme.id.short_name())
    };

    let title_face = match theme.style {
        ThemeVisualStyle::YorhaTerminal => FontFace::Mono,
        ThemeVisualStyle::ComicPop => FontFace::KineticItalic,
        _ => FontFace::UiBold,
    };
    let tag_px = 10.0 * scale;
    let title_px = 12.0 * scale;
    let tag_w = measure_text_styled(tag, tag_px, FontFace::Mono, 0.4 * scale) + 18.0 * scale;
    let title_w = measure_text_styled(title, title_px, title_face, 0.5 * scale) + 28.0 * scale;
    let pill_w = (tag_w + title_w).min((WHEEL_SURFACE_LOGICAL_SIZE - 28.0) * scale);
    let pill_h = 26.0 * scale;
    let px = (c - pill_w * 0.5).round();
    let py = ((WHEEL_SURFACE_LOGICAL_SIZE - 36.0) * scale).round();

    let badge_col = if state.hovered_index.is_some() {
        theme.accent_primary
    } else {
        theme.telemetry_ring.with_alpha(0.85)
    };
    let border = if state.hovered_index.is_some() {
        theme.pill_border
    } else {
        theme.telemetry_ring.with_alpha(0.65)
    };

    match theme.style {
        ThemeVisualStyle::ComicPop => {
            // Tilted Persona 5 / ZZZ Parallelogram Banner with bold ink drop shadow!
            let skew = 8.0 * scale;
            let sh = 3.5 * scale;
            let build_para = |ox: f32, oy: f32, w: f32| {
                let mut pb = PathBuilder::new();
                pb.move_to(ox + skew, oy);
                pb.line_to(ox + w, oy);
                pb.line_to(ox + w - skew, oy + pill_h);
                pb.line_to(ox, oy + pill_h);
                pb.close();
                pb.finish()
            };
            if let Some(sp) = build_para(px + sh, py + sh, pill_w) {
                pixmap.fill_path(&sp, &make_paint(theme.sector_outline_outer), FillRule::Winding, Transform::identity(), None);
            }
            if let Some(plate) = build_para(px, py, pill_w) {
                pixmap.fill_path(&plate, &make_paint(theme.pill_fill), FillRule::Winding, Transform::identity(), None);
                if let Some(bp) = build_para(px, py, tag_w + skew) {
                    pixmap.fill_path(&bp, &make_paint(badge_col), FillRule::Winding, Transform::identity(), None);
                }
                let st = Stroke {
                    width: 2.0 * scale,
                    ..Default::default()
                };
                pixmap.stroke_path(&plate, &make_paint(border), &st, Transform::identity(), None);
            }
        }
        ThemeVisualStyle::AstrolabeFiligree => {
            // Pointed Celestial Ribbon Banner (diamond-tapered ends + star pips!)
            let tip = 10.0 * scale;
            let mut ribbon = PathBuilder::new();
            ribbon.move_to(px + tip, py);
            ribbon.line_to(px + pill_w - tip, py);
            ribbon.line_to(px + pill_w, py + pill_h * 0.5);
            ribbon.line_to(px + pill_w - tip, py + pill_h);
            ribbon.line_to(px + tip, py + pill_h);
            ribbon.line_to(px, py + pill_h * 0.5);
            ribbon.close();
            if let Some(p) = ribbon.finish() {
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
            for &sx_p in &[px - 5.0 * scale, px + pill_w + 5.0 * scale] {
                if let Some(star) = build_four_point_star(sx_p, py + pill_h * 0.5, 4.0 * scale, 1.4 * scale) {
                    pixmap.fill_path(&star, &make_paint(theme.accent_primary), FillRule::Winding, Transform::identity(), None);
                }
            }
        }
        ThemeVisualStyle::YorhaTerminal => {
            // Classic NieR: Automata crisp 0px-radius rectangular terminal bar + trailing square pip!
            let mut rect = PathBuilder::new();
            rect.move_to(px, py);
            rect.line_to(px + pill_w, py);
            rect.line_to(px + pill_w, py + pill_h);
            rect.line_to(px, py + pill_h);
            rect.close();
            if let Some(p) = rect.finish() {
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
                    width: 1.2 * scale,
                    ..Default::default()
                };
                pixmap.stroke_path(&p, &make_paint(border), &st, Transform::identity(), None);
            }
            draw_square_pip(pixmap, px + pill_w + 7.0 * scale, py + pill_h * 0.5, 2.5 * scale, theme.accent_primary);
        }
        ThemeVisualStyle::SakuraKamon => {
            // Traditional Japanese Tanzaku shrine plaque with scalloped V-notched ends + Sakura mini-petal!
            let notch = 6.0 * scale;
            let mut plaque = PathBuilder::new();
            plaque.move_to(px, py);
            plaque.line_to(px + pill_w, py);
            plaque.line_to(px + pill_w - notch, py + pill_h * 0.5);
            plaque.line_to(px + pill_w, py + pill_h);
            plaque.line_to(px, py + pill_h);
            plaque.line_to(px + notch, py + pill_h * 0.5);
            plaque.close();
            if let Some(p) = plaque.finish() {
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
                if let Some(petal) =
                    build_mini_sakura_petal(pet_x, py + pill_h * 0.5, pet_a, 8.0 * scale)
                {
                    pixmap.fill_path(&petal, &make_paint(theme.accent_primary), FillRule::Winding, Transform::identity(), None);
                }
            }
        }
        ThemeVisualStyle::VerdantRelic => {
            // Carved Zonai Stepped Temple-Gate Jade Stele + symmetric Akasha 3-leaf botanical emblems!
            let ear_w = 5.0 * scale;
            let ear_h = 5.5 * scale;
            let mut stele = PathBuilder::new();
            stele.move_to(px + ear_w, py);
            stele.line_to(px + pill_w - ear_w, py);
            stele.line_to(px + pill_w - ear_w, py + ear_h);
            stele.line_to(px + pill_w, py + ear_h);
            stele.line_to(px + pill_w, py + pill_h - ear_h);
            stele.line_to(px + pill_w - ear_w, py + pill_h - ear_h);
            stele.line_to(px + pill_w - ear_w, py + pill_h);
            stele.line_to(px + ear_w, py + pill_h);
            stele.line_to(px + ear_w, py + pill_h - ear_h);
            stele.line_to(px, py + pill_h - ear_h);
            stele.line_to(px, py + ear_h);
            stele.line_to(px + ear_w, py + ear_h);
            stele.close();

            if let Some(p) = stele.finish() {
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
                    pixmap.fill_path(
                        &leaf,
                        &make_paint(theme.accent_primary),
                        FillRule::Winding,
                        Transform::identity(),
                        None,
                    );
                }
            }
        }
        _ => {
            // Clean chamfered plate (Endfield, Schale)
            let ch = 6.0 * scale;
            let mut plate = PathBuilder::new();
            plate.move_to(px + ch, py);
            plate.line_to(px + pill_w - ch, py);
            plate.line_to(px + pill_w, py + ch);
            plate.line_to(px + pill_w, py + pill_h - ch);
            plate.line_to(px + pill_w - ch, py + pill_h);
            plate.line_to(px + ch, py + pill_h);
            plate.line_to(px, py + pill_h - ch);
            plate.line_to(px, py + ch);
            plate.close();

            if let Some(p) = plate.finish() {
                pixmap.fill_path(
                    &p,
                    &make_paint(theme.pill_fill),
                    FillRule::Winding,
                    Transform::identity(),
                    None,
                );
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
                    pixmap.fill_path(
                        &bp,
                        &make_paint(badge_col),
                        FillRule::Winding,
                        Transform::identity(),
                        None,
                    );
                }
                let st = Stroke {
                    width: 1.25 * scale,
                    ..Default::default()
                };
                pixmap.stroke_path(&p, &make_paint(border), &st, Transform::identity(), None);
            }
        }
    }

    draw_text_styled(
        pixmap,
        tag,
        px + tag_w * 0.5 + if theme.style == ThemeVisualStyle::ComicPop { 3.0 * scale } else { 0.0 },
        py + pill_h * 0.5,
        tag_px,
        theme.pill_tag_text,
        TextAlign::Center,
        FontFace::Mono,
        0.4 * scale,
    );

    draw_text_styled(
        pixmap,
        title,
        px + tag_w + (pill_w - tag_w) * 0.5,
        py + pill_h * 0.5,
        title_px,
        theme.pill_title_text,
        TextAlign::Center,
        title_face,
        0.5 * scale,
    );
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
        pixmap.fill_path(
            &p,
            &make_paint(theme.accent_primary.with_alpha(alpha)),
            FillRule::Winding,
            Transform::identity(),
            None,
        );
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
        pixmap.stroke_path(
            &p,
            &make_paint(theme.accent_secondary.with_alpha(alpha)),
            &st,
            Transform::identity(),
            None,
        );
    }
}

/// Zero-allocation UTF-8 safe character-count slice truncation.
fn truncate_str_chars(s: &str, max_chars: usize) -> &str {
    match s.char_indices().nth(max_chars) {
        Some((byte_idx, _)) => &s[..byte_idx],
        None => s,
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
