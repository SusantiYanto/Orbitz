mod draw;
mod util;

use draw::{
    blit_pixmap_over, draw_dot, draw_rounded_box, draw_section_label, draw_tag_pill, fill_rect,
};
use orbitz_audio::SfxEngine;
use orbitz_core::fsm::{SfxCue, WHEEL_HALF_EXTENT, WHEEL_SURFACE_LOGICAL_SIZE};
use orbitz_core::geometry::{MonitorRect, Point2D};
use orbitz_core::{
    ActionConfig, ColorRgba, GestureCommand, GestureEvent, GestureFsm, OrbitzConfig, SliceConfig,
    ThemeId, ThemeSpec, TriggerMode,
};
use orbitz_render::{
    AVAILABLE_ICONS, FontFace, Pixmap, TextAlign, draw_icon, draw_text_styled,
    render_app_logo_pixmap, render_app_logo_rgba, render_wheel_into, wheel_pixmap_dimensions,
};
use softbuffer::{Context, Surface};
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};
use tiny_skia::Color;
use util::{
    compass_dir_label, domain_label_from_url, logical_key_to_token, read_system_clipboard_text,
    truncate_left,
};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, KeyEvent, Modifiers, MouseButton, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key, NamedKey};
use winit::window::{Icon as WinitIcon, Window, WindowId};

const DEFAULT_W: f32 = 1100.0;
const DEFAULT_H: f32 = 680.0;
const MIN_W: f32 = 900.0;
const MIN_H: f32 = 590.0;
const HEADER_H: f32 = 58.0;
const FOOTER_H: f32 = 34.0;

