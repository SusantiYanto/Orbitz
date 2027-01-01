use orbitz_core::{ColorRgba, GestureEvent, GestureFsm, MonitorRect, OrbitzConfig, Point2D, ThemeId, ThemeSpec};
use orbitz_render::{
    FontFace, Pixmap, TextAlign, TrayPopupAction, TrayPopupState, draw_text_styled,
    measure_text_styled, render_app_logo_pixmap, render_tray_popup, render_wheel,
};
use std::path::Path;
use tiny_skia::{Color, FillRule, Paint, Path as SkiaPath, PathBuilder, PixmapPaint, Stroke, Transform};

const BG_CANVAS: ColorRgba = ColorRgba::rgb(0x09, 0x0B, 0x0F);
const BG_CARD: ColorRgba = ColorRgba::rgb(0x10, 0x13, 0x1A);
const BORDER_CARD: ColorRgba = ColorRgba::rgb(0x23, 0x29, 0x38);
const TEXT_PRI: ColorRgba = ColorRgba::rgb(0xF4, 0xF5, 0xF9);
const TEXT_SEC: ColorRgba = ColorRgba::rgb(0x94, 0x9E, 0xB2);
const TEXT_MUTED: ColorRgba = ColorRgba::rgb(0x63, 0x6D, 0x80);

pub fn export_all_showcase_assets(out_dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(out_dir).map_err(|e| e.to_string())?;

    // 1. High-res app icon (512x512)
    let icon = render_app_logo_pixmap(512);
    icon.save_png(out_dir.join("icon.png"))
        .map_err(|e| e.to_string())?;

    // 2. Individual crisp 2x wheel renders (for interactive GitHub Pages theme switcher)
    let mut cfg = OrbitzConfig::default();
    for theme_id in ThemeId::ALL {
        cfg.general.theme = theme_id;
        let state = sample_wheel_state(&cfg);
        let pm = render_wheel(&state, &cfg, 1.5);
        let fname = format!("wheel_{:?}.png", theme_id).to_ascii_lowercase();
        pm.save_png(out_dir.join(fname))
            .map_err(|e| e.to_string())?;
    }

    // 3. Individual Studio & Tray renders
    cfg.general.theme = ThemeId::Astral01;
    let studio_t1_path = out_dir.join("studio_tab1_apps.png");
    let studio_t2_path = out_dir.join("studio_tab2_shortcut.png");
    orbitz_studio::export_studio_preview_sized(
        &cfg,
        orbitz_studio::StudioTab::WheelSlots,
        1180.0,
        720.0,
        1.25,
        &studio_t1_path,
    )?;
    orbitz_studio::export_studio_preview_sized(
        &cfg,
        orbitz_studio::StudioTab::ThemesLook,
        1180.0,
        720.0,
        1.25,
        &studio_t2_path,
    )?;

    let tray_pm = render_tray_popup(
        &cfg,
        TrayPopupState {
            paused: false,
            hovered: Some(TrayPopupAction::OpenStudio),
        },
        1.5,
    );
    tray_pm
        .save_png(out_dir.join("tray_popup.png"))
        .map_err(|e| e.to_string())?;

    // 4. Editorial Hero Banner (1600x560)
    let hero = render_hero_banner(&cfg);
    hero.save_png(out_dir.join("hero-banner.png"))
        .map_err(|e| e.to_string())?;

    // 5. Editorial 7-Theme Gallery Showcase (1600x880)
    let themes = render_themes_showcase(&cfg);
    themes
        .save_png(out_dir.join("themes-showcase.png"))
        .map_err(|e| e.to_string())?;

    // 6. Editorial Studio + Tray Showcase (1600x600)
    let studio_banner = render_studio_showcase(&studio_t1_path, &studio_t2_path, &cfg)?;
    studio_banner
        .save_png(out_dir.join("studio-showcase.png"))
        .map_err(|e| e.to_string())?;

    Ok(())
}

