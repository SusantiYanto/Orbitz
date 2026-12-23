use crate::config::{ActionConfig, OrbitzConfig, TriggerMode};
use crate::geometry::{
    MonitorRect, Point2D, clamp_wheel_center, polar_from_center, sector_index, shortest_angle_diff,
};
use crate::spring::{Spring, SpringParams};
use std::f32::consts::TAU;

/// Canvas logical size of the compact radial wheel overlay window.
pub const WHEEL_SURFACE_LOGICAL_SIZE: f32 = 460.0;
pub const WHEEL_HALF_EXTENT: f32 = WHEEL_SURFACE_LOGICAL_SIZE * 0.5;

/// Angular hysteresis margin (in degrees) past a sector boundary before switching.
const SECTOR_HYSTERESIS_DEG: f32 = 6.5;
/// Deadzone Schmitt-trigger margins (logical px) for entering/exiting the center hub.
const DEADZONE_ENTER_PAD: f32 = 4.0;
const DEADZONE_EXIT_PAD: f32 = 6.0;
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
    origin_screen: Point2D,
    center_screen: Point2D,
    cursor_screen: Point2D,
    press_time_ms: u64,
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
            origin_screen: Point2D::default(),
            center_screen: Point2D::default(),
            cursor_screen: Point2D::default(),
            press_time_ms: 0,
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
            trail_duration_ms: 140.0,
            dirty: false,
        }
    }

    pub fn is_visible(&self) -> bool {
        !matches!(self.phase, InternalPhase::Idle | InternalPhase::Arming)
    }

    pub fn is_active(&self) -> bool {
        !matches!(self.phase, InternalPhase::Idle)
    }

    pub fn is_toggle_mode_open(&self) -> bool {
        self.effective_mode == TriggerMode::Toggle && self.phase == InternalPhase::WheelOpen
    }

    pub fn active_scale(&self) -> f32 {
        self.active_scale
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

                self.effective_mode = mode;
                self.active_scale = monitor.scale_factor().clamp(1.0, 3.0);
                self.origin_screen = cursor;
                self.cursor_screen = cursor;
                self.center_screen =
                    clamp_wheel_center(cursor, monitor, WHEEL_HALF_EXTENT * self.active_scale);
                self.press_time_ms = now_ms;
                self.hovered_index = None;
                self.last_raw_angle = None;
                self.bloom_spring.snap(0.0);
                self.bloom_spring.set_target(1.0);
                for s in &mut self.sector_springs {
                    s.snap(0.0);
                }
                self.dirty = true;

                if mode == TriggerMode::Toggle {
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
                if self.cursor_screen.distance_to(cursor) < 1.8 * self.active_scale {
                    return cmds;
                }
                self.cursor_screen = cursor;
                let (dist_px, angle) = polar_from_center(self.center_screen, cursor);
                let dist_logical = dist_px / self.active_scale;

                if dist_logical > cfg.wheel.radius_inner * 0.75 {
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
                if self.effective_mode == TriggerMode::Toggle {
                    return cmds;
                }
                self.cursor_screen = cursor;
                self.commit_or_cancel(cursor, now_ms, cfg, &mut cmds);
            }

            GestureEvent::LeftClicked { cursor, now_ms } => {
                if self.phase == InternalPhase::WheelOpen {
                    self.cursor_screen = cursor;
                    self.commit_or_cancel(cursor, now_ms, cfg, &mut cmds);
                }
            }

            GestureEvent::Cancel { .. } => {
                if self.phase != InternalPhase::Idle {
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
                    if self.hovered_index.is_some_and(|i| i >= cfg.slices.len()) {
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

        if dist_logical <= deadzone_threshold {
            if self.hovered_index.is_some() {
                self.hovered_index = None;
                self.dirty = true;
            }
            return;
        }

        let count = cfg.slices.len();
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
        let (dist_px, angle) = polar_from_center(self.center_screen, cursor);
        let dist_logical = dist_px / self.active_scale;

        if self.phase == InternalPhase::Arming {
            let flick_dist_logical = self.origin_screen.distance_to(cursor) / self.active_scale;
            if elapsed <= cfg.wheel.expert_flick_ms
                && flick_dist_logical >= cfg.wheel.expert_flick_dist
            {
                let (_, flick_angle) = polar_from_center(self.origin_screen, cursor);
                if let Some(idx) = sector_index(flick_angle, cfg.slices.len())
                    && let Some(slice) = cfg.slices.get(idx)
                {
                    self.start_marking_trail(cursor);
                    cmds.push(GestureCommand::ShowWheel {
                        center: self.center_screen,
                    });
                    cmds.push(GestureCommand::PlaySfx(SfxCue::Confirm));
                    cmds.push(GestureCommand::ExecuteAction(slice.action.clone()));
                    return;
                }
            }
            self.reset_to_idle();
            cmds.push(GestureCommand::HideWheel);
            return;
        }

        if self.hovered_index.is_none() && dist_logical <= cfg.wheel.radius_inner {
            self.reset_to_idle();
            cmds.push(GestureCommand::PlaySfx(SfxCue::Cancel));
            cmds.push(GestureCommand::HideWheel);
            return;
        }

        let chosen_idx = self
            .hovered_index
            .or_else(|| sector_index(angle, cfg.slices.len()));
        if let Some(idx) = chosen_idx
            && let Some(slice) = cfg.slices.get(idx)
        {
            let action = slice.action.clone();
            self.start_marking_trail(cursor);
            cmds.push(GestureCommand::PlaySfx(SfxCue::Confirm));
            cmds.push(GestureCommand::ExecuteAction(action));
            return;
        }

        self.reset_to_idle();
        cmds.push(GestureCommand::HideWheel);
    }

    fn start_marking_trail(&mut self, cursor: Point2D) {
        self.phase = InternalPhase::ClosingTrail;
        self.trail_elapsed_ms = 0.0;
        self.trail_duration_ms = 135.0;
        self.trail_origin_local = Point2D::new(WHEEL_HALF_EXTENT, WHEEL_HALF_EXTENT);
        let dx = ((cursor.x - self.center_screen.x) / self.active_scale)
            .clamp(-WHEEL_HALF_EXTENT + 12.0, WHEEL_HALF_EXTENT - 12.0);
        let dy = ((cursor.y - self.center_screen.y) / self.active_scale)
            .clamp(-WHEEL_HALF_EXTENT + 12.0, WHEEL_HALF_EXTENT - 12.0);
        self.trail_end_local = Point2D::new(WHEEL_HALF_EXTENT + dx, WHEEL_HALF_EXTENT + dy);
        self.dirty = true;
    }

    fn reset_to_idle(&mut self) {
        self.phase = InternalPhase::Idle;
        self.hovered_index = None;
        self.bloom_spring.snap(0.0);
        self.dirty = false;
    }

    pub fn render_state(&self, _cfg: &OrbitzConfig) -> WheelRenderState {
        let (dist_px, angle) = polar_from_center(self.center_screen, self.cursor_screen);
        let dist_logical = dist_px / self.active_scale;
        let cursor_local = Point2D::new(
            WHEEL_HALF_EXTENT + (self.cursor_screen.x - self.center_screen.x) / self.active_scale,
            WHEEL_HALF_EXTENT + (self.cursor_screen.y - self.center_screen.y) / self.active_scale,
        );

        let mode = match self.phase {
            InternalPhase::Idle | InternalPhase::Arming => WheelViewMode::Hidden,
            InternalPhase::WheelOpen => WheelViewMode::Root,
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
                cursor: Point2D::new(565.0, 435.0), // Sector 1 = CAPTURE (Hotkey)
                now_ms: 1060,
            },
            &cfg,
        );
        assert!(cmds
            .iter()
            .any(|c| matches!(c, GestureCommand::ExecuteAction(ActionConfig::Hotkey { .. }))));
    }

    #[test]
    fn deadzone_release_cancels_safely() {
        let cfg = OrbitzConfig::default();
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
                dt_sec: 0.06,
                now_ms: 60,
            },
            &cfg,
        );
        assert!(fsm.is_visible());

        let cmds = fsm.handle(
            GestureEvent::TriggerReleased {
                cursor: Point2D::new(510.0, 505.0),
                now_ms: 120,
            },
            &cfg,
        );
        assert!(!cmds
            .iter()
            .any(|c| matches!(c, GestureCommand::ExecuteAction(_))));
        assert!(cmds.iter().any(|c| matches!(c, GestureCommand::HideWheel)));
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

        // 8-slice boundary is 22.5 deg; 24.5 deg is within hysteresis -> stays on 0
        let a25 = 24.5_f32.to_radians();
        fsm.handle(
            GestureEvent::PointerMoved {
                cursor: Point2D::new(500.0 + 90.0 * a25.sin(), 500.0 - 90.0 * a25.cos()),
                now_ms: 40,
            },
            &cfg,
        );
        assert_eq!(fsm.render_state(&cfg).hovered_index, Some(0));

        // 34 deg cleanly crosses hysteresis -> switches to sector 1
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
        assert_eq!(st.center_screen, Point2D::new(460.0, 460.0));

        fsm.handle(
            GestureEvent::PointerMoved {
                cursor: Point2D::new(510.0, 460.0),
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
}
