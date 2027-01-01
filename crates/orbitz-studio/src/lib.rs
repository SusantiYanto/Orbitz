mod draw;
mod util;
mod views;
mod widgets;

use draw::{
    blit_pixmap_over, copy_opaque_subrect, draw_dot, draw_machined_box, draw_rounded_box,
    draw_section_header, draw_tag_pill, draw_viewport_backdrop, fill_rect,
};
use orbitz_audio::SfxEngine;
use orbitz_core::fsm::SfxCue;
use orbitz_core::geometry::{MonitorRect, Point2D, polar_from_center, sector_index};
use orbitz_core::{
    ActionConfig, ColorRgba, ConfirmAction, GestureCommand, GestureEvent, GestureFsm, MediaAction,
    OrbitzConfig, SliceConfig, SystemAction, ThemeId, ThemeSpec, TriggerMode, WheelViewMode,
};
use orbitz_platform::actions::execute_action_standalone;
use orbitz_platform::ipc::{IpcCommand, send_ipc_command, try_acquire_studio_instance};
use orbitz_render::{
    AVAILABLE_ICONS, FontFace, Pixmap, TextAlign, draw_icon, draw_text_clipped, draw_text_styled,
    fit_text_to_width, measure_text_styled, render_app_logo_pixmap, render_app_logo_rgba,
    render_wheel_into, wheel_pixmap_dimensions_for_config,
};
use softbuffer::{Context, Surface};
use std::collections::HashMap;
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};
use tiny_skia::Color;
use util::{
    TextEditCursor, char_to_byte, compass_dir_label, domain_label_from_url, key_event_to_token,
};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, KeyEvent, Modifiers, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{Key, NamedKey};
use winit::window::{CursorIcon, Icon as WinitIcon, Window, WindowId};

const DEFAULT_W: f32 = 1180.0;
const DEFAULT_H: f32 = 720.0;
const MIN_W: f32 = 900.0;
const MIN_H: f32 = 590.0;
const TOPBAR_H: f32 = 56.0;
const FOOTER_H: f32 = 28.0;

// True anodized carbon-graphite & warm alabaster hardware chassis palette (zero generic Tailwind blue-slate!)
const BG_CANVAS: ColorRgba = ColorRgba::rgb(0x09, 0x0A, 0x0C);
const BG_SIDEBAR: ColorRgba = ColorRgba::rgb(0x0D, 0x0E, 0x11);
const BG_PANEL: ColorRgba = ColorRgba::rgb(0x10, 0x12, 0x15);
const BG_CARD: ColorRgba = ColorRgba::rgb(0x16, 0x18, 0x1D);
const BG_CARD_HOVER: ColorRgba = ColorRgba::rgb(0x1E, 0x21, 0x28);
const BG_INPUT: ColorRgba = ColorRgba::rgb(0x08, 0x09, 0x0B);
const BORDER_SUBTLE: ColorRgba = ColorRgba::rgb(0x23, 0x26, 0x2E);
const BORDER_HOVER: ColorRgba = ColorRgba::rgb(0x39, 0x3F, 0x4C);
const TEXT_PRIMARY: ColorRgba = ColorRgba::rgb(0xF2, 0xF0, 0xEB);
const TEXT_SECONDARY: ColorRgba = ColorRgba::rgb(0x9A, 0x9E, 0xA8);
const TEXT_MUTED: ColorRgba = ColorRgba::rgb(0x61, 0x66, 0x70);
const DANGER_COL: ColorRgba = ColorRgba::rgb(0xF2, 0x5F, 0x5C);
const SUCCESS_COL: ColorRgba = ColorRgba::rgb(0x2E, 0xCC, 0x8F);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StudioTab {
    WheelSlots,
    ThemesLook,
    Triggers,
    Preferences,
}

impl StudioTab {
    const ALL: [(Self, &'static str, &'static str); 4] = [
        (Self::WheelSlots, "Wheel Slots", "wheel"),
        (Self::ThemesLook, "Themes & Look", "palette"),
        (Self::Triggers, "Triggers", "keyboard"),
        (Self::Preferences, "Preferences", "sliders"),
    ];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(clippy::enum_variant_names)]