fn sample_wheel_state(cfg: &OrbitzConfig) -> orbitz_core::WheelRenderState {
    let mut fsm = GestureFsm::new();
    let center = Point2D::new(500.0, 500.0);
    fsm.handle(
        GestureEvent::TriggerPressed {
            cursor: center,
            monitor: MonitorRect::default(),
            now_ms: 0,
            force_toggle: false,
        },
        cfg,
    );
    fsm.handle(
        GestureEvent::PointerMoved {
            cursor: Point2D::new(582.0, 455.0),
            now_ms: 60,
        },
        cfg,
    );
    for t in 0..35 {
        fsm.handle(
            GestureEvent::Tick {
                dt_sec: 1.0 / 120.0,
                now_ms: 65 + t * 8,
            },
            cfg,
        );
    }
    fsm.render_state(cfg)
}

fn render_hero_banner(base_cfg: &OrbitzConfig) -> Pixmap {
    let w = 1600u32;
    let h = 560u32;
    let mut pm = Pixmap::new(w, h).expect("valid hero pixmap");
    draw_editorial_backdrop(&mut pm);

    // Subtle crisp top accent rule
    fill_rounded_rect(
        &mut pm,
        72.0,
        54.0,
        44.0,
        3.0,
        1.5,
        ColorRgba::rgb(0xFF, 0x4E, 0x26),
    );

    // Brand row: Logo + Orbitz + version pill
    let logo_box_x = 72.0;
    let logo_box_y = 84.0;
    draw_framed_card(&mut pm, logo_box_x, logo_box_y, 76.0, 76.0, 18.0, BG_CARD, BORDER_CARD);
    let logo = render_app_logo_pixmap(58);
    pm.draw_pixmap(
        (logo_box_x + 9.0) as i32,
        (logo_box_y + 9.0) as i32,
        logo.as_ref(),
        &PixmapPaint::default(),
        Transform::identity(),
        None,
    );

    draw_text_styled(
        &mut pm,
        "Orbitz",
        168.0,
        122.0,
        56.0,
        TEXT_PRI,
        TextAlign::Left,
        FontFace::Display,
        -0.5,
    );

    // Version pill
    let ver_x = 342.0;
    let ver_y = 106.0;
    draw_framed_card(
        &mut pm,
        ver_x,
        ver_y,
        74.0,
        32.0,
        16.0,
        ColorRgba::rgb(0x14, 0x18, 0x22),
        ColorRgba::rgb(0x2B, 0x33, 0x46),
    );
    draw_text_styled(
        &mut pm,
        concat!("v", env!("CARGO_PKG_VERSION")),
        ver_x + 37.0,
        ver_y + 16.0,
        14.0,
        TEXT_SEC,
        TextAlign::Center,
        FontFace::Mono,
        0.3,
    );

    // Tagline & Description
    draw_text_styled(
        &mut pm,
        "Flick to launch anything — in a single gesture.",
        72.0,
        220.0,
        31.0,
        TEXT_PRI,
        TextAlign::Left,
        FontFace::UiBold,
        -0.2,
    );
    draw_text_styled(
        &mut pm,
        "Ultra-lightweight Pure Rust anime-tactical radial quick-menu for apps, websites & shortcuts.",
        72.0,
        274.0,
        18.0,
        TEXT_SEC,
        TextAlign::Left,
        FontFace::UiRegular,
        0.0,
    );
    draw_text_styled(
        &mut pm,
        "7 bespoke anime wheel themes · Native Studio editor · 0 telemetry · 120+ FPS.",
        72.0,
        304.0,
        18.0,
        TEXT_SEC,
        TextAlign::Left,
        FontFace::UiRegular,
        0.0,
    );

    // 4 Crisp Metric Pills (matching LinkRay editorial polish!)
    let pills = [
        ("0.60 MB idle RAM", ColorRgba::rgb(0x2E, 0xE5, 0x9D)),
        ("1.9 MB binary", ColorRgba::rgb(0xFF, 0x4E, 0x26)),
        ("120+ FPS native", ColorRgba::rgb(0x18, 0xB8, 0xFF)),
        ("Win · macOS · Linux", ColorRgba::rgb(0xF6, 0xD6, 0x9B)),
    ];
    let mut px = 72.0_f32;
    let py = 362.0_f32;
    for (label, dot_col) in pills {
        let tw = measure_text_styled(label, 14.0, FontFace::Mono, 0.2);
        let pw = tw + 38.0;
        draw_framed_card(
            &mut pm,
            px,
            py,
            pw,
            38.0,
            10.0,
            ColorRgba::rgb(0x12, 0x16, 0x20),
            ColorRgba::rgb(0x27, 0x2F, 0x40),
        );
        fill_circle(&mut pm, px + 16.0, py + 19.0, 4.0, dot_col);
        draw_text_styled(
            &mut pm,
            label,
            px + 28.0,
            py + 19.0,
            14.0,
            ColorRgba::rgb(0xDC, 0xE2, 0xEE),
            TextAlign::Left,
            FontFace::Mono,
            0.2,
        );
        px += pw + 12.0;
    }

    // Subtle footer signature on left
    draw_text_styled(
        &mut pm,
        "HOLD MOUSE4 OR ALT+Q  ·  FLICK TO LAUNCH  ·  PURE RUST ZERO-WEBVIEW",
        72.0,
        462.0,
        12.0,
        TEXT_MUTED,
        TextAlign::Left,
        FontFace::Mono,
        0.7,
    );

    // Right Stage: Framed preview card containing real ASTRAL-01 wheel + floating Taskbar Popup!
    let stage_x = 890.0;
    let stage_y = 38.0;
    let stage_w = 656.0;
    let stage_h = 484.0;
    draw_framed_card(
        &mut pm,
        stage_x,
        stage_y,
        stage_w,
        stage_h,
        20.0,
        ColorRgba::rgb(0x0D, 0x10, 0x17),
        ColorRgba::rgb(0x21, 0x27, 0x36),
    );

    // Render real ASTRAL-01 wheel cleanly at 1.0x (460x460)
    let mut astral_cfg = base_cfg.clone();
    astral_cfg.general.theme = ThemeId::Astral01;
    let state = sample_wheel_state(&astral_cfg);
    let wheel_pm = render_wheel(&state, &astral_cfg, 1.0);
    pm.draw_pixmap(
        (stage_x + 14.0) as i32,
        (stage_y + 12.0) as i32,
        wheel_pm.as_ref(),
        &PixmapPaint::default(),
        Transform::identity(),
        None,
    );

    // Render real Taskbar Popup cleanly at 0.85x scale tucked on right side of hero stage
    let popup_pm = render_tray_popup(
        &astral_cfg,
        TrayPopupState {
            paused: false,
            hovered: Some(TrayPopupAction::OpenStudio),
        },
        1.0,
    );
    let pop_scale = 0.78_f32;
    pm.draw_pixmap(
        0,
        0,
        popup_pm.as_ref(),
        &PixmapPaint {
            quality: tiny_skia::FilterQuality::Bilinear,
            ..Default::default()
        },
        Transform::from_scale(pop_scale, pop_scale).post_translate(stage_x + 422.0, stage_y + 114.0),
        None,
    );

    pm
}

