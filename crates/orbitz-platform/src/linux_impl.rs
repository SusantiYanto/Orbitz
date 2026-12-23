#![cfg(target_os = "linux")]

use crate::{HookConfig, OverlaySurface, PlatformInputEvent, PopupSurface, PopupWindowEvent};
use crossbeam_channel::{Receiver, Sender, unbounded};
use orbitz_core::{MonitorRect, Point2D, TriggerSpec};
use orbitz_render::rgba_premul_to_bgra;
use std::collections::HashMap;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use tiny_skia::Pixmap;
use x11rb::connection::Connection;
use x11rb::protocol::Event;
use x11rb::protocol::randr::ConnectionExt as RandrExt;
use x11rb::protocol::shape::{self, ConnectionExt as ShapeExt};
use x11rb::protocol::xinput::{ConnectionExt as XInputExt, EventMask as XiEventMask, XIEventMask};
use x11rb::protocol::xproto::{
    AtomEnum, ColormapAlloc, ConnectionExt, CreateWindowAux, EventMask, ImageFormat, PropMode,
    WindowClass,
};
use x11rb::protocol::xtest::ConnectionExt as XTestExt;
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as WrapperExt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LinuxSession {
    Wayland,
    X11,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ActiveTrigger {
    Primary,
    Fallback,
}

pub struct LinuxRuntime {
    session: LinuxSession,
    hook_cfg: Arc<Mutex<HookConfig>>,
    wheel_active: Arc<AtomicBool>,
    swallow_clicks: Arc<AtomicBool>,
}

impl LinuxRuntime {
    pub fn init(hook_cfg: HookConfig) -> Result<(Self, Receiver<PlatformInputEvent>), String> {
        let session = if std::env::var_os("WAYLAND_DISPLAY").is_some() {
            log::info!(
                "Linux Wayland session detected (XWayland ARGB + IPC `orbitz trigger` mode)"
            );
            LinuxSession::Wayland
        } else {
            log::info!(
                "Linux X11 session detected (native XInput2 global hooks + ARGB XShape overlay)"
            );
            LinuxSession::X11
        };

        let (tx, rx) = unbounded::<PlatformInputEvent>();
        let shared_cfg = Arc::new(Mutex::new(hook_cfg));
        let wheel_active = Arc::new(AtomicBool::new(false));
        let swallow_clicks = Arc::new(AtomicBool::new(false));

        // Spawn X11 XInput2 global input hook whenever DISPLAY is available (works natively on X11
        // and provides pointer/click tracking under XWayland).
        if std::env::var_os("DISPLAY").is_some() {
            let cfg_clone = Arc::clone(&shared_cfg);
            let active_clone = Arc::clone(&wheel_active);
            let _ = thread::Builder::new()
                .name("orbitz-x11-hooks".to_string())
                .spawn(move || run_x11_input_loop(tx, cfg_clone, active_clone));
        }

        Ok((
            Self {
                session,
                hook_cfg: shared_cfg,
                wheel_active,
                swallow_clicks,
            },
            rx,
        ))
    }

    pub fn update_hook_config(&self, cfg: HookConfig) {
        if let Ok(mut guard) = self.hook_cfg.lock() {
            *guard = cfg;
        }
    }

    pub fn set_wheel_state(&self, active: bool, swallow_clicks: bool) {
        self.wheel_active.store(active, Ordering::Relaxed);
        self.swallow_clicks.store(swallow_clicks, Ordering::Relaxed);
    }

    pub fn create_overlay(&self, name: &str) -> Result<Box<dyn OverlaySurface>, String> {
        match self.session {
            LinuxSession::X11 => Ok(Box::new(X11OverlaySurface::new(name)?)),
            LinuxSession::Wayland => {
                // On Wayland, prefer XWayland/X11 ARGB surface when DISPLAY is set (standard on
                // GNOME, KDE, Hyprland, Sway), falling back cleanly if pure headless Wayland.
                if std::env::var_os("DISPLAY").is_some()
                    && let Ok(surf) = X11OverlaySurface::new(name)
                {
                    return Ok(Box::new(surf));
                }
                log::warn!(
                    "Pure Wayland without XWayland DISPLAY detected; overlay surface running in fallback mode."
                );
                Ok(Box::new(WaylandLayerOverlayStub::new(name)))
            }
        }
    }

    pub fn create_tray_popup(&self) -> Result<Box<dyn PopupSurface>, String> {
        Ok(Box::new(NoopPopupSurface))
    }

    pub fn pump_events(&self) {}

    pub fn cursor_position(&self) -> Point2D {
        if let Ok((conn, screen_num)) = RustConnection::connect(None) {
            return query_pointer_on_conn(&conn, screen_num);
        }
        Point2D::new(960.0, 540.0)
    }

    pub fn monitor_at_point(&self, pt: Point2D) -> MonitorRect {
        if let Ok((conn, screen_num)) = RustConnection::connect(None) {
            return monitor_at_point_on_conn(&conn, screen_num, pt);
        }
        MonitorRect::default()
    }

    pub fn primary_monitor(&self) -> MonitorRect {
        if let Ok((conn, screen_num)) = RustConnection::connect(None) {
            return primary_monitor_on_conn(&conn, screen_num);
        }
        MonitorRect::default()
    }

    pub fn send_hotkey_chord(&self, keys: &[String]) {
        if keys.is_empty() {
            return;
        }
        // Prefer native Pure-Rust X11 XTEST synthesis (zero external binaries needed on X11!)
        if self.session == LinuxSession::X11 && send_x11_xtest_chord(keys) {
            return;
        }
        // Fallback for pure Wayland or if XTEST is unavailable
        let chord = keys.join("+").to_ascii_lowercase();
        if Command::new("xdotool")
            .args(["key", "--clearmodifiers", &chord])
            .spawn()
            .is_err()
        {
            let _ = Command::new("wtype").args(keys).spawn();
        }
    }

    pub fn trim_idle_memory(&self) {}

    pub fn sleep_high_res(&self, dur: std::time::Duration) {
        std::thread::sleep(dur);
    }
}

fn detect_linux_scale_x100() -> u32 {
    for var in ["GDK_SCALE", "QT_SCALE_FACTOR"] {
        if let Ok(val) = std::env::var(var)
            && let Ok(f) = val.trim().parse::<f32>()
            && f.is_finite()
            && f >= 1.0
        {
            return (f * 100.0).round().clamp(100.0, 300.0) as u32;
        }
    }
    100
}

fn query_pointer_on_conn(conn: &RustConnection, screen_num: usize) -> Point2D {
    let root = conn.setup().roots[screen_num].root;
    if let Ok(cookie) = conn.query_pointer(root)
        && let Ok(reply) = cookie.reply()
    {
        return Point2D::new(reply.root_x as f32, reply.root_y as f32);
    }
    Point2D::new(960.0, 540.0)
}

fn randr_monitors(conn: &RustConnection, screen_num: usize) -> Vec<MonitorRect> {
    let root = conn.setup().roots[screen_num].root;
    let scale = detect_linux_scale_x100();
    let mut out = Vec::new();
    if let Ok(res_cookie) = conn.randr_get_screen_resources_current(root)
        && let Ok(res) = res_cookie.reply()
    {
        for &crtc in &res.crtcs {
            if let Ok(info_cookie) = conn.randr_get_crtc_info(crtc, res.config_timestamp)
                && let Ok(info) = info_cookie.reply()
                && info.width > 0
                && info.height > 0
            {
                out.push(MonitorRect {
                    x: info.x as i32,
                    y: info.y as i32,
                    width: info.width as i32,
                    height: info.height as i32,
                    scale_factor_x100: scale,
                });
            }
        }
    }
    out
}

fn primary_monitor_on_conn(conn: &RustConnection, screen_num: usize) -> MonitorRect {
    let monitors = randr_monitors(conn, screen_num);
    if let Some(first) = monitors.first() {
        return *first;
    }
    let screen = &conn.setup().roots[screen_num];
    MonitorRect {
        x: 0,
        y: 0,
        width: screen.width_in_pixels as i32,
        height: screen.height_in_pixels as i32,
        scale_factor_x100: detect_linux_scale_x100(),
    }
}

fn monitor_at_point_on_conn(conn: &RustConnection, screen_num: usize, pt: Point2D) -> MonitorRect {
    let monitors = randr_monitors(conn, screen_num);
    let px = pt.x.round() as i32;
    let py = pt.y.round() as i32;
    for mon in &monitors {
        if px >= mon.x && px < mon.x + mon.width && py >= mon.y && py < mon.y + mon.height {
            return *mon;
        }
    }
    primary_monitor_on_conn(conn, screen_num)
}

/// Maps X11 keysym constants to Orbitz uppercase key token names.
fn keysym_to_token(sym: u32) -> Option<String> {
    match sym {
        0x0061..=0x007a => Some(((sym as u8).to_ascii_uppercase() as char).to_string()),
        0x0041..=0x005a => Some((sym as u8 as char).to_string()),
        0x0030..=0x0039 => Some((sym as u8 as char).to_string()),
        0x0020 => Some("SPACE".to_string()),
        0x002e => Some(".".to_string()),
        0xff09 => Some("TAB".to_string()),
        0xff0d => Some("ENTER".to_string()),
        0xff1b => Some("ESC".to_string()),
        0xffbe..=0xffc9 => Some(format!("F{}", sym - 0xffbe + 1)),
        _ => None,
    }
}

/// Maps an Orbitz key name to standard X11 keysym constants.
fn token_to_keysym(name: &str) -> Option<u32> {
    let up = name.trim().to_ascii_uppercase();
    if up.len() == 1 {
        let ch = up.as_bytes()[0];
        return match ch {
            b'A'..=b'Z' => Some((ch.to_ascii_lowercase()) as u32),
            b'0'..=b'9' => Some(ch as u32),
            b'.' => Some(0x002e),
            b',' => Some(0x002c),
            b'/' => Some(0x002f),
            b'-' => Some(0x002d),
            b'=' => Some(0x003d),
            _ => None,
        };
    }
    match up.as_str() {
        "CTRL" | "CONTROL" => Some(0xffe3),
        "ALT" | "OPTION" | "OPT" => Some(0xffe9),
        "SHIFT" => Some(0xffe1),
        "WIN" | "SUPER" | "META" | "CMD" => Some(0xffeb),
        "SPACE" => Some(0x0020),
        "TAB" => Some(0xff09),
        "ENTER" | "RETURN" => Some(0xff0d),
        "ESC" | "ESCAPE" => Some(0xff1b),
        "F1" => Some(0xffbe),
        "F2" => Some(0xffbf),
        "F3" => Some(0xffc0),
        "F4" => Some(0xffc1),
        "F5" => Some(0xffc2),
        "F6" => Some(0xffc3),
        "F7" => Some(0xffc4),
        "F8" => Some(0xffc5),
        "F9" => Some(0xffc6),
        "F10" => Some(0xffc7),
        "F11" => Some(0xffc8),
        "F12" => Some(0xffc9),
        _ => None,
    }
}

struct X11KeyMap {
    keycode_to_sym: HashMap<u8, u32>,
    sym_to_keycode: HashMap<u32, u8>,
}

impl X11KeyMap {
    fn load(conn: &RustConnection) -> Self {
        let min_kc = conn.setup().min_keycode;
        let max_kc = conn.setup().max_keycode;
        let count = max_kc.saturating_sub(min_kc).saturating_add(1);
        let mut keycode_to_sym = HashMap::new();
        let mut sym_to_keycode = HashMap::new();
        if let Ok(cookie) = conn.get_keyboard_mapping(min_kc, count)
            && let Ok(reply) = cookie.reply()
        {
            let per = reply.keysyms_per_keycode as usize;
            if per > 0 {
                for i in 0..(count as usize) {
                    let kc = min_kc.wrapping_add(i as u8);
                    let base = i * per;
                    if let Some(&sym) = reply.keysyms.get(base)
                        && sym != 0
                    {
                        keycode_to_sym.insert(kc, sym);
                        sym_to_keycode.entry(sym).or_insert(kc);
                    }
                }
            }
        }
        Self {
            keycode_to_sym,
            sym_to_keycode,
        }
    }
}

fn send_x11_xtest_chord(keys: &[String]) -> bool {
    let Ok((conn, screen_num)) = RustConnection::connect(None) else {
        return false;
    };
    let root = conn.setup().roots[screen_num].root;
    let keymap = X11KeyMap::load(&conn);
    let mut keycodes = Vec::with_capacity(keys.len());
    for k in keys {
        let Some(sym) = token_to_keysym(k) else {
            return false;
        };
        let Some(&kc) = keymap.sym_to_keycode.get(&sym) else {
            return false;
        };
        keycodes.push(kc);
    }
    if keycodes.is_empty() {
        return false;
    }
    const KEY_PRESS: u8 = 2;
    const KEY_RELEASE: u8 = 3;
    for &kc in &keycodes {
        if conn
            .xtest_fake_input(KEY_PRESS, kc, 0, root, 0, 0, 0)
            .is_err()
        {
            return false;
        }
    }
    for &kc in keycodes.iter().rev() {
        let _ = conn.xtest_fake_input(KEY_RELEASE, kc, 0, root, 0, 0, 0);
    }
    conn.flush().is_ok()
}

fn match_mouse_button(spec: &TriggerSpec, x11_button: u32) -> bool {
    matches!(
        (spec, x11_button),
        (TriggerSpec::Mouse4, 8) | (TriggerSpec::Mouse5, 9) | (TriggerSpec::MouseMiddle, 2)
    )
}

#[derive(Default)]
struct ModState {
    ctrl: bool,
    alt: bool,
    shift: bool,
    meta: bool,
}

impl ModState {
    fn update(&mut self, keysym: u32, pressed: bool) -> bool {
        match keysym {
            0xffe3 | 0xffe4 => {
                self.ctrl = pressed;
                true
            }
            0xffe9 | 0xffea => {
                self.alt = pressed;
                true
            }
            0xffe1 | 0xffe2 => {
                self.shift = pressed;
                true
            }
            0xffeb | 0xffec => {
                self.meta = pressed;
                true
            }
            _ => false,
        }
    }

    fn matches_chord(&self, spec: &TriggerSpec, key_token: &str) -> bool {
        match spec {
            TriggerSpec::KeyChord {
                ctrl,
                alt,
                shift,
                meta,
                key,
            } => {
                *ctrl == self.ctrl
                    && *alt == self.alt
                    && *shift == self.shift
                    && *meta == self.meta
                    && key.eq_ignore_ascii_case(key_token)
            }
            _ => false,
        }
    }
}

/// Pure-Rust X11 XInput2 raw event loop capturing global mouse triggers, keyboard chords,
/// pointer motion (only while wheel active), and left-click confirmation.
fn run_x11_input_loop(
    tx: Sender<PlatformInputEvent>,
    cfg: Arc<Mutex<HookConfig>>,
    wheel_active: Arc<AtomicBool>,
) {
    let Ok((conn, screen_num)) = RustConnection::connect(None) else {
        log::warn!("X11 input hook connection unavailable.");
        return;
    };
    let root = conn.setup().roots[screen_num].root;

    if conn.xinput_xi_query_version(2, 0).is_err() {
        log::warn!("XInput2 extension unavailable on this X11 display.");
        return;
    }

    let mask_bits = XIEventMask::RAW_BUTTON_PRESS
        | XIEventMask::RAW_BUTTON_RELEASE
        | XIEventMask::RAW_KEY_PRESS
        | XIEventMask::RAW_KEY_RELEASE
        | XIEventMask::RAW_MOTION;
    let event_mask = XiEventMask {
        deviceid: 1, // XIAllMasterDevices
        mask: vec![mask_bits],
    };
    if conn.xinput_xi_select_events(root, &[event_mask]).is_err() || conn.flush().is_err() {
        log::warn!("Failed to subscribe to XInput2 raw events.");
        return;
    }

    let keymap = X11KeyMap::load(&conn);
    let mut mods = ModState::default();
    let mut active_trigger: Option<ActiveTrigger> = None;

    while let Ok(ev) = conn.wait_for_event() {
        match ev {
            Event::XinputRawButtonPress(btn) => {
                let is_active = wheel_active.load(Ordering::Relaxed);
                if btn.detail == 1 && is_active {
                    let cursor = query_pointer_on_conn(&conn, screen_num);
                    let _ = tx.send(PlatformInputEvent::LeftClicked { cursor });
                    continue;
                }
                let Ok(hook_cfg) = cfg.lock() else {
                    continue;
                };
                if hook_cfg.paused {
                    continue;
                }
                let matched = if match_mouse_button(&hook_cfg.primary_trigger, btn.detail) {
                    Some(ActiveTrigger::Primary)
                } else if match_mouse_button(&hook_cfg.fallback_trigger, btn.detail) {
                    Some(ActiveTrigger::Fallback)
                } else {
                    None
                };
                drop(hook_cfg);
                if let Some(which) = matched
                    && active_trigger.is_none()
                {
                    active_trigger = Some(which);
                    let cursor = query_pointer_on_conn(&conn, screen_num);
                    let monitor = monitor_at_point_on_conn(&conn, screen_num, cursor);
                    let _ = tx.send(PlatformInputEvent::WheelTriggerPressed { cursor, monitor });
                }
            }
            Event::XinputRawButtonRelease(btn) => {
                let Some(which) = active_trigger else {
                    continue;
                };
                let Ok(hook_cfg) = cfg.lock() else {
                    continue;
                };
                let spec = match which {
                    ActiveTrigger::Primary => &hook_cfg.primary_trigger,
                    ActiveTrigger::Fallback => &hook_cfg.fallback_trigger,
                };
                let matches = match_mouse_button(spec, btn.detail);
                drop(hook_cfg);
                if matches {
                    active_trigger = None;
                    let cursor = query_pointer_on_conn(&conn, screen_num);
                    let _ = tx.send(PlatformInputEvent::WheelTriggerReleased { cursor });
                }
            }
            Event::XinputRawKeyPress(kp) => {
                let kc = kp.detail as u8;
                let Some(&sym) = keymap.keycode_to_sym.get(&kc) else {
                    continue;
                };
                if mods.update(sym, true) {
                    continue;
                }
                let Some(token) = keysym_to_token(sym) else {
                    continue;
                };
                if token == "ESC" && wheel_active.load(Ordering::Relaxed) {
                    active_trigger = None;
                    let _ = tx.send(PlatformInputEvent::CancelPressed);
                    continue;
                }
                let Ok(hook_cfg) = cfg.lock() else {
                    continue;
                };
                if hook_cfg.paused {
                    continue;
                }
                let matched = if mods.matches_chord(&hook_cfg.primary_trigger, &token) {
                    Some(ActiveTrigger::Primary)
                } else if mods.matches_chord(&hook_cfg.fallback_trigger, &token) {
                    Some(ActiveTrigger::Fallback)
                } else {
                    None
                };
                drop(hook_cfg);
                if let Some(which) = matched
                    && active_trigger.is_none()
                {
                    active_trigger = Some(which);
                    let cursor = query_pointer_on_conn(&conn, screen_num);
                    let monitor = monitor_at_point_on_conn(&conn, screen_num, cursor);
                    let _ = tx.send(PlatformInputEvent::WheelTriggerPressed { cursor, monitor });
                }
            }
            Event::XinputRawKeyRelease(kr) => {
                let kc = kr.detail as u8;
                let Some(&sym) = keymap.keycode_to_sym.get(&kc) else {
                    continue;
                };
                let was_mod = mods.update(sym, false);
                let Some(which) = active_trigger else {
                    continue;
                };
                let Ok(hook_cfg) = cfg.lock() else {
                    continue;
                };
                let spec = match which {
                    ActiveTrigger::Primary => &hook_cfg.primary_trigger,
                    ActiveTrigger::Fallback => &hook_cfg.fallback_trigger,
                };
                let released_chord = match spec {
                    TriggerSpec::KeyChord { key, .. } => {
                        was_mod
                            || keysym_to_token(sym)
                                .map(|t| t.eq_ignore_ascii_case(key))
                                .unwrap_or(false)
                    }
                    _ => false,
                };
                drop(hook_cfg);
                if released_chord {
                    active_trigger = None;
                    let cursor = query_pointer_on_conn(&conn, screen_num);
                    let _ = tx.send(PlatformInputEvent::WheelTriggerReleased { cursor });
                }
            }
            Event::XinputRawMotion(_) if wheel_active.load(Ordering::Relaxed) => {
                // Zero idle overhead: only query pointer coordinates while the wheel is open!
                let cursor = query_pointer_on_conn(&conn, screen_num);
                let _ = tx.send(PlatformInputEvent::PointerMoved { cursor });
            }
            _ => {}
        }
    }
}

/// Pure-Rust X11 32-bit ARGB transparent click-through OverrideRedirect overlay (`x11rb`).
struct X11OverlaySurface {
    conn: RustConnection,
    win: u32,
    gc: u32,
    depth: u8,
    visible: bool,
}

impl X11OverlaySurface {
    fn new(_name: &str) -> Result<Self, String> {
        let (conn, screen_num) =
            RustConnection::connect(None).map_err(|e| format!("X11 connect failed: {e}"))?;
        let screen = &conn.setup().roots[screen_num];

        // Find 32-bit ARGB TrueColor visual for per-pixel transparency
        let (depth, visual) = screen
            .allowed_depths
            .iter()
            .find(|d| d.depth == 32)
            .and_then(|d| d.visuals.first().map(|v| (32u8, v.visual_id)))
            .unwrap_or((screen.root_depth, screen.root_visual));

        let colormap = conn.generate_id().map_err(|e| e.to_string())?;
        conn.create_colormap(ColormapAlloc::NONE, colormap, screen.root, visual)
            .map_err(|e| e.to_string())?;

        let win = conn.generate_id().map_err(|e| e.to_string())?;
        let aux = CreateWindowAux::new()
            .background_pixel(0)
            .border_pixel(0)
            .colormap(colormap)
            .override_redirect(1)
            .event_mask(EventMask::EXPOSURE);

        conn.create_window(
            depth,
            win,
            screen.root,
            0,
            0,
            64,
            64,
            0,
            WindowClass::INPUT_OUTPUT,
            visual,
            &aux,
        )
        .map_err(|e| e.to_string())?;

        // Hint compositors (Picom/KWin/Mutter) that this is a shadow-free notification overlay
        if let (Ok(wt_c), Ok(notif_c)) = (
            conn.intern_atom(false, b"_NET_WM_WINDOW_TYPE"),
            conn.intern_atom(false, b"_NET_WM_WINDOW_TYPE_NOTIFICATION"),
        ) && let (Ok(wt), Ok(notif)) = (wt_c.reply(), notif_c.reply())
        {
            let _ = conn.change_property32(
                PropMode::REPLACE,
                win,
                wt.atom,
                AtomEnum::ATOM,
                &[notif.atom],
            );
        }

        // Set empty XShape input region so all mouse clicks pass straight through!
        let _ = conn.shape_rectangles(
            shape::SO::SET,
            shape::SK::INPUT,
            x11rb::protocol::xproto::ClipOrdering::UNSORTED,
            win,
            0,
            0,
            &[],
        );

        let gc = conn.generate_id().map_err(|e| e.to_string())?;
        conn.create_gc(gc, win, &Default::default())
            .map_err(|e| e.to_string())?;
        let _ = conn.flush();

        Ok(Self {
            conn,
            win,
            gc,
            depth,
            visible: false,
        })
    }
}

impl OverlaySurface for X11OverlaySurface {
    fn show_pixmap(&mut self, screen_x: i32, screen_y: i32, pixmap: &Pixmap) {
        let w = pixmap.width() as u16;
        let h = pixmap.height() as u16;
        let bgra = rgba_premul_to_bgra(pixmap);

        let cfg = x11rb::protocol::xproto::ConfigureWindowAux::new()
            .x(screen_x)
            .y(screen_y)
            .width(w as u32)
            .height(h as u32)
            .stack_mode(x11rb::protocol::xproto::StackMode::ABOVE);
        let _ = self.conn.configure_window(self.win, &cfg);

        if !self.visible {
            let _ = self.conn.map_window(self.win);
            self.visible = true;
        }
        let _ = self.conn.put_image(
            ImageFormat::Z_PIXMAP,
            self.win,
            self.gc,
            w,
            h,
            0,
            0,
            0,
            self.depth,
            &bgra,
        );
        let _ = self.conn.flush();
    }

    fn hide(&mut self) {
        if self.visible {
            let _ = self.conn.unmap_window(self.win);
            let _ = self.conn.flush();
            self.visible = false;
        }
    }

    fn is_visible(&self) -> bool {
        self.visible
    }
}

struct WaylandLayerOverlayStub {
    name: String,
    visible: bool,
}

impl WaylandLayerOverlayStub {
    fn new(name: &str) -> Self {
        Self {
            name: name.to_string(),
            visible: false,
        }
    }
}

impl OverlaySurface for WaylandLayerOverlayStub {
    fn show_pixmap(&mut self, screen_x: i32, screen_y: i32, pixmap: &Pixmap) {
        log::debug!(
            "Wayland fallback overlay '{}' frame {}x{} at ({}, {})",
            self.name,
            pixmap.width(),
            pixmap.height(),
            screen_x,
            screen_y
        );
        self.visible = true;
    }

    fn hide(&mut self) {
        self.visible = false;
    }

    fn is_visible(&self) -> bool {
        self.visible
    }
}

struct NoopPopupSurface;

impl PopupSurface for NoopPopupSurface {
    fn show_pixmap(&mut self, _screen_x: i32, _screen_y: i32, _pixmap: &Pixmap) {}
    fn update_pixmap(&mut self, _screen_x: i32, _screen_y: i32, _pixmap: &Pixmap) {}
    fn hide(&mut self) {}
    fn is_visible(&self) -> bool {
        false
    }
    fn poll_event(&mut self) -> Option<PopupWindowEvent> {
        None
    }
}
