use orbitz_core::ThemeVisualStyle;
use std::f32::consts::{FRAC_PI_2, TAU};
use tiny_skia::{Path, PathBuilder};

/// Adaptive arc subdivision so 1-slice (356°), 2-slice (176°), and 8-slice (41°) sectors
/// ALL render with identical silky smoothness and zero polygonal jaggies!
#[inline]
fn arc_steps(span: f32) -> usize {
    ((span.abs().to_degrees() / 4.5).ceil() as usize).clamp(8, 72)
}

/// Dispatches to each anime game theme's signature parametric sector silhouette,
/// guaranteed geometrically sound for ANY slice count `1..=8`!
#[allow(clippy::too_many_arguments)]
pub(crate) fn build_theme_sector_path(
    style: ThemeVisualStyle,
    cx: f32,
    cy: f32,
    r_in: f32,
    r_out: f32,
    a0: f32,
    a1: f32,
    chamfer: f32,
    index: usize,
) -> Option<Path> {
    if a1 <= a0 || r_out <= r_in {
        return None;
    }
    match style {
        ThemeVisualStyle::TacticalEndfield => {
            build_endfield_stepped_plate(cx, cy, r_in, r_out, a0, a1, chamfer)
        }
        ThemeVisualStyle::ComicPop => build_comic_shard_polygon(cx, cy, r_in, r_out, a0, a1, index),
        ThemeVisualStyle::AstrolabeFiligree => {
            build_astrolabe_pointed_petal(cx, cy, r_in, r_out, a0, a1)
        }
        ThemeVisualStyle::YorhaTerminal => build_yorha_pure_arc(cx, cy, r_in, r_out, a0, a1),
        ThemeVisualStyle::SchaleDaylight => {
            build_chamfered_arc_wedge(cx, cy, r_in, r_out, a0, a1, chamfer)
        }
        ThemeVisualStyle::SakuraKamon => build_sakura_notched_petal(cx, cy, r_in, r_out, a0, a1),
        ThemeVisualStyle::VerdantRelic => build_verdant_jade_shield(cx, cy, r_in, r_out, a0, a1),
    }
}

/// Arknights: Endfield — Asymmetric machined industrial armor plate.
fn build_endfield_stepped_plate(
    cx: f32,
    cy: f32,
    r_in: f32,
    r_out: f32,
    a0: f32,
    a1: f32,
    chamfer: f32,
) -> Option<Path> {
    let span = a1 - a0;
    let lead_r = (chamfer * 1.55).min((r_out - r_in) * 0.30);
    let lead_ang = (chamfer * 1.35 / r_out.max(1.0)).min(span * 0.22);
    let trail_r = (chamfer * 0.45).min((r_out - r_in) * 0.14);
    let trail_ang = (chamfer * 0.45 / r_out.max(1.0)).min(span * 0.10);
    let in_ch_r = (chamfer * 0.42).min((r_out - r_in) * 0.12);
    let in_ch_ang = (chamfer * 0.45 / r_in.max(1.0)).min(span * 0.12);

    let mut pb = PathBuilder::new();
    pb.move_to(
        cx + (a0 + in_ch_ang).cos() * r_in,
        cy + (a0 + in_ch_ang).sin() * r_in,
    );
    pb.line_to(
        cx + a0.cos() * (r_in + in_ch_r),
        cy + a0.sin() * (r_in + in_ch_r),
    );
    pb.line_to(
        cx + a0.cos() * (r_out - lead_r),
        cy + a0.sin() * (r_out - lead_r),
    );
    pb.line_to(
        cx + (a0 + lead_ang).cos() * r_out,
        cy + (a0 + lead_ang).sin() * r_out,
    );

    let outer_start = a0 + lead_ang;
    let outer_end = a1 - trail_ang;
    let out_steps = arc_steps(outer_end - outer_start);
    for s in 1..=out_steps {
        let t = outer_start + (outer_end - outer_start) * (s as f32 / out_steps as f32);
        pb.line_to(cx + t.cos() * r_out, cy + t.sin() * r_out);
    }

    pb.line_to(
        cx + a1.cos() * (r_out - trail_r),
        cy + a1.sin() * (r_out - trail_r),
    );
    pb.line_to(
        cx + a1.cos() * (r_in + in_ch_r),
        cy + a1.sin() * (r_in + in_ch_r),
    );
    pb.line_to(
        cx + (a1 - in_ch_ang).cos() * r_in,
        cy + (a1 - in_ch_ang).sin() * r_in,
    );

    let in_start = a1 - in_ch_ang;
    let in_end = a0 + in_ch_ang;
    let in_steps = arc_steps(in_start - in_end);
    for s in 1..=in_steps {
        let t = in_start - (in_start - in_end) * (s as f32 / in_steps as f32);
        pb.line_to(cx + t.cos() * r_in, cy + t.sin() * r_in);
    }

    pb.close();
    pb.finish()
}