fn render_themes_showcase(base_cfg: &OrbitzConfig) -> Pixmap {
    let w = 1600u32;
    let h = 920u32;
    let mut pm = Pixmap::new(w, h).expect("valid themes showcase pixmap");
    draw_editorial_backdrop(&mut pm);

    // Header
    draw_text_styled(
        &mut pm,
        "SEVEN BESPOKE ANIME-TACTICAL WHEEL THEMES",
        800.0,
        46.0,
        13.0,
        ColorRgba::rgb(0xFF, 0x4E, 0x26),
        TextAlign::Center,
        FontFace::Mono,
        1.6,
    );
    draw_text_styled(
        &mut pm,
        "Every theme has its own vector silhouette, hub geometry, outer orbital & nameplate",
        800.0,
        78.0,
        24.0,
        TEXT_PRI,
        TextAlign::Center,
        FontFace::UiBold,
        -0.1,
    );

    let pad_x = 46.0_f32;
    let gap = 22.0_f32;
    let row1_y = 114.0_f32;
    let card_h = 374.0_f32;
    let card_w = (w as f32 - pad_x * 2.0 - gap * 3.0) / 4.0; // 360.5px each

    // Row 1: 4 themes (Astral01, SolarInk, Astrolabe, Yorha02)
    for (idx, &theme_id) in ThemeId::ALL[0..4].iter().enumerate() {
        let cx = pad_x + idx as f32 * (card_w + gap);
        draw_theme_card(&mut pm, base_cfg, theme_id, cx, row1_y, card_w, card_h);
    }

    // Row 2: 3 themes centered (SchaleSky, SakuraKamon, VerdantRelic)
    let row2_y = row1_y + card_h + 24.0;
    let row2_total_w = card_w * 3.0 + gap * 2.0;
    let row2_start_x = (w as f32 - row2_total_w) * 0.5;
    for (idx, &theme_id) in ThemeId::ALL[4..7].iter().enumerate() {
        let cx = row2_start_x + idx as f32 * (card_w + gap);
        draw_theme_card(&mut pm, base_cfg, theme_id, cx, row2_y, card_w, card_h);
    }

    pm
}

