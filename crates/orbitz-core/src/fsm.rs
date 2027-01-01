use crate::config::{ActionConfig, ConfirmAction, OrbitzConfig, SliceConfig, TriggerMode};
use crate::geometry::{MonitorRect, Point2D, polar_from_center, sector_index, shortest_angle_diff};
use crate::spring::{Spring, SpringParams};
use std::f32::consts::TAU;

/// Default logical size for standard radius_outer = 140px (kept for backward compatibility).
pub const WHEEL_SURFACE_LOGICAL_SIZE: f32 = 472.0;
pub const WHEEL_HALF_EXTENT: f32 = WHEEL_SURFACE_LOGICAL_SIZE * 0.5;

/// Angular hysteresis margin (in degrees) past a sector boundary before switching.
const SECTOR_HYSTERESIS_DEG: f32 = 6.5;
/// Deadzone Schmitt-trigger margins (logical px) for entering/exiting the center hub.
const DEADZONE_ENTER_PAD: f32 = 4.0;
const DEADZONE_EXIT_PAD: f32 = 6.0;
/// Outer cancel margin beyond `radius_outer` in Toggle & Click mode.
const TOGGLE_OUTER_CANCEL_PAD: f32 = 48.0;
/// Minimum interval (ms) between sector tick SFX to prevent rapid bursts.
const SFX_TICK_COOLDOWN_MS: u64 = 35;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum GestureEvent {
    TriggerPressed {
        cursor: Point2D,
        monitor: MonitorRect,
        now_ms: u64,
        force_toggle: bool,
    },
    TriggerReleased {
        cursor: Point2D,
        now_ms: u64,
    },
    PointerMoved {
        cursor: Point2D,
        now_ms: u64,
    },
    LeftClicked {
        cursor: Point2D,
        now_ms: u64,
    },
    RightClicked {
        cursor: Point2D,
        now_ms: u64,
    },
    Cancel {
        now_ms: u64,
    },
    Tick {
        dt_sec: f32,
        now_ms: u64,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SfxCue {
    Open,
    SectorTick { index: usize },
    Confirm,
    Cancel,
}

#[derive(Debug, Clone)]
pub enum GestureCommand {
    ShowWheel { center: Point2D },
    HideWheel,
    ExecuteAction(ActionConfig),
    PlaySfx(SfxCue),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WheelViewMode {
    Hidden,
    Root,
    SubMenu { parent_index: usize },
    MarkingTrailOnly,
}

#[derive(Debug, Clone, Copy)]
pub struct MarkingTrail {
    pub origin_local: Point2D,
    pub end_local: Point2D,
    pub progress: f32,
}

/// Zero-allocation immutable snapshot consumed by `orbitz-render` each frame.
#[derive(Debug, Clone, Copy)]
pub struct WheelRenderState {
    pub visible: bool,
    pub mode: WheelViewMode,
    pub effective_mode: TriggerMode,
    pub center_screen: Point2D,
    pub cursor_local: Point2D,
    pub cursor_dist: f32,
    pub cursor_angle_cw: f32,
    pub in_deadzone: bool,
    pub hovered_index: Option<usize>,
    pub bloom_progress: f32,
    pub sector_detach: [f32; 8],
    pub compass_angle_rad: f32,
    pub marking_trail: Option<MarkingTrail>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum InternalPhase {
    Idle,
    Arming,
    WheelOpen,
    ClosingTrail,
}

pub struct GestureFsm {
    phase: InternalPhase,
    effective_mode: TriggerMode,
    active_scale: f32,
    active_half_extent: f32,
    origin_screen: Point2D,
    center_screen: Point2D,
    cursor_screen: Point2D,
    press_time_ms: u64,
    submenu_parent: Option<usize>,
    hovered_index: Option<usize>,
    last_tick_sfx_ms: u64,
    bloom_spring: Spring,
    compass_spring: Spring,
    last_raw_angle: Option<f32>,
    unwrapped_angle: f32,
    sector_springs: Vec<Spring>,
    trail_origin_local: Point2D,
    trail_end_local: Point2D,
    trail_elapsed_ms: f32,
    trail_duration_ms: f32,
    dirty: bool,
}

impl GestureFsm {
    pub fn new() -> Self {
        Self {
            phase: InternalPhase::Idle,
            effective_mode: TriggerMode::Hold,
            active_scale: 1.0,
            active_half_extent: WHEEL_HALF_EXTENT,
            origin_screen: Point2D::default(),
            center_screen: Point2D::default(),
            cursor_screen: Point2D::default(),
            press_time_ms: 0,
            submenu_parent: None,
            hovered_index: None,
            last_tick_sfx_ms: 0,
            bloom_spring: Spring::new(0.0),
            compass_spring: Spring::new(0.0),
            last_raw_angle: None,
            unwrapped_angle: 0.0,
            sector_springs: vec![Spring::new(0.0); 8],
            trail_origin_local: Point2D::new(WHEEL_HALF_EXTENT, WHEEL_HALF_EXTENT),
            trail_end_local: Point2D::new(WHEEL_HALF_EXTENT, WHEEL_HALF_EXTENT),
            trail_elapsed_ms: 0.0,
            trail_duration_ms: 130.0,
            dirty: false,
        }
    }

    pub fn is_visible(&self) -> bool {
        !matches!(self.phase, InternalPhase::Idle | InternalPhase::Arming)
    }

    /// True whenever the FSM needs tick/render frames (including closing trail animation).
    pub fn is_active(&self) -> bool {
        !matches!(self.phase, InternalPhase::Idle)
    }

    /// True ONLY while the wheel is actively capturing global pointer/click input.
    /// Returns `false` during `ClosingTrail` so user clicks are NEVER swallowed after launch!
    pub fn is_capturing_input(&self) -> bool {
        matches!(self.phase, InternalPhase::Arming | InternalPhase::WheelOpen)
    }

    pub fn is_toggle_mode_open(&self) -> bool {
        self.effective_mode == TriggerMode::Toggle && self.phase == InternalPhase::WheelOpen
    }

    pub fn active_scale(&self) -> f32 {
        self.active_scale
    }

    pub fn active_half_extent(&self) -> f32 {
        self.active_half_extent
    }

    pub fn active_slices<'a>(&self, cfg: &'a OrbitzConfig) -> &'a [SliceConfig] {
        if let Some(parent_idx) = self.submenu_parent
            && let Some(SliceConfig {
                action: ActionConfig::SubMenu { items },
                ..
            }) = cfg.slices.get(parent_idx)
            && !items.is_empty()
        {
            return items.as_slice();
        }
        cfg.slices.as_slice()
    }

    pub fn needs_redraw(&self) -> bool {
        if !self.is_visible() {
            return false;
        }
        if self.dirty || self.phase == InternalPhase::ClosingTrail {
            return true;
        }
        !self.bloom_spring.is_settled()
            || !self.compass_spring.is_settled()
            || self.sector_springs.iter().any(|s| !s.is_settled())
    }

    pub fn mark_rendered(&mut self) {
        self.dirty = false;
    }

    /// Returns the polar reference point for gesture evaluation:
    /// - In **Hold & Flick** mode: relative to `origin_screen` so triggering near screen edges
    ///   (where visual `center_screen` is clamped) NEVER misfires on tiny cursor jitter!
    /// - In **Toggle & Click** mode: relative to visual `center_screen` so clicking directly on
    ///   visible slices is always 1:1 pixel-accurate.
    fn gesture_ref_point(&self) -> Point2D {
        match self.effective_mode {
            TriggerMode::Hold => self.origin_screen,
            TriggerMode::Toggle => self.center_screen,
        }
    }

    pub fn handle(&mut self, event: GestureEvent, cfg: &OrbitzConfig) -> Vec<GestureCommand> {
        let mut cmds = Vec::new();
        match event {
            GestureEvent::TriggerPressed {
                cursor,
                monitor,
                now_ms,
                force_toggle,
            } => {
                let mode = if force_toggle {
                    TriggerMode::Toggle
                } else {
                    cfg.general.mode
                };

                if mode == TriggerMode::Toggle && self.phase == InternalPhase::WheelOpen {
                    self.reset_to_idle();
                    cmds.push(GestureCommand::PlaySfx(SfxCue::Cancel));
                    cmds.push(GestureCommand::HideWheel);
                    return cmds;
                }

                // In Hold mode, ignore any duplicate TriggerPressed while already Arming/Open
                // so the wheel opens ONCE and NEVER flickers or respawns!
                if mode == TriggerMode::Hold
                    && matches!(self.phase, InternalPhase::Arming | InternalPhase::WheelOpen)
                {
                    return cmds;
                }

                self.effective_mode = mode;
                self.active_scale = cfg.wheel.effective_scale(monitor.scale_factor());
                self.active_half_extent = cfg.wheel.half_extent();
                self.origin_screen = cursor;
                self.cursor_screen = cursor;
                // Always center the radial wheel directly on the cursor (even near monitor edges)
                // so muscle memory and visual hub alignment are 100% centered on the pointer.
                self.center_screen = cursor;
                self.press_time_ms = now_ms;
                self.submenu_parent = None;
                self.hovered_index = None;
                self.last_raw_angle = None;
                self.bloom_spring.snap(0.0);
                self.bloom_spring.set_target(1.0);
                for s in &mut self.sector_springs {
                    s.snap(0.0);
                }
                self.dirty = true;

                if mode == TriggerMode::Toggle || cfg.general.confirm != ConfirmAction::Release {
                    self.phase = InternalPhase::WheelOpen;
                    cmds.push(GestureCommand::ShowWheel {
                        center: self.center_screen,
                    });
                    cmds.push(GestureCommand::PlaySfx(SfxCue::Open));
                } else {
                    self.phase = InternalPhase::Arming;
                }
            }

            GestureEvent::PointerMoved { cursor, now_ms } => {
                if self.phase == InternalPhase::Idle || self.phase == InternalPhase::ClosingTrail {
                    return cmds;
                }
                if self.cursor_screen.distance_to(cursor) < 0.75 * self.active_scale {
                    return cmds;
                }
                self.cursor_screen = cursor;

                let ref_pt = self.gesture_ref_point();
                let (dist_px, angle) = polar_from_center(ref_pt, cursor);
                let dist_logical = dist_px / self.active_scale;

                if dist_logical > cfg.wheel.radius_inner * 0.75
                    && (self.effective_mode == TriggerMode::Hold
                        || dist_logical <= cfg.wheel.radius_outer + TOGGLE_OUTER_CANCEL_PAD)
                {
                    if let Some(prev) = self.last_raw_angle {
                        self.unwrapped_angle += shortest_angle_diff(prev, angle);
                    }
                    self.last_raw_angle = Some(angle);
                    self.compass_spring.set_target(self.unwrapped_angle * 0.25);
                }

                if self.phase == InternalPhase::Arming {
                    let dt = now_ms.saturating_sub(self.press_time_ms);
                    if dt >= 45 || dist_logical > cfg.wheel.radius_inner + DEADZONE_ENTER_PAD {
                        self.phase = InternalPhase::WheelOpen;
                        self.dirty = true;
                        cmds.push(GestureCommand::ShowWheel {
                            center: self.center_screen,
                        });
                        cmds.push(GestureCommand::PlaySfx(SfxCue::Open));
                    }
                }

                if self.phase == InternalPhase::WheelOpen {
                    self.dirty = true;
                    self.update_hover(dist_logical, angle, now_ms, cfg, &mut cmds);
                }
            }

            GestureEvent::TriggerReleased { cursor, now_ms } => {
                if self.effective_mode == TriggerMode::Toggle
                    || !matches!(self.phase, InternalPhase::Arming | InternalPhase::WheelOpen)
                {
                    return cmds;
                }
                // When user explicitly requires a click (LeftClick or RightClick), releasing
                // the trigger without clicking simply closes/hides the wheel without launching!
                if cfg.general.confirm != ConfirmAction::Release {
                    self.reset_to_idle();
                    cmds.push(GestureCommand::HideWheel);
                    return cmds;
                }
                self.cursor_screen = cursor;
                // Re-evaluate hover at exact release coordinate before committing
                if self.phase == InternalPhase::WheelOpen {
                    let (dist_px, angle) = polar_from_center(self.gesture_ref_point(), cursor);
                    let dist_logical = dist_px / self.active_scale;
                    self.update_hover(dist_logical, angle, now_ms, cfg, &mut cmds);
                }
                self.commit_or_cancel(cursor, now_ms, cfg, &mut cmds);
            }

            GestureEvent::LeftClicked { cursor, now_ms } => {
                if self.phase == InternalPhase::WheelOpen {
                    if cfg.general.confirm == ConfirmAction::RightClick {
                        self.reset_to_idle();
                        cmds.push(GestureCommand::PlaySfx(SfxCue::Cancel));
                        cmds.push(GestureCommand::HideWheel);
                    } else {
                        self.cursor_screen = cursor;
                        let (dist_px, angle) = polar_from_center(self.gesture_ref_point(), cursor);
                        let dist_logical = dist_px / self.active_scale;
                        self.update_hover(dist_logical, angle, now_ms, cfg, &mut cmds);
                        self.commit_or_cancel(cursor, now_ms, cfg, &mut cmds);
                    }
                }
            }

            GestureEvent::RightClicked { cursor, now_ms } => {
                if self.phase == InternalPhase::WheelOpen {
                    if cfg.general.confirm == ConfirmAction::RightClick {
                        self.cursor_screen = cursor;
                        let (dist_px, angle) = polar_from_center(self.gesture_ref_point(), cursor);
                        let dist_logical = dist_px / self.active_scale;
                        self.update_hover(dist_logical, angle, now_ms, cfg, &mut cmds);
                        self.commit_or_cancel(cursor, now_ms, cfg, &mut cmds);
                    } else {
                        self.reset_to_idle();
                        cmds.push(GestureCommand::PlaySfx(SfxCue::Cancel));
                        cmds.push(GestureCommand::HideWheel);
                    }
                }
            }

            GestureEvent::Cancel { .. } => {
                if self.phase != InternalPhase::Idle {
                    if self.submenu_parent.is_some() && self.effective_mode == TriggerMode::Toggle {
                        // In Toggle mode, Cancel inside SubMenu steps back cleanly to Root if preferred,
                        // or Right-Click / Esc always closes cleanly. Keep Cancel = full close!
                    }
                    self.reset_to_idle();
                    cmds.push(GestureCommand::PlaySfx(SfxCue::Cancel));
                    cmds.push(GestureCommand::HideWheel);
                }
            }

            GestureEvent::Tick { dt_sec, now_ms } => match self.phase {
                InternalPhase::Idle => {}
                InternalPhase::Arming => {
                    let dt = now_ms.saturating_sub(self.press_time_ms);
                    if dt >= 45 {
                        self.phase = InternalPhase::WheelOpen;
                        self.dirty = true;
                        cmds.push(GestureCommand::ShowWheel {
                            center: self.center_screen,
                        });
                        cmds.push(GestureCommand::PlaySfx(SfxCue::Open));
                    }
                }
                InternalPhase::WheelOpen => {
                    let slice_count = self.active_slices(cfg).len();
                    if self.hovered_index.is_some_and(|i| i >= slice_count) {
                        self.hovered_index = None;
                        self.dirty = true;
                    }
                    if !self.bloom_spring.is_settled() {
                        self.bloom_spring.step(dt_sec, SpringParams::TACTICAL_SNAP);
                        self.dirty = true;
                    }
                    if !self.compass_spring.is_settled() {
                        self.compass_spring
                            .step(dt_sec, SpringParams::COMPASS_INERTIA);
                        self.dirty = true;
                    }
                    for (i, s) in self.sector_springs.iter_mut().enumerate() {
                        s.set_target(if self.hovered_index == Some(i) {
                            1.0
                        } else {
                            0.0
                        });
                        if !s.is_settled() {
                            s.step(dt_sec, SpringParams::DETACH);
                            self.dirty = true;
                        }
                    }
                }
                InternalPhase::ClosingTrail => {
                    self.trail_elapsed_ms += dt_sec * 1000.0;
                    self.dirty = true;
                    if self.trail_elapsed_ms >= self.trail_duration_ms {
                        self.reset_to_idle();
                        cmds.push(GestureCommand::HideWheel);
                    }
                }
            },
        }
        cmds
    }

    fn update_hover(
        &mut self,
        dist_logical: f32,
        angle: f32,
        now_ms: u64,
        cfg: &OrbitzConfig,
        cmds: &mut Vec<GestureCommand>,
    ) {
        let deadzone_threshold = if self.hovered_index.is_none() {
            cfg.wheel.radius_inner + DEADZONE_ENTER_PAD
        } else {
            (cfg.wheel.radius_inner - DEADZONE_EXIT_PAD).max(14.0)
        };

        // In Toggle & Click mode, moving far outside the wheel unselects cleanly so clicking outside cancels!
        let outside_toggle_bounds = self.effective_mode == TriggerMode::Toggle
            && dist_logical > cfg.wheel.radius_outer + TOGGLE_OUTER_CANCEL_PAD;

        if dist_logical <= deadzone_threshold || outside_toggle_bounds {
            if self.hovered_index.is_some() {
                self.hovered_index = None;
                self.dirty = true;
            }
            return;
        }

        let count = self.active_slices(cfg).len();
        let candidate = sector_index(angle, count);

        let new_idx = match (self.hovered_index, candidate) {
            (Some(cur), Some(cand)) if cur != cand && count > 1 => {
                let span = TAU / count as f32;
                let cur_center = (cur as f32 * span) % TAU;
                let dist_from_cur_center = shortest_angle_diff(cur_center, angle).abs();
                let hyst_deg = ((360.0 / count as f32) * 0.12).clamp(4.5, SECTOR_HYSTERESIS_DEG);
                let stick_limit = span * 0.5 + hyst_deg.to_radians();
                if dist_from_cur_center <= stick_limit {
                    Some(cur)
                } else {
                    Some(cand)
                }
            }
            (_, cand) => cand,
        };

        if new_idx != self.hovered_index {
            self.hovered_index = new_idx;
            self.dirty = true;
            if let Some(i) = new_idx
                && now_ms.saturating_sub(self.last_tick_sfx_ms) >= SFX_TICK_COOLDOWN_MS
            {
                self.last_tick_sfx_ms = now_ms;
                cmds.push(GestureCommand::PlaySfx(SfxCue::SectorTick { index: i }));
            }
        }
    }

    fn commit_or_cancel(
        &mut self,
        cursor: Point2D,
        now_ms: u64,
        cfg: &OrbitzConfig,
        cmds: &mut Vec<GestureCommand>,
    ) {
        let elapsed = now_ms.saturating_sub(self.press_time_ms);

        if self.phase == InternalPhase::Arming {
            let flick_dist_logical = self.origin_screen.distance_to(cursor) / self.active_scale;
            if elapsed <= cfg.wheel.expert_flick_ms
                && flick_dist_logical >= cfg.wheel.expert_flick_dist
            {
                let (_, flick_angle) = polar_from_center(self.origin_screen, cursor);
                let slices = self.active_slices(cfg);
                if let Some(idx) = sector_index(flick_angle, slices.len())
                    && let Some(slice) = slices.get(idx)
                {
                    match &slice.action {
                        ActionConfig::SubMenu { items } if !items.is_empty() => {
                            // Open sub-wheel in Toggle mode so user can pick a child cleanly!
                            self.enter_submenu(idx, cursor, cfg, cmds);
                            return;
                        }
                        ActionConfig::SubMenu { .. } => {}
                        action => {
                            let action = action.clone();
                            self.start_marking_trail(cursor);
                            cmds.push(GestureCommand::ShowWheel {
                                center: self.center_screen,
                            });
                            cmds.push(GestureCommand::PlaySfx(SfxCue::Confirm));
                            cmds.push(GestureCommand::ExecuteAction(action));
                            return;
                        }
                    }
                }
            }
            self.reset_to_idle();
            cmds.push(GestureCommand::HideWheel);
            return;
        }

        // Strict WYSIWYG guarantee: if the UI shows NOTHING selected (`hovered_index == None`),
        // releasing or clicking MUST NEVER launch a random sector!
        let Some(idx) = self.hovered_index else {
            // In Toggle mode inside a SubMenu, clicking the center hub returns to Root!
            if self.submenu_parent.is_some() && self.effective_mode == TriggerMode::Toggle {
                let (dist_px, _) = polar_from_center(self.center_screen, cursor);
                let dist_logical = dist_px / self.active_scale;
                if dist_logical <= cfg.wheel.radius_inner + DEADZONE_ENTER_PAD {
                    self.submenu_parent = None;
                    self.hovered_index = None;
                    self.bloom_spring.snap(0.4);
                    self.bloom_spring.set_target(1.0);
                    for s in &mut self.sector_springs {
                        s.snap(0.0);
                    }
                    self.dirty = true;
                    cmds.push(GestureCommand::PlaySfx(SfxCue::Open));
                    return;
                }
            }
            self.reset_to_idle();
            cmds.push(GestureCommand::PlaySfx(SfxCue::Cancel));
            cmds.push(GestureCommand::HideWheel);
            return;
        };

        let slices = self.active_slices(cfg);
        if let Some(slice) = slices.get(idx) {
            match &slice.action {
                ActionConfig::SubMenu { items } if !items.is_empty() && self.submenu_parent.is_none() => {
                    self.enter_submenu(idx, cursor, cfg, cmds);
                    return;
                }
                ActionConfig::SubMenu { .. } => {
                    self.reset_to_idle();
                    cmds.push(GestureCommand::PlaySfx(SfxCue::Cancel));
                    cmds.push(GestureCommand::HideWheel);
                    return;
                }
                action => {
                    let action = action.clone();
                    self.start_marking_trail(cursor);
                    cmds.push(GestureCommand::PlaySfx(SfxCue::Confirm));
                    cmds.push(GestureCommand::ExecuteAction(action));
                    return;
                }
            }
        }

        self.reset_to_idle();
        cmds.push(GestureCommand::HideWheel);
    }

    fn enter_submenu(
        &mut self,
        parent_idx: usize,
        cursor: Point2D,
        cfg: &OrbitzConfig,
        cmds: &mut Vec<GestureCommand>,
    ) {
        self.submenu_parent = Some(parent_idx);
        self.effective_mode = TriggerMode::Toggle;
        self.phase = InternalPhase::WheelOpen;
        self.origin_screen = cursor;
        self.cursor_screen = cursor;
        self.active_half_extent = cfg.wheel.half_extent();
        self.center_screen = cursor;
        self.hovered_index = None;
        self.bloom_spring.snap(0.25);
        self.bloom_spring.set_target(1.0);
        for s in &mut self.sector_springs {
            s.snap(0.0);
        }
        self.dirty = true;
        cmds.push(GestureCommand::ShowWheel {
            center: self.center_screen,
        });
        cmds.push(GestureCommand::PlaySfx(SfxCue::Open));
    }

    fn start_marking_trail(&mut self, cursor: Point2D) {
        self.phase = InternalPhase::ClosingTrail;
        self.trail_elapsed_ms = 0.0;
        self.trail_duration_ms = 125.0;
        let half = self.active_half_extent;
        self.trail_origin_local = Point2D::new(half, half);
        let ref_pt = self.gesture_ref_point();
        let dx = ((cursor.x - ref_pt.x) / self.active_scale).clamp(-half + 14.0, half - 14.0);
        let dy = ((cursor.y - ref_pt.y) / self.active_scale).clamp(-half + 14.0, half - 14.0);
        self.trail_end_local = Point2D::new(half + dx, half + dy);
        self.dirty = true;
    }

    fn reset_to_idle(&mut self) {
        self.phase = InternalPhase::Idle;
        self.submenu_parent = None;
        self.hovered_index = None;
        self.bloom_spring.snap(0.0);
        self.dirty = false;
    }

    pub fn render_state(&self, _cfg: &OrbitzConfig) -> WheelRenderState {
        let ref_pt = self.gesture_ref_point();
        let (dist_px, angle) = polar_from_center(ref_pt, self.cursor_screen);
        let dist_logical = dist_px / self.active_scale;
        let half = self.active_half_extent;
        let cursor_local = Point2D::new(
            half + (self.cursor_screen.x - ref_pt.x) / self.active_scale,
            half + (self.cursor_screen.y - ref_pt.y) / self.active_scale,
        );

        let mode = match self.phase {
            InternalPhase::Idle | InternalPhase::Arming => WheelViewMode::Hidden,
            InternalPhase::WheelOpen => match self.submenu_parent {
                Some(parent_index) => WheelViewMode::SubMenu { parent_index },
                None => WheelViewMode::Root,
            },
            InternalPhase::ClosingTrail => WheelViewMode::MarkingTrailOnly,
        };

        let mut sector_detach = [0.0_f32; 8];
        for (slot, spring) in sector_detach.iter_mut().zip(self.sector_springs.iter()) {
            *slot = spring.value;
        }

        let marking_trail = if self.phase == InternalPhase::ClosingTrail {
            Some(MarkingTrail {
                origin_local: self.trail_origin_local,
                end_local: self.trail_end_local,
                progress: (self.trail_elapsed_ms / self.trail_duration_ms).clamp(0.0, 1.0),
            })
        } else {
            None
        };

        WheelRenderState {
            visible: self.is_visible(),
            mode,
            effective_mode: self.effective_mode,
            center_screen: self.center_screen,
            cursor_local,
            cursor_dist: dist_logical,
            cursor_angle_cw: angle % TAU,
            in_deadzone: self.hovered_index.is_none(),
            hovered_index: self.hovered_index,
            bloom_progress: self.bloom_spring.value.clamp(0.0, 1.15),
            sector_detach,
            compass_angle_rad: self.compass_spring.value,
            marking_trail,
        }
    }
}

impl Default for GestureFsm {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::SystemAction;

    #[test]
    fn expert_flick_executes_without_waiting_for_bloom() {
        let cfg = OrbitzConfig::default();
        let mut fsm = GestureFsm::new();
        let mon = MonitorRect::default();

        let cmds = fsm.handle(
            GestureEvent::TriggerPressed {
                cursor: Point2D::new(500.0, 500.0),
                monitor: mon,
                now_ms: 1000,
                force_toggle: false,
            },
            &cfg,
        );
        assert!(cmds.is_empty());

        let cmds = fsm.handle(
            GestureEvent::TriggerReleased {
                cursor: Point2D::new(565.0, 435.0), // Sector 1 = Capture (System::Screenshot)
                now_ms: 1060,
            },
            &cfg,
        );
        assert!(cmds.iter().any(|c| matches!(
            c,
            GestureCommand::ExecuteAction(ActionConfig::System {
                command: SystemAction::Screenshot
            })
        )));
        // ClosingTrail must NOT capture mouse clicks!
        assert!(!fsm.is_capturing_input());
        assert!(fsm.is_active());
    }

    #[test]
    fn deadzone_hysteresis_never_misfires_when_ui_shows_none() {
        let cfg = OrbitzConfig::default(); // radius_inner = 40, enter threshold = 44
        let mut fsm = GestureFsm::new();
        let mon = MonitorRect::default();

        fsm.handle(
            GestureEvent::TriggerPressed {
                cursor: Point2D::new(500.0, 500.0),
                monitor: mon,
                now_ms: 0,
                force_toggle: false,
            },
            &cfg,
        );
        fsm.handle(
            GestureEvent::Tick {
                dt_sec: 0.05,
                now_ms: 55,
            },
            &cfg,
        );
        fsm.handle(
            GestureEvent::PointerMoved {
                cursor: Point2D::new(500.0, 458.0), // 42px: inside enter pad -> hovered_index == None
                now_ms: 70,
            },
            &cfg,
        );
        assert_eq!(fsm.render_state(&cfg).hovered_index, None);

        let cmds = fsm.handle(
            GestureEvent::TriggerReleased {
                cursor: Point2D::new(500.0, 458.0),
                now_ms: 90,
            },
            &cfg,
        );
        assert!(
            !cmds
                .iter()
                .any(|c| matches!(c, GestureCommand::ExecuteAction(_))),
            "Releasing in deadzone pad MUST cancel, not misfire!"
        );
        assert!(cmds.iter().any(|c| matches!(c, GestureCommand::HideWheel)));
    }

    #[test]
    fn screen_edge_clamp_never_misfires_on_small_jitter() {
        let cfg = OrbitzConfig::default();
        let mut fsm = GestureFsm::new();
        let mon = MonitorRect::default();

        fsm.handle(
            GestureEvent::TriggerPressed {
                cursor: Point2D::new(15.0, 15.0),
                monitor: mon,
                now_ms: 0,
                force_toggle: false,
            },
            &cfg,
        );
        fsm.handle(
            GestureEvent::PointerMoved {
                cursor: Point2D::new(18.0, 15.0), // 3px hand jitter
                now_ms: 20,
            },
            &cfg,
        );
        assert_eq!(fsm.render_state(&cfg).hovered_index, None);

        let cmds = fsm.handle(
            GestureEvent::TriggerReleased {
                cursor: Point2D::new(18.0, 15.0),
                now_ms: 60,
            },
            &cfg,
        );
        assert!(
            !cmds
                .iter()
                .any(|c| matches!(c, GestureCommand::ExecuteAction(_))),
            "3px jitter near screen corner MUST NOT misfire!"
        );
    }

    #[test]
    fn toggle_mode_click_outside_wheel_cancels_cleanly() {
        let cfg = OrbitzConfig::default();
        let mut fsm = GestureFsm::new();
        let mon = MonitorRect::default();

        fsm.handle(
            GestureEvent::TriggerPressed {
                cursor: Point2D::new(500.0, 500.0),
                monitor: mon,
                now_ms: 0,
                force_toggle: true,
            },
            &cfg,
        );
        // Move far outside wheel (300px away)
        fsm.handle(
            GestureEvent::PointerMoved {
                cursor: Point2D::new(800.0, 500.0),
                now_ms: 30,
            },
            &cfg,
        );
        assert_eq!(fsm.render_state(&cfg).hovered_index, None);

        let cmds = fsm.handle(
            GestureEvent::LeftClicked {
                cursor: Point2D::new(800.0, 500.0),
                now_ms: 50,
            },
            &cfg,
        );
        assert!(!cmds
            .iter()
            .any(|c| matches!(c, GestureCommand::ExecuteAction(_))));
        assert!(cmds.iter().any(|c| matches!(c, GestureCommand::HideWheel)));
    }

    #[test]
    fn submenu_navigation_and_center_back_works() {
        let cfg = OrbitzConfig::default(); // Slot 0 is SubMenu("Media")
        let mut fsm = GestureFsm::new();
        let mon = MonitorRect::default();

        fsm.handle(
            GestureEvent::TriggerPressed {
                cursor: Point2D::new(500.0, 500.0),
                monitor: mon,
                now_ms: 0,
                force_toggle: true,
            },
            &cfg,
        );
        fsm.handle(
            GestureEvent::PointerMoved {
                cursor: Point2D::new(500.0, 410.0), // North = Slot 0 (Media SubMenu)
                now_ms: 30,
            },
            &cfg,
        );
        fsm.handle(
            GestureEvent::LeftClicked {
                cursor: Point2D::new(500.0, 410.0),
                now_ms: 50,
            },
            &cfg,
        );
        assert_eq!(
            fsm.render_state(&cfg).mode,
            WheelViewMode::SubMenu { parent_index: 0 }
        );
        assert_eq!(fsm.active_slices(&cfg).len(), 6);

        // Clicking center hub returns to Root
        let c = fsm.render_state(&cfg).center_screen;
        fsm.handle(
            GestureEvent::LeftClicked {
                cursor: c,
                now_ms: 90,
            },
            &cfg,
        );
        assert_eq!(fsm.render_state(&cfg).mode, WheelViewMode::Root);
    }

    #[test]
    fn sector_hysteresis_prevents_boundary_jitter() {
        let cfg = OrbitzConfig::default();
        let mut fsm = GestureFsm::new();
        let mon = MonitorRect::default();

        fsm.handle(
            GestureEvent::TriggerPressed {
                cursor: Point2D::new(500.0, 500.0),
                monitor: mon,
                now_ms: 0,
                force_toggle: true,
            },
            &cfg,
        );
        fsm.handle(
            GestureEvent::PointerMoved {
                cursor: Point2D::new(500.0, 410.0),
                now_ms: 20,
            },
            &cfg,
        );
        assert_eq!(fsm.render_state(&cfg).hovered_index, Some(0));

        let a25 = 24.5_f32.to_radians();
        fsm.handle(
            GestureEvent::PointerMoved {
                cursor: Point2D::new(500.0 + 90.0 * a25.sin(), 500.0 - 90.0 * a25.cos()),
                now_ms: 40,
            },
            &cfg,
        );
        assert_eq!(fsm.render_state(&cfg).hovered_index, Some(0));

        let a34 = 34.0_f32.to_radians();
        fsm.handle(
            GestureEvent::PointerMoved {
                cursor: Point2D::new(500.0 + 90.0 * a34.sin(), 500.0 - 90.0 * a34.cos()),
                now_ms: 60,
            },
            &cfg,
        );
        assert_eq!(fsm.render_state(&cfg).hovered_index, Some(1));
    }

    #[test]
    fn hidpi_clamping_and_deadzone_scale_accurately() {
        let cfg = OrbitzConfig::default();
        let mut fsm = GestureFsm::new();
        let hidpi_mon = MonitorRect {
            x: 0,
            y: 0,
            width: 3840,
            height: 2160,
            scale_factor_x100: 200,
        };

        fsm.handle(
            GestureEvent::TriggerPressed {
                cursor: Point2D::new(20.0, 20.0),
                monitor: hidpi_mon,
                now_ms: 0,
                force_toggle: true,
            },
            &cfg,
        );
        let st = fsm.render_state(&cfg);
        assert_eq!(st.center_screen, Point2D::new(20.0, 20.0));

        fsm.handle(
            GestureEvent::PointerMoved {
                cursor: Point2D::new(20.0 + 50.0, 20.0),
                now_ms: 50,
            },
            &cfg,
        );
        assert!(fsm.render_state(&cfg).in_deadzone);
    }

    #[test]
    fn needs_redraw_becomes_false_once_springs_settle() {
        let cfg = OrbitzConfig::default();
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
        assert!(fsm.needs_redraw());
        for i in 0..120 {
            fsm.handle(
                GestureEvent::Tick {
                    dt_sec: 1.0 / 60.0,
                    now_ms: i * 16,
                },
                &cfg,
            );
            fsm.mark_rendered();
        }
        assert!(!fsm.needs_redraw());
    }

    #[test]
    fn hold_mode_opens_once_never_flickers_on_sweep_and_hides_on_release() {
        let mut cfg = OrbitzConfig::default();
        cfg.general.mode = TriggerMode::Hold;
        let mut fsm = GestureFsm::new();
        let mon = MonitorRect::default();

        // Press & hold
        fsm.handle(
            GestureEvent::TriggerPressed {
                cursor: Point2D::new(500.0, 500.0),
                monitor: mon,
                now_ms: 0,
                force_toggle: false,
            },
            &cfg,
        );
        let cmds = fsm.handle(
            GestureEvent::Tick {
                dt_sec: 0.05,
                now_ms: 55,
            },
            &cfg,
        );
        assert!(cmds.iter().any(|c| matches!(c, GestureCommand::ShowWheel { .. })));
        assert!(fsm.is_visible());

        // Duplicate TriggerPressed while held MUST be ignored (no respawn / flicker!)
        let dup = fsm.handle(
            GestureEvent::TriggerPressed {
                cursor: Point2D::new(1500.0, 900.0),
                monitor: mon,
                now_ms: 120,
                force_toggle: false,
            },
            &cfg,
        );
        assert!(dup.is_empty());
        assert_eq!(fsm.render_state(&cfg).center_screen, Point2D::new(500.0, 500.0));

        // Sweep mouse from one edge of the screen to the opposite edge while still holding
        for &(x, y, t) in &[
            (10.0, 10.0, 150),
            (1910.0, 10.0, 200),
            (1910.0, 1070.0, 250),
            (10.0, 1070.0, 300),
            (500.0, 500.0, 350),
        ] {
            let mv = fsm.handle(
                GestureEvent::PointerMoved {
                    cursor: Point2D::new(x, y),
                    now_ms: t,
                },
                &cfg,
            );
            assert!(!mv.iter().any(|c| matches!(c, GestureCommand::HideWheel | GestureCommand::ShowWheel { .. })));
            assert!(fsm.is_visible());
        }

        // Release -> immediately hides!
        let rel = fsm.handle(
            GestureEvent::TriggerReleased {
                cursor: Point2D::new(500.0, 500.0),
                now_ms: 400,
            },
            &cfg,
        );
        assert!(rel.iter().any(|c| matches!(c, GestureCommand::HideWheel)));
        assert!(!fsm.is_visible());
    }

    #[test]
    fn toggle_mode_stays_open_after_release_and_edge_to_edge_sweep() {
        let mut cfg = OrbitzConfig::default();
        cfg.general.mode = TriggerMode::Toggle;
        let mut fsm = GestureFsm::new();
        let mon = MonitorRect::default();

        // Tap trigger (press + release)
        let press = fsm.handle(
            GestureEvent::TriggerPressed {
                cursor: Point2D::new(600.0, 450.0),
                monitor: mon,
                now_ms: 0,
                force_toggle: false,
            },
            &cfg,
        );
        assert!(press.iter().any(|c| matches!(c, GestureCommand::ShowWheel { .. })));
        let rel = fsm.handle(
            GestureEvent::TriggerReleased {
                cursor: Point2D::new(600.0, 450.0),
                now_ms: 60,
            },
            &cfg,
        );
        assert!(rel.is_empty());
        assert!(fsm.is_visible());

        // Move mouse far away edge-to-edge -> wheel stays rock-solid open, zero flicker!
        for &(x, y, t) in &[
            (5.0, 5.0, 120),
            (1915.0, 1075.0, 180),
            (600.0, 360.0, 240),
        ] {
            let mv = fsm.handle(
                GestureEvent::PointerMoved {
                    cursor: Point2D::new(x, y),
                    now_ms: t,
                },
                &cfg,
            );
            assert!(!mv.iter().any(|c| matches!(c, GestureCommand::HideWheel | GestureCommand::ShowWheel { .. })));
            assert!(fsm.is_visible());
        }
        assert_eq!(fsm.render_state(&cfg).hovered_index, Some(0));

        // Second tap closes cleanly
        let second_tap = fsm.handle(
            GestureEvent::TriggerPressed {
                cursor: Point2D::new(600.0, 360.0),
                monitor: mon,
                now_ms: 300,
                force_toggle: false,
            },
            &cfg,
        );
        assert!(second_tap.iter().any(|c| matches!(c, GestureCommand::HideWheel)));
        assert!(!fsm.is_visible());
    }

    #[test]
    fn hold_mode_release_after_left_click_confirm_does_not_emit_cancel() {
        let mut cfg = OrbitzConfig::default();
        cfg.general.mode = TriggerMode::Hold;
        cfg.slices[0].action = ActionConfig::OpenUrl {
            url: "https://example.com".to_string(),
        };
        let mut fsm = GestureFsm::new();
        let mon = MonitorRect::default();

        fsm.handle(
            GestureEvent::TriggerPressed {
                cursor: Point2D::new(500.0, 500.0),
                monitor: mon,
                now_ms: 0,
                force_toggle: false,
            },
            &cfg,
        );
        fsm.handle(
            GestureEvent::PointerMoved {
                cursor: Point2D::new(500.0, 390.0),
                now_ms: 60,
            },
            &cfg,
        );
        let click = fsm.handle(
            GestureEvent::LeftClicked {
                cursor: Point2D::new(500.0, 390.0),
                now_ms: 90,
            },
            &cfg,
        );
        assert!(click.iter().any(|c| matches!(c, GestureCommand::ExecuteAction(_))));

        // Releasing trigger after confirming must NOT cancel or interrupt closing trail!
        let rel = fsm.handle(
            GestureEvent::TriggerReleased {
                cursor: Point2D::new(500.0, 390.0),
                now_ms: 110,
            },
            &cfg,
        );
        assert!(rel.is_empty());
    }

    #[test]
    fn wheel_scale_scales_clamping_and_deadzone_proportionally() {
        let mut cfg = OrbitzConfig::default();
        cfg.wheel.scale = 1.5;
        let mut fsm = GestureFsm::new();
        let mon = MonitorRect::default();

        fsm.handle(
            GestureEvent::TriggerPressed {
                cursor: Point2D::new(10.0, 10.0),
                monitor: mon,
                now_ms: 0,
                force_toggle: true,
            },
            &cfg,
        );
        assert!((fsm.active_scale() - 1.5).abs() < 0.001);
        assert_eq!(fsm.render_state(&cfg).center_screen, Point2D::new(10.0, 10.0));
        // 50px physical at 1.5x scale = 33.3px logical -> inside 40px deadzone!
        fsm.handle(
            GestureEvent::PointerMoved {
                cursor: Point2D::new(10.0 + 50.0, 10.0),
                now_ms: 40,
            },
            &cfg,
        );
        assert!(fsm.render_state(&cfg).in_deadzone);
    }

    #[test]
    fn hold_with_left_click_confirm_closes_on_release_and_activates_on_left_click() {
        let mut cfg = OrbitzConfig::default();
        cfg.general.mode = TriggerMode::Hold;
        cfg.general.confirm = ConfirmAction::LeftClick;
        cfg.slices[0].action = ActionConfig::OpenUrl {
            url: "https://example.com".into(),
        };
        let mut fsm = GestureFsm::new();
        let mon = MonitorRect::default();

        // Press opens immediately when click confirmation is required
        let open = fsm.handle(
            GestureEvent::TriggerPressed {
                cursor: Point2D::new(500.0, 500.0),
                monitor: mon,
                now_ms: 0,
                force_toggle: false,
            },
            &cfg,
        );
        assert!(open.iter().any(|c| matches!(c, GestureCommand::ShowWheel { .. })));

        // Hover slice 0 and release trigger WITHOUT clicking -> MUST NOT launch, just hide!
        fsm.handle(
            GestureEvent::PointerMoved {
                cursor: Point2D::new(500.0, 400.0),
                now_ms: 20,
            },
            &cfg,
        );
        let rel = fsm.handle(
            GestureEvent::TriggerReleased {
                cursor: Point2D::new(500.0, 400.0),
                now_ms: 40,
            },
            &cfg,
        );
        assert!(!rel.iter().any(|c| matches!(c, GestureCommand::ExecuteAction(_))));
        assert!(rel.iter().any(|c| matches!(c, GestureCommand::HideWheel)));

        // Re-open, hover slice 0, and Left-Click -> MUST launch!
        fsm.handle(
            GestureEvent::TriggerPressed {
                cursor: Point2D::new(500.0, 500.0),
                monitor: mon,
                now_ms: 100,
                force_toggle: false,
            },
            &cfg,
        );
        fsm.handle(
            GestureEvent::PointerMoved {
                cursor: Point2D::new(500.0, 400.0),
                now_ms: 120,
            },
            &cfg,
        );
        let click = fsm.handle(
            GestureEvent::LeftClicked {
                cursor: Point2D::new(500.0, 400.0),
                now_ms: 140,
            },
            &cfg,
        );
        assert!(click.iter().any(|c| matches!(c, GestureCommand::ExecuteAction(_))));
    }

    #[test]
    fn right_click_confirm_activates_on_right_click_and_cancels_on_left_click() {
        let mut cfg = OrbitzConfig::default();
        cfg.general.mode = TriggerMode::Toggle;
        cfg.general.confirm = ConfirmAction::RightClick;
        cfg.slices[0].action = ActionConfig::OpenUrl {
            url: "https://example.com".into(),
        };
        let mut fsm = GestureFsm::new();
        let mon = MonitorRect::default();

        // Open & hover slice 0 -> Left-Click cancels!
        fsm.handle(
            GestureEvent::TriggerPressed {
                cursor: Point2D::new(500.0, 500.0),
                monitor: mon,
                now_ms: 0,
                force_toggle: false,
            },
            &cfg,
        );
        fsm.handle(
            GestureEvent::PointerMoved {
                cursor: Point2D::new(500.0, 400.0),
                now_ms: 20,
            },
            &cfg,
        );
        let lclick = fsm.handle(
            GestureEvent::LeftClicked {
                cursor: Point2D::new(500.0, 400.0),
                now_ms: 40,
            },
            &cfg,
        );
        assert!(!lclick.iter().any(|c| matches!(c, GestureCommand::ExecuteAction(_))));
        assert!(lclick.iter().any(|c| matches!(c, GestureCommand::HideWheel)));

        // Re-open & hover slice 0 -> Right-Click activates!
        fsm.handle(
            GestureEvent::TriggerPressed {
                cursor: Point2D::new(500.0, 500.0),
                monitor: mon,
                now_ms: 100,
                force_toggle: false,
            },
            &cfg,
        );
        fsm.handle(
            GestureEvent::PointerMoved {
                cursor: Point2D::new(500.0, 400.0),
                now_ms: 120,
            },
            &cfg,
        );
        let rclick = fsm.handle(
            GestureEvent::RightClicked {
                cursor: Point2D::new(500.0, 400.0),
                now_ms: 140,
            },
            &cfg,
        );
        assert!(rclick.iter().any(|c| matches!(c, GestureCommand::ExecuteAction(_))));
    }
}