/// Persona 5 x Zenless Zone Zero — Rebellious faceted comic shard that scales cleanly
/// from 1 slice to 8 slices without EVER degenerating into triangles or covering the hub!
fn build_comic_shard_polygon(
    cx: f32,
    cy: f32,
    r_in: f32,
    r_out: f32,
    a0: f32,
    a1: f32,
    index: usize,
) -> Option<Path> {
    let span = a1 - a0;
    let even = index.is_multiple_of(2);

    let mut pb = PathBuilder::new();
    pb.move_to(cx + a0.cos() * r_in, cy + a0.sin() * r_in);

    if span <= 1.25 {
        // 6–8 slices: crisp signature skewed comic shard
        let r_left = if even { r_out * 0.95 } else { r_out * 1.01 };
        let r_right = if even { r_out * 1.02 } else { r_out * 0.94 };
        let peak_frac = if even { 0.60 } else { 0.40 };
        let a_peak = a0 + span * peak_frac;
        let r_peak = r_out * 1.045;

        pb.line_to(cx + a0.cos() * r_left, cy + a0.sin() * r_left);
        pb.line_to(cx + a_peak.cos() * r_peak, cy + a_peak.sin() * r_peak);
        pb.line_to(cx + a1.cos() * r_right, cy + a1.sin() * r_right);
    } else {
        // 1–5 slices: multi-facet angular comic arc so wide sectors stay bold & properly shaped!
        let facets = ((span.to_degrees() / 24.0).ceil() as usize).clamp(3, 16);
        for k in 0..=facets {
            let u = k as f32 / facets as f32;
            let a = a0 + span * u;
            let jitter = if k == 0 || k == facets {
                0.96
            } else if (k + index).is_multiple_of(2) {
                1.04
            } else {
                0.99
            };
            let r = r_out * jitter;
            pb.line_to(cx + a.cos() * r, cy + a.sin() * r);
        }
    }

    pb.line_to(cx + a1.cos() * r_in, cy + a1.sin() * r_in);
    let in_steps = arc_steps(span);
    for s in 1..=in_steps {
        let t = a1 - span * (s as f32 / in_steps as f32);
        pb.line_to(cx + t.cos() * r_in, cy + t.sin() * r_in);
    }
    pb.close();
    pb.finish()
}