fn draw_theme_card(
    pm: &mut Pixmap,
    base_cfg: &OrbitzConfig,
    theme_id: ThemeId,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
) {
    let spec = ThemeSpec::from_id(theme_id);
    draw_framed_card(pm, x, y, w, h, 16.0, BG_CARD, BORDER_CARD);

    // Crisp top accent bar
    fill_rounded_rect(pm, x + 20.0, y + 1.0, 52.0, 2.5, 1.0, spec.accent_primary);

    // Header inside card: Theme Name + Subtitle + 3 swatch dots
    draw_text_styled(
        pm,
        theme_id.short_name(),
        x + 20.0,
        y + 28.0,
        16.0,
        TEXT_PRI,
        TextAlign::Left,
        FontFace::Display,
        0.5,
    );
    draw_text_styled(
        pm,
        theme_id.subtitle(),
        x + 20.0,
        y + 49.0,
        11.0,
        TEXT_MUTED,
        TextAlign::Left,
        FontFace::Mono,
        0.4,
    );

    let swatches = theme_id.preview_swatches();
    for (si, &col) in swatches.iter().enumerate() {
        let sx = x + w - 22.0 - (2 - si) as f32 * 16.0;
        let sy = y + 32.0;
        fill_circle(pm, sx, sy, 5.5, ColorRgba::rgb(0x28, 0x30, 0x42));
        fill_circle(pm, sx, sy, 4.5, col);
    }

    // Subtle dark stage backing behind wheel
    let wheel_area_y = y + 66.0;
    let wheel_area_h = h - 78.0;
    draw_framed_card(
        pm,
        x + 12.0,
        wheel_area_y,
        w - 24.0,
        wheel_area_h,
        12.0,
        ColorRgba::rgb(0x0B, 0x0E, 0x14),
        ColorRgba::rgb(0x1B, 0x20, 0x2D),
    );

    // Render crisp wheel cleanly fitted into the card stage
    let mut cfg = base_cfg.clone();
    cfg.general.theme = theme_id;
    let state = sample_wheel_state(&cfg);
    let wheel_hi = render_wheel(&state, &cfg, 1.5); // 690x690 oversampled for crisp downscale
    let target_side = (wheel_area_h - 14.0).min(w - 38.0);
    let sc = target_side / wheel_hi.width() as f32;
    let wx = x + (w - target_side) * 0.5;
    let wy = wheel_area_y + (wheel_area_h - target_side) * 0.5;
    pm.draw_pixmap(
        0,
        0,
        wheel_hi.as_ref(),
        &PixmapPaint {
            quality: tiny_skia::FilterQuality::Bilinear,
            ..Default::default()
        },
        Transform::from_scale(sc, sc).post_translate(wx, wy),
        None,
    );
}