enum TextFieldId {
    SliceLabel,
    SliceTarget,
    SliceArgs,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RecordTarget {
    PrimaryTrigger,
    FallbackTrigger,
    SliceHotkey,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum SliceActionKind {
    App,
    Url,
    Folder,
    Hotkey,
    Media,
    Snippet,
    System,
    SubMenu,
}

impl SliceActionKind {
    fn from_action(a: &ActionConfig) -> Self {
        match a {
            ActionConfig::LaunchApp { .. } => Self::App,
            ActionConfig::OpenUrl { .. } => Self::Url,
            ActionConfig::OpenFolder { .. } => Self::Folder,
            ActionConfig::Hotkey { .. } => Self::Hotkey,
            ActionConfig::Media { .. } => Self::Media,
            ActionConfig::Snippet { .. } => Self::Snippet,
            ActionConfig::System { .. } => Self::System,
            ActionConfig::SubMenu { .. } => Self::SubMenu,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SliderId {
    WheelScale,
    Deadzone,
    WheelRadius,
    SfxVolume,
    FlickMs,
    FlickDist,
}

#[derive(Debug, Clone, Copy)]
struct SliderHit {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    id: SliderId,
    disabled: bool,
}

impl SliderHit {
    fn contains(&self, px: f32, py: f32) -> bool {
        !self.disabled
            && px >= self.x - 8.0
            && px <= self.x + self.w + 8.0
            && py >= self.y - 8.0
            && py <= self.y + self.h + 8.0
    }

    fn normalized(&self, px: f32) -> f32 {
        ((px - self.x) / self.w.max(1.0)).clamp(0.0, 1.0)
    }
}

#[derive(Debug, Clone, Copy)]
struct HitRect {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    action: HitAction,
    is_text: bool,
}

impl HitRect {
    fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && px <= self.x + self.w && py >= self.y && py <= self.y + self.h
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HitAction {
    SwitchTab(StudioTab),
    SelectSlice(usize),
    AddSlice,
    DuplicateSlice,
    DeleteSlice,
    RotateLeft,
    RotateRight,
    EnterSubMenu(usize),
    ExitSubMenu,
    SetSliceKind(SliceActionKind),
    SetMediaAction(MediaAction),
    SetSystemAction(SystemAction),
    ToggleSnippetRestore,
    FocusTextField(TextFieldId),
    BrowseTarget,
    StartRecording(RecordTarget),
    ClearFallbackTrigger,
    SetPresetTarget(bool), // true = primary, false = fallback
    SelectTriggerPreset(usize),
    AssignIcon(usize),
    SelectTheme(ThemeId),
    SelectMode(TriggerMode),
    SelectConfirm(ConfirmAction),
    ToggleCompass,
    ToggleActionPill,
    ToggleCursorTether,
    ToggleSfx,
    ToggleStartAtLogin,
    ToggleAutoSave,
    TogglePreviewBg(bool), // true = light bg, false = dark bg
    TestSelectedAction,
    OpenConfigFolder,
    OpenConfigFile,
    ResetDefaults,
    Undo,
    SaveConfig,
}

/// Clean Top-Bar + 2-Column responsive layout: Top Navigation Header | Scrollable Left Inspector | Right Interactive Wheel Stage.
#[derive(Debug, Clone, Copy)]
struct ResponsiveLayout {
    w: f32,
    h: f32,
    body_y: f32,
    insp_x: f32,
    insp_w: f32,
    insp_h: f32,
    insp_pad: f32,
    content_w: f32,
    stage_x: f32,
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
    fn compute(w: f32, h: f32, surface_logical_size: f32, wheel_scale: f32) -> Self {
        let w = w.max(MIN_W);
        let h = h.max(MIN_H);
        let body_y = TOPBAR_H;
        let body_h = (h - body_y - FOOTER_H).max(400.0);

        // Balanced 2-column split from 900x590 all the way to 1920x1080 / 2560x1440 / 4K fullscreen!
        let insp_w = (w * 0.44).clamp(430.0, 680.0);
        let insp_x = 0.0;
        let insp_pad = if insp_w >= 580.0 {
            28.0
        } else if insp_w >= 480.0 {
            22.0
        } else {
            18.0
        };
        let content_w = (insp_w - insp_pad * 2.0 - 8.0).max(320.0);

        let stage_x = insp_x + insp_w;
        let stage_w = (w - stage_x).max(380.0);
        let stage_h = body_h;

        // Full-bleed precision viewport card fills the entire right workspace cleanly (ZERO giant empty black void!)
        let stage_pad = if stage_w >= 720.0 { 20.0 } else { 14.0 };
        let card_w = (stage_w - stage_pad * 2.0).max(340.0);
        let card_h = (stage_h - stage_pad * 2.0).max(400.0);
        let card_x = stage_x + (stage_w - card_w) * 0.5;
        let card_y = body_y + (stage_h - card_h) * 0.5;

        let vp_hdr_h = 47.0;
        let vp_ftr_h = 30.0;
        let vp_inner_h = (card_h - vp_hdr_h - vp_ftr_h).max(200.0);
        let wheel_cx = card_x + card_w * 0.5;
        let wheel_cy = card_y + vp_hdr_h + vp_inner_h * 0.5;
        let avail = (card_w - 48.0).min(vp_inner_h - 24.0).max(240.0);
        // Cap preview wheel scale cleanly so 1080p/1440p/4K fullscreen stays crisp & 60 FPS fluid!
        let max_fit = (avail / surface_logical_size.max(320.0)).clamp(0.50, 1.32);
        // Anchor 100% scale cleanly with visual headroom so dragging Wheel Size (60%-160%)
        // visibly shrinks and grows the live wheel right inside the viewport!
        let base_100_fit = (max_fit * 0.80).min(1.04);
        let wheel_fit = (base_100_fit * wheel_scale.clamp(0.60, 1.60)).clamp(0.38, max_fit);

        Self {
            w,
            h,
            body_y,
            insp_x,
            insp_w,
            insp_h: body_h,
            insp_pad,
            content_w,
            stage_x,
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

/// Launches the single-instance transient `Orbitz Studio` spatial visual configurator.
pub fn run_studio(config_path: PathBuf) -> Result<(), String> {
    let Some(_instance_guard) = try_acquire_studio_instance() else {
        // Another Orbitz Studio is already open (and we just focused it!).
        return Ok(());
    };
    let cfg = OrbitzConfig::load_or_create(&config_path).map_err(|e| e.to_string())?;
    let event_loop = EventLoop::new().map_err(|e| e.to_string())?;
    event_loop.set_control_flow(ControlFlow::Wait);

    let mut app = StudioApp::new(config_path, cfg);
    event_loop.run_app(&mut app).map_err(|e| e.to_string())
}

/// Renders a crisp HiDPI PNG screenshot of Orbitz Studio at default `1180x720`.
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
    let mut preview_cfg = cfg.clone();
    preview_cfg.general.auto_save = false;
    let mut app = StudioApp::new(
        std::env::temp_dir().join("orbitz-studio-preview.toml"),
        preview_cfg,
    );
    app.tab = tab;
    let layout = ResponsiveLayout::compute(
        width,
        height,
        app.cfg.wheel.surface_logical_size(),
        app.cfg.wheel.scale,
    );
    app.recenter_preview_fsm(layout);
    app.preview_fsm.handle(
        GestureEvent::PointerMoved {
            cursor: Point2D::new(layout.wheel_cx + 86.0, layout.wheel_cy - 54.0),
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
    undo_stack: Vec<OrbitzConfig>,
    draft_cache: HashMap<(Option<usize>, usize, SliceActionKind), ActionConfig>,
    tab: StudioTab,
    editing_submenu: Option<usize>,
    selected_slice: usize,
    focused_field: Option<TextFieldId>,
    text_cursor: TextEditCursor,
    recording: Option<RecordTarget>,
    preset_for_primary: bool,
    preview_light_bg: bool,
    confirm_reset_armed: bool,
    scroll_y: f32,
    max_scroll: f32,
    modifiers: Modifiers,
    unsaved: bool,
    auto_save_due: Option<Instant>,
    window: Option<Rc<Window>>,
    surface: Option<Surface<Rc<Window>, Rc<Window>>>,
    surface_size: (u32, u32),
    canvas_pm: Option<Pixmap>,
    wheel_pm: Option<Pixmap>,
    logo_pm: Option<Pixmap>,
    stage_bg_pm: Option<Pixmap>,
    stage_bg_key: (u32, u32, bool, ColorRgba),
    present_rgb_cache: Vec<u32>,
    ui_dirty: bool,
    last_hovered_hit: Option<usize>,
    last_cursor_icon: CursorIcon,
    cursor_in_stage: bool,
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

impl Drop for StudioApp {
    fn drop(&mut self) {
        if self.recording.is_some() {
            let _ = send_ipc_command(&IpcCommand::SuspendHooks(false));
        }
        if self.unsaved && self.cfg.general.auto_save {
            let _ = self.cfg.save_to_path(&self.config_path);
        }
    }
}

impl StudioApp {
    fn new(config_path: PathBuf, cfg: OrbitzConfig) -> Self {
        let layout = ResponsiveLayout::compute(
            DEFAULT_W,
            DEFAULT_H,
            cfg.wheel.surface_logical_size(),
            cfg.wheel.scale,
        );
        let mut app = Self {
            config_path,
            cfg,
            undo_stack: Vec::with_capacity(32),
            draft_cache: HashMap::new(),
            tab: StudioTab::WheelSlots,
            editing_submenu: None,
            selected_slice: 0,
            focused_field: None,
            text_cursor: TextEditCursor::default(),
            recording: None,
            preset_for_primary: true,
            preview_light_bg: false,
            confirm_reset_armed: false,
            scroll_y: 0.0,
            max_scroll: 0.0,
            modifiers: Modifiers::default(),
            unsaved: false,
            auto_save_due: None,
            window: None,
            surface: None,
            surface_size: (0, 0),
            canvas_pm: None,
            wheel_pm: None,
            logo_pm: None,
            stage_bg_pm: None,
            stage_bg_key: (0, 0, false, ColorRgba::rgb(0, 0, 0)),
            present_rgb_cache: Vec::new(),
            ui_dirty: true,
            last_hovered_hit: None,
            last_cursor_icon: CursorIcon::Default,
            cursor_in_stage: false,
            last_redraw_at: Instant::now() - Duration::from_secs(1),
            layout,
            preview_fsm: GestureFsm::new(),
            sfx: SfxEngine::spawn(),
            cursor_logical: Point2D::new(layout.wheel_cx, layout.wheel_cy),
            dragging_slider: None,
            hits: Vec::with_capacity(96),
            sliders: Vec::with_capacity(8),
            status_banner: "Click any slice on the Live Preview wheel to customize it.".to_string(),
            start_time: Instant::now(),
            last_frame: Instant::now(),
        };
        app.recenter_preview_fsm(layout);
        app
    }

    fn active_slices(&self) -> &[SliceConfig] {
        if let Some(parent_idx) = self.editing_submenu
            && let Some(SliceConfig {
                action: ActionConfig::SubMenu { items },
                ..
            }) = self.cfg.slices.get(parent_idx)
        {
            return items.as_slice();
        }
        self.cfg.slices.as_slice()
    }

    fn active_slices_mut(&mut self) -> &mut Vec<SliceConfig> {
        let valid_sub = self.editing_submenu.filter(|&p| {
            p < self.cfg.slices.len()
                && matches!(self.cfg.slices[p].action, ActionConfig::SubMenu { .. })
        });
        if let Some(parent_idx) = valid_sub {
            match &mut self.cfg.slices[parent_idx].action {
                ActionConfig::SubMenu { items } => items,
                _ => unreachable!(),
            }
        } else {
            self.editing_submenu = None;
            &mut self.cfg.slices
        }
    }

    fn push_undo_snapshot(&mut self) {
        if self.undo_stack.len() >= 30 {
            self.undo_stack.remove(0);
        }
        self.undo_stack.push(self.cfg.clone());
    }

    fn mark_mutated(&mut self, banner: impl Into<String>) {
        self.unsaved = true;
        self.ui_dirty = true;
        self.confirm_reset_armed = false;
        self.status_banner = banner.into();
        if self.cfg.general.auto_save {
            self.auto_save_due = Some(Instant::now() + Duration::from_millis(260));
        }
    }

    fn save_now(&mut self, silent: bool) {
        self.auto_save_due = None;
        match self.cfg.save_to_path(&self.config_path) {
            Ok(()) => {
                self.unsaved = false;
                if !silent {
                    self.status_banner = "Saved — changes are live on the radial wheel.".to_string();
                    self.sfx.play(
                        SfxCue::Confirm,
                        self.cfg.general.sfx_enabled,
                        self.cfg.general.sfx_volume,
                    );
                }
            }
            Err(err) => {
                self.status_banner = format!("Save error: {err}");
            }
        }
        self.ui_dirty = true;
    }

    fn set_recording(&mut self, next: Option<RecordTarget>) {
        let was_rec = self.recording.is_some();
        let now_rec = next.is_some();
        self.recording = next;
        if was_rec != now_rec {
            // Suspend daemon global hooks while recording so Mouse4/Alt+Q never trigger the wheel!
            let _ = send_ipc_command(&IpcCommand::SuspendHooks(now_rec));
        }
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
        self.active_slices()
            .get(self.selected_slice)
            .map(|s| SliceActionKind::from_action(&s.action))
            .unwrap_or(SliceActionKind::App)
    }

    fn current_field_text(&self, field: TextFieldId) -> String {
        let Some(sl) = self.active_slices().get(self.selected_slice) else {
            return String::new();
        };
        match field {
            TextFieldId::SliceLabel => sl.label.clone(),
            TextFieldId::SliceTarget => sl.action.target_display(),
            TextFieldId::SliceArgs => sl.action.args_display(),
        }
    }

    fn set_field_text(&mut self, field: TextFieldId, value: String) {
        let idx = self.selected_slice;
        let slices = self.active_slices_mut();
        if let Some(sl) = slices.get_mut(idx) {
            match field {
                TextFieldId::SliceLabel => sl.label = value,
                TextFieldId::SliceTarget => sl.action.set_target_string(value),
                TextFieldId::SliceArgs => sl.action.set_args_string(&value),
            }
        }
    }

    fn apply_slider_value(&mut self, id: SliderId, t: f32) {
        let t = t.clamp(0.0, 1.0);
        match id {
            SliderId::WheelScale => {
                // Snap cleanly in 5% steps across 60%..=160%
                let val = (0.60 + (t * 20.0).round() * 0.05).clamp(0.60, 1.60);
                self.cfg.wheel.scale = (val * 100.0).round() / 100.0;
                self.mark_mutated(format!(
                    "Wheel size set to {:.0}%",
                    self.cfg.wheel.scale * 100.0
                ));
            }
            SliderId::Deadzone => {
                let val = (24.0 + t * 40.0).round();
                self.cfg.wheel.radius_inner = val;
                if self.cfg.wheel.radius_outer - self.cfg.wheel.radius_inner < 60.0 {
                    self.cfg.wheel.radius_outer = (self.cfg.wheel.radius_inner + 60.0).min(176.0);
                    self.cfg.wheel.radius_inner = (self.cfg.wheel.radius_outer - 60.0).max(24.0);
                }
                self.mark_mutated(format!(
                    "Deadzone set to {:.0} px (ring gap {:.0} px)",
                    self.cfg.wheel.radius_inner,
                    self.cfg.wheel.radius_outer - self.cfg.wheel.radius_inner
                ));
            }
            SliderId::WheelRadius => {
                let val = (108.0 + t * 68.0).round();
                self.cfg.wheel.radius_outer = val;
                if self.cfg.wheel.radius_outer - self.cfg.wheel.radius_inner < 60.0 {
                    self.cfg.wheel.radius_inner = (self.cfg.wheel.radius_outer - 60.0).max(24.0);
                }
                self.mark_mutated(format!(
                    "Wheel radius set to {:.0} px",
                    self.cfg.wheel.radius_outer
                ));
            }
            SliderId::SfxVolume => {
                self.cfg.general.sfx_volume = ((t * 20.0).round() / 20.0).clamp(0.0, 1.0);
                self.mark_mutated(format!(
                    "Sound volume set to {:.0}%",
                    self.cfg.general.sfx_volume * 100.0
                ));
            }
            SliderId::FlickMs => {
                self.cfg.wheel.expert_flick_ms = (80.0 + t * 180.0).round() as u64;
                self.mark_mutated(format!(
                    "Expert flick window set to {} ms",
                    self.cfg.wheel.expert_flick_ms
                ));
            }
            SliderId::FlickDist => {
                self.cfg.wheel.expert_flick_dist = (35.0 + t * 65.0).round();
                self.mark_mutated(format!(
                    "Expert flick distance set to {:.0} px",
                    self.cfg.wheel.expert_flick_dist
                ));
            }
        }
    }

    fn apply_recorded_shortcut(&mut self, target: RecordTarget, chord: String) {
        self.push_undo_snapshot();
        match target {
            RecordTarget::PrimaryTrigger => {
                self.cfg.general.trigger = chord.clone();
                self.set_recording(None);
                self.mark_mutated(format!("Primary trigger set to {}", chord.to_uppercase()));
            }
            RecordTarget::FallbackTrigger => {
                self.cfg.general.fallback_trigger = chord.clone();
                self.set_recording(None);
                self.mark_mutated(format!("Fallback trigger set to {}", chord.to_uppercase()));
            }
            RecordTarget::SliceHotkey => {
                let idx = self.selected_slice;
                let slices = self.active_slices_mut();
                if let Some(slice) = slices.get_mut(idx) {
                    slice.action = ActionConfig::Hotkey {
                        keys: chord
                            .split('+')
                            .map(|s| s.trim().to_string())
                            .filter(|s| !s.is_empty())
                            .collect(),
                    };
                }
                self.set_recording(None);
                self.mark_mutated(format!(
                    "Slot {:02} shortcut updated to {}",
                    idx + 1,
                    chord.to_uppercase()
                ));
            }
        }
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
                    .set_title("Select Application (.exe / .lnk)")
                    .add_filter("Applications & Shortcuts", &["exe", "lnk", "bat", "cmd"])
                    .add_filter("All Files", &["*"]);
                #[cfg(not(target_os = "windows"))]
                let dlg = rfd::FileDialog::new().set_title("Select Application");
                if let Some(path) = dlg.pick_file() {
                    self.push_undo_snapshot();
                    let stem = path
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or("App")
                        .to_string();
                    let short_name: String = stem.chars().take(16).collect();
                    let full_path = path.to_string_lossy().to_string();
                    let idx = self.selected_slice;
                    let slices = self.active_slices_mut();
                    if let Some(slice) = slices.get_mut(idx) {
                        let existing_args = match &slice.action {
                            ActionConfig::LaunchApp { args, .. } => args.clone(),
                            _ => vec![],
                        };
                        if slice.label.starts_with("Slot ") || slice.label.is_empty() {
                            slice.label = short_name.clone();
                        }
                        slice.action = ActionConfig::LaunchApp {
                            command: full_path,
                            args: existing_args,
                        };
                    }
                    self.mark_mutated(format!("Selected application: {short_name}"));
                }
            }
            SliceActionKind::Folder => {
                if let Some(folder) = rfd::FileDialog::new().set_title("Select Folder").pick_folder()
                {
                    self.push_undo_snapshot();
                    let name = folder
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or("Folder")
                        .to_string();
                    let short_name: String = name.chars().take(16).collect();
                    let full_path = folder.to_string_lossy().to_string();
                    let idx = self.selected_slice;
                    let slices = self.active_slices_mut();
                    if let Some(slice) = slices.get_mut(idx) {
                        if slice.label.starts_with("Slot ") || slice.label.is_empty() {
                            slice.label = short_name.clone();
                        }
                        slice.icon = "folder".to_string();
                        slice.action = ActionConfig::OpenFolder { path: full_path };
                    }
                    self.mark_mutated(format!("Selected folder: {short_name}"));
                }
            }
            SliceActionKind::Hotkey => {
                self.focused_field = None;
                self.set_recording(Some(RecordTarget::SliceHotkey));
                self.status_banner =
                    "Press any key combination now (hooks paused; Esc to cancel)...".to_string();
            }
            SliceActionKind::Url => {
                if let Some(pasted) = orbitz_platform::read_clipboard_text() {
                    let trimmed = pasted.trim().to_string();
                    if !trimmed.is_empty() {
                        self.push_undo_snapshot();
                        let idx = self.selected_slice;
                        let mut lbl_out = String::new();
                        let slices = self.active_slices_mut();
                        if let Some(slice) = slices.get_mut(idx) {
                            slice.action = ActionConfig::OpenUrl {
                                url: trimmed.clone(),
                            };
                            if slice.label.starts_with("Slot ") || slice.label.is_empty() {
                                slice.label = domain_label_from_url(&trimmed);
                            }
                            lbl_out = slice.label.clone();
                        }
                        self.mark_mutated(format!("Pasted URL for {lbl_out}"));
                    }
                } else {
                    self.focused_field = Some(TextFieldId::SliceTarget);
                    self.text_cursor.set_end(&self.current_field_text(TextFieldId::SliceTarget));
                    self.status_banner = "Clipboard is empty — type a website URL manually.".to_string();
                }
            }
            _ => {}
        }
        self.ui_dirty = true;
    }

    fn handle_action(&mut self, action: HitAction) {
        if !matches!(action, HitAction::FocusTextField(_)) {
            self.focused_field = None;
        }
        if !matches!(action, HitAction::StartRecording(_)) {
            self.set_recording(None);
        }
        if !matches!(action, HitAction::ResetDefaults) {
            self.confirm_reset_armed = false;
        }

        match action {
            HitAction::SwitchTab(tab) => {
                self.tab = tab;
                self.scroll_y = 0.0;
                self.sfx.play(
                    SfxCue::Open,
                    self.cfg.general.sfx_enabled,
                    self.cfg.general.sfx_volume,
                );
            }
            HitAction::SelectSlice(idx) => {
                if idx < self.active_slices().len() {
                    self.selected_slice = idx;
                    let lbl = self.active_slices()[idx].label.clone();
                    self.status_banner = format!("Editing Slot {:02} ({lbl})", idx + 1);
                }
            }
            HitAction::AddSlice => {
                if self.active_slices().len() < 8 {
                    self.push_undo_snapshot();
                    let slices = self.active_slices_mut();
                    let num = slices.len() + 1;
                    slices.push(SliceConfig {
                        label: format!("Slot {num}"),
                        icon: "grid".to_string(),
                        action: ActionConfig::LaunchApp {
                            command: String::new(),
                            args: vec![],
                        },
                    });
                    self.selected_slice = slices.len() - 1;
                    self.mark_mutated(format!("Added Slot {:02}", num));
                } else {
                    self.status_banner = "Maximum 8 slots per wheel reached.".to_string();
                }
            }
            HitAction::DuplicateSlice => {
                if self.active_slices().len() < 8 {
                    self.push_undo_snapshot();
                    let idx = self.selected_slice;
                    let slices = self.active_slices_mut();
                    if let Some(cloned) = slices.get(idx).cloned() {
                        let insert_at = (idx + 1).min(slices.len());
                        slices.insert(insert_at, cloned);
                        self.selected_slice = insert_at;
                        self.mark_mutated("Duplicated selected slot.");
                    }
                } else {
                    self.status_banner = "Maximum 8 slots per wheel reached.".to_string();
                }
            }
            HitAction::DeleteSlice => {
                let min_allowed = if self.editing_submenu.is_some() { 1 } else { 2 };
                if self.active_slices().len() > min_allowed {
                    self.push_undo_snapshot();
                    let idx = self.selected_slice;
                    let (removed_lbl, new_len) = {
                        let slices = self.active_slices_mut();
                        if idx < slices.len() {
                            let removed = slices.remove(idx);
                            (Some(removed.label), slices.len())
                        } else {
                            (None, slices.len())
                        }
                    };
                    if let Some(lbl) = removed_lbl {
                        if self.selected_slice >= new_len {
                            self.selected_slice = new_len.saturating_sub(1);
                        }
                        self.mark_mutated(format!("Removed '{lbl}'."));
                    }
                } else {
                    self.status_banner = format!("At least {min_allowed} slots are required.");
                }
            }
            HitAction::RotateLeft => {
                let len = self.active_slices().len();
                if len > 1 && self.selected_slice < len {
                    self.push_undo_snapshot();
                    let idx = self.selected_slice;
                    let prev = if idx == 0 { len - 1 } else { idx - 1 };
                    self.active_slices_mut().swap(idx, prev);
                    self.selected_slice = prev;
                    self.mark_mutated("Moved slot counter-clockwise.");
                }
            }
            HitAction::RotateRight => {
                let len = self.active_slices().len();
                if len > 1 && self.selected_slice < len {
                    self.push_undo_snapshot();
                    let idx = self.selected_slice;
                    let next = (idx + 1) % len;
                    self.active_slices_mut().swap(idx, next);
                    self.selected_slice = next;
                    self.mark_mutated("Moved slot clockwise.");
                }
            }
            HitAction::EnterSubMenu(parent_idx) => {
                if let Some(SliceConfig {
                    action: ActionConfig::SubMenu { items },
                    ..
                }) = self.cfg.slices.get_mut(parent_idx)
                {
                    if items.is_empty() {
                        items.push(SliceConfig {
                            label: "Play/Pause".to_string(),
                            icon: "play".to_string(),
                            action: ActionConfig::Media {
                                command: MediaAction::PlayPause,
                            },
                        });
                        items.push(SliceConfig {
                            label: "Next".to_string(),
                            icon: "skip-forward".to_string(),
                            action: ActionConfig::Media {
                                command: MediaAction::NextTrack,
                            },
                        });
                    }
                    self.editing_submenu = Some(parent_idx);
                    self.selected_slice = 0;
                    self.scroll_y = 0.0;
                    self.status_banner = "Editing Sub-Menu slots (click Back to return to Root).".to_string();
                }
            }
            HitAction::ExitSubMenu => {
                if let Some(parent) = self.editing_submenu.take() {
                    self.selected_slice = parent.min(self.cfg.slices.len().saturating_sub(1));
                    self.scroll_y = 0.0;
                    self.status_banner = "Returned to Root Wheel.".to_string();
                }
            }
            HitAction::SetSliceKind(kind) => {
                if kind == SliceActionKind::SubMenu && self.editing_submenu.is_some() {
                    self.status_banner = "Nested Sub-Menus inside a Sub-Menu are not supported.".to_string();
                    return;
                }
                let cur_kind = self.current_slice_kind();
                if cur_kind == kind {
                    return;
                }
                self.push_undo_snapshot();
                let scope = self.editing_submenu;
                let idx = self.selected_slice;
                // Cache current action non-destructively so switching back restores previous text/URL!
                if let Some(sl) = self.active_slices().get(idx) {
                    self.draft_cache.insert((scope, idx, cur_kind), sl.action.clone());
                }
                let restored = self.draft_cache.get(&(scope, idx, kind)).cloned();
                let slices = self.active_slices_mut();
                if let Some(slice) = slices.get_mut(idx) {
                    slice.action = restored.unwrap_or_else(|| match kind {
                        SliceActionKind::App => ActionConfig::LaunchApp {
                            command: String::new(),
                            args: vec![],
                        },
                        SliceActionKind::Url => ActionConfig::OpenUrl {
                            url: "https://".to_string(),
                        },
                        SliceActionKind::Folder => ActionConfig::OpenFolder {
                            path: "~".to_string(),
                        },
                        SliceActionKind::Hotkey => ActionConfig::Hotkey {
                            keys: vec!["Ctrl".into(), "Shift".into(), "M".into()],
                        },
                        SliceActionKind::Media => ActionConfig::Media {
                            command: MediaAction::PlayPause,
                        },
                        SliceActionKind::Snippet => ActionConfig::Snippet {
                            text: String::new(),
                            restore_clipboard: true,
                        },
                        SliceActionKind::System => ActionConfig::System {
                            command: SystemAction::Screenshot,
                        },
                        SliceActionKind::SubMenu => ActionConfig::SubMenu {
                            items: vec![
                                SliceConfig {
                                    label: "Play/Pause".into(),
                                    icon: "play".into(),
                                    action: ActionConfig::Media {
                                        command: MediaAction::PlayPause,
                                    },
                                },
                                SliceConfig {
                                    label: "Next".into(),
                                    icon: "skip-forward".into(),
                                    action: ActionConfig::Media {
                                        command: MediaAction::NextTrack,
                                    },
                                },
                            ],
                        },
                    });
                }
                self.mark_mutated(format!("Switched action type to {:?} (previous draft preserved).", kind));
            }
            HitAction::SetMediaAction(cmd) => {
                self.push_undo_snapshot();
                let idx = self.selected_slice;
                let slices = self.active_slices_mut();
                if let Some(sl) = slices.get_mut(idx) {
                    sl.action = ActionConfig::Media { command: cmd };
                    sl.icon = cmd.default_icon().to_string();
                    if sl.label.starts_with("Slot ")
                        || MediaAction::ALL.iter().any(|m| m.short_label().eq_ignore_ascii_case(&sl.label))
                    {
                        sl.label = cmd.short_label().to_string();
                    }
                }
                self.mark_mutated(format!("Media action set to {}.", cmd.label()));
            }
            HitAction::SetSystemAction(cmd) => {
                self.push_undo_snapshot();
                let idx = self.selected_slice;
                let slices = self.active_slices_mut();
                if let Some(sl) = slices.get_mut(idx) {
                    sl.action = ActionConfig::System { command: cmd };
                    sl.icon = cmd.default_icon().to_string();
                    if sl.label.starts_with("Slot ")
                        || SystemAction::ALL.iter().any(|s| s.label().eq_ignore_ascii_case(&sl.label))
                    {
                        sl.label = cmd.label().to_string();
                    }
                }
                self.mark_mutated(format!("System action set to {}.", cmd.label()));
            }
            HitAction::ToggleSnippetRestore => {
                self.push_undo_snapshot();
                let idx = self.selected_slice;
                let slices = self.active_slices_mut();
                if let Some(SliceConfig {
                    action: ActionConfig::Snippet { restore_clipboard, .. },
                    ..
                }) = slices.get_mut(idx)
                {
                    *restore_clipboard = !*restore_clipboard;
                }
                self.mark_mutated("Updated snippet clipboard restore setting.");
            }
            HitAction::FocusTextField(field) => {
                self.focused_field = Some(field);
                let txt = self.current_field_text(field);
                self.text_cursor.set_end(&txt);
                self.status_banner =
                    "Editing text (← → Home/End, Shift+Select, Ctrl+A/C/V/X, Enter to finish)."
                        .to_string();
            }
            HitAction::BrowseTarget => self.handle_browse_target(),
            HitAction::StartRecording(target) => {
                self.set_recording(Some(target));
                self.status_banner =
                    "Recording shortcut (daemon hooks paused)... press any key or Mouse4/Mouse5 (Esc to cancel)."
                        .to_string();
            }
            HitAction::ClearFallbackTrigger => {
                self.push_undo_snapshot();
                self.cfg.general.fallback_trigger.clear();
                self.mark_mutated("Fallback trigger disabled (None).");
            }
            HitAction::SetPresetTarget(is_primary) => {
                self.preset_for_primary = is_primary;
                self.status_banner = if is_primary {
                    "Quick presets will apply to Primary trigger.".to_string()
                } else {
                    "Quick presets will apply to Fallback trigger.".to_string()
                };
            }
            HitAction::SelectTriggerPreset(idx) => {
                if let Some(&tr) = TRIGGER_PRESETS.get(idx) {
                    self.push_undo_snapshot();
                    if self.preset_for_primary {
                        self.cfg.general.trigger = tr.to_string();
                        self.mark_mutated(format!("Primary trigger set to {}.", tr.to_uppercase()));
                    } else {
                        self.cfg.general.fallback_trigger = tr.to_string();
                        self.mark_mutated(format!("Fallback trigger set to {}.", tr.to_uppercase()));
                    }
                }
            }
            HitAction::AssignIcon(icon_idx) => {
                if let Some(&icon_name) = AVAILABLE_ICONS.get(icon_idx) {
                    self.push_undo_snapshot();
                    let idx = self.selected_slice;
                    let slices = self.active_slices_mut();
                    if let Some(sl) = slices.get_mut(idx) {
                        sl.icon = icon_name.to_string();
                    }
                    self.mark_mutated(format!("Assigned icon '{icon_name}'."));
                }
            }
            HitAction::SelectTheme(theme) => {
                self.push_undo_snapshot();
                self.cfg.general.theme = theme;
                self.mark_mutated(format!("Theme: {}", theme.display_name()));
                self.sfx.play(
                    SfxCue::SectorTick { index: 2 },
                    self.cfg.general.sfx_enabled,
                    self.cfg.general.sfx_volume,
                );
            }
            HitAction::SelectMode(mode) => {
                self.push_undo_snapshot();
                self.cfg.general.mode = mode;
                self.mark_mutated(format!("Trigger mode set to {:?}.", mode));
            }
            HitAction::SelectConfirm(confirm) => {
                self.push_undo_snapshot();
                self.cfg.general.confirm = confirm;
                let msg = match confirm {
                    ConfirmAction::Release => "Activate on trigger release (Hold mode) or click.",
                    ConfirmAction::LeftClick => "Require Left-Click to activate (Right-Click cancels).",
                    ConfirmAction::RightClick => "Require Right-Click to activate (Left-Click cancels).",
                };
                self.mark_mutated(msg);
            }
            HitAction::ToggleCompass => {
                self.push_undo_snapshot();
                self.cfg.wheel.show_telemetry_ring = !self.cfg.wheel.show_telemetry_ring;
                self.mark_mutated("Toggled outer telemetry compass ring.");
            }
            HitAction::ToggleActionPill => {
                self.push_undo_snapshot();
                self.cfg.wheel.show_action_pill = !self.cfg.wheel.show_action_pill;
                self.mark_mutated(if self.cfg.wheel.show_action_pill {
                    "Bottom action HUD bar enabled."
                } else {
                    "Bottom action HUD bar hidden."
                });
            }
            HitAction::ToggleCursorTether => {
                self.push_undo_snapshot();
                self.cfg.wheel.show_cursor_tether = !self.cfg.wheel.show_cursor_tether;
                self.mark_mutated(if self.cfg.wheel.show_cursor_tether {
                    "Live cursor tracking line enabled."
                } else {
                    "Live cursor tracking line hidden."
                });
            }
            HitAction::ToggleSfx => {
                self.push_undo_snapshot();
                self.cfg.general.sfx_enabled = !self.cfg.general.sfx_enabled;
                self.mark_mutated(if self.cfg.general.sfx_enabled {
                    "Sound effects enabled."
                } else {
                    "Sound effects muted."
                });
            }
            HitAction::ToggleStartAtLogin => {
                self.push_undo_snapshot();
                self.cfg.general.start_at_login = !self.cfg.general.start_at_login;
                let enabled = self.cfg.general.start_at_login;
                match orbitz_platform::sync_start_at_login(enabled) {
                    Ok(()) => self.mark_mutated(if enabled {
                        "Orbitz will start automatically at login."
                    } else {
                        "Start at login disabled."
                    }),
                    Err(e) => self.mark_mutated(format!("Autostart sync warning: {e}")),
                }
            }
            HitAction::ToggleAutoSave => {
                self.cfg.general.auto_save = !self.cfg.general.auto_save;
                self.mark_mutated(if self.cfg.general.auto_save {
                    "Auto-Save enabled."
                } else {
                    "Auto-Save disabled (press Ctrl+S or Save to apply)."
                });
            }
            HitAction::TogglePreviewBg(light) => {
                self.preview_light_bg = light;
                self.status_banner = if light {
                    "Previewing over Light Wallpaper (check dual-contrast legibility).".to_string()
                } else {
                    "Previewing over Dark Backdrop.".to_string()
                };
            }
            HitAction::TestSelectedAction => {
                if let Some(sl) = self.active_slices().get(self.selected_slice).cloned() {
                    match sl.action {
                        ActionConfig::SubMenu { .. } => {
                            if self.editing_submenu.is_none() {
                                self.handle_action(HitAction::EnterSubMenu(self.selected_slice));
                            }
                        }
                        act => {
                            execute_action_standalone(act);
                            self.sfx.play(
                                SfxCue::Confirm,
                                self.cfg.general.sfx_enabled,
                                self.cfg.general.sfx_volume,
                            );
                            self.status_banner = format!("Executed test run for '{}'.", sl.label);
                        }
                    }
                }
            }
            HitAction::OpenConfigFolder => {
                if let Some(parent) = self.config_path.parent() {
                    execute_action_standalone(ActionConfig::OpenFolder {
                        path: parent.to_string_lossy().to_string(),
                    });
                    self.status_banner = format!("Opened {}", parent.display());
                }
            }
            HitAction::OpenConfigFile => {
                orbitz_platform::actions::open_path_default(&self.config_path);
                self.status_banner = format!("Opened {}", self.config_path.display());
            }
            HitAction::ResetDefaults => {
                if !self.confirm_reset_armed {
                    self.confirm_reset_armed = true;
                    self.status_banner =
                        "Click 'Confirm Reset' again to restore default wheel & settings."
                            .to_string();
                } else {
                    self.push_undo_snapshot();
                    self.cfg = OrbitzConfig::default();
                    self.editing_submenu = None;
                    self.selected_slice = 0;
                    self.confirm_reset_armed = false;
                    self.mark_mutated("Restored factory defaults (Ctrl+Z to undo).");
                }
            }
            HitAction::Undo => {
                if let Some(prev) = self.undo_stack.pop() {
                    self.cfg = prev;
                    self.editing_submenu = None;
                    self.selected_slice =
                        self.selected_slice.min(self.cfg.slices.len().saturating_sub(1));
                    self.mark_mutated("Undid last change.");
                } else {
                    self.status_banner = "Nothing to undo.".to_string();
                }
            }
            HitAction::SaveConfig => self.save_now(false),
        }
        self.ui_dirty = true;
    }

    fn handle_keyboard(&mut self, event: KeyEvent) {
        if event.state != ElementState::Pressed {
            return;
        }

        let ctrl_or_cmd =
            self.modifiers.state().control_key() || self.modifiers.state().super_key();
        let shift = self.modifiers.state().shift_key();

        if let Some(target) = self.recording {
            if event.logical_key == Key::Named(NamedKey::Escape) {
                self.set_recording(None);
                self.status_banner = "Shortcut recording canceled.".to_string();
                self.ui_dirty = true;
                return;
            }
            if let Some(key_name) = key_event_to_token(event.physical_key, &event.logical_key) {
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

        // Global Studio shortcuts: Ctrl+S (Save) & Ctrl+Z (Undo when not typing)
        if ctrl_or_cmd && matches!(&event.logical_key, Key::Character(c) if c.eq_ignore_ascii_case("s"))
        {
            self.save_now(false);
            return;
        }
        if ctrl_or_cmd
            && self.focused_field.is_none()
            && matches!(&event.logical_key, Key::Character(c) if c.eq_ignore_ascii_case("z"))
        {
            self.handle_action(HitAction::Undo);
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
            self.status_banner = "Finished editing field.".to_string();
            self.ui_dirty = true;
            return;
        }

        let mut text = self.current_field_text(field);
        self.text_cursor.clamp(&text);
        let max_chars = if field == TextFieldId::SliceLabel {
            Some(18)
        } else {
            None
        };

        let mut changed = false;

        if ctrl_or_cmd {
            match &event.logical_key {
                Key::Character(c) if c.eq_ignore_ascii_case("a") => {
                    self.text_cursor.select_all(&text);
                    self.ui_dirty = true;
                    return;
                }
                Key::Character(c) if c.eq_ignore_ascii_case("c") => {
                    if let Some(sel) = self.text_cursor.selected_text(&text) {
                        let _ = orbitz_platform::write_clipboard_text(&sel);
                    }
                    return;
                }
                Key::Character(c) if c.eq_ignore_ascii_case("x") => {
                    if let Some(sel) = self.text_cursor.selected_text(&text) {
                        let _ = orbitz_platform::write_clipboard_text(&sel);
                        self.push_undo_snapshot();
                        changed = self.text_cursor.delete_selection(&mut text);
                    }
                }
                Key::Character(c) if c.eq_ignore_ascii_case("v") => {
                    if let Some(pasted) = orbitz_platform::read_clipboard_text() {
                        self.push_undo_snapshot();
                        changed = self.text_cursor.insert_str(&mut text, pasted.trim(), max_chars);
                    }
                }
                Key::Named(NamedKey::Backspace) => {
                    self.push_undo_snapshot();
                    changed = self.text_cursor.backspace(&mut text, true);
                }
                Key::Named(NamedKey::ArrowLeft) => {
                    self.text_cursor.move_left(&text, shift, true);
                    self.ui_dirty = true;
                    return;
                }
                Key::Named(NamedKey::ArrowRight) => {
                    self.text_cursor.move_right(&text, shift, true);
                    self.ui_dirty = true;
                    return;
                }
                _ => return,
            }
        } else {
            match &event.logical_key {
                Key::Named(NamedKey::ArrowLeft) => {
                    self.text_cursor.move_left(&text, shift, false);
                    self.ui_dirty = true;
                    return;
                }
                Key::Named(NamedKey::ArrowRight) => {
                    self.text_cursor.move_right(&text, shift, false);
                    self.ui_dirty = true;
                    return;
                }
                Key::Named(NamedKey::Home) => {
                    self.text_cursor.move_home(shift);
                    self.ui_dirty = true;
                    return;
                }
                Key::Named(NamedKey::End) => {
                    self.text_cursor.move_end(&text, shift);
                    self.ui_dirty = true;
                    return;
                }
                Key::Named(NamedKey::Backspace) => {
                    changed = self.text_cursor.backspace(&mut text, false);
                }
                Key::Named(NamedKey::Delete) => {
                    changed = self.text_cursor.delete_forward(&mut text);
                }
                _ => {
                    if let Some(txt) = &event.text {
                        changed = self.text_cursor.insert_str(&mut text, txt, max_chars);
                    }
                }
            }
        }

        if changed {
            self.set_field_text(field, text);
            self.mark_mutated("Updated field.");
        }
    }

    fn render_frame(&mut self) {
        let now = Instant::now();
        let dt = now.duration_since(self.last_frame).as_secs_f32().min(0.05);
        self.last_frame = now;
        let now_ms = now.duration_since(self.start_time).as_millis() as u64;

        if let Some(due) = self.auto_save_due
            && now >= due
            && self.unsaved
            && self.cfg.general.auto_save
        {
            self.save_now(true);
        }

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

        let logical_w = size.width as f32 / dpi_scale;
        let logical_h = size.height as f32 / dpi_scale;
        let layout = ResponsiveLayout::compute(
            logical_w,
            logical_h,
            self.cfg.wheel.surface_logical_size(),
            self.cfg.wheel.scale,
        );
        if (layout.wheel_cx - self.layout.wheel_cx).abs() > 1.0
            || (layout.wheel_cy - self.layout.wheel_cy).abs() > 1.0
            || (layout.wheel_fit - self.layout.wheel_fit).abs() > 0.01
        {
            self.recenter_preview_fsm(layout);
            self.ui_dirty = true;
        } else {
            self.layout = layout;
        }

        let mut snap_redraw = false;
        let was_full_redraw = self.ui_dirty;
        let wheel_was_dirty = self.preview_fsm.needs_redraw();
        let total_px = (size.width as usize) * (size.height as usize);
        let resized = self.surface_size != (size.width, size.height);
        let cache_ready = self.present_rgb_cache.len() == total_px && !resized;

        // Pure OS WM_PAINT (window uncovered/restored without UI or wheel changes):
        // blit cached frame directly in <0.2ms with ZERO vector re-rendering!
        if !was_full_redraw && !wheel_was_dirty && cache_ready {
            if let Some(surface) = self.surface.as_mut()
                && let Ok(mut buf) = surface.buffer_mut()
            {
                buf.copy_from_slice(&self.present_rgb_cache);
                let _ = buf.present();
            }
            self.canvas_pm = Some(pm);
            self.last_redraw_at = Instant::now();
            return;
        }

        let damage_rect = if self.ui_dirty {
            self.ui_dirty = false;
            self.draw_scene(&mut pm, layout, dpi_scale);
            snap_redraw = self.ui_dirty;
            None
        } else {
            let accent = ThemeSpec::from_id(self.cfg.general.theme).accent_primary;
            self.draw_stage_dynamic_only(&mut pm, layout, accent, dpi_scale)
        };

        if let Some(surface) = self.surface.as_mut() {
            if resized {
                let _ = surface.resize(
                    NonZeroU32::new(size.width).unwrap(),
                    NonZeroU32::new(size.height).unwrap(),
                );
                self.surface_size = (size.width, size.height);
            }
            let cache_fresh = self.present_rgb_cache.len() == total_px && !resized && !was_full_redraw;
            if self.present_rgb_cache.len() != total_px {
                self.present_rgb_cache.resize(total_px, 0);
            }

            if let Ok(mut buf) = surface.buffer_mut() {
                if cache_fresh
                    && let Some((dx, dy, dw, dh)) = damage_rect
                    && let (Some(nw), Some(nh)) = (NonZeroU32::new(dw), NonZeroU32::new(dh))
                {
                    // Fast path: convert ONLY the damaged wheel rectangle (10x faster at 1080p/4K fullscreen!)
                    let stride = size.width as usize;
                    let src_all = pm.data();
                    let y_end = (dy + dh).min(size.height) as usize;
                    let x_start = dx.min(size.width) as usize;
                    let x_end = (dx + dw).min(size.width) as usize;
                    for row in (dy as usize)..y_end {
                        let base = row * stride;
                        let src_row = &src_all[(base + x_start) * 4..(base + x_end) * 4];
                        let (src_px, _) = src_row.as_chunks::<4>();
                        #[cfg(target_os = "windows")]
                        {
                            let dst_row = &mut buf[base + x_start..base + x_end];
                            let cache_row =
                                &mut self.present_rgb_cache[base + x_start..base + x_end];
                            for ((dst, cache_px), px) in dst_row
                                .iter_mut()
                                .zip(cache_row.iter_mut())
                                .zip(src_px.iter())
                            {
                                let rgb = ((px[0] as u32) << 16)
                                    | ((px[1] as u32) << 8)
                                    | (px[2] as u32);
                                *dst = rgb;
                                *cache_px = rgb;
                            }
                        }
                        #[cfg(not(target_os = "windows"))]
                        {
                            let cache_row =
                                &mut self.present_rgb_cache[base + x_start..base + x_end];
                            for (dst, px) in cache_row.iter_mut().zip(src_px.iter()) {
                                *dst = ((px[0] as u32) << 16)
                                    | ((px[1] as u32) << 8)
                                    | (px[2] as u32);
                            }
                        }
                    }
                    #[cfg(not(target_os = "windows"))]
                    buf.copy_from_slice(&self.present_rgb_cache);

                    let _ = buf.present_with_damage(&[softbuffer::Rect {
                        x: dx,
                        y: dy,
                        width: nw,
                        height: nh,
                    }]);
                } else {
                    let (src_px, _) = pm.data().as_chunks::<4>();
                    for (dst, px) in self.present_rgb_cache.iter_mut().zip(src_px.iter()) {
                        *dst = ((px[0] as u32) << 16) | ((px[1] as u32) << 8) | (px[2] as u32);
                    }
                    buf.copy_from_slice(&self.present_rgb_cache);
                    let _ = buf.present();
                }
            }
        }
        self.canvas_pm = Some(pm);
        self.preview_fsm.mark_rendered();
        self.ui_dirty = snap_redraw;
        self.last_redraw_at = Instant::now();
    }

    fn draw_scene(&mut self, pm: &mut Pixmap, l: ResponsiveLayout, s: f32) {
        self.hits.clear();
        self.sliders.clear();

        let accent = ThemeSpec::from_id(self.cfg.general.theme).accent_primary;

        // 1. Base Canvas + 2-Column Body Surface
        pm.fill(Color::from_rgba8(BG_CANVAS.r, BG_CANVAS.g, BG_CANVAS.b, 255));
        fill_rect(pm, l.insp_x * s, l.body_y * s, l.insp_w * s, l.insp_h * s, BG_PANEL);

        // 2. Left Scrollable Inspector (rendered BEFORE Top Bar & Footer overlays so scroll clips cleanly!)
        let content_bottom = match self.tab {
            StudioTab::WheelSlots => self.draw_tab_wheel_slots(pm, l, accent, s),
            StudioTab::ThemesLook => self.draw_tab_themes_look(pm, l, accent, s),
            StudioTab::Triggers => self.draw_tab_triggers(pm, l, accent, s),
            StudioTab::Preferences => self.draw_tab_preferences(pm, l, accent, s),
        };
        // Clip inspector hit-rects & sliders strictly to the visible viewport `[body_y, h - FOOTER_H]`!
        let min_y = l.body_y;
        let max_y = l.h - FOOTER_H;
        self.hits.retain_mut(|h| {
            let top = h.y.max(min_y);
            let bot = (h.y + h.h).min(max_y);
            if bot - top < 4.0 {
                return false;
            }
            h.y = top;
            h.h = bot - top;
            true
        });
        self.sliders
            .retain(|sl| sl.y >= min_y && sl.y + sl.h <= max_y);

        let total_content_h = (content_bottom - l.body_y) + self.scroll_y + 24.0;
        self.max_scroll = (total_content_h - l.insp_h).max(0.0);
        let clamped_scroll = self.scroll_y.clamp(0.0, self.max_scroll);
        if (clamped_scroll - self.scroll_y).abs() > 0.5 {
            self.scroll_y = clamped_scroll;
            // Content shrank while scrolled down -> schedule an immediate clean snap frame!
            self.ui_dirty = true;
        }

        // Crisp subtle scrollbar on right edge of inspector when content overflows
        if self.max_scroll > 1.0 {
            let track_x = l.insp_x + l.insp_w - 7.0;
            let track_y = l.body_y + 10.0;
            let track_h = l.insp_h - 20.0;
            let visible_ratio = (l.insp_h / total_content_h).clamp(0.18, 0.95);
            let thumb_h = (track_h * visible_ratio).max(28.0);
            let thumb_y = track_y + (track_h - thumb_h) * (self.scroll_y / self.max_scroll);
            draw_rounded_box(
                pm,
                track_x * s,
                thumb_y * s,
                4.0 * s,
                thumb_h * s,
                2.0 * s,
                BORDER_HOVER,
                ColorRgba::new(0, 0, 0, 0),
                0.0,
            );
        }

        // Hairline vertical divider between inspector & preview stage
        fill_rect(
            pm,
            l.stage_x * s,
            l.body_y * s,
            1.0 * s,
            l.stage_h * s,
            BORDER_SUBTLE,
        );

        // 3. Right Interactive Wheel Stage
        self.draw_right_stage(pm, l, accent, s);

        // 4. Top Navigation Bar (drawn AFTER inspector so scrolled content clips invisibly behind it!)
        self.draw_topbar(pm, l, accent, s);

        // 5. Minimal Calm Footer Bar (full width, drawn LAST so scrolled inspector clips above it!)
        let fy = l.h - FOOTER_H;
        fill_rect(pm, 0.0, fy * s, l.w * s, FOOTER_H * s, BG_SIDEBAR);
        fill_rect(pm, 0.0, fy * s, l.w * s, 1.0 * s, BORDER_SUBTLE);

        let led_col = if self.recording.is_some() {
            ColorRgba::rgb(0xFF, 0xC4, 0x00)
        } else if self.unsaved {
            accent
        } else {
            SUCCESS_COL
        };
        draw_dot(pm, 18.0 * s, (fy + FOOTER_H * 0.5) * s, 3.0 * s, led_col);
        let status_fit = fit_text_to_width(
            &self.status_banner,
            (l.w - 220.0) * s,
            10.6 * s,
            FontFace::UiRegular,
            0.05 * s,
        );
        draw_text_styled(
            pm,
            &status_fit,
            29.0 * s,
            (fy + FOOTER_H * 0.5) * s,
            10.6 * s,
            TEXT_SECONDARY,
            TextAlign::Left,
            FontFace::UiRegular,
            0.05 * s,
        );
        draw_text_styled(
            pm,
            "Ctrl+S Save  ·  Ctrl+Z Undo",
            (l.w - 18.0) * s,
            (fy + FOOTER_H * 0.5) * s,
            10.0 * s,
            TEXT_MUTED,
            TextAlign::Right,
            FontFace::Mono,
            0.05 * s,
        );
    }

    fn update_cursor_icon(&mut self, lx: f32, ly: f32) {
        let next = if let Some(hit) = self.hits.iter().find(|h| h.contains(lx, ly)) {
            if hit.is_text {
                CursorIcon::Text
            } else {
                CursorIcon::Pointer
            }
        } else if self.sliders.iter().any(|sl| sl.contains(lx, ly))
            || self.hit_test_preview_wheel(lx, ly).is_some()
        {
            CursorIcon::Pointer
        } else {
            CursorIcon::Default
        };
        if next != self.last_cursor_icon {
            self.last_cursor_icon = next;
            if let Some(win) = &self.window {
                win.set_cursor(next);
            }
        }
    }

    /// Maps a click/hover on the right Live Preview Wheel directly to a slice index (or `Some(usize::MAX)` for center hub).
    fn hit_test_preview_wheel(&self, lx: f32, ly: f32) -> Option<usize> {
        let l = self.layout;
        if !(l.card_x..=l.card_x + l.card_w).contains(&lx)
            || !(l.card_y + 47.0..=l.card_y + l.card_h - 30.0).contains(&ly)
        {
            return None;
        }
        let mapped = Point2D::new(
            l.wheel_cx + (lx - l.wheel_cx) / l.wheel_fit,
            l.wheel_cy + (ly - l.wheel_cy) / l.wheel_fit,
        );
        let (dist, angle) = polar_from_center(Point2D::new(l.wheel_cx, l.wheel_cy), mapped);
        if dist <= self.cfg.wheel.radius_inner {
            return if self.editing_submenu.is_some() {
                Some(usize::MAX)
            } else {
                None
            };
        }
        if dist <= self.cfg.wheel.radius_outer + 14.0 {
            return sector_index(angle, self.active_slices().len());
        }
        None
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
            WindowEvent::CloseRequested => {
                if self.recording.is_some() {
                    self.set_recording(None);
                }
                if self.unsaved && self.cfg.general.auto_save {
                    self.save_now(true);
                }
                event_loop.exit();
            }
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {
                self.scroll_y = 0.0;
                self.dragging_slider = None;
                self.ui_dirty = true;
                if let Some(win) = &self.window {
                    win.request_redraw();
                }
            }
            WindowEvent::Focused(focused) => {
                if !focused {
                    self.dragging_slider = None;
                } else if let Some(win) = &self.window {
                    win.request_redraw();
                }
            }
            WindowEvent::Occluded(false) => {
                if let Some(win) = &self.window {
                    win.request_redraw();
                }
            }
            WindowEvent::ModifiersChanged(mods) => {
                self.modifiers = mods;
            }
            WindowEvent::KeyboardInput { event, .. } => {
                self.handle_keyboard(event);
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let l = self.layout;
                let in_inspector = (l.insp_x..=l.insp_x + l.insp_w).contains(&self.cursor_logical.x)
                    && (l.body_y..=l.body_y + l.insp_h).contains(&self.cursor_logical.y);
                if in_inspector && self.max_scroll > 0.0 {
                    let dy = match delta {
                        MouseScrollDelta::LineDelta(_, y) => -y * 34.0,
                        MouseScrollDelta::PixelDelta(pos) => -(pos.y as f32),
                    };
                    let next = (self.scroll_y + dy).clamp(0.0, self.max_scroll);
                    if (next - self.scroll_y).abs() > 0.5 {
                        self.scroll_y = next;
                        self.ui_dirty = true;
                    }
                }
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

                    self.update_cursor_icon(lx, ly);

                    let new_hover = self.hits.iter().rposition(|h| h.contains(lx, ly));
                    if new_hover != self.last_hovered_hit {
                        self.last_hovered_hit = new_hover;
                        self.ui_dirty = true;
                    }

                    let l = self.layout;
                    let in_stage = (l.card_x..=l.card_x + l.card_w).contains(&lx)
                        && (l.card_y + 47.0..=l.card_y + l.card_h - 30.0).contains(&ly);
                    if in_stage {
                        self.cursor_in_stage = true;
                        let ratio = self.preview_fsm.active_scale() / l.wheel_fit.max(0.1);
                        let mapped = Point2D::new(
                            l.wheel_cx + (lx - l.wheel_cx) * ratio,
                            l.wheel_cy + (ly - l.wheel_cy) * ratio,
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
                    } else if self.cursor_in_stage {
                        // Cleanly un-hover the preview wheel when mouse leaves the stage!
                        self.cursor_in_stage = false;
                        let now_ms = self.start_time.elapsed().as_millis() as u64;
                        let _ = self.preview_fsm.handle(
                            GestureEvent::PointerMoved {
                                cursor: Point2D::new(l.wheel_cx, l.wheel_cy),
                                now_ms,
                            },
                            &self.cfg,
                        );
                    }
                }
            }
            WindowEvent::MouseInput {
                state: ElementState::Released,
                button: MouseButton::Left,
                ..
            } => {
                if let Some(sid) = self.dragging_slider.take()
                    && sid == SliderId::SfxVolume
                {
                    // Play a crisp preview sound on release so user immediately hears the volume!
                    self.sfx.play(
                        SfxCue::SectorTick { index: 3 },
                        self.cfg.general.sfx_enabled,
                        self.cfg.general.sfx_volume,
                    );
                }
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
                        MouseButton::Back | MouseButton::Other(4) => Some("Mouse4"),
                        MouseButton::Forward | MouseButton::Other(5) => Some("Mouse5"),
                        MouseButton::Middle => Some("Middle"),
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

                let lx = self.cursor_logical.x;
                let ly = self.cursor_logical.y;

                // Block clicks inside footer bar
                let in_footer = ly >= self.layout.h - FOOTER_H;
                if in_footer {
                    return;
                }

                // Prefer topbar hits (drawn last) over any underlying clipped hits
                if let Some(hit) = self
                    .hits
                    .iter()
                    .rev()
                    .find(|h| h.contains(lx, ly))
                    .copied()
                {
                    self.handle_action(hit.action);
                    return;
                }

                if let Some(sl) = self
                    .sliders
                    .iter()
                    .find(|s| s.contains(lx, ly))
                    .copied()
                {
                    self.push_undo_snapshot();
                    self.dragging_slider = Some(sl.id);
                    self.focused_field = None;
                    self.apply_slider_value(sl.id, sl.normalized(lx));
                    return;
                }

                // Direct spatial manipulation: click any slice on the Live Preview Wheel to edit it!
                if let Some(wheel_hit) = self.hit_test_preview_wheel(lx, ly) {
                    if wheel_hit == usize::MAX {
                        self.handle_action(HitAction::ExitSubMenu);
                    } else {
                        self.tab = StudioTab::WheelSlots;
                        self.handle_action(HitAction::SelectSlice(wheel_hit));
                    }
                    return;
                }

                self.focused_field = None;
                self.set_recording(None);
                self.ui_dirty = true;
            }
            WindowEvent::RedrawRequested => {
                self.render_frame();
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        // Flush pending debounced auto-save immediately when deadline elapses (prevents WaitUntil past spin-loop!)
        if let Some(due) = self.auto_save_due
            && Instant::now() >= due
        {
            if self.unsaved && self.cfg.general.auto_save {
                self.save_now(true);
            } else {
                self.auto_save_due = None;
            }
        }

        if self.ui_dirty || self.preview_fsm.needs_redraw() {
            // Smooth 60 FPS cap prevents fullscreen software BitBlt thrashing!
            let min_interval = Duration::from_millis(16);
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
        } else if let Some(due) = self.auto_save_due {
            event_loop.set_control_flow(ControlFlow::WaitUntil(due));
        } else {
            event_loop.set_control_flow(ControlFlow::Wait);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn studio_renders_all_4_tabs_at_min_and_maximized_resolutions() {
        let mut cfg = OrbitzConfig::default();
        cfg.general.auto_save = false;
        let test_cfg_path = std::env::temp_dir().join("orbitz-studio-render-test.toml");
        for tab in [
            StudioTab::WheelSlots,
            StudioTab::ThemesLook,
            StudioTab::Triggers,
            StudioTab::Preferences,
        ] {
            for (w, h) in [(MIN_W, MIN_H), (DEFAULT_W, DEFAULT_H), (1920.0, 1080.0)] {
                let mut app = StudioApp::new(test_cfg_path.clone(), cfg.clone());
                app.tab = tab;
                let layout = ResponsiveLayout::compute(
                    w,
                    h,
                    cfg.wheel.surface_logical_size(),
                    cfg.wheel.scale,
                );
                app.recenter_preview_fsm(layout);
                let mut pm = Pixmap::new(w as u32, h as u32).unwrap();
                app.draw_scene(&mut pm, layout, 1.0);
                assert!(!app.hits.is_empty());
                assert!(pm.data().iter().any(|&b| b != 0));
            }
        }
    }

    #[test]
    fn switching_action_type_preserves_previous_draft() {
        let mut cfg = OrbitzConfig::default();
        cfg.general.auto_save = false;
        cfg.slices[3].action = ActionConfig::OpenUrl {
            url: "https://example.com".to_string(),
        };
        let test_cfg_path = std::env::temp_dir().join("orbitz-studio-draft-test.toml");
        let mut app = StudioApp::new(test_cfg_path, cfg);
        app.selected_slice = 3;
        assert_eq!(app.current_slice_kind(), SliceActionKind::Url);
        app.handle_action(HitAction::SetSliceKind(SliceActionKind::App));
        assert_eq!(app.current_slice_kind(), SliceActionKind::App);
        app.handle_action(HitAction::SetSliceKind(SliceActionKind::Url));
        assert_eq!(
            app.cfg.slices[3].action.target_display(),
            "https://example.com"
        );
    }
}