/// Honkai: Star Rail x Metaphor — Ornate pointed celestial petal / cathedral arch.
fn build_astrolabe_pointed_petal(
    cx: f32,
    cy: f32,
    r_in: f32,
    r_out: f32,
    a0: f32,
    a1: f32,
) -> Option<Path> {
    let span = a1 - a0;
    let mid = (a0 + a1) * 0.5;
    // Scale crown gently on wider sectors so petals never crash into the outer armillary ring
    let crown_boost = if span <= 1.2 { 1.045 } else { 1.032 };
    let r_shoulder = r_out * 0.925;
    let r_crown = r_out * crown_boost;
    let half_steps = (arc_steps(span) / 2).max(6);

    let mut pb = PathBuilder::new();
    pb.move_to(cx + a0.cos() * r_in, cy + a0.sin() * r_in);
    pb.line_to(cx + a0.cos() * r_shoulder, cy + a0.sin() * r_shoulder);

    for s in 1..=half_steps {
        let u = s as f32 / half_steps as f32;
        let a = a0 + (mid - a0) * u;
        let lift = u.powf(0.72);
        let r = r_shoulder + (r_crown - r_shoulder) * lift;
        pb.line_to(cx + a.cos() * r, cy + a.sin() * r);
    }
    for s in 1..=half_steps {
        let u = s as f32 / half_steps as f32;
        let a = mid + (a1 - mid) * u;
        let drop = (1.0 - u).powf(0.72);
        let r = r_shoulder + (r_crown - r_shoulder) * drop;
        pb.line_to(cx + a.cos() * r, cy + a.sin() * r);
    }

    pb.line_to(cx + a1.cos() * r_in, cy + a1.sin() * r_in);
    let in_steps = arc_steps(span);
    for s in 1..=in_steps {
        let t = a1 - span * (s as f32 / in_steps as f32);
        pb.line_to(cx + t.cos() * r_in, cy + t.sin() * r_in);
    }
    pb.close();
    pb.finish()
}

/// NieR: Automata — Pure taut orthogonal/concentric military terminal arc.
fn build_yorha_pure_arc(
    cx: f32,
    cy: f32,
    r_in: f32,
    r_out: f32,
    a0: f32,
    a1: f32,
) -> Option<Path> {
    let span = a1 - a0;
    let steps = arc_steps(span);
    let mut pb = PathBuilder::new();
    pb.move_to(cx + a0.cos() * r_in, cy + a0.sin() * r_in);
    for s in 0..=steps {
        let t = a0 + span * (s as f32 / steps as f32);
        pb.line_to(cx + t.cos() * r_out, cy + t.sin() * r_out);
    }
    for s in 0..=steps {
        let t = a1 - span * (s as f32 / steps as f32);
        pb.line_to(cx + t.cos() * r_in, cy + t.sin() * r_in);
    }
    pb.close();
    pb.finish()
}

/// Japanese Sakura Kamon — Iconic M-notched cherry blossom petal (scales gracefully 1..=8 slices!).
fn build_sakura_notched_petal(
    cx: f32,
    cy: f32,
    r_in: f32,
    r_out: f32,
    a0: f32,
    a1: f32,
) -> Option<Path> {
    let span = a1 - a0;
    let mid = (a0 + a1) * 0.5;
    let r_shoulder = r_out * 0.925;
    let r_lobe = r_out * 1.028;
    let r_notch = r_out * 0.928;
    // Cap cleft angular width so wide 2–4 slice petals still have a crisp delicate V-notch!
    let cleft_half = (span * 0.095).min(0.085);
    let a_cleft_l = mid - cleft_half;
    let a_cleft_r = mid + cleft_half;
    let a_lobe_l = a0 + (a_cleft_l - a0) * 0.65;
    let a_lobe_r = a1 - (a1 - a_cleft_r) * 0.65;

    let lobe_steps = (arc_steps(span) / 3).max(6);
    let mut pb = PathBuilder::new();
    pb.move_to(cx + a0.cos() * r_in, cy + a0.sin() * r_in);
    pb.line_to(cx + a0.cos() * r_shoulder, cy + a0.sin() * r_shoulder);

    for s in 1..=lobe_steps {
        let u = s as f32 / lobe_steps as f32;
        let a = a0 + (a_lobe_l - a0) * u;
        let r = r_shoulder + (r_lobe - r_shoulder) * (u * FRAC_PI_2).sin();
        pb.line_to(cx + a.cos() * r, cy + a.sin() * r);
    }
    for s in 1..=4 {
        let u = s as f32 / 4.0;
        let a = a_lobe_l + (a_cleft_l - a_lobe_l) * u;
        let r = r_lobe - (r_lobe - r_out * 0.995) * (u * u);
        pb.line_to(cx + a.cos() * r, cy + a.sin() * r);
    }

    pb.line_to(cx + mid.cos() * r_notch, cy + mid.sin() * r_notch);

    for s in 0..=4 {
        let u = s as f32 / 4.0;
        let a = a_cleft_r + (a_lobe_r - a_cleft_r) * u;
        let r = r_out * 0.995 + (r_lobe - r_out * 0.995) * (1.0 - (1.0 - u) * (1.0 - u));
        pb.line_to(cx + a.cos() * r, cy + a.sin() * r);
    }
    for s in 1..=lobe_steps {
        let u = s as f32 / lobe_steps as f32;
        let a = a_lobe_r + (a1 - a_lobe_r) * u;
        let r = r_shoulder + (r_lobe - r_shoulder) * ((1.0 - u) * FRAC_PI_2).sin();
        pb.line_to(cx + a.cos() * r, cy + a.sin() * r);
    }

    pb.line_to(cx + a1.cos() * r_in, cy + a1.sin() * r_in);
    let in_steps = arc_steps(span);
    for s in 1..=in_steps {
        let t = a1 - span * (s as f32 / in_steps as f32);
        pb.line_to(cx + t.cos() * r_in, cy + t.sin() * r_in);
    }
    pb.close();
    pb.finish()
}