fn render_studio_showcase(
    tab1_path: &Path,
    tab2_path: &Path,
    cfg: &OrbitzConfig,
) -> Result<Pixmap, String> {
    let w = 1600u32;
    let h = 610u32;
    let mut pm = Pixmap::new(w, h).expect("valid studio showcase pixmap");
    draw_editorial_backdrop(&mut pm);

    let tab1_pm = Pixmap::load_png(tab1_path).map_err(|e| e.to_string())?;
    let tab2_pm = Pixmap::load_png(tab2_path).map_err(|e| e.to_string())?;
    let tray_pm = render_tray_popup(
        cfg,
        TrayPopupState {
            paused: false,
            hovered: Some(TrayPopupAction::OpenStudio),
        },
        1.5,
    );

    // Section header
    draw_text_styled(
        &mut pm,
        "NATIVE ORBITZ STUDIO & INSTANT TASKBAR POPOVER",
        800.0,
        42.0,
        13.0,
        ColorRgba::rgb(0x18, 0xB8, 0xFF),
        TextAlign::Center,
        FontFace::Mono,
        1.6,
    );
    draw_text_styled(
        &mut pm,
        "Zero-WebView visual configurator with live interactive preview & 1-click theme switcher",
        800.0,
        74.0,
        22.0,
        TEXT_PRI,
        TextAlign::Center,
        FontFace::UiBold,
        -0.1,
    );

    // 3 Clean Editorial Columns: [Studio Tab 1: 604px] [Studio Tab 2: 604px] [Taskbar Popup: 274px]
    let top_y = 112.0_f32;
    let studio_card_w = 604.0_f32;
    let studio_card_h = 446.0_f32;
    let popup_card_w = 266.0_f32;
    let gap = 20.0_f32;
    let start_x = (w as f32 - (studio_card_w * 2.0 + popup_card_w + gap * 2.0)) * 0.5;

    // Card 1: Studio Tab 1
    draw_labeled_screenshot_card(
        &mut pm,
        start_x,
        top_y,
        studio_card_w,
        studio_card_h,
        "01 · WHEEL SLOTS & LIVE PREVIEW",
        &tab1_pm,
    );

    // Card 2: Studio Tab 2
    let x2 = start_x + studio_card_w + gap;
    draw_labeled_screenshot_card(
        &mut pm,
        x2,
        top_y,
        studio_card_w,
        studio_card_h,
        "02 · SHORTCUTS, THEMES & TUNING",
        &tab2_pm,
    );

    // Card 3: Taskbar Popup
    let x3 = x2 + studio_card_w + gap;
    draw_framed_card(&mut pm, x3, top_y, popup_card_w, studio_card_h, 14.0, BG_CARD, BORDER_CARD);
    draw_text_styled(
        &mut pm,
        "03 · TASKBAR POPOVER",
        x3 + 18.0,
        top_y + 24.0,
        11.5,
        TEXT_SEC,
        TextAlign::Left,
        FontFace::Mono,
        0.7,
    );
    let avail_w = popup_card_w - 22.0;
    let avail_h = studio_card_h - 54.0;
    let sc = (avail_w / tray_pm.width() as f32).min(avail_h / tray_pm.height() as f32);
    let dw = tray_pm.width() as f32 * sc;
    let dh = tray_pm.height() as f32 * sc;
    pm.draw_pixmap(
        0,
        0,
        tray_pm.as_ref(),
        &PixmapPaint {
            quality: tiny_skia::FilterQuality::Bilinear,
            ..Default::default()
        },
        Transform::from_scale(sc, sc)
            .post_translate(x3 + (popup_card_w - dw) * 0.5, top_y + 42.0 + (avail_h - dh) * 0.5),
        None,
    );

    Ok(pm)
}