// Calm Linear / Teenage Engineering matte neutral palette (60-30-10 restraint)
const BG_CANVAS: ColorRgba = ColorRgba::rgb(0x0B, 0x0D, 0x11);
const BG_PANEL: ColorRgba = ColorRgba::rgb(0x10, 0x13, 0x1A);
const BG_CARD: ColorRgba = ColorRgba::rgb(0x15, 0x19, 0x22);
const BG_CARD_HOVER: ColorRgba = ColorRgba::rgb(0x1B, 0x21, 0x2D);
const BG_INPUT: ColorRgba = ColorRgba::rgb(0x0D, 0x10, 0x16);
const BORDER_SUBTLE: ColorRgba = ColorRgba::rgb(0x22, 0x28, 0x36);
const BORDER_HOVER: ColorRgba = ColorRgba::rgb(0x36, 0x40, 0x54);
const TEXT_PRIMARY: ColorRgba = ColorRgba::rgb(0xF3, 0xF5, 0xF9);
const TEXT_SECONDARY: ColorRgba = ColorRgba::rgb(0x92, 0x9C, 0xAE);
const TEXT_MUTED: ColorRgba = ColorRgba::rgb(0x5E, 0x67, 0x78);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StudioTab {
    AppsWheel,
    ShortcutTheme,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TextFieldId {
    SliceLabel,
    SliceTarget,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RecordTarget {
    PrimaryTrigger,
    FallbackTrigger,
    SliceHotkey,
}

#[derive(Debug, Clone, Copy)]
struct HitRect {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    action: HitAction,
}

impl HitRect {
    fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && px <= self.x + self.w && py >= self.y && py <= self.y + self.h
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SliderId {
    Deadzone,
    WheelRadius,
    SfxVolume,
}

#[derive(Debug, Clone, Copy)]
struct SliderHit {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    id: SliderId,
}

impl SliderHit {
    fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x - 8.0
            && px <= self.x + self.w + 8.0
            && py >= self.y - 8.0
            && py <= self.y + self.h + 8.0
    }

    fn normalized(&self, px: f32) -> f32 {
        ((px - self.x) / self.w.max(1.0)).clamp(0.0, 1.0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SliceActionKind {
    App,
    Url,
    Folder,
    Hotkey,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HitAction {
    SwitchTab(StudioTab),
    SelectSlice(usize),
    AddSlice,
    DeleteSlice,
    MoveSliceUp,
    MoveSliceDown,
    SetSliceKind(SliceActionKind),
    FocusTextField(TextFieldId),
    BrowseTarget,
    StartRecording(RecordTarget),
    AssignIcon(usize),
    SelectTheme(ThemeId),
    SelectTriggerPreset(usize),
    SelectMode(TriggerMode),
    ToggleCompass,
    ToggleSfx,
    OpenConfigFile,
    SaveConfig,
}

/// Dynamic responsive layout metrics recalculated cleanly for any window size & DPI!
#[derive(Debug, Clone, Copy)]
struct ResponsiveLayout {
    w: f32,
    h: f32,
    pad: f32,
    left_w: f32,
    left_x: f32,
    top_y: f32,
    content_w: f32,
    col_gap: f32,
    col_w: f32,
    stage_x: f32,
    stage_y: f32,
    stage_w: f32,
    stage_h: f32,
    card_x: f32,
    card_y: f32,
    card_w: f32,
    card_h: f32,
    wheel_cx: f32,
    wheel_cy: f32,
    wheel_fit: f32,
}

impl ResponsiveLayout {
    fn compute(w: f32, h: f32) -> Self {
        let w = w.max(MIN_W);
        let h = h.max(MIN_H);
        let pad = if w >= 1280.0 { 28.0 } else { 22.0 };
        let body_h = (h - HEADER_H - FOOTER_H).max(360.0);

        // True balanced 50/50 split on all screen sizes (never leaves a giant empty right void!)
        let left_w = (w * 0.50).clamp(468.0, (w - 420.0).max(468.0));
        let content_w = (left_w - pad * 2.0).min(680.0);
        let left_x = ((left_w - content_w) * 0.5).max(pad);
        let top_y = HEADER_H + ((body_h - 562.0) * 0.38).clamp(18.0, 128.0);
        let col_gap = 10.0;
        let col_w = (content_w - col_gap) * 0.5;

        let stage_x = left_w;
        let stage_y = HEADER_H;
        let stage_w = (w - stage_x).max(340.0);
        let stage_h = body_h;

        // Centered proportional Live Preview frame inside the right pane
        let card_w = (stage_w - pad * 2.0).clamp(360.0, 680.0);
        let card_h = (stage_h - pad * 2.0).clamp(420.0, 680.0);
        let card_x = stage_x + (stage_w - card_w) * 0.5;
        let card_y = stage_y + (stage_h - card_h) * 0.5;

        let wheel_cx = card_x + card_w * 0.5;
        let wheel_cy = card_y + card_h * 0.52;
        let avail = (card_w - 40.0).min(card_h - 108.0).max(260.0);
        let wheel_fit = (avail / WHEEL_SURFACE_LOGICAL_SIZE).clamp(0.75, 1.24);

        Self {
            w,
            h,
            pad,
            left_w,
            left_x,
            top_y,
            content_w,
            col_gap,
            col_w,
            stage_x,
            stage_y,
            stage_w,
            stage_h,
            card_x,
            card_y,
            card_w,
            card_h,
            wheel_cx,
            wheel_cy,
            wheel_fit,
        }
    }
}

const TRIGGER_PRESETS: [&str; 4] = ["Mouse4", "Mouse5", "Alt+Q", "Ctrl+Space"];

/// Launches the transient `Orbitz Studio` responsive visual configurator window.
pub fn run_studio(config_path: PathBuf) -> Result<(), String> {
    let cfg = OrbitzConfig::load_or_create(&config_path).map_err(|e| e.to_string())?;
    let event_loop = EventLoop::new().map_err(|e| e.to_string())?;
    event_loop.set_control_flow(ControlFlow::Wait);

    let mut app = StudioApp::new(config_path, cfg);
    event_loop.run_app(&mut app).map_err(|e| e.to_string())
}

/// Renders a crisp HiDPI PNG screenshot of Orbitz Studio at default `1100x680` (for visual QA & docs).
pub fn export_studio_preview(
    cfg: &OrbitzConfig,
    tab: StudioTab,
    out_path: &Path,
) -> Result<(), String> {
    export_studio_preview_sized(cfg, tab, DEFAULT_W, DEFAULT_H, 2.0, out_path)
}

/// Renders a PNG screenshot of Orbitz Studio at any target logical resolution & DPI scale.
pub fn export_studio_preview_sized(
    cfg: &OrbitzConfig,
    tab: StudioTab,
    width: f32,
    height: f32,
    scale: f32,
    out_path: &Path,
) -> Result<(), String> {
    let mut app = StudioApp::new(PathBuf::from("orbitz.toml"), cfg.clone());
    app.tab = tab;
    let layout = ResponsiveLayout::compute(width, height);
    app.recenter_preview_fsm(layout);
    app.preview_fsm.handle(
        GestureEvent::PointerMoved {
            cursor: Point2D::new(layout.wheel_cx + 84.0, layout.wheel_cy - 48.0),
            now_ms: 40,
        },
        &app.cfg,
    );
    for t in 0..45 {
        app.preview_fsm.handle(
            GestureEvent::Tick {
                dt_sec: 1.0 / 120.0,
                now_ms: 45 + t * 8,
            },
            &app.cfg,
        );
    }
    let pw = (width * scale).round() as u32;
    let ph = (height * scale).round() as u32;
    let mut pm = Pixmap::new(pw, ph).ok_or("Failed to create preview pixmap")?;
    app.draw_scene(&mut pm, layout, scale);
    pm.save_png(out_path).map_err(|e| e.to_string())
}

struct StudioApp {
    config_path: PathBuf,
    cfg: OrbitzConfig,
    tab: StudioTab,
    selected_slice: usize,
    focused_field: Option<TextFieldId>,
    recording: Option<RecordTarget>,
    modifiers: Modifiers,
    unsaved: bool,
    window: Option<Rc<Window>>,
    surface: Option<Surface<Rc<Window>, Rc<Window>>>,
    surface_size: (u32, u32),
    canvas_pm: Option<Pixmap>,
    wheel_pm: Option<Pixmap>,
    logo_pm: Option<Pixmap>,
    ui_dirty: bool,
    last_hovered_hit: Option<usize>,
    last_redraw_at: Instant,
    layout: ResponsiveLayout,
    preview_fsm: GestureFsm,
    sfx: SfxEngine,
    cursor_logical: Point2D,
    dragging_slider: Option<SliderId>,
    hits: Vec<HitRect>,
    sliders: Vec<SliderHit>,
    status_banner: String,
    start_time: Instant,
    last_frame: Instant,
}

impl StudioApp {
    fn new(config_path: PathBuf, cfg: OrbitzConfig) -> Self {
        let layout = ResponsiveLayout::compute(DEFAULT_W, DEFAULT_H);
        let mut app = Self {
            config_path,
            cfg,
            tab: StudioTab::AppsWheel,
            selected_slice: 0,
            focused_field: None,
            recording: None,
            modifiers: Modifiers::default(),
            unsaved: false,
            window: None,
            surface: None,
            surface_size: (0, 0),
            canvas_pm: None,
            wheel_pm: None,
            logo_pm: None,
            ui_dirty: true,
            last_hovered_hit: None,
            last_redraw_at: Instant::now() - Duration::from_secs(1),
            layout,
            preview_fsm: GestureFsm::new(),
            sfx: SfxEngine::spawn(),
            cursor_logical: Point2D::new(layout.wheel_cx, layout.wheel_cy),
            dragging_slider: None,
            hits: Vec::with_capacity(64),
            sliders: Vec::with_capacity(6),
            status_banner: "Select a slot to customize, then click Save Changes.".to_string(),
            start_time: Instant::now(),
            last_frame: Instant::now(),
        };
        app.recenter_preview_fsm(layout);
        app
    }

    fn recenter_preview_fsm(&mut self, layout: ResponsiveLayout) {
        self.layout = layout;
        self.preview_fsm = GestureFsm::new();
        self.preview_fsm.handle(
            GestureEvent::TriggerPressed {
                cursor: Point2D::new(layout.wheel_cx, layout.wheel_cy),
                monitor: MonitorRect {
                    x: 0,
                    y: 0,
                    width: layout.w.round() as i32,
                    height: layout.h.round() as i32,
                    scale_factor_x100: 100,
                },
                now_ms: 0,
                force_toggle: true,
            },
            &self.cfg,
        );
    }

    fn current_slice_kind(&self) -> SliceActionKind {
        match self.cfg.slices.get(self.selected_slice).map(|s| &s.action) {
            Some(ActionConfig::LaunchApp { .. }) => SliceActionKind::App,
            Some(ActionConfig::OpenUrl { .. }) => SliceActionKind::Url,
            Some(ActionConfig::OpenFolder { .. }) => SliceActionKind::Folder,
            Some(ActionConfig::Hotkey { .. }) => SliceActionKind::Hotkey,
            None => SliceActionKind::App,
        }
    }

    fn apply_slider_value(&mut self, id: SliderId, t: f32) {
        let t = t.clamp(0.0, 1.0);
        match id {
            SliderId::Deadzone => {
                self.cfg.wheel.radius_inner = (24.0 + t * 34.0).round();
                self.status_banner = format!("Center deadzone set to {:.0} px", self.cfg.wheel.radius_inner);
            }
            SliderId::WheelRadius => {
                self.cfg.wheel.radius_outer = (112.0 + t * 44.0).round();
                self.status_banner = format!("Wheel radius set to {:.0} px", self.cfg.wheel.radius_outer);
            }
            SliderId::SfxVolume => {
                self.cfg.general.sfx_volume = (t * 20.0).round() / 20.0;
                self.status_banner = format!("Sound volume set to {:.0}%", self.cfg.general.sfx_volume * 100.0);
            }
        }
        self.unsaved = true;
        self.ui_dirty = true;
    }

    fn apply_recorded_shortcut(&mut self, target: RecordTarget, chord: String) {
        match target {
            RecordTarget::PrimaryTrigger => {
                self.cfg.general.trigger = chord.clone();
                self.status_banner = format!("Primary trigger updated to {}", chord.to_uppercase());
            }
            RecordTarget::FallbackTrigger => {
                self.cfg.general.fallback_trigger = chord.clone();
                self.status_banner = format!("Fallback trigger updated to {}", chord.to_uppercase());
            }
            RecordTarget::SliceHotkey => {
                if let Some(slice) = self.cfg.slices.get_mut(self.selected_slice) {
                    slice.action = ActionConfig::Hotkey {
                        keys: chord
                            .split('+')
                            .map(|s| s.trim().to_string())
                            .filter(|s| !s.is_empty())
                            .collect(),
                    };
                    self.status_banner = format!(
                        "Slot {:02} shortcut updated to {}",
                        self.selected_slice + 1,
                        chord.to_uppercase()
                    );
                }
            }
        }
        self.recording = None;
        self.unsaved = true;
        self.ui_dirty = true;
        self.sfx.play(
            SfxCue::Confirm,
            self.cfg.general.sfx_enabled,
            self.cfg.general.sfx_volume,
        );
    }

    fn handle_browse_target(&mut self) {
        let kind = self.current_slice_kind();
        match kind {
            SliceActionKind::App => {
                #[cfg(target_os = "windows")]
                let dlg = rfd::FileDialog::new()
                    .set_title("Select Application (.exe / .lnk / .app)")
                    .add_filter("Applications & Shortcuts", &["exe", "lnk", "bat", "cmd"])
                    .add_filter("All Files", &["*"]);
                #[cfg(not(target_os = "windows"))]
                let dlg = rfd::FileDialog::new()
                    .set_title("Select Application (.exe / .lnk / .app)");
                if let Some(path) = dlg.pick_file() {
                    let stem = path
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or("APP")
                        .to_ascii_uppercase();
                    let short_name: String = stem.chars().take(10).collect();
                    let full_path = path.to_string_lossy().to_string();
                    if let Some(slice) = self.cfg.slices.get_mut(self.selected_slice) {
                        slice.label = short_name.clone();
                        slice.action = ActionConfig::LaunchApp {
                            command: full_path,
                            args: vec![],
                        };
                        self.unsaved = true;
                        self.status_banner = format!("Selected application: {short_name}");
                    }
                }
            }
            SliceActionKind::Folder => {
                if let Some(folder) = rfd::FileDialog::new().set_title("Select Folder").pick_folder()
                {
                    let name = folder
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or("FOLDER")
                        .to_ascii_uppercase();
                    let short_name: String = name.chars().take(10).collect();
                    let full_path = folder.to_string_lossy().to_string();
                    if let Some(slice) = self.cfg.slices.get_mut(self.selected_slice) {
                        slice.label = short_name.clone();
                        slice.icon = "folder".to_string();
                        slice.action = ActionConfig::OpenFolder { path: full_path };
                        self.unsaved = true;
                        self.status_banner = format!("Selected folder: {short_name}");
                    }
                }
            }
            SliceActionKind::Hotkey => {
                self.recording = Some(RecordTarget::SliceHotkey);
                self.focused_field = None;
                self.status_banner = "Press a shortcut key combination now (Esc to cancel)...".to_string();
            }
            SliceActionKind::Url => {
                if let Some(pasted) = read_system_clipboard_text() {
                    let trimmed = pasted.trim().to_string();
                    if !trimmed.is_empty() {
                        if let Some(slice) = self.cfg.slices.get_mut(self.selected_slice) {
                            slice.action = ActionConfig::OpenUrl {
                                url: trimmed.clone(),
                            };
                            slice.icon = "globe".to_string();
                            if slice.label.starts_with("APP ") || slice.label.is_empty() {
                                slice.label = domain_label_from_url(&trimmed);
                            }
                            self.unsaved = true;
                            self.status_banner = format!("Pasted URL for {}", slice.label);
                        }
                    } else {
                        self.focused_field = Some(TextFieldId::SliceTarget);
                        self.status_banner = "Clipboard is empty — type a website URL manually.".to_string();
                    }
                } else {
                    self.focused_field = Some(TextFieldId::SliceTarget);
                    self.status_banner = "Type a website URL (e.g. youtube.com).".to_string();
                }
            }
        }
        self.ui_dirty = true;
    }

    fn handle_action(&mut self, action: HitAction) {
        self.focused_field = None;
        if !matches!(action, HitAction::StartRecording(_)) {
            self.recording = None;
        }

        match action {
            HitAction::SwitchTab(tab) => {
                self.tab = tab;
                self.sfx.play(
                    SfxCue::Open,
                    self.cfg.general.sfx_enabled,
                    self.cfg.general.sfx_volume,
                );
            }
            HitAction::SelectSlice(idx) => {
                if idx < self.cfg.slices.len() {
                    self.selected_slice = idx;
                    self.status_banner = format!(
                        "Editing Slot {:02} ({})",
                        idx + 1,
                        self.cfg.slices[idx].label
                    );
                }
            }
            HitAction::AddSlice => {
                if self.cfg.slices.len() < 8 {
                    let num = self.cfg.slices.len() + 1;
                    self.cfg.slices.push(SliceConfig {
                        label: format!("APP {num}"),
                        icon: "grid".to_string(),
                        action: ActionConfig::LaunchApp {
                            command: String::new(),
                            args: vec![],
                        },
                    });
                    self.selected_slice = self.cfg.slices.len() - 1;
                    self.unsaved = true;
                    self.status_banner =
                        format!("Added Slot {:02} — browse an app or enter a URL.", num);
                } else {
                    self.status_banner = "Maximum 8 slots reached on the radial wheel.".to_string();
                }
            }
            HitAction::DeleteSlice => {
                if self.cfg.slices.len() > 2 && self.selected_slice < self.cfg.slices.len() {
                    let removed = self.cfg.slices.remove(self.selected_slice);
                    if self.selected_slice >= self.cfg.slices.len() {
                        self.selected_slice = self.cfg.slices.len().saturating_sub(1);
                    }
                    self.unsaved = true;
                    self.status_banner = format!("Removed slot '{}'.", removed.label);
                } else {
                    self.status_banner = "At least 2 slots are required on the wheel.".to_string();
                }
            }
            HitAction::MoveSliceUp => {
                if self.selected_slice > 0 && self.selected_slice < self.cfg.slices.len() {
                    self.cfg
                        .slices
                        .swap(self.selected_slice, self.selected_slice - 1);
                    self.selected_slice -= 1;
                    self.unsaved = true;
                }
            }
            HitAction::MoveSliceDown => {
                if self.selected_slice + 1 < self.cfg.slices.len() {
                    self.cfg
                        .slices
                        .swap(self.selected_slice, self.selected_slice + 1);
                    self.selected_slice += 1;
                    self.unsaved = true;
                }
            }
            HitAction::SetSliceKind(kind) => {
                if let Some(slice) = self.cfg.slices.get_mut(self.selected_slice) {
                    slice.action = match kind {
                        SliceActionKind::App => ActionConfig::LaunchApp {
                            command: String::new(),
                            args: vec![],
                        },
                        SliceActionKind::Url => {
                            slice.icon = "globe".to_string();
                            ActionConfig::OpenUrl {
                                url: "https://".to_string(),
                            }
                        }
                        SliceActionKind::Folder => {
                            slice.icon = "folder".to_string();
                            ActionConfig::OpenFolder {
                                path: String::new(),
                            }
                        }
                        SliceActionKind::Hotkey => {
                            slice.icon = "spark".to_string();
                            ActionConfig::Hotkey {
                                keys: vec!["Ctrl".to_string(), "Shift".to_string(), "M".to_string()],
                            }
                        }
                    };
                    self.unsaved = true;
                    self.status_banner = format!("Slot type changed to {:?}.", kind);
                }
            }
            HitAction::FocusTextField(field) => {
                self.focused_field = Some(field);
                self.status_banner = match field {
                    TextFieldId::SliceLabel => {
                        "Typing label (max 10 chars) — press Enter when done.".to_string()
                    }
                    TextFieldId::SliceTarget => {
                        "Typing path, URL, or shortcut — press Enter when done.".to_string()
                    }
                };
            }
            HitAction::BrowseTarget => self.handle_browse_target(),
            HitAction::StartRecording(target) => {
                self.recording = Some(target);
                self.status_banner =
                    "Recording shortcut... press any key or Mouse4/Mouse5 (Esc to cancel)."
                        .to_string();
            }
            HitAction::AssignIcon(icon_idx) => {
                if let Some(&icon_name) = AVAILABLE_ICONS.get(icon_idx)
                    && let Some(slice) = self.cfg.slices.get_mut(self.selected_slice)
                {
                    slice.icon = icon_name.to_string();
                    self.unsaved = true;
                }
            }
            HitAction::SelectTheme(theme) => {
                self.cfg.general.theme = theme;
                self.unsaved = true;
                self.status_banner = format!("Theme preview: {}", theme.display_name());
                self.sfx.play(
                    SfxCue::SectorTick { index: 2 },
                    self.cfg.general.sfx_enabled,
                    self.cfg.general.sfx_volume,
                );
            }
            HitAction::SelectTriggerPreset(idx) => {
                if let Some(&tr) = TRIGGER_PRESETS.get(idx) {
                    self.cfg.general.trigger = tr.to_string();
                    self.unsaved = true;
                    self.status_banner = format!("Primary trigger set to {}.", tr.to_uppercase());
                }
            }
            HitAction::SelectMode(mode) => {
                self.cfg.general.mode = mode;
                self.unsaved = true;
                self.status_banner = format!("Trigger mode set to {:?}.", mode);
            }
            HitAction::ToggleCompass => {
                self.cfg.wheel.show_telemetry_ring = !self.cfg.wheel.show_telemetry_ring;
                self.unsaved = true;
            }
            HitAction::ToggleSfx => {
                self.cfg.general.sfx_enabled = !self.cfg.general.sfx_enabled;
                self.unsaved = true;
            }
            HitAction::OpenConfigFile => {
                let _ = open::that(&self.config_path);
                self.status_banner = format!("Opened {}", self.config_path.display());
            }
            HitAction::SaveConfig => match self.cfg.save_to_path(&self.config_path) {
                Ok(()) => {
                    self.unsaved = false;
                    self.status_banner = "Saved — changes are now live on the radial wheel.".to_string();
                    self.sfx.play(
                        SfxCue::Confirm,
                        self.cfg.general.sfx_enabled,
                        self.cfg.general.sfx_volume,
                    );
                }
                Err(err) => {
                    self.status_banner = format!("Save error: {err}");
                }
            },
        }
        self.ui_dirty = true;
    }

    fn handle_keyboard(&mut self, event: KeyEvent) {
        if event.state != ElementState::Pressed {
            return;
        }

        if let Some(target) = self.recording {
            if event.logical_key == Key::Named(NamedKey::Escape) {
                self.recording = None;
                self.status_banner = "Shortcut recording canceled.".to_string();
                self.ui_dirty = true;
                return;
            }
            if let Some(key_name) = logical_key_to_token(&event.logical_key) {
                let mut parts = Vec::new();
                let m = self.modifiers.state();
                if m.control_key() {
                    parts.push("Ctrl".to_string());
                }
                if m.alt_key() {
                    parts.push("Alt".to_string());
                }
                if m.shift_key() {
                    parts.push("Shift".to_string());
                }
                if m.super_key() {
                    parts.push(if cfg!(target_os = "macos") {
                        "Cmd".to_string()
                    } else {
                        "Win".to_string()
                    });
                }
                parts.push(key_name);
                self.apply_recorded_shortcut(target, parts.join("+"));
            }
            return;
        }

        let Some(field) = self.focused_field else {
            return;
        };
        if matches!(
            event.logical_key,
            Key::Named(NamedKey::Enter) | Key::Named(NamedKey::Escape)
        ) {
            self.focused_field = None;
            self.status_banner = "Done editing — click Save Changes to apply.".to_string();
            self.ui_dirty = true;
            return;
        }

        if let Some(slice) = self.cfg.slices.get_mut(self.selected_slice) {
            let ctrl_or_cmd = self.modifiers.state().control_key() || self.modifiers.state().super_key();

            if ctrl_or_cmd {
                if matches!(&event.logical_key, Key::Character(c) if c.eq_ignore_ascii_case("v")) {
                    if let Some(pasted) = read_system_clipboard_text() {
                        let clean: String = pasted.trim().chars().filter(|c| !c.is_control()).collect();
                        match field {
                            TextFieldId::SliceLabel => {
                                slice.label = clean.to_ascii_uppercase().chars().take(12).collect();
                            }
                            TextFieldId::SliceTarget => {
                                slice.action.set_target_string(clean.clone());
                                if matches!(slice.action, ActionConfig::OpenUrl { .. })
                                    && (slice.label.starts_with("APP ") || slice.label.is_empty())
                                {
                                    slice.label = domain_label_from_url(&clean);
                                }
                            }
                        }
                        self.unsaved = true;
                        self.ui_dirty = true;
                    }
                    return;
                }
                if event.logical_key == Key::Named(NamedKey::Backspace) {
                    match field {
                        TextFieldId::SliceLabel => slice.label.clear(),
                        TextFieldId::SliceTarget => slice.action.set_target_string(String::new()),
                    }
                    self.unsaved = true;
                    self.ui_dirty = true;
                    return;
                }
            }

            match field {
                TextFieldId::SliceLabel => {
                    if event.logical_key == Key::Named(NamedKey::Backspace) {
                        slice.label.pop();
                        self.unsaved = true;
                    } else if let Some(txt) = event.text {
                        for ch in txt.chars() {
                            if !ch.is_control() && slice.label.chars().count() < 12 {
                                slice.label.push(ch.to_ascii_uppercase());
                                self.unsaved = true;
                            }
                        }
                    }
                }
                TextFieldId::SliceTarget => {
                    let mut cur = slice.action.target_display();
                    if event.logical_key == Key::Named(NamedKey::Backspace) {
                        cur.pop();
                        slice.action.set_target_string(cur);
                        self.unsaved = true;
                    } else if let Some(txt) = event.text {
                        for ch in txt.chars() {
                            if !ch.is_control() {
                                cur.push(ch);
                                self.unsaved = true;
                            }
                        }
                        slice.action.set_target_string(cur);
                    }
                }
            }
            self.ui_dirty = true;
        }
    }

    fn render_frame(&mut self) {
        let now = Instant::now();
        let dt = now.duration_since(self.last_frame).as_secs_f32().min(0.05);
        self.last_frame = now;
        let now_ms = now.duration_since(self.start_time).as_millis() as u64;

        let cmds = self
            .preview_fsm
            .handle(GestureEvent::Tick { dt_sec: dt, now_ms }, &self.cfg);
        for cmd in cmds {
            if let GestureCommand::PlaySfx(cue) = cmd {
                self.sfx
                    .play(cue, self.cfg.general.sfx_enabled, self.cfg.general.sfx_volume);
            }
        }

        let (size, dpi_scale) = match self.window.as_ref() {
            Some(win) => (win.inner_size(), (win.scale_factor() as f32).clamp(1.0, 3.0)),
            None => return,
        };
        if size.width == 0 || size.height == 0 || self.surface.is_none() {
            return;
        }

        let needs_alloc = self
            .canvas_pm
            .as_ref()
            .map(|p| p.width() != size.width || p.height() != size.height)
            .unwrap_or(true);
        if needs_alloc {
            self.canvas_pm = Pixmap::new(size.width, size.height);
            self.ui_dirty = true;
        }
        let Some(mut pm) = self.canvas_pm.take() else {
            return;
        };

        // True 1:1 physical HiDPI rendering — never stretches or blurs!
        let logical_w = size.width as f32 / dpi_scale;
        let logical_h = size.height as f32 / dpi_scale;
        let layout = ResponsiveLayout::compute(logical_w, logical_h);
        if (layout.wheel_cx - self.layout.wheel_cx).abs() > 1.0
            || (layout.wheel_cy - self.layout.wheel_cy).abs() > 1.0
        {
            self.recenter_preview_fsm(layout);
            self.ui_dirty = true;
        } else {
            self.layout = layout;
        }

        // Fast-path stage-only redraw: when sweeping the live wheel preview, NEVER re-render
        // the static left panel / header / footer (10x faster -> silky 120+ FPS!).
        if self.ui_dirty {
            self.draw_scene(&mut pm, layout, dpi_scale);
        } else {
            let accent = ThemeSpec::from_id(self.cfg.general.theme).accent_primary;
            self.draw_stage_dynamic_only(&mut pm, layout, accent, dpi_scale);
        }

        if let Some(surface) = self.surface.as_mut() {
            if self.surface_size != (size.width, size.height) {
                let _ = surface.resize(
                    NonZeroU32::new(size.width).unwrap(),
                    NonZeroU32::new(size.height).unwrap(),
                );
                self.surface_size = (size.width, size.height);
            }
            if let Ok(mut buf) = surface.buffer_mut() {
                let (src_px, _) = pm.data().as_chunks::<4>();
                for (dst, px) in buf.iter_mut().zip(src_px.iter()) {
                    *dst = ((px[0] as u32) << 16) | ((px[1] as u32) << 8) | (px[2] as u32);
                }
                let _ = buf.present();
            }
        }
        self.canvas_pm = Some(pm);
        self.preview_fsm.mark_rendered();
        self.ui_dirty = false;
        self.last_redraw_at = Instant::now();
    }

    fn draw_scene(&mut self, pm: &mut Pixmap, l: ResponsiveLayout, s: f32) {
        self.hits.clear();
        self.sliders.clear();

        let active_theme = ThemeSpec::from_id(self.cfg.general.theme);
        let accent = active_theme.accent_primary;

        // 1. Calm matte canvas + crisp elevated left control panel
        pm.fill(Color::from_rgba8(BG_CANVAS.r, BG_CANVAS.g, BG_CANVAS.b, 255));
        fill_rect(
            pm,
            0.0,
            HEADER_H * s,
            l.left_w * s,
            (l.h - HEADER_H - FOOTER_H) * s,
            BG_PANEL,
        );
        // Hairline vertical split divider between left console & right stage
        fill_rect(
            pm,
            l.left_w * s,
            HEADER_H * s,
            1.0 * s,
            (l.h - HEADER_H - FOOTER_H) * s,
            BORDER_SUBTLE,
        );

        // 2. Minimalist Top Header (no hazard stripes, no clutter!)
        fill_rect(pm, 0.0, 0.0, l.w * s, HEADER_H * s, BG_PANEL);
        fill_rect(pm, 0.0, (HEADER_H - 1.0) * s, l.w * s, 1.0 * s, BORDER_SUBTLE);

        let logo_px = (32.0 * s).round().max(16.0) as u32;
        if self
            .logo_pm
            .as_ref()
            .map(|p| p.width() != logo_px)
            .unwrap_or(true)
        {
            self.logo_pm = Some(render_app_logo_pixmap(logo_px));
        }
        if let Some(logo) = self.logo_pm.as_ref() {
            blit_pixmap_over(
                pm,
                logo,
                (l.pad * s).round() as i32,
                ((HEADER_H - 32.0) * 0.5 * s).round() as i32,
            );
        }
        draw_text_styled(
            pm,
            "Orbitz",
            (l.pad + 42.0) * s,
            (HEADER_H * 0.5) * s,
            16.5 * s,
            TEXT_PRIMARY,
            TextAlign::Left,
            FontFace::Display,
            0.2 * s,
        );
        draw_text_styled(
            pm,
            "Studio",
            (l.pad + 98.0) * s,
            (HEADER_H * 0.5 + 0.5) * s,
            12.5 * s,
            TEXT_MUTED,
            TextAlign::Left,
            FontFace::UiRegular,
            0.1 * s,
        );

        // Centered clean segmented tab control
        let seg_w = 328.0;
        let seg_h = 34.0;
        let seg_x = (l.w * 0.5 - seg_w * 0.5).max(l.pad + 158.0);
        let seg_y = (HEADER_H - seg_h) * 0.5;
        draw_rounded_box(
            pm,
            seg_x * s,
            seg_y * s,
            seg_w * s,
            seg_h * s,
            8.0 * s,
            BG_INPUT,
            BORDER_SUBTLE,
            1.0 * s,
        );
        self.draw_segmented_tab(
            pm,
            seg_x + 3.0,
            seg_y + 3.0,
            seg_w * 0.5 - 4.0,
            seg_h - 6.0,
            "Wheel Slots",
            StudioTab::AppsWheel,
            s,
        );
        self.draw_segmented_tab(
            pm,
            seg_x + seg_w * 0.5 + 1.0,
            seg_y + 3.0,
            seg_w * 0.5 - 4.0,
            seg_h - 6.0,
            "Shortcuts & Themes",
            StudioTab::ShortcutTheme,
            s,
        );

        // Clean primary Save CTA on far right
        let save_w = 136.0;
        let save_label = if self.unsaved { "Save Changes" } else { "Saved" };
        self.push_button(
            pm,
            l.w - l.pad - save_w,
            (HEADER_H - 34.0) * 0.5,
            save_w,
            34.0,
            save_label,
            HitAction::SaveConfig,
            if self.unsaved { accent } else { BG_CARD },
            if self.unsaved {
                ColorRgba::rgb(0x0A, 0x0C, 0x10)
            } else {
                TEXT_SECONDARY
            },
            if self.unsaved { accent } else { BORDER_SUBTLE },
            s,
        );

        // 3. Left Control Console
        match self.tab {
            StudioTab::AppsWheel => self.draw_tab_apps_wheel(pm, l, accent, s),
            StudioTab::ShortcutTheme => self.draw_tab_shortcut_theme(pm, l, accent, s),
        }

        // 4. Right Serene Live Preview Stage
        self.draw_right_stage(pm, l, accent, s);

        // 5. Minimal Footer Bar
        let fy = l.h - FOOTER_H;
        fill_rect(pm, 0.0, fy * s, l.w * s, FOOTER_H * s, BG_PANEL);
        fill_rect(pm, 0.0, fy * s, l.w * s, 1.0 * s, BORDER_SUBTLE);
        let led_col = if self.recording.is_some() {
            ColorRgba::rgb(0xFF, 0xC4, 0x00)
        } else if self.unsaved {
            accent
        } else {
            ColorRgba::rgb(0x2E, 0xCC, 0x8F)
        };
        draw_dot(pm, (l.pad + 4.0) * s, (fy + FOOTER_H * 0.5) * s, 3.2 * s, led_col);
        draw_text_styled(
            pm,
            &self.status_banner,
            (l.pad + 16.0) * s,
            (fy + FOOTER_H * 0.5) * s,
            11.0 * s,
            TEXT_SECONDARY,
            TextAlign::Left,
            FontFace::UiRegular,
            0.1 * s,
        );
        draw_text_styled(
            pm,
            "Pure Rust  •  HiDPI Native",
            (l.w - l.pad) * s,
            (fy + FOOTER_H * 0.5) * s,
            10.5 * s,
            TEXT_MUTED,
            TextAlign::Right,
            FontFace::UiRegular,
            0.1 * s,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_segmented_tab(
        &mut self,
        pm: &mut Pixmap,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        label: &str,
        tab: StudioTab,
        s: f32,
    ) {
        let rect = HitRect {
            x,
            y,
            w,
            h,
            action: HitAction::SwitchTab(tab),
        };
        let hovered = rect.contains(self.cursor_logical.x, self.cursor_logical.y);
        let active = self.tab == tab;
        self.hits.push(rect);

        if active {
            draw_rounded_box(
                pm,
                x * s,
                y * s,
                w * s,
                h * s,
                6.0 * s,
                BG_CARD_HOVER,
                BORDER_HOVER,
                1.0 * s,
            );
        } else if hovered {
            draw_rounded_box(
                pm,
                x * s,
                y * s,
                w * s,
                h * s,
                6.0 * s,
                ColorRgba::rgb(0x14, 0x18, 0x21),
                ColorRgba::new(0, 0, 0, 0),
                0.0,
            );
        }

        draw_text_styled(
            pm,
            label,
            (x + w * 0.5) * s,
            (y + h * 0.5) * s,
            11.8 * s,
            if active { TEXT_PRIMARY } else { TEXT_SECONDARY },
            TextAlign::Center,
            if active {
                FontFace::UiBold
            } else {
                FontFace::UiRegular
            },
            0.1 * s,
        );
    }

    /// Tab 1: Clean, spacious Wheel Slot Customizer
    fn draw_tab_apps_wheel(&mut self, pm: &mut Pixmap, l: ResponsiveLayout, accent: ColorRgba, s: f32) {
        let mut y = l.top_y;
        let x0 = l.left_x;

        // Section 1 header + compact quiet action toolbar right-aligned on the same line!
        draw_section_label(
            pm,
            x0,
            y + 10.0,
            &format!("WHEEL SLOTS ({}/8)", self.cfg.slices.len()),
            s,
        );
        let tb_y = y - 2.0;
        let tb_h = 26.0;
        let right = x0 + l.content_w;
        self.push_ghost_btn(pm, right - 44.0, tb_y, 44.0, tb_h, "Dn", HitAction::MoveSliceDown, s);
        self.push_ghost_btn(pm, right - 92.0, tb_y, 44.0, tb_h, "Up", HitAction::MoveSliceUp, s);
        self.push_ghost_btn(pm, right - 158.0, tb_y, 60.0, tb_h, "Delete", HitAction::DeleteSlice, s);
        self.push_button(
            pm,
            right - 230.0,
            tb_y,
            66.0,
            tb_h,
            "+ Add",
            HitAction::AddSlice,
            BG_CARD_HOVER,
            TEXT_PRIMARY,
            BORDER_HOVER,
            s,
        );

        y += 32.0;
        let slice_count = self.cfg.slices.len();
        if self.selected_slice >= slice_count && slice_count > 0 {
            self.selected_slice = 0;
        }

        // Clean 2-column slot grid (4 rows) — zero Vec/String clones per redraw!
        let row_h = 34.0;
        let row_gap = 7.0;
        for i in 0..slice_count.min(8) {
            let col = i % 2;
            let row = i / 2;
            let sx = x0 + col as f32 * (l.col_w + l.col_gap);
            let sy = y + row as f32 * (row_h + row_gap);

            let rect = HitRect {
                x: sx,
                y: sy,
                w: l.col_w,
                h: row_h,
                action: HitAction::SelectSlice(i),
            };
            let hovered = rect.contains(self.cursor_logical.x, self.cursor_logical.y);
            let selected = self.selected_slice == i;
            self.hits.push(rect);

            let slice = &self.cfg.slices[i];
            draw_rounded_box(
                pm,
                sx * s,
                sy * s,
                l.col_w * s,
                row_h * s,
                7.0 * s,
                if selected {
                    BG_CARD_HOVER
                } else if hovered {
                    ColorRgba::rgb(0x18, 0x1D, 0x28)
                } else {
                    BG_CARD
                },
                if selected { accent } else { BORDER_SUBTLE },
                if selected { 1.4 * s } else { 1.0 * s },
            );

            let dir_lbl = compass_dir_label(i, slice_count);
            draw_text_styled(
                pm,
                dir_lbl,
                (sx + 18.0) * s,
                (sy + row_h * 0.5) * s,
                9.2 * s,
                if selected { accent } else { TEXT_MUTED },
                TextAlign::Center,
                FontFace::Mono,
                0.1 * s,
            );
            draw_icon(
                pm,
                &slice.icon,
                (sx + 40.0) * s,
                (sy + row_h * 0.5) * s,
                14.5 * s,
                if selected { TEXT_PRIMARY } else { TEXT_SECONDARY },
            );
            draw_text_styled(
                pm,
                &slice.label,
                (sx + 58.0) * s,
                (sy + row_h * 0.5) * s,
                11.8 * s,
                TEXT_PRIMARY,
                TextAlign::Left,
                FontFace::UiBold,
                0.15 * s,
            );
            draw_tag_pill(
                pm,
                (sx + l.col_w - 42.0) * s,
                (sy + 8.0) * s,
                34.0 * s,
                18.0 * s,
                if selected {
                    accent.with_alpha(0.18)
                } else {
                    ColorRgba::rgb(0x1D, 0x23, 0x30)
                },
                slice.action.tag(),
                if selected { accent } else { TEXT_MUTED },
                s,
            );
        }

        y += 4.0 * (row_h + row_gap) + 12.0;
        fill_rect(pm, x0 * s, y * s, l.content_w * s, 1.0 * s, BORDER_SUBTLE);
        y += 18.0;

        // Section 2: Selected Slot Editor
        draw_section_label(
            pm,
            x0,
            y,
            &format!("EDIT SLOT {:02}", self.selected_slice + 1),
            s,
        );
        y += 16.0;

        // Clean segmented kind selector (4 options in 1 calm container)
        let cur_kind = self.current_slice_kind();
        let kinds = [
            (SliceActionKind::App, "App"),
            (SliceActionKind::Url, "Website"),
            (SliceActionKind::Folder, "Folder"),
            (SliceActionKind::Hotkey, "Shortcut"),
        ];
        draw_rounded_box(
            pm,
            x0 * s,
            y * s,
            l.content_w * s,
            32.0 * s,
            7.0 * s,
            BG_INPUT,
            BORDER_SUBTLE,
            1.0 * s,
        );
        let seg_item_w = (l.content_w - 6.0) / 4.0;
        for (i, (k, lbl)) in kinds.iter().enumerate() {
            let kx = x0 + 3.0 + i as f32 * seg_item_w;
            let active = cur_kind == *k;
            let rect = HitRect {
                x: kx,
                y: y + 3.0,
                w: seg_item_w,
                h: 26.0,
                action: HitAction::SetSliceKind(*k),
            };
            let hovered = rect.contains(self.cursor_logical.x, self.cursor_logical.y);
            self.hits.push(rect);
            if active || hovered {
                draw_rounded_box(
                    pm,
                    kx * s,
                    (y + 3.0) * s,
                    seg_item_w * s,
                    26.0 * s,
                    5.0 * s,
                    if active { BG_CARD_HOVER } else { BG_CARD },
                    if active { BORDER_HOVER } else { ColorRgba::new(0, 0, 0, 0) },
                    if active { 1.0 * s } else { 0.0 },
                );
            }
            draw_text_styled(
                pm,
                lbl,
                (kx + seg_item_w * 0.5) * s,
                (y + 16.0) * s,
                11.4 * s,
                if active { TEXT_PRIMARY } else { TEXT_SECONDARY },
                TextAlign::Center,
                if active { FontFace::UiBold } else { FontFace::UiRegular },
                0.1 * s,
            );
        }

        let (cur_label, cur_target, cur_icon) = self
            .cfg
            .slices
            .get(self.selected_slice)
            .map(|sl| {
                (
                    sl.label.clone(),
                    sl.action.target_display(),
                    sl.icon.clone(),
                )
            })
            .unwrap_or_default();

        y += 42.0;
        self.push_text_input(
            pm,
            x0,
            y,
            l.content_w,
            34.0,
            "Label",
            &cur_label,
            TextFieldId::SliceLabel,
            accent,
            s,
        );

        y += 42.0;
        let target_caption = match cur_kind {
            SliceActionKind::App => "Path",
            SliceActionKind::Url => "URL",
            SliceActionKind::Folder => "Folder",
            SliceActionKind::Hotkey => "Keys",
        };
        let browse_btn_label = match cur_kind {
            SliceActionKind::App => "Browse",
            SliceActionKind::Folder => "Browse",
            SliceActionKind::Hotkey => {
                if self.recording == Some(RecordTarget::SliceHotkey) {
                    "Press Key..."
                } else {
                    "Record Key"
                }
            }
            SliceActionKind::Url => "Paste URL",
        };
        let btn_w = 104.0;
        let max_target_chars = ((l.content_w - btn_w - 84.0) / 7.0).clamp(28.0, 72.0) as usize;
        let display_target = truncate_left(&cur_target, max_target_chars);
        self.push_text_input(
            pm,
            x0,
            y,
            l.content_w - btn_w - 8.0,
            34.0,
            target_caption,
            &display_target,
            TextFieldId::SliceTarget,
            accent,
            s,
        );
        self.push_button(
            pm,
            x0 + l.content_w - btn_w,
            y,
            btn_w,
            34.0,
            browse_btn_label,
            HitAction::BrowseTarget,
            if self.recording == Some(RecordTarget::SliceHotkey) {
                ColorRgba::rgb(0xFF, 0xC4, 0x00)
            } else {
                BG_CARD_HOVER
            },
            if self.recording == Some(RecordTarget::SliceHotkey) {
                ColorRgba::rgb(0x0A, 0x0C, 0x10)
            } else {
                TEXT_PRIMARY
            },
            BORDER_HOVER,
            s,
        );

        // Section 3: Clean Icon Grid (8 x 2)
        y += 52.0;
        draw_section_label(pm, x0, y, "ICON", s);
        y += 16.0;
        let icon_gap = 8.0;
        let iw = (l.content_w - icon_gap * 7.0) / 8.0;
        let ih = ((l.h - FOOTER_H - y - 24.0) * 0.5).clamp(38.0, 48.0);
        for (i, &icon_name) in AVAILABLE_ICONS.iter().take(16).enumerate() {
            let col = i % 8;
            let row = i / 8;
            let ix = x0 + col as f32 * (iw + icon_gap);
            let iy = y + row as f32 * (ih + icon_gap);
            let rect = HitRect {
                x: ix,
                y: iy,
                w: iw,
                h: ih,
                action: HitAction::AssignIcon(i),
            };
            let hovered = rect.contains(self.cursor_logical.x, self.cursor_logical.y);
            let active = cur_icon.eq_ignore_ascii_case(icon_name);
            self.hits.push(rect);

            draw_rounded_box(
                pm,
                ix * s,
                iy * s,
                iw * s,
                ih * s,
                7.0 * s,
                if active {
                    accent.with_alpha(0.16)
                } else if hovered {
                    BG_CARD_HOVER
                } else {
                    BG_CARD
                },
                if active { accent } else { BORDER_SUBTLE },
                if active { 1.4 * s } else { 1.0 * s },
            );
            draw_icon(
                pm,
                icon_name,
                (ix + iw * 0.5) * s,
                (iy + ih * 0.5) * s,
                18.5 * s,
                if active { TEXT_PRIMARY } else { TEXT_SECONDARY },
            );
        }
    }

    /// Tab 2: Calm, balanced Shortcuts, 7 Anime Themes & Tuning
    fn draw_tab_shortcut_theme(
        &mut self,
        pm: &mut Pixmap,
        l: ResponsiveLayout,
        accent: ColorRgba,
        s: f32,
    ) {
        let mut y = l.top_y;
        let x0 = l.left_x;

        draw_section_label(pm, x0, y + 6.0, "TRIGGER SHORTCUTS", s);
        y += 22.0;

        // Primary & Fallback Trigger Cards side-by-side
        let rec_primary = self.recording == Some(RecordTarget::PrimaryTrigger);
        self.push_trigger_card(
            pm,
            x0,
            y,
            l.col_w,
            56.0,
            "Primary",
            &self.cfg.general.trigger.to_uppercase(),
            rec_primary,
            HitAction::StartRecording(RecordTarget::PrimaryTrigger),
            accent,
            s,
        );
        let rec_fallback = self.recording == Some(RecordTarget::FallbackTrigger);
        self.push_trigger_card(
            pm,
            x0 + l.col_w + l.col_gap,
            y,
            l.col_w,
            56.0,
            "Fallback",
            &self.cfg.general.fallback_trigger.to_uppercase(),
            rec_fallback,
            HitAction::StartRecording(RecordTarget::FallbackTrigger),
            accent,
            s,
        );

        // Quick Preset Pills (4 equal width)
        y += 64.0;
        let preset_gap = 8.0;
        let preset_w = (l.content_w - preset_gap * 3.0) / 4.0;
        for (i, &tr) in TRIGGER_PRESETS.iter().enumerate() {
            let bx = x0 + i as f32 * (preset_w + preset_gap);
            let active = self.cfg.general.trigger.eq_ignore_ascii_case(tr);
            self.push_pill_option(
                pm,
                bx,
                y,
                preset_w,
                28.0,
                tr,
                active,
                HitAction::SelectTriggerPreset(i),
                accent,
                s,
            );
        }

        // Hold & Flick vs Toggle & Click
        y += 36.0;
        self.push_mode_card(
            pm,
            x0,
            y,
            l.col_w,
            46.0,
            "Hold & Flick",
            "Hold, flick, release",
            self.cfg.general.mode == TriggerMode::Hold,
            HitAction::SelectMode(TriggerMode::Hold),
            accent,
            s,
        );
        self.push_mode_card(
            pm,
            x0 + l.col_w + l.col_gap,
            y,
            l.col_w,
            46.0,
            "Toggle & Click",
            "Press once, then click",
            self.cfg.general.mode == TriggerMode::Toggle,
            HitAction::SelectMode(TriggerMode::Toggle),
            accent,
            s,
        );

        y += 60.0;
        fill_rect(pm, x0 * s, y * s, l.content_w * s, 1.0 * s, BORDER_SUBTLE);
        y += 18.0;

        // Section 2: 7 Anime Themes (clean minimalist swatch cards)
        draw_section_label(pm, x0, y, "ANIME THEMES (7)", s);
        y += 16.0;

        let card_h = 56.0;
        let card_gap = 8.0;
        let row1_w = (l.content_w - card_gap * 3.0) / 4.0;
        let row2_w = (l.content_w - card_gap * 2.0) / 3.0;

        for (i, &id) in ThemeId::ALL.iter().enumerate() {
            let (cx, cy, cw) = if i < 4 {
                (x0 + i as f32 * (row1_w + card_gap), y, row1_w)
            } else {
                (
                    x0 + (i - 4) as f32 * (row2_w + card_gap),
                    y + card_h + card_gap,
                    row2_w,
                )
            };

            let rect = HitRect {
                x: cx,
                y: cy,
                w: cw,
                h: card_h,
                action: HitAction::SelectTheme(id),
            };
            let hovered = rect.contains(self.cursor_logical.x, self.cursor_logical.y);
            let active = self.cfg.general.theme == id;
            self.hits.push(rect);

            draw_rounded_box(
                pm,
                cx * s,
                cy * s,
                cw * s,
                card_h * s,
                8.0 * s,
                if active {
                    BG_CARD_HOVER
                } else if hovered {
                    ColorRgba::rgb(0x18, 0x1D, 0x28)
                } else {
                    BG_CARD
                },
                if active { accent } else { BORDER_SUBTLE },
                if active { 1.5 * s } else { 1.0 * s },
            );

            // 3 clean circular color swatches
            let swatches = id.preview_swatches();
            for (k, &sw) in swatches.iter().enumerate() {
                let dcx = (cx + 15.0 + k as f32 * 14.0) * s;
                let dcy = (cy + 14.0) * s;
                draw_dot(pm, dcx, dcy, 4.6 * s, BORDER_HOVER);
                draw_dot(pm, dcx, dcy, 3.8 * s, sw);
            }

            if active {
                draw_dot(pm, (cx + cw - 12.0) * s, (cy + 14.0) * s, 3.2 * s, accent);
            }

            draw_text_styled(
                pm,
                id.short_name(),
                (cx + 11.0) * s,
                (cy + 32.0) * s,
                11.4 * s,
                if active { TEXT_PRIMARY } else { ColorRgba::rgb(0xDD, 0xE2, 0xEC) },
                TextAlign::Left,
                FontFace::UiBold,
                0.15 * s,
            );
            draw_text_styled(
                pm,
                id.subtitle(),
                (cx + 11.0) * s,
                (cy + 46.0) * s,
                8.8 * s,
                if active { accent } else { TEXT_MUTED },
                TextAlign::Left,
                FontFace::UiRegular,
                0.1 * s,
            );
        }

        y += card_h * 2.0 + card_gap + 16.0;
        fill_rect(pm, x0 * s, y * s, l.content_w * s, 1.0 * s, BORDER_SUBTLE);
        y += 18.0;

        // Section 3: Wheel Size & Audio
        draw_section_label(pm, x0, y, "TUNING & AUDIO", s);
        y += 18.0;

        self.push_slider(
            pm,
            x0,
            y,
            l.col_w,
            "Deadzone",
            &format!("{:.0} px", self.cfg.wheel.radius_inner),
            (self.cfg.wheel.radius_inner - 24.0) / 34.0,
            SliderId::Deadzone,
            accent,
            s,
        );
        self.push_slider(
            pm,
            x0 + l.col_w + l.col_gap,
            y,
            l.col_w,
            "Wheel Size",
            &format!("{:.0} px", self.cfg.wheel.radius_outer),
            (self.cfg.wheel.radius_outer - 112.0) / 44.0,
            SliderId::WheelRadius,
            accent,
            s,
        );

        y += 46.0;
        let toml_w = 112.0;
        self.push_slider(
            pm,
            x0,
            y,
            l.content_w - toml_w - 12.0,
            "Sound Volume",
            &format!("{:.0}%", self.cfg.general.sfx_volume * 100.0),
            self.cfg.general.sfx_volume,
            SliderId::SfxVolume,
            accent,
            s,
        );
        self.push_ghost_btn(
            pm,
            x0 + l.content_w - toml_w,
            y + 4.0,
            toml_w,
            30.0,
            "Open TOML",
            HitAction::OpenConfigFile,
            s,
        );

        y += 46.0;
        self.push_toggle_switch(
            pm,
            x0,
            y,
            l.col_w,
            38.0,
            "Outer Ring",
            self.cfg.wheel.show_telemetry_ring,
            HitAction::ToggleCompass,
            accent,
            s,
        );
        self.push_toggle_switch(
            pm,
            x0 + l.col_w + l.col_gap,
            y,
            l.col_w,
            38.0,
            "Sound Effects",
            self.cfg.general.sfx_enabled,
            HitAction::ToggleSfx,
            accent,
            s,
        );
    }

    /// Serene, gallery-grade interactive preview stage framed cleanly inside the right pane.
    fn draw_right_stage(&mut self, pm: &mut Pixmap, l: ResponsiveLayout, accent: ColorRgba, s: f32) {
        draw_rounded_box(
            pm,
            l.card_x * s,
            l.card_y * s,
            l.card_w * s,
            l.card_h * s,
            12.0 * s,
            BG_PANEL,
            BORDER_SUBTLE,
            1.0 * s,
        );
        draw_text_styled(
            pm,
            "Live Preview",
            (l.card_x + 22.0) * s,
            (l.card_y + 22.0) * s,
            12.2 * s,
            TEXT_PRIMARY,
            TextAlign::Left,
            FontFace::UiBold,
            0.1 * s,
        );
        draw_text_styled(
            pm,
            "Move cursor over the wheel to test feel",
            (l.card_x + 22.0) * s,
            (l.card_y + 39.0) * s,
            10.6 * s,
            TEXT_MUTED,
            TextAlign::Left,
            FontFace::UiRegular,
            0.05 * s,
        );

        self.draw_stage_dynamic_only(pm, l, accent, s);
    }

    /// Ultra-fast partial redraw of ONLY the inner preview wheel & summary inside the stage card.
    fn draw_stage_dynamic_only(
        &mut self,
        pm: &mut Pixmap,
        l: ResponsiveLayout,
        accent: ColorRgba,
        s: f32,
    ) {
        // Clear only the dynamic wheel + caption interior (preserves stage card border & header!)
        fill_rect(
            pm,
            (l.card_x + 4.0) * s,
            (l.card_y + 52.0) * s,
            (l.card_w - 8.0) * s,
            (l.card_h - 60.0) * s,
            BG_PANEL,
        );

        let wheel_state = self.preview_fsm.render_state(&self.cfg);
        let eff_scale = (s * l.wheel_fit).clamp(0.75, 3.0);
        let side = wheel_pixmap_dimensions(eff_scale);
        let needs_wheel_alloc = self
            .wheel_pm
            .as_ref()
            .map(|p| p.width() != side)
            .unwrap_or(true);
        if needs_wheel_alloc {
            self.wheel_pm = Pixmap::new(side, side);
        }
        if let Some(wheel_pm) = self.wheel_pm.as_mut() {
            render_wheel_into(wheel_pm, &wheel_state, &self.cfg, eff_scale);
            let wx = (l.wheel_cx * s - WHEEL_HALF_EXTENT * eff_scale).round() as i32;
            let wy = (l.wheel_cy * s - WHEEL_HALF_EXTENT * eff_scale).round() as i32;
            blit_pixmap_over(pm, wheel_pm, wx, wy);
        }

        // Quiet bottom summary inside stage card
        let summary_y = l.card_y + l.card_h - 22.0;
        let locked = wheel_state
            .hovered_index
            .and_then(|i| self.cfg.slices.get(i))
            .map(|sl| sl.label.as_str())
            .unwrap_or("Center");
        let summary = format!(
            "{}  •  {} / {}  •  {:?}",
            locked,
            self.cfg.general.trigger.to_uppercase(),
            self.cfg.general.fallback_trigger.to_uppercase(),
            self.cfg.general.mode
        );
        draw_text_styled(
            pm,
            &summary,
            l.wheel_cx * s,
            summary_y * s,
            10.8 * s,
            if wheel_state.hovered_index.is_some() {
                accent
            } else {
                TEXT_MUTED
            },
            TextAlign::Center,
            FontFace::Mono,
            0.2 * s,
        );
    }

    // --- Minimalist, HD Interactive Widgets ---

    #[allow(clippy::too_many_arguments)]
    fn push_text_input(
        &mut self,
        pm: &mut Pixmap,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        caption: &str,
        value: &str,
        id: TextFieldId,
        accent: ColorRgba,
        s: f32,
    ) {
        let rect = HitRect {
            x,
            y,
            w,
            h,
            action: HitAction::FocusTextField(id),
        };
        let focused = self.focused_field == Some(id);
        let hovered = rect.contains(self.cursor_logical.x, self.cursor_logical.y);
        self.hits.push(rect);

        draw_rounded_box(
            pm,
            x * s,
            y * s,
            w * s,
            h * s,
            7.0 * s,
            BG_INPUT,
            if focused {
                accent
            } else if hovered {
                BORDER_HOVER
            } else {
                BORDER_SUBTLE
            },
            if focused { 1.5 * s } else { 1.0 * s },
        );

        draw_text_styled(
            pm,
            caption,
            (x + 12.0) * s,
            (y + h * 0.5) * s,
            10.8 * s,
            if focused { accent } else { TEXT_MUTED },
            TextAlign::Left,
            FontFace::UiBold,
            0.1 * s,
        );

        let display_val = if focused {
            format!("{value}|")
        } else if value.is_empty() {
            "Click to type...".to_string()
        } else {
            value.to_string()
        };
        draw_text_styled(
            pm,
            &display_val,
            (x + 62.0) * s,
            (y + h * 0.5) * s,
            11.4 * s,
            if value.is_empty() && !focused {
                TEXT_MUTED
            } else {
                TEXT_PRIMARY
            },
            TextAlign::Left,
            FontFace::Mono,
            0.1 * s,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn push_trigger_card(
        &mut self,
        pm: &mut Pixmap,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        label: &str,
        current_key: &str,
        is_recording: bool,
        action: HitAction,
        accent: ColorRgba,
        s: f32,
    ) {
        let rect = HitRect { x, y, w, h, action };
        let hovered = rect.contains(self.cursor_logical.x, self.cursor_logical.y);
        self.hits.push(rect);

        let rec_amber = ColorRgba::rgb(0xFF, 0xC4, 0x00);
        draw_rounded_box(
            pm,
            x * s,
            y * s,
            w * s,
            h * s,
            8.0 * s,
            if is_recording {
                ColorRgba::rgb(0x23, 0x1D, 0x10)
            } else if hovered {
                BG_CARD_HOVER
            } else {
                BG_CARD
            },
            if is_recording {
                rec_amber
            } else if hovered {
                BORDER_HOVER
            } else {
                BORDER_SUBTLE
            },
            if is_recording { 1.5 * s } else { 1.0 * s },
        );

        draw_text_styled(
            pm,
            label,
            (x + 12.0) * s,
            (y + 15.0) * s,
            10.5 * s,
            if is_recording { rec_amber } else { TEXT_SECONDARY },
            TextAlign::Left,
            FontFace::UiRegular,
            0.05 * s,
        );
        draw_text_styled(
            pm,
            if is_recording { "Recording..." } else { "Edit" },
            (x + w - 12.0) * s,
            (y + 15.0) * s,
            10.2 * s,
            if is_recording {
                rec_amber
            } else if hovered {
                accent
            } else {
                TEXT_MUTED
            },
            TextAlign::Right,
            FontFace::UiBold,
            0.05 * s,
        );

        let key_txt = if is_recording {
            "Press key / Mouse4..."
        } else {
            current_key
        };
        draw_rounded_box(
            pm,
            (x + 10.0) * s,
            (y + 27.0) * s,
            (w - 20.0) * s,
            22.0 * s,
            5.0 * s,
            BG_INPUT,
            if is_recording { rec_amber } else { BORDER_SUBTLE },
            1.0 * s,
        );
        draw_text_styled(
            pm,
            key_txt,
            (x + w * 0.5) * s,
            (y + 38.0) * s,
            11.0 * s,
            if is_recording { rec_amber } else { TEXT_PRIMARY },
            TextAlign::Center,
            FontFace::Mono,
            0.3 * s,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn push_pill_option(
        &mut self,
        pm: &mut Pixmap,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        label: &str,
        active: bool,
        action: HitAction,
        accent: ColorRgba,
        s: f32,
    ) {
        let rect = HitRect { x, y, w, h, action };
        let hovered = rect.contains(self.cursor_logical.x, self.cursor_logical.y);
        self.hits.push(rect);

        draw_rounded_box(
            pm,
            x * s,
            y * s,
            w * s,
            h * s,
            6.0 * s,
            if active {
                accent.with_alpha(0.16)
            } else if hovered {
                BG_CARD_HOVER
            } else {
                BG_CARD
            },
            if active {
                accent
            } else if hovered {
                BORDER_HOVER
            } else {
                BORDER_SUBTLE
            },
            if active { 1.3 * s } else { 1.0 * s },
        );
        draw_text_styled(
            pm,
            label,
            (x + w * 0.5) * s,
            (y + h * 0.5) * s,
            10.8 * s,
            if active { TEXT_PRIMARY } else { TEXT_SECONDARY },
            TextAlign::Center,
            FontFace::Mono,
            0.15 * s,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn push_mode_card(
        &mut self,
        pm: &mut Pixmap,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        title: &str,
        subtitle: &str,
        active: bool,
        action: HitAction,
        accent: ColorRgba,
        s: f32,
    ) {
        let rect = HitRect { x, y, w, h, action };
        let hovered = rect.contains(self.cursor_logical.x, self.cursor_logical.y);
        self.hits.push(rect);

        draw_rounded_box(
            pm,
            x * s,
            y * s,
            w * s,
            h * s,
            8.0 * s,
            if active {
                BG_CARD_HOVER
            } else if hovered {
                ColorRgba::rgb(0x18, 0x1D, 0x28)
            } else {
                BG_CARD
            },
            if active { accent } else { BORDER_SUBTLE },
            if active { 1.4 * s } else { 1.0 * s },
        );
        draw_text_styled(
            pm,
            title,
            (x + 12.0) * s,
            (y + 16.0) * s,
            12.0 * s,
            if active { TEXT_PRIMARY } else { TEXT_SECONDARY },
            TextAlign::Left,
            FontFace::UiBold,
            0.1 * s,
        );
        draw_text_styled(
            pm,
            subtitle,
            (x + 12.0) * s,
            (y + 33.0) * s,
            10.2 * s,
            TEXT_MUTED,
            TextAlign::Left,
            FontFace::UiRegular,
            0.05 * s,
        );
        if active {
            draw_dot(pm, (x + w - 13.0) * s, (y + 16.0) * s, 3.2 * s, accent);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn push_slider(
        &mut self,
        pm: &mut Pixmap,
        x: f32,
        y: f32,
        w: f32,
        label: &str,
        value_txt: &str,
        norm: f32,
        id: SliderId,
        accent: ColorRgba,
        s: f32,
    ) {
        let norm = norm.clamp(0.0, 1.0);
        draw_text_styled(
            pm,
            label,
            x * s,
            (y + 8.0) * s,
            11.0 * s,
            TEXT_SECONDARY,
            TextAlign::Left,
            FontFace::UiRegular,
            0.05 * s,
        );
        draw_text_styled(
            pm,
            value_txt,
            (x + w) * s,
            (y + 8.0) * s,
            10.6 * s,
            TEXT_PRIMARY,
            TextAlign::Right,
            FontFace::Mono,
            0.1 * s,
        );

        let track_y = y + 23.0;
        let track_h = 6.0;
        self.sliders.push(SliderHit {
            x,
            y: track_y,
            w,
            h: track_h,
            id,
        });

        draw_rounded_box(
            pm,
            x * s,
            track_y * s,
            w * s,
            track_h * s,
            3.0 * s,
            ColorRgba::rgb(0x1D, 0x23, 0x30),
            ColorRgba::new(0, 0, 0, 0),
            0.0,
        );
        if w * norm > 2.0 {
            draw_rounded_box(
                pm,
                x * s,
                track_y * s,
                (w * norm) * s,
                track_h * s,
                3.0 * s,
                accent,
                ColorRgba::new(0, 0, 0, 0),
                0.0,
            );
        }
        let thumb_cx = (x + w * norm) * s;
        let thumb_cy = (track_y + track_h * 0.5) * s;
        draw_dot(pm, thumb_cx, thumb_cy, 7.2 * s, ColorRgba::rgb(0x0B, 0x0D, 0x11));
        draw_dot(pm, thumb_cx, thumb_cy, 5.8 * s, TEXT_PRIMARY);
    }

    #[allow(clippy::too_many_arguments)]
    fn push_toggle_switch(
        &mut self,
        pm: &mut Pixmap,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        label: &str,
        on: bool,
        action: HitAction,
        accent: ColorRgba,
        s: f32,
    ) {
        let rect = HitRect { x, y, w, h, action };
        let hovered = rect.contains(self.cursor_logical.x, self.cursor_logical.y);
        self.hits.push(rect);

        draw_rounded_box(
            pm,
            x * s,
            y * s,
            w * s,
            h * s,
            8.0 * s,
            if hovered { BG_CARD_HOVER } else { BG_CARD },
            if hovered { BORDER_HOVER } else { BORDER_SUBTLE },
            1.0 * s,
        );
        draw_text_styled(
            pm,
            label,
            (x + 12.0) * s,
            (y + h * 0.5) * s,
            11.4 * s,
            TEXT_PRIMARY,
            TextAlign::Left,
            FontFace::UiRegular,
            0.05 * s,
        );

        let sw_w = 38.0;
        let sw_h = 20.0;
        let sw_x = x + w - sw_w - 12.0;
        let sw_y = y + (h - sw_h) * 0.5;
        draw_rounded_box(
            pm,
            sw_x * s,
            sw_y * s,
            sw_w * s,
            sw_h * s,
            10.0 * s,
            if on { accent } else { ColorRgba::rgb(0x24, 0x2B, 0x3A) },
            ColorRgba::new(0, 0, 0, 0),
            0.0,
        );
        let knob_cx = if on {
            (sw_x + sw_w - 10.0) * s
        } else {
            (sw_x + 10.0) * s
        };
        draw_dot(
            pm,
            knob_cx,
            (sw_y + sw_h * 0.5) * s,
            7.2 * s,
            if on {
                ColorRgba::rgb(0x0B, 0x0D, 0x11)
            } else {
                TEXT_SECONDARY
            },
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn push_ghost_btn(
        &mut self,
        pm: &mut Pixmap,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        label: &str,
        action: HitAction,
        s: f32,
    ) {
        self.push_button(
            pm,
            x,
            y,
            w,
            h,
            label,
            action,
            BG_CARD,
            TEXT_SECONDARY,
            BORDER_SUBTLE,
            s,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn push_button(
        &mut self,
        pm: &mut Pixmap,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        label: &str,
        action: HitAction,
        bg: ColorRgba,
        fg: ColorRgba,
        border: ColorRgba,
        s: f32,
    ) {
        let rect = HitRect { x, y, w, h, action };
        let hovered = rect.contains(self.cursor_logical.x, self.cursor_logical.y);
        self.hits.push(rect);

        let fill = if hovered {
            ColorRgba::rgb(
                bg.r.saturating_add(14),
                bg.g.saturating_add(14),
                bg.b.saturating_add(14),
            )
        } else {
            bg
        };
        draw_rounded_box(
            pm,
            x * s,
            y * s,
            w * s,
            h * s,
            7.0 * s,
            fill,
            if hovered { BORDER_HOVER } else { border },
            1.0 * s,
        );
        draw_text_styled(
            pm,
            label,
            (x + w * 0.5) * s,
            (y + h * 0.5) * s,
            11.2 * s,
            fg,
            TextAlign::Center,
            FontFace::UiBold,
            0.15 * s,
        );
    }
}

impl ApplicationHandler for StudioApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let (icon_rgba, iw, ih) = render_app_logo_rgba(64);
        let mut attrs = Window::default_attributes()
            .with_title("Orbitz Studio")
            .with_inner_size(LogicalSize::new(DEFAULT_W, DEFAULT_H))
            .with_min_inner_size(LogicalSize::new(MIN_W, MIN_H))
            .with_resizable(true);
        if let Ok(icon) = WinitIcon::from_rgba(icon_rgba, iw, ih) {
            attrs = attrs.with_window_icon(Some(icon));
        }
        if let Ok(win) = event_loop.create_window(attrs) {
            let win = Rc::new(win);
            if let Ok(ctx) = Context::new(win.clone())
                && let Ok(surf) = Surface::new(&ctx, win.clone())
            {
                self.surface = Some(surf);
            }
            self.window = Some(win);
            self.ui_dirty = true;
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {
                self.ui_dirty = true;
            }
            WindowEvent::ModifiersChanged(mods) => {
                self.modifiers = mods;
            }
            WindowEvent::KeyboardInput { event, .. } => {
                self.handle_keyboard(event);
            }
            WindowEvent::CursorMoved { position, .. } => {
                if let Some(win) = &self.window {
                    let scale = (win.scale_factor() as f32).clamp(1.0, 3.0);
                    let lx = position.x as f32 / scale;
                    let ly = position.y as f32 / scale;
                    self.cursor_logical = Point2D::new(lx, ly);

                    if let Some(sid) = self.dragging_slider {
                        if let Some(sl) = self.sliders.iter().find(|s| s.id == sid).copied() {
                            self.apply_slider_value(sid, sl.normalized(lx));
                        }
                        return;
                    }

                    // Only mark chrome dirty when the hovered interactive button actually changes!
                    let new_hover = self.hits.iter().position(|h| h.contains(lx, ly));
                    if new_hover != self.last_hovered_hit {
                        self.last_hovered_hit = new_hover;
                        self.ui_dirty = true;
                    }

                    let l = self.layout;
                    if (l.stage_x..=l.stage_x + l.stage_w).contains(&lx)
                        && (l.stage_y..=l.stage_y + l.stage_h).contains(&ly)
                    {
                        // Map cursor smoothly relative to the responsive wheel fit scale!
                        let mapped = Point2D::new(
                            l.wheel_cx + (lx - l.wheel_cx) / l.wheel_fit,
                            l.wheel_cy + (ly - l.wheel_cy) / l.wheel_fit,
                        );
                        let now_ms = self.start_time.elapsed().as_millis() as u64;
                        let cmds = self.preview_fsm.handle(
                            GestureEvent::PointerMoved {
                                cursor: mapped,
                                now_ms,
                            },
                            &self.cfg,
                        );
                        for cmd in cmds {
                            if let GestureCommand::PlaySfx(cue) = cmd {
                                self.sfx.play(
                                    cue,
                                    self.cfg.general.sfx_enabled,
                                    self.cfg.general.sfx_volume,
                                );
                            }
                        }
                    }
                }
            }
            WindowEvent::MouseInput {
                state: ElementState::Released,
                button: MouseButton::Left,
                ..
            } => {
                self.dragging_slider = None;
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button,
                ..
            } => {
                if let Some(target) = self.recording
                    && target != RecordTarget::SliceHotkey
                {
                    let captured = match button {
                        MouseButton::Back => Some("Mouse4"),
                        MouseButton::Forward => Some("Mouse5"),
                        MouseButton::Middle => Some("Middle"),
                        MouseButton::Other(4) => Some("Mouse4"),
                        MouseButton::Other(5) => Some("Mouse5"),
                        _ => None,
                    };
                    if let Some(name) = captured {
                        self.apply_recorded_shortcut(target, name.to_string());
                        return;
                    }
                }

                if button != MouseButton::Left {
                    return;
                }

                if let Some(sl) = self
                    .sliders
                    .iter()
                    .find(|s| s.contains(self.cursor_logical.x, self.cursor_logical.y))
                    .copied()
                {
                    self.dragging_slider = Some(sl.id);
                    self.focused_field = None;
                    self.apply_slider_value(sl.id, sl.normalized(self.cursor_logical.x));
                    return;
                }

                if let Some(hit) = self
                    .hits
                    .iter()
                    .find(|h| h.contains(self.cursor_logical.x, self.cursor_logical.y))
                    .copied()
                {
                    self.handle_action(hit.action);
                    return;
                }

                self.focused_field = None;
                self.recording = None;
                self.ui_dirty = true;
            }
            WindowEvent::RedrawRequested => {
                self.render_frame();
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if self.ui_dirty || self.preview_fsm.needs_redraw() {
            let min_interval = Duration::from_micros(8000); // Smooth 120 FPS cap (prevents 1000Hz mouse flood!)
            let elapsed = self.last_redraw_at.elapsed();
            if elapsed >= min_interval {
                if let Some(win) = &self.window {
                    win.request_redraw();
                }
                event_loop.set_control_flow(ControlFlow::WaitUntil(Instant::now() + min_interval));
            } else {
                event_loop.set_control_flow(ControlFlow::WaitUntil(
                    self.last_redraw_at + min_interval,
                ));
            }
        } else {
            event_loop.set_control_flow(ControlFlow::Wait);
        }
    }
}