/// Builds a tiny standalone notched cherry blossom petal centered at `(cx, cy)` pointing along `angle`.
pub(crate) fn build_mini_sakura_petal(cx: f32, cy: f32, angle: f32, len: f32) -> Option<Path> {
    let dir_x = angle.cos();
    let dir_y = angle.sin();
    let perp_x = -dir_y;
    let perp_y = dir_x;
    let pt = |fwd: f32, side: f32| (cx + dir_x * fwd + perp_x * side, cy + dir_y * fwd + perp_y * side);

    let p_base = pt(-len * 0.52, 0.0);
    let p_l1 = pt(-len * 0.05, -len * 0.44);
    let p_l2 = pt(len * 0.55, -len * 0.34);
    let p_notch = pt(len * 0.28, 0.0);
    let p_r2 = pt(len * 0.55, len * 0.34);
    let p_r1 = pt(-len * 0.05, len * 0.44);

    let mut pb = PathBuilder::new();
    pb.move_to(p_base.0, p_base.1);
    pb.line_to(p_l1.0, p_l1.1);
    pb.line_to(p_l2.0, p_l2.1);
    pb.line_to(p_notch.0, p_notch.1);
    pb.line_to(p_r2.0, p_r2.1);
    pb.line_to(p_r1.0, p_r1.1);
    pb.close();
    pb.finish()
}