fn draw_labeled_screenshot_card(
    pm: &mut Pixmap,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    label: &str,
    shot: &Pixmap,
) {
    draw_framed_card(pm, x, y, w, h, 14.0, BG_CARD, BORDER_CARD);
    draw_text_styled(
        pm,
        label,
        x + 18.0,
        y + 24.0,
        11.5,
        TEXT_SEC,
        TextAlign::Left,
        FontFace::Mono,
        0.7,
    );
    let inner_x = x + 14.0;
    let inner_y = y + 44.0;
    let avail_w = w - 28.0;
    let avail_h = h - 58.0;
    let sc = (avail_w / shot.width() as f32).min(avail_h / shot.height() as f32);
    let dw = shot.width() as f32 * sc;
    let dh = shot.height() as f32 * sc;
    let dx = inner_x + (avail_w - dw) * 0.5;
    let dy = inner_y + (avail_h - dh) * 0.5;

    pm.draw_pixmap(
        0,
        0,
        shot.as_ref(),
        &PixmapPaint {
            quality: tiny_skia::FilterQuality::Bilinear,
            ..Default::default()
        },
        Transform::from_scale(sc, sc).post_translate(dx, dy),
        None,
    );

    // Crisp hairline border around embedded screenshot
    if let Some(border) = rounded_rect_path(dx, dy, dw, dh, 8.0) {
        let st = Stroke {
            width: 1.0,
            ..Default::default()
        };
        pm.stroke_path(&border, &paint(ColorRgba::new(255, 255, 255, 28)), &st, Transform::identity(), None);
    }
}

fn draw_editorial_backdrop(pm: &mut Pixmap) {
    let w = pm.width() as f32;
    let h = pm.height() as f32;
    pm.fill(Color::from_rgba8(BG_CANVAS.r, BG_CANVAS.g, BG_CANVAS.b, 255));

    // Crisp subtle matte dot-grid (matching LinkRay editorial aesthetic!)
    let dot_paint = paint(ColorRgba::new(255, 255, 255, 13));
    let mut pb = PathBuilder::new();
    let step = 24;
    for gy in (16..pm.height()).step_by(step) {
        for gx in (16..pm.width()).step_by(step) {
            pb.push_circle(gx as f32, gy as f32, 1.0);
        }
    }
    if let Some(p) = pb.finish() {
        pm.fill_path(&p, &dot_paint, FillRule::Winding, Transform::identity(), None);
    }

    // Subtle crisp outer border
    if let Some(p) = rounded_rect_path(1.0, 1.0, w - 2.0, h - 2.0, 18.0) {
        let st = Stroke {
            width: 1.2,
            ..Default::default()
        };
        pm.stroke_path(
            &p,
            &paint(ColorRgba::new(255, 255, 255, 22)),
            &st,
            Transform::identity(),
            None,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_framed_card(
    pm: &mut Pixmap,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    r: f32,
    fill: ColorRgba,
    border: ColorRgba,
) {
    if let Some(p) = rounded_rect_path(x, y, w, h, r) {
        pm.fill_path(&p, &paint(fill), FillRule::Winding, Transform::identity(), None);
        let st = Stroke {
            width: 1.0,
            ..Default::default()
        };
        pm.stroke_path(&p, &paint(border), &st, Transform::identity(), None);
    }
}

fn fill_rounded_rect(pm: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, r: f32, col: ColorRgba) {
    if let Some(p) = rounded_rect_path(x, y, w, h, r) {
        pm.fill_path(&p, &paint(col), FillRule::Winding, Transform::identity(), None);
    }
}

fn fill_circle(pm: &mut Pixmap, cx: f32, cy: f32, r: f32, col: ColorRgba) {
    let mut pb = PathBuilder::new();
    pb.push_circle(cx, cy, r);
    if let Some(p) = pb.finish() {
        pm.fill_path(&p, &paint(col), FillRule::Winding, Transform::identity(), None);
    }
}

fn paint(c: ColorRgba) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color(Color::from_rgba8(c.r, c.g, c.b, c.a));
    p.anti_alias = true;
    p
}

fn rounded_rect_path(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<SkiaPath> {
    let r = r.min(w * 0.5).min(h * 0.5).max(0.0);
    let mut pb = PathBuilder::new();
    pb.move_to(x + r, y);
    pb.line_to(x + w - r, y);
    pb.quad_to(x + w, y, x + w, y + r);
    pb.line_to(x + w, y + h - r);
    pb.quad_to(x + w, y + h, x + w - r, y + h);
    pb.line_to(x + r, y + h);
    pb.quad_to(x, y + h, x, y + h - r);
    pb.line_to(x, y + r);
    pb.quad_to(x, y, x + r, y);
    pb.close();
    pb.finish()
}