/// Sumeru Akasha x Zelda Zonai — Carved Jade Crystal Tablet with curved polar flanks
/// so 2, 3, 4, 5, 6, 7, and 8 slices ALL stay cleanly separated and never cut across the hub!
fn build_verdant_jade_shield(
    cx: f32,
    cy: f32,
    r_in: f32,
    r_out: f32,
    a0: f32,
    a1: f32,
) -> Option<Path> {
    let span = a1 - a0;
    let mid = (a0 + a1) * 0.5;
    let depth = r_out - r_in;

    let step_ang = (span * 0.10).min(0.085);
    let crown_ang = (span * 0.26).min(0.24);
    let r_body_lo = r_in + depth * 0.06;
    let r_body_hi = r_in + depth * 0.80;
    let r_step_in = r_in + depth * 0.84;
    let r_step_hi = r_in + depth * 0.93;
    let r_crown_sh = r_out * 0.992;
    let r_apex = r_out * 1.038;

    let mut pb = PathBuilder::new();
    pb.move_to(cx + a0.cos() * r_body_lo, cy + a0.sin() * r_body_lo);
    pb.line_to(cx + a0.cos() * r_body_hi, cy + a0.sin() * r_body_hi);
    pb.line_to(
        cx + (a0 + step_ang).cos() * r_step_in,
        cy + (a0 + step_ang).sin() * r_step_in,
    );
    pb.line_to(
        cx + (a0 + step_ang).cos() * r_step_hi,
        cy + (a0 + step_ang).sin() * r_step_hi,
    );

    // Smooth curved shoulder up to faceted spire crown (handles wide 2-4 slice arcs cleanly!)
    let left_sh_start = a0 + step_ang;
    let left_sh_end = mid - crown_ang;
    if left_sh_end > left_sh_start {
        let steps = arc_steps(left_sh_end - left_sh_start).max(4);
        for s in 1..=steps {
            let u = s as f32 / steps as f32;
            let a = left_sh_start + (left_sh_end - left_sh_start) * u;
            let r = r_step_hi + (r_crown_sh - r_step_hi) * u;
            pb.line_to(cx + a.cos() * r, cy + a.sin() * r);
        }
    }

    pb.line_to(cx + mid.cos() * r_apex, cy + mid.sin() * r_apex);

    let right_sh_start = mid + crown_ang;
    let right_sh_end = a1 - step_ang;
    if right_sh_end > right_sh_start {
        pb.line_to(
            cx + right_sh_start.cos() * r_crown_sh,
            cy + right_sh_start.sin() * r_crown_sh,
        );
        let steps = arc_steps(right_sh_end - right_sh_start).max(4);
        for s in 1..=steps {
            let u = s as f32 / steps as f32;
            let a = right_sh_start + (right_sh_end - right_sh_start) * u;
            let r = r_crown_sh + (r_step_hi - r_crown_sh) * u;
            pb.line_to(cx + a.cos() * r, cy + a.sin() * r);
        }
    } else {
        pb.line_to(
            cx + (a1 - step_ang).cos() * r_step_hi,
            cy + (a1 - step_ang).sin() * r_step_hi,
        );
    }

    pb.line_to(
        cx + (a1 - step_ang).cos() * r_step_in,
        cy + (a1 - step_ang).sin() * r_step_in,
    );
    pb.line_to(cx + a1.cos() * r_body_hi, cy + a1.sin() * r_body_hi);
    pb.line_to(cx + a1.cos() * r_body_lo, cy + a1.sin() * r_body_lo);

    // Smooth curved inner base with subtle central crystal notch
    let in_steps = arc_steps(span);
    for s in 1..=in_steps {
        let u = s as f32 / in_steps as f32;
        let t = a1 - span * u;
        let center_dip = (1.0 - (u * 2.0 - 1.0).abs()).powf(2.0);
        let r = r_body_lo - depth * 0.045 * center_dip;
        pb.line_to(cx + t.cos() * r, cy + t.sin() * r);
    }
    pb.close();
    pb.finish()
}

/// Builds a crisp Sumeru Akasha / Dendro 3-leaf botanical crystal emblem pointing outward along `angle`.
pub(crate) fn build_akasha_tri_leaf(cx: f32, cy: f32, angle: f32, size: f32) -> Option<Path> {
    let mut pb = PathBuilder::new();
    let add_diamond = |pb: &mut PathBuilder, ang: f32, base_fwd: f32, len: f32, half_w: f32| {
        let dx = ang.cos();
        let dy = ang.sin();
        let px = -dy;
        let py = dx;
        let bx = cx + angle.cos() * base_fwd;
        let by = cy + angle.sin() * base_fwd;
        pb.move_to(bx, by);
        pb.line_to(
            bx + dx * (len * 0.45) - px * half_w,
            by + dy * (len * 0.45) - py * half_w,
        );
        pb.line_to(bx + dx * len, by + dy * len);
        pb.line_to(
            bx + dx * (len * 0.45) + px * half_w,
            by + dy * (len * 0.45) + py * half_w,
        );
        pb.close();
    };
    add_diamond(&mut pb, angle, -size * 0.35, size * 1.15, size * 0.28);
    add_diamond(&mut pb, angle - 0.72, -size * 0.30, size * 0.78, size * 0.20);
    add_diamond(&mut pb, angle + 0.72, -size * 0.30, size * 0.78, size * 0.20);
    pb.finish()
}

/// Classic chamfered arc wedge (used by `SchaleDaylight`) with adaptive arc smoothness.
pub(crate) fn build_chamfered_arc_wedge(
    cx: f32,
    cy: f32,
    r_in: f32,
    r_out: f32,
    a0: f32,
    a1: f32,
    chamfer: f32,
) -> Option<Path> {
    if a1 <= a0 || r_out <= r_in {
        return None;
    }
    let span = a1 - a0;
    let ch_r = chamfer.min((r_out - r_in) * 0.28);
    let ch_ang = (chamfer / r_out.max(1.0)).min(span * 0.18);

    let mut pb = PathBuilder::new();
    pb.move_to(cx + a0.cos() * r_in, cy + a0.sin() * r_in);
    pb.line_to(
        cx + a0.cos() * (r_out - ch_r),
        cy + a0.sin() * (r_out - ch_r),
    );
    pb.line_to(
        cx + (a0 + ch_ang).cos() * r_out,
        cy + (a0 + ch_ang).sin() * r_out,
    );

    let outer_start = a0 + ch_ang;
    let outer_end = a1 - ch_ang;
    let out_steps = arc_steps(outer_end - outer_start);
    for s in 1..=out_steps {
        let t = outer_start + (outer_end - outer_start) * (s as f32 / out_steps as f32);
        pb.line_to(cx + t.cos() * r_out, cy + t.sin() * r_out);
    }

    pb.line_to(
        cx + a1.cos() * (r_out - ch_r),
        cy + a1.sin() * (r_out - ch_r),
    );
    pb.line_to(cx + a1.cos() * r_in, cy + a1.sin() * r_in);

    let in_steps = arc_steps(span);
    for s in 1..=in_steps {
        let t = a1 - span * (s as f32 / in_steps as f32);
        pb.line_to(cx + t.cos() * r_in, cy + t.sin() * r_in);
    }

    pb.close();
    pb.finish()
}

pub(crate) fn build_arc_stroke(cx: f32, cy: f32, r: f32, a0: f32, a1: f32) -> Option<Path> {
    if a1 <= a0 {
        return None;
    }
    let mut pb = PathBuilder::new();
    let steps = arc_steps(a1 - a0);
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

pub(crate) fn build_regular_polygon(
    cx: f32,
    cy: f32,
    r: f32,
    sides: usize,
    rot_rad: f32,
) -> Option<Path> {
    if sides < 3 || r <= 0.0 {
        return None;
    }
    let mut pb = PathBuilder::new();
    for k in 0..sides {
        let a = -FRAC_PI_2 + rot_rad + k as f32 * (TAU / sides as f32);
        let x = cx + a.cos() * r;
        let y = cy + a.sin() * r;
        if k == 0 {
            pb.move_to(x, y);
        } else {
            pb.line_to(x, y);
        }
    }
    pb.close();
    pb.finish()
}

/// Builds a sharp 4-point celestial star diamond centered at `(cx, cy)`.
pub(crate) fn build_four_point_star(cx: f32, cy: f32, r_outer: f32, r_inner: f32) -> Option<Path> {
    let mut pb = PathBuilder::new();
    for k in 0..8 {
        let a = -FRAC_PI_2 + k as f32 * (TAU / 8.0);
        let r = if k % 2 == 0 { r_outer } else { r_inner };
        let x = cx + a.cos() * r;
        let y = cy + a.sin() * r;
        if k == 0 {
            pb.move_to(x, y);
        } else {
            pb.line_to(x, y);
        }
    }
    pb.close();
    pb.finish()
}
