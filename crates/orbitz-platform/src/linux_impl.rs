#![cfg(target_os = "linux")]

use crate::{HookConfig, OverlaySurface, PlatformInputEvent, PopupSurface, PopupWindowEvent};
use crossbeam_channel::{Receiver, Sender, unbounded};
use orbitz_core::{MonitorRect, Point2D, TriggerSpec};
use std::collections::HashMap;
use std::io::{Seek, SeekFrom, Write};
use std::os::fd::AsFd;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;
use tiny_skia::Pixmap;
use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::{
    wl_buffer, wl_compositor, wl_keyboard, wl_output, wl_pointer, wl_registry, wl_seat, wl_shm,
    wl_shm_pool, wl_surface,
};
use wayland_client::{Connection as WlConnection, Dispatch, QueueHandle, WEnum};
use wayland_protocols_wlr::layer_shell::v1::client::{zwlr_layer_shell_v1, zwlr_layer_surface_v1};
use x11rb::connection::{Connection, RequestConnection};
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
    input_tx: Sender<PlatformInputEvent>,
    x11_helper: Mutex<Option<(RustConnection, usize)>>,
}

impl LinuxRuntime {
    pub fn init(hook_cfg: HookConfig) -> Result<(Self, Receiver<PlatformInputEvent>), String> {
        let session = if std::env::var_os("WAYLAND_DISPLAY").is_some() {
            log::info!(
                "Linux Wayland session detected (native wlr-layer-shell / XWayland fallback + IPC `orbitz trigger`)"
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
        // and assists pointer/click tracking under XWayland).
        if std::env::var_os("DISPLAY").is_some() {
            let tx_clone = tx.clone();
            let cfg_clone = Arc::clone(&shared_cfg);
            let active_clone = Arc::clone(&wheel_active);
            let _ = thread::Builder::new()
                .name("orbitz-x11-hooks".to_string())
                .spawn(move || run_x11_input_loop(tx_clone, cfg_clone, active_clone));
        }

        let x11_helper = RustConnection::connect(None).ok();

        Ok((
            Self {
                session,
                hook_cfg: shared_cfg,
                wheel_active,
                swallow_clicks,
                input_tx: tx,
                x11_helper: Mutex::new(x11_helper),
            },
            rx,
        ))
    }

    fn with_x11<T>(&self, f: impl FnOnce(&RustConnection, usize) -> T) -> Option<T> {
        let mut guard = self.x11_helper.lock().ok()?;
        if guard.is_none() && std::env::var_os("DISPLAY").is_some() {
            *guard = RustConnection::connect(None).ok();
        }
        let (conn, screen_num) = guard.as_ref()?;
        Some(f(conn, *screen_num))
    }

    pub fn update_hook_config(&self, cfg: HookConfig) {
        let paused = cfg.paused;
        if let Ok(mut guard) = self.hook_cfg.lock() {
            *guard = cfg;
        }
        if paused {
            self.wheel_active.store(false, Ordering::Relaxed);
            self.swallow_clicks.store(false, Ordering::Relaxed);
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
                // 1. Prefer native Wayland wlr-layer-shell (Hyprland, Sway, KDE Plasma 6, River,
                //    Wayfire, Niri, Labwc, Cosmic) — zero XWayland cursor-isolation bugs!
                match WaylandLayerOverlay::try_new(name, self.input_tx.clone()) {
                    Ok(surf) => {
                        log::info!("Using native Wayland zwlr_layer_shell_v1 overlay surface");
                        return Ok(Box::new(surf));
                    }
                    Err(err) => {
                        log::info!(
                            "Wayland wlr-layer-shell unavailable ({err}); falling back to XWayland ARGB surface"
                        );
                    }
                }
                // 2. Fallback to XWayland/X11 ARGB surface (e.g., GNOME Mutter Wayland)
                if std::env::var_os("DISPLAY").is_some()
                    && let Ok(surf) = X11OverlaySurface::new(name)
                {
                    return Ok(Box::new(surf));
                }
                log::warn!(
                    "Neither Wayland wlr-layer-shell nor XWayland DISPLAY is available; overlay running in headless stub mode."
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
        if let Some(pt) = self.with_x11(query_pointer_on_conn) {
            return pt;
        }
        let mon = self.primary_monitor();
        mon.center()
    }

    pub fn monitor_at_point(&self, pt: Point2D) -> MonitorRect {
        if let Some(mon) = self.with_x11(|c, s| monitor_at_point_on_conn(c, s, pt)) {
            return mon;
        }
        self.primary_monitor()
    }

    pub fn primary_monitor(&self) -> MonitorRect {
        if let Some(mon) = self.with_x11(primary_monitor_on_conn) {
            return mon;
        }
        MonitorRect {
            x: 0,
            y: 0,
            width: 1920,
            height: 1080,
            scale_factor_x100: detect_linux_scale_x100(),
        }
    }

    pub fn send_hotkey_chord(&self, keys: &[String]) {
        if keys.is_empty() {
            return;
        }
        // Prefer native Pure-Rust X11 XTEST synthesis on X11 (zero external binaries needed!)
        if self.session == LinuxSession::X11
            && self
                .with_x11(|c, s| send_x11_xtest_chord_on_conn(c, s, keys))
                .unwrap_or(false)
        {
            return;
        }
        // Wayland-native hotkey synthesis via `wtype` with proper `-M mod -k key -m mod` flags
        if self.session == LinuxSession::Wayland {
            let wtype_args = build_wtype_args(keys);
            if !wtype_args.is_empty() && Command::new("wtype").args(&wtype_args).spawn().is_ok() {
                return;
            }
        }
        // Fallback via `xdotool` with normalized X11 keysym names
        let xdo_chord = build_xdotool_chord(keys);
        if !xdo_chord.is_empty()
            && Command::new("xdotool")
                .args(["key", "--clearmodifiers", &xdo_chord])
                .spawn()
                .is_ok()
        {
            return;
        }
        let wtype_args = build_wtype_args(keys);
        if !wtype_args.is_empty() {
            let _ = Command::new("wtype").args(&wtype_args).spawn();
        }
    }

    pub fn trim_idle_memory(&self) {}

    pub fn sleep_high_res(&self, dur: Duration) {
        thread::sleep(dur);
    }
}

fn normalize_x11_keysym_name(up: &str) -> Option<&'static str> {
    match up {
        "SPACE" => Some("space"),
        "ENTER" | "RETURN" => Some("Return"),
        "TAB" => Some("Tab"),
        "ESC" | "ESCAPE" => Some("Escape"),
        "BACKSPACE" => Some("BackSpace"),
        "DELETE" | "DEL" => Some("Delete"),
        "INSERT" | "INS" => Some("Insert"),
        "HOME" => Some("Home"),
        "END" => Some("End"),
        "PAGEUP" | "PGUP" => Some("Page_Up"),
        "PAGEDOWN" | "PGDN" => Some("Page_Down"),
        "LEFT" => Some("Left"),
        "RIGHT" => Some("Right"),
        "UP" => Some("Up"),
        "DOWN" => Some("Down"),
        "PRINT" | "PRINTSCREEN" | "PRTSC" => Some("Print"),
        "." | "PERIOD" | "DOT" => Some("period"),
        "," | "COMMA" => Some("comma"),
        "+" | "PLUS" => Some("plus"),
        "-" | "MINUS" => Some("minus"),
        "=" | "EQUALS" | "EQUAL" => Some("equal"),
        "/" | "SLASH" => Some("slash"),
        "\\" | "BACKSLASH" => Some("backslash"),
        ";" | "SEMICOLON" => Some("semicolon"),
        "'" | "APOSTROPHE" | "QUOTE" => Some("apostrophe"),
        "[" | "LBRACKET" => Some("bracketleft"),
        "]" | "RBRACKET" => Some("bracketright"),
        "`" | "GRAVE" | "BACKQUOTE" => Some("grave"),
        "MEDIA_PLAY_PAUSE" => Some("XF86AudioPlay"),
        "MEDIA_NEXT" => Some("XF86AudioNext"),
        "MEDIA_PREV" => Some("XF86AudioPrev"),
        "VOLUME_UP" => Some("XF86AudioRaiseVolume"),
        "VOLUME_DOWN" => Some("XF86AudioLowerVolume"),
        "VOLUME_MUTE" => Some("XF86AudioMute"),
        "MIC_MUTE" => Some("XF86AudioMicMute"),
        _ => None,
    }
}

fn build_wtype_args(keys: &[String]) -> Vec<String> {
    let mut mods: Vec<&'static str> = Vec::new();
    let mut tap_keys: Vec<String> = Vec::new();
    for raw in keys {
        let up = raw.trim().to_ascii_uppercase();
        match up.as_str() {
            "CTRL" | "CONTROL" => mods.push("ctrl"),
            "ALT" | "OPTION" | "OPT" => mods.push("alt"),
            "SHIFT" => mods.push("shift"),
            "WIN" | "SUPER" | "META" | "CMD" => mods.push("logo"),
            other if !other.is_empty() => {
                if let Some(sym) = normalize_x11_keysym_name(other) {
                    tap_keys.push(sym.to_string());
                } else if other.len() == 1 {
                    tap_keys.push(other.to_ascii_lowercase());
                } else {
                    tap_keys.push(other.to_string());
                }
            }
            _ => {}
        }
    }
    if tap_keys.is_empty() {
        return Vec::new();
    }
    let mut args = Vec::new();
    for m in &mods {
        args.push("-M".to_string());
        args.push((*m).to_string());
    }
    for k in &tap_keys {
        args.push("-k".to_string());
        args.push(k.clone());
    }
    for m in mods.iter().rev() {
        args.push("-m".to_string());
        args.push((*m).to_string());
    }
    args
}

fn build_xdotool_chord(keys: &[String]) -> String {
    let parts: Vec<String> = keys
        .iter()
        .filter_map(|raw| {
            let up = raw.trim().to_ascii_uppercase();
            match up.as_str() {
                "CTRL" | "CONTROL" => Some("ctrl".to_string()),
                "ALT" | "OPTION" | "OPT" => Some("alt".to_string()),
                "SHIFT" => Some("shift".to_string()),
                "WIN" | "SUPER" | "META" | "CMD" => Some("super".to_string()),
                other if !other.is_empty() => {
                    if let Some(sym) = normalize_x11_keysym_name(other) {
                        Some(sym.to_string())
                    } else if other.starts_with('F')
                        && other[1..].chars().all(|c| c.is_ascii_digit())
                        && other.len() >= 2
                    {
                        Some(other.to_string())
                    } else {
                        Some(other.to_ascii_lowercase())
                    }
                }
                _ => None,
            }
        })
        .collect();
    parts.join("+")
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
        0x002b => Some("PLUS".to_string()),
        0x002c => Some(",".to_string()),
        0x002d => Some("-".to_string()),
        0x002e => Some(".".to_string()),
        0x002f => Some("/".to_string()),
        0x003b => Some(";".to_string()),
        0x003d => Some("=".to_string()),
        0x0027 => Some("'".to_string()),
        0x005b => Some("[".to_string()),
        0x005c => Some("\\".to_string()),
        0x005d => Some("]".to_string()),
        0x0060 => Some("`".to_string()),
        0xff08 => Some("BACKSPACE".to_string()),
        0xff09 => Some("TAB".to_string()),
        0xff0d => Some("ENTER".to_string()),
        0xff1b => Some("ESC".to_string()),
        0xff50 => Some("HOME".to_string()),
        0xff51 => Some("LEFT".to_string()),
        0xff52 => Some("UP".to_string()),
        0xff53 => Some("RIGHT".to_string()),
        0xff54 => Some("DOWN".to_string()),
        0xff55 => Some("PAGEUP".to_string()),
        0xff56 => Some("PAGEDOWN".to_string()),
        0xff57 => Some("END".to_string()),
        0xff61 => Some("PRINT".to_string()),
        0xff63 => Some("INSERT".to_string()),
        0xffff => Some("DELETE".to_string()),
        0xffbe..=0xffd5 => Some(format!("F{}", sym - 0xffbe + 1)),
        0x1008ff11 => Some("VOLUME_DOWN".to_string()),
        0x1008ff12 => Some("VOLUME_MUTE".to_string()),
        0x1008ff13 => Some("VOLUME_UP".to_string()),
        0x1008ff14 => Some("MEDIA_PLAY_PAUSE".to_string()),
        0x1008ff16 => Some("MEDIA_PREV".to_string()),
        0x1008ff17 => Some("MEDIA_NEXT".to_string()),
        0x1008ffb2 => Some("MIC_MUTE".to_string()),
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
            b'+' => Some(0x002b),
            b';' => Some(0x003b),
            b'\'' => Some(0x0027),
            b'[' => Some(0x005b),
            b'\\' => Some(0x005c),
            b']' => Some(0x005d),
            b'`' => Some(0x0060),
            _ => None,
        };
    }
    if let Some(rest) = up.strip_prefix('F')
        && let Ok(n) = rest.parse::<u32>()
        && (1..=24).contains(&n)
    {
        return Some(0xffbe + (n - 1));
    }
    match up.as_str() {
        "CTRL" | "CONTROL" => Some(0xffe3),
        "ALT" | "OPTION" | "OPT" => Some(0xffe9),
        "SHIFT" => Some(0xffe1),
        "WIN" | "SUPER" | "META" | "CMD" => Some(0xffeb),
        "SPACE" => Some(0x0020),
        "BACKSPACE" => Some(0xff08),
        "TAB" => Some(0xff09),
        "ENTER" | "RETURN" => Some(0xff0d),
        "ESC" | "ESCAPE" => Some(0xff1b),
        "HOME" => Some(0xff50),
        "LEFT" => Some(0xff51),
        "UP" => Some(0xff52),
        "RIGHT" => Some(0xff53),
        "DOWN" => Some(0xff54),
        "PAGEUP" | "PGUP" => Some(0xff55),
        "PAGEDOWN" | "PGDN" => Some(0xff56),
        "END" => Some(0xff57),
        "PRINT" | "PRINTSCREEN" | "PRTSC" => Some(0xff61),
        "INSERT" | "INS" => Some(0xff63),
        "DELETE" | "DEL" => Some(0xffff),
        "PLUS" => Some(0x002b),
        "MINUS" => Some(0x002d),
        "EQUALS" | "EQUAL" => Some(0x003d),
        "COMMA" => Some(0x002c),
        "PERIOD" | "DOT" => Some(0x002e),
        "SLASH" => Some(0x002f),
        "BACKSLASH" => Some(0x005c),
        "SEMICOLON" => Some(0x003b),
        "APOSTROPHE" | "QUOTE" => Some(0x0027),
        "LBRACKET" => Some(0x005b),
        "RBRACKET" => Some(0x005d),
        "GRAVE" | "BACKQUOTE" => Some(0x0060),
        "VOLUME_DOWN" => Some(0x1008ff11),
        "VOLUME_MUTE" => Some(0x1008ff12),
        "VOLUME_UP" => Some(0x1008ff13),
        "MEDIA_PLAY_PAUSE" => Some(0x1008ff14),
        "MEDIA_PREV" => Some(0x1008ff16),
        "MEDIA_NEXT" => Some(0x1008ff17),
        "MIC_MUTE" => Some(0x1008ffb2),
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

fn send_x11_xtest_chord_on_conn(
    conn: &RustConnection,
    screen_num: usize,
    keys: &[String],
) -> bool {
    let root = conn.setup().roots[screen_num].root;
    let keymap = X11KeyMap::load(conn);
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
/// pointer motion (only while wheel active), left-click confirm, and right-click cancel.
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
                if btn.detail == 3 && is_active {
                    let cursor = query_pointer_on_conn(&conn, screen_num);
                    let _ = tx.send(PlatformInputEvent::RightClicked { cursor });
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
                    wheel_active.store(true, Ordering::Relaxed);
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
                    wheel_active.store(true, Ordering::Relaxed);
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
                // Ignore synthetic X11 key auto-repeat releases while the physical key is still held down!
                // Prevents Hold & Flick keyboard triggers (e.g. Alt+Q / Ctrl+Space) from flickering/closing after 500ms.
                let still_physically_down = conn
                    .query_keymap()
                    .ok()
                    .and_then(|c| c.reply().ok())
                    .map(|km| {
                        let byte_idx = (kc / 8) as usize;
                        let bit_mask = 1u8 << (kc % 8);
                        km.keys.get(byte_idx).is_some_and(|&b| (b & bit_mask) != 0)
                    })
                    .unwrap_or(false);
                if still_physically_down {
                    continue;
                }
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
                    TriggerSpec::KeyChord {
                        ctrl,
                        alt,
                        shift,
                        meta,
                        key,
                    } => {
                        let has_mod = *ctrl || *alt || *shift || *meta;
                        (was_mod && has_mod)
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
                let cursor = query_pointer_on_conn(&conn, screen_num);
                let _ = tx.send(PlatformInputEvent::PointerMoved { cursor });
            }
            _ => {}
        }
    }
}

fn write_rgba_premul_to_bgra(pixmap: &Pixmap, out: &mut Vec<u8>) {
    let src = pixmap.data();
    out.resize(src.len(), 0);
    let (dst_chunks, _) = out.as_chunks_mut::<4>();
    let (src_chunks, _) = src.as_chunks::<4>();
    for (dst, chunk) in dst_chunks.iter_mut().zip(src_chunks.iter()) {
        dst[0] = chunk[2]; // B
        dst[1] = chunk[1]; // G
        dst[2] = chunk[0]; // R
        dst[3] = chunk[3]; // A
    }
}

/// Pure-Rust X11 32-bit ARGB transparent click-through OverrideRedirect overlay (`x11rb`)
/// with zero-allocation reused BGRA buffer and chunked PutImage for arbitrary HiDPI sizes.
struct X11OverlaySurface {
    conn: RustConnection,
    win: u32,
    gc: u32,
    colormap: u32,
    depth: u8,
    visible: bool,
    bgra_buf: Vec<u8>,
}

impl X11OverlaySurface {
    fn new(_name: &str) -> Result<Self, String> {
        let (conn, screen_num) =
            RustConnection::connect(None).map_err(|e| format!("X11 connect failed: {e}"))?;
        let screen = &conn.setup().roots[screen_num];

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
            colormap,
            depth,
            visible: false,
            bgra_buf: Vec::new(),
        })
    }
}

impl OverlaySurface for X11OverlaySurface {
    fn show_pixmap(&mut self, screen_x: i32, screen_y: i32, pixmap: &Pixmap) {
        let w = pixmap.width() as u16;
        let h = pixmap.height() as u16;
        write_rgba_premul_to_bgra(pixmap, &mut self.bgra_buf);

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

        // Send PutImage in safe horizontal strips well below X11 maximum_request_bytes
        // so 2.0x / 3.0x HiDPI overlays (3.4 MB - 7.6 MB) never get dropped by any X server!
        let row_bytes = (w as usize) * 4;
        let max_req = self.conn.maximum_request_bytes().saturating_sub(64).max(4096);
        let max_chunk_bytes = max_req.min(128 * 1024);
        let rows_per_chunk = (max_chunk_bytes / row_bytes.max(1)).max(1) as u16;

        let mut y = 0u16;
        while y < h {
            let chunk_h = rows_per_chunk.min(h - y);
            let start = (y as usize) * row_bytes;
            let end = start + (chunk_h as usize) * row_bytes;
            let _ = self.conn.put_image(
                ImageFormat::Z_PIXMAP,
                self.win,
                self.gc,
                w,
                chunk_h,
                0,
                y as i16,
                0,
                self.depth,
                &self.bgra_buf[start..end],
            );
            y += chunk_h;
        }
        let _ = self.conn.flush();
    }

    fn hide(&mut self) {
        if self.visible {
            let _ = self.conn.unmap_window(self.win);
            let _ = self.conn.flush();
            self.visible = false;
        }
        self.bgra_buf.clear();
        self.bgra_buf.shrink_to_fit();
    }

    fn is_visible(&self) -> bool {
        self.visible
    }
}

impl Drop for X11OverlaySurface {
    fn drop(&mut self) {
        let _ = self.conn.free_gc(self.gc);
        let _ = self.conn.destroy_window(self.win);
        let _ = self.conn.free_colormap(self.colormap);
        let _ = self.conn.flush();
    }
}

// --- Native Pure-Rust Wayland zwlr_layer_shell_v1 Overlay (Hyprland, Sway, KDE 6, River, etc.) ---

enum WaylandCmd {
    Show {
        screen_x: i32,
        screen_y: i32,
        width: u32,
        height: u32,
        bgra: Vec<u8>,
    },
    Hide,
    Shutdown,
}

struct WaylandAppState {
    input_tx: Sender<PlatformInputEvent>,
    origin_x: f32,
    origin_y: f32,
    scale: f32,
    last_pointer_px: Point2D,
    configured: bool,
    pointer: Option<wl_pointer::WlPointer>,
    keyboard: Option<wl_keyboard::WlKeyboard>,
}

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for WaylandAppState {
    fn event(
        _: &mut Self,
        _: &wl_registry::WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &WlConnection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<wl_compositor::WlCompositor, ()> for WaylandAppState {
    fn event(
        _: &mut Self,
        _: &wl_compositor::WlCompositor,
        _: wl_compositor::Event,
        _: &(),
        _: &WlConnection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<wl_shm::WlShm, ()> for WaylandAppState {
    fn event(
        _: &mut Self,
        _: &wl_shm::WlShm,
        _: wl_shm::Event,
        _: &(),
        _: &WlConnection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<wl_shm_pool::WlShmPool, ()> for WaylandAppState {
    fn event(
        _: &mut Self,
        _: &wl_shm_pool::WlShmPool,
        _: wl_shm_pool::Event,
        _: &(),
        _: &WlConnection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<wl_buffer::WlBuffer, ()> for WaylandAppState {
    fn event(
        _: &mut Self,
        _: &wl_buffer::WlBuffer,
        _: wl_buffer::Event,
        _: &(),
        _: &WlConnection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<wl_surface::WlSurface, ()> for WaylandAppState {
    fn event(
        _: &mut Self,
        _: &wl_surface::WlSurface,
        _: wl_surface::Event,
        _: &(),
        _: &WlConnection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<wl_output::WlOutput, ()> for WaylandAppState {
    fn event(
        _: &mut Self,
        _: &wl_output::WlOutput,
        _: wl_output::Event,
        _: &(),
        _: &WlConnection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<zwlr_layer_shell_v1::ZwlrLayerShellV1, ()> for WaylandAppState {
    fn event(
        _: &mut Self,
        _: &zwlr_layer_shell_v1::ZwlrLayerShellV1,
        _: zwlr_layer_shell_v1::Event,
        _: &(),
        _: &WlConnection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<zwlr_layer_surface_v1::ZwlrLayerSurfaceV1, ()> for WaylandAppState {
    fn event(
        state: &mut Self,
        surface: &zwlr_layer_surface_v1::ZwlrLayerSurfaceV1,
        event: zwlr_layer_surface_v1::Event,
        _: &(),
        _: &WlConnection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            zwlr_layer_surface_v1::Event::Configure { serial, .. } => {
                surface.ack_configure(serial);
                state.configured = true;
            }
            zwlr_layer_surface_v1::Event::Closed => {
                let _ = state.input_tx.send(PlatformInputEvent::CancelPressed);
            }
            _ => {}
        }
    }
}

impl Dispatch<wl_seat::WlSeat, ()> for WaylandAppState {
    fn event(
        state: &mut Self,
        seat: &wl_seat::WlSeat,
        event: wl_seat::Event,
        _: &(),
        _: &WlConnection,
        qh: &QueueHandle<Self>,
    ) {
        if let wl_seat::Event::Capabilities {
            capabilities: WEnum::Value(caps),
        } = event
        {
            if caps.contains(wl_seat::Capability::Pointer) && state.pointer.is_none() {
                state.pointer = Some(seat.get_pointer(qh, ()));
            }
            if caps.contains(wl_seat::Capability::Keyboard) && state.keyboard.is_none() {
                state.keyboard = Some(seat.get_keyboard(qh, ()));
            }
        }
    }
}

impl Dispatch<wl_pointer::WlPointer, ()> for WaylandAppState {
    fn event(
        state: &mut Self,
        _: &wl_pointer::WlPointer,
        event: wl_pointer::Event,
        _: &(),
        _: &WlConnection,
        _: &QueueHandle<Self>,
    ) {
        const BTN_LEFT: u32 = 0x110;
        const BTN_RIGHT: u32 = 0x111;
        const BTN_MIDDLE: u32 = 0x112;
        const BTN_SIDE: u32 = 0x113;
        const BTN_EXTRA: u32 = 0x114;
        match event {
            wl_pointer::Event::Enter {
                surface_x,
                surface_y,
                ..
            }
            | wl_pointer::Event::Motion {
                surface_x,
                surface_y,
                ..
            } => {
                let cursor = Point2D::new(
                    state.origin_x + surface_x as f32 * state.scale,
                    state.origin_y + surface_y as f32 * state.scale,
                );
                state.last_pointer_px = cursor;
                let _ = state.input_tx.send(PlatformInputEvent::PointerMoved { cursor });
            }
            wl_pointer::Event::Button {
                button,
                state: WEnum::Value(wl_pointer::ButtonState::Pressed),
                ..
            } => {
                if button == BTN_LEFT {
                    let _ = state.input_tx.send(PlatformInputEvent::LeftClicked {
                        cursor: state.last_pointer_px,
                    });
                } else if button == BTN_RIGHT {
                    let _ = state.input_tx.send(PlatformInputEvent::RightClicked {
                        cursor: state.last_pointer_px,
                    });
                }
            }
            wl_pointer::Event::Button {
                button,
                state: WEnum::Value(wl_pointer::ButtonState::Released),
                ..
            } if matches!(button, BTN_MIDDLE | BTN_SIDE | BTN_EXTRA) => {
                let _ = state.input_tx.send(PlatformInputEvent::WheelTriggerReleased {
                    cursor: state.last_pointer_px,
                });
            }
            _ => {}
        }
    }
}

impl Dispatch<wl_keyboard::WlKeyboard, ()> for WaylandAppState {
    fn event(
        state: &mut Self,
        _: &wl_keyboard::WlKeyboard,
        event: wl_keyboard::Event,
        _: &(),
        _: &WlConnection,
        _: &QueueHandle<Self>,
    ) {
        const KEY_ESC: u32 = 1;
        if let wl_keyboard::Event::Key {
            key,
            state: WEnum::Value(wl_keyboard::KeyState::Pressed),
            ..
        } = event
            && key == KEY_ESC
        {
            let _ = state.input_tx.send(PlatformInputEvent::CancelPressed);
        }
    }
}

struct WaylandActiveSurface {
    wl_surface: wl_surface::WlSurface,
    layer_surface: zwlr_layer_surface_v1::ZwlrLayerSurfaceV1,
    shm_pool: Option<wl_shm_pool::WlShmPool>,
    buffer: Option<wl_buffer::WlBuffer>,
    shm_file: Option<std::fs::File>,
    width: u32,
    height: u32,
}

impl WaylandActiveSurface {
    fn destroy(mut self) {
        if let Some(buf) = self.buffer.take() {
            buf.destroy();
        }
        if let Some(pool) = self.shm_pool.take() {
            pool.destroy();
        }
        self.layer_surface.destroy();
        self.wl_surface.destroy();
        self.shm_file = None;
    }
}

fn create_shm_file(size: usize) -> std::io::Result<std::fs::File> {
    let base_dir = if std::path::Path::new("/dev/shm").is_dir() {
        std::path::PathBuf::from("/dev/shm")
    } else {
        std::env::temp_dir()
    };
    let pid = std::process::id();
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let path = base_dir.join(format!("orbitz-wl-{pid}-{nanos}.shm"));
    let file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create_new(true)
        .open(&path)?;
    // Unlink immediately so no temp file ever remains on disk even on abrupt exit!
    let _ = std::fs::remove_file(&path);
    file.set_len(size as u64)?;
    Ok(file)
}

struct WaylandLayerOverlay {
    cmd_tx: Sender<WaylandCmd>,
    visible: bool,
}

impl WaylandLayerOverlay {
    fn try_new(name: &str, input_tx: Sender<PlatformInputEvent>) -> Result<Self, String> {
        let conn = WlConnection::connect_to_env().map_err(|e| format!("Wayland connect: {e}"))?;
        let (globals, mut queue) =
            registry_queue_init::<WaylandAppState>(&conn).map_err(|e| format!("Wayland globals: {e}"))?;
        let qh = queue.handle();

        let compositor: wl_compositor::WlCompositor = globals
            .bind(&qh, 1..=6, ())
            .map_err(|e| format!("wl_compositor: {e}"))?;
        let shm: wl_shm::WlShm = globals
            .bind(&qh, 1..=1, ())
            .map_err(|e| format!("wl_shm: {e}"))?;
        let layer_shell: zwlr_layer_shell_v1::ZwlrLayerShellV1 = globals
            .bind(&qh, 1..=4, ())
            .map_err(|e| format!("zwlr_layer_shell_v1: {e}"))?;
        let _seat: Option<wl_seat::WlSeat> = globals.bind(&qh, 1..=9, ()).ok();

        let (cmd_tx, cmd_rx) = unbounded::<WaylandCmd>();
        let surface_ns = name.to_string();

        thread::Builder::new()
            .name("orbitz-wayland-overlay".to_string())
            .spawn(move || {
                let mut state = WaylandAppState {
                    input_tx,
                    origin_x: 0.0,
                    origin_y: 0.0,
                    scale: 1.0,
                    last_pointer_px: Point2D::default(),
                    configured: false,
                    pointer: None,
                    keyboard: None,
                };
                let _ = queue.roundtrip(&mut state);
                let mut active: Option<WaylandActiveSurface> = None;

                loop {
                    let next_cmd = if active.is_some() {
                        match cmd_rx.try_recv() {
                            Ok(c) => Some(c),
                            Err(crossbeam_channel::TryRecvError::Empty) => None,
                            Err(crossbeam_channel::TryRecvError::Disconnected) => {
                                Some(WaylandCmd::Shutdown)
                            }
                        }
                    } else {
                        match cmd_rx.recv() {
                            Ok(c) => Some(c),
                            Err(_) => Some(WaylandCmd::Shutdown),
                        }
                    };

                    if let Some(cmd) = next_cmd {
                        match cmd {
                            WaylandCmd::Shutdown => {
                                if let Some(s) = active.take() {
                                    s.destroy();
                                    let _ = conn.flush();
                                }
                                break;
                            }
                            WaylandCmd::Hide => {
                                if let Some(s) = active.take() {
                                    s.destroy();
                                    let _ = conn.flush();
                                }
                                continue;
                            }
                            WaylandCmd::Show {
                                screen_x,
                                screen_y,
                                width,
                                height,
                                bgra,
                            } => {
                                // Derive monitor HiDPI scale from environment (NOT from pixmap width,
                                // which varies with user `wheel.scale` 0.6x–1.6x and `radius_outer`!).
                                // Wayland requires buffer dimensions to be exact multiples of `buffer_scale`.
                                let raw_scale = (detect_linux_scale_x100() as f32 / 100.0)
                                    .round()
                                    .clamp(1.0, 3.0) as i32;
                                let scale_int = if raw_scale > 1
                                    && width.is_multiple_of(raw_scale as u32)
                                    && height.is_multiple_of(raw_scale as u32)
                                {
                                    raw_scale
                                } else {
                                    1
                                };
                                let scale = scale_int as f32;
                                let logical_w = (width / scale_int as u32).max(1);
                                let logical_h = (height / scale_int as u32).max(1);
                                let logical_x = (screen_x as f32 / scale).round() as i32;
                                let logical_y = (screen_y as f32 / scale).round() as i32;
                                state.origin_x = screen_x as f32;
                                state.origin_y = screen_y as f32;
                                state.scale = scale;

                                if active.is_none() {
                                    let wl_surface = compositor.create_surface(&qh, ());
                                    let layer_surface = layer_shell.get_layer_surface(
                                        &wl_surface,
                                        None,
                                        zwlr_layer_shell_v1::Layer::Overlay,
                                        surface_ns.clone(),
                                        &qh,
                                        (),
                                    );
                                    layer_surface.set_anchor(
                                        zwlr_layer_surface_v1::Anchor::Top
                                            | zwlr_layer_surface_v1::Anchor::Left,
                                    );
                                    layer_surface.set_exclusive_zone(-1);
                                    layer_surface.set_keyboard_interactivity(
                                        zwlr_layer_surface_v1::KeyboardInteractivity::OnDemand,
                                    );
                                    layer_surface.set_size(logical_w, logical_h);
                                    layer_surface.set_margin(logical_y, 0, 0, logical_x);
                                    wl_surface.set_buffer_scale(scale_int);
                                    wl_surface.commit();
                                    state.configured = false;
                                    let _ = queue.roundtrip(&mut state);
                                    active = Some(WaylandActiveSurface {
                                        wl_surface,
                                        layer_surface,
                                        shm_pool: None,
                                        buffer: None,
                                        shm_file: None,
                                        width: 0,
                                        height: 0,
                                    });
                                }

                                if let Some(surf) = active.as_mut() {
                                    surf.layer_surface.set_size(logical_w, logical_h);
                                    surf.layer_surface.set_margin(logical_y, 0, 0, logical_x);
                                    surf.wl_surface.set_buffer_scale(scale_int);

                                    if surf.width != width || surf.height != height || surf.shm_file.is_none() {
                                        if let Some(b) = surf.buffer.take() {
                                            b.destroy();
                                        }
                                        if let Some(p) = surf.shm_pool.take() {
                                            p.destroy();
                                        }
                                        if let Ok(file) = create_shm_file(bgra.len()) {
                                            let pool = shm.create_pool(
                                                file.as_fd(),
                                                bgra.len() as i32,
                                                &qh,
                                                (),
                                            );
                                            let buffer = pool.create_buffer(
                                                0,
                                                width as i32,
                                                height as i32,
                                                (width * 4) as i32,
                                                wl_shm::Format::Argb8888,
                                                &qh,
                                                (),
                                            );
                                            surf.shm_file = Some(file);
                                            surf.shm_pool = Some(pool);
                                            surf.buffer = Some(buffer);
                                            surf.width = width;
                                            surf.height = height;
                                        }
                                    }

                                    if let (Some(file), Some(buf)) =
                                        (surf.shm_file.as_mut(), surf.buffer.as_ref())
                                        && file.seek(SeekFrom::Start(0)).is_ok()
                                        && file.write_all(&bgra).is_ok()
                                    {
                                        surf.wl_surface.attach(Some(buf), 0, 0);
                                        surf.wl_surface.damage_buffer(
                                            0,
                                            0,
                                            width as i32,
                                            height as i32,
                                        );
                                        surf.wl_surface.commit();
                                    }
                                    let _ = conn.flush();
                                }
                            }
                        }
                    }

                    if active.is_some() {
                        let _ = queue.dispatch_pending(&mut state);
                        let _ = conn.flush();
                        if let Some(guard) = conn.prepare_read() {
                            let _ = guard.read();
                        }
                        let _ = queue.dispatch_pending(&mut state);
                        thread::sleep(Duration::from_millis(3));
                    }
                }
            })
            .map_err(|e| e.to_string())?;

        Ok(Self {
            cmd_tx,
            visible: false,
        })
    }
}

impl OverlaySurface for WaylandLayerOverlay {
    fn show_pixmap(&mut self, screen_x: i32, screen_y: i32, pixmap: &Pixmap) {
        let mut bgra = Vec::new();
        write_rgba_premul_to_bgra(pixmap, &mut bgra);
        let _ = self.cmd_tx.send(WaylandCmd::Show {
            screen_x,
            screen_y,
            width: pixmap.width(),
            height: pixmap.height(),
            bgra,
        });
        self.visible = true;
    }

    fn hide(&mut self) {
        if self.visible {
            let _ = self.cmd_tx.send(WaylandCmd::Hide);
            self.visible = false;
        }
    }

    fn is_visible(&self) -> bool {
        self.visible
    }
}

impl Drop for WaylandLayerOverlay {
    fn drop(&mut self) {
        let _ = self.cmd_tx.send(WaylandCmd::Shutdown);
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
    fn set_pointer_cursor(&mut self, _hand: bool) {}
    fn hide(&mut self) {}
    fn is_visible(&self) -> bool {
        false
    }
    fn poll_event(&mut self) -> Option<PopupWindowEvent> {
        None
    }
}

pub(crate) fn send_hotkey_chord_standalone(keys: &[String]) {
    if keys.is_empty() {
        return;
    }
    if std::env::var_os("WAYLAND_DISPLAY").is_none()
        && let Ok((conn, screen_num)) = RustConnection::connect(None)
        && send_x11_xtest_chord_on_conn(&conn, screen_num, keys)
    {
        return;
    }
    let wtype_args = build_wtype_args(keys);
    if !wtype_args.is_empty() && Command::new("wtype").args(&wtype_args).spawn().is_ok() {
        return;
    }
    let xdo_chord = build_xdotool_chord(keys);
    if !xdo_chord.is_empty() {
        let _ = Command::new("xdotool")
            .args(["key", "--clearmodifiers", &xdo_chord])
            .spawn();
    }
}

pub(crate) fn lock_workstation() {
    for (cmd, args) in [
        ("loginctl", &["lock-session"][..]),
        ("xdg-screensaver", &["lock"][..]),
        ("hyprlock", &[][..]),
        ("swaylock", &[][..]),
    ] {
        if Command::new(cmd).args(args).spawn().is_ok() {
            return;
        }
    }
}

pub(crate) fn focus_existing_studio_window() -> bool {
    if let Ok(status) = Command::new("wmctrl").args(["-a", "Orbitz Studio"]).status()
        && status.success()
    {
        return true;
    }
    if let Ok(status) = Command::new("xdotool")
        .args(["search", "--name", "Orbitz Studio", "windowactivate"])
        .status()
        && status.success()
    {
        return true;
    }
    false
}

pub(crate) fn read_clipboard_text() -> Option<String> {
    for (cmd, args) in [
        ("wl-paste", &["-n"][..]),
        ("xclip", &["-o", "-selection", "clipboard"][..]),
        ("xsel", &["-ob"][..]),
    ] {
        if let Ok(out) = Command::new(cmd).args(args).output()
            && out.status.success()
        {
            let s = String::from_utf8_lossy(&out.stdout).to_string();
            if !s.is_empty() {
                return Some(s);
            }
        }
    }
    None
}

pub(crate) fn write_clipboard_text(text: &str) -> bool {
    for (cmd, args) in [
        ("wl-copy", &[][..]),
        ("xclip", &["-selection", "clipboard"][..]),
        ("xsel", &["-ib"][..]),
    ] {
        if let Ok(mut child) = Command::new(cmd)
            .args(args)
            .stdin(std::process::Stdio::piped())
            .spawn()
        {
            if let Some(mut stdin) = child.stdin.take() {
                let _ = stdin.write_all(text.as_bytes());
            }
            if child.wait().map(|s| s.success()).unwrap_or(false) {
                return true;
            }
        }
    }
    false
}

pub(crate) fn is_start_at_login_enabled() -> bool {
    let config_dir = if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME")
        && !xdg.trim().is_empty()
    {
        std::path::PathBuf::from(xdg)
    } else if let Ok(home) = std::env::var("HOME") {
        std::path::PathBuf::from(home).join(".config")
    } else {
        return false;
    };
    config_dir.join("autostart").join("orbitz.desktop").exists()
}

pub(crate) fn sync_start_at_login(enabled: bool) -> Result<(), String> {
    let config_dir = if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME")
        && !xdg.trim().is_empty()
    {
        std::path::PathBuf::from(xdg)
    } else {
        let home = std::env::var("HOME").map_err(|_| "HOME environment variable not set".to_string())?;
        std::path::PathBuf::from(home).join(".config")
    };
    let autostart_dir = config_dir.join("autostart");
    let desktop_path = autostart_dir.join("orbitz.desktop");
    if enabled {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        std::fs::create_dir_all(&autostart_dir).map_err(|e| e.to_string())?;
        let entry = format!(
            "[Desktop Entry]\n\
             Type=Application\n\
             Name=Orbitz\n\
             Comment=Ultra-lightweight Pure Rust anime-tactical radial quick-menu\n\
             Exec=\"{}\" --background\n\
             Terminal=false\n\
             X-GNOME-Autostart-enabled=true\n",
            exe.display()
        );
        std::fs::write(&desktop_path, entry).map_err(|e| e.to_string())?;
    } else if desktop_path.exists() {
        let _ = std::fs::remove_file(&desktop_path);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_linux_media_navigation_and_function_keys() {
        assert_eq!(token_to_keysym("MEDIA_PLAY_PAUSE"), Some(0x1008ff14));
        assert_eq!(token_to_keysym("VOLUME_UP"), Some(0x1008ff13));
        assert_eq!(token_to_keysym("LEFT"), Some(0xff51));
        assert_eq!(token_to_keysym("RIGHT"), Some(0xff53));
        assert_eq!(token_to_keysym("PRINT"), Some(0xff61));
        assert_eq!(token_to_keysym("F12"), Some(0xffc9));
        assert_eq!(keysym_to_token(0x1008ff14).as_deref(), Some("MEDIA_PLAY_PAUSE"));
        assert_eq!(keysym_to_token(0xff51).as_deref(), Some("LEFT"));
    }

    #[test]
    fn builds_wtype_and_xdotool_chords_cleanly() {
        let snap = vec!["Win".to_string(), "Left".to_string()];
        assert_eq!(build_xdotool_chord(&snap), "super+Left");
        assert_eq!(build_wtype_args(&snap), vec!["-M", "logo", "-k", "Left", "-m", "logo"]);

        let media = vec!["MEDIA_PLAY_PAUSE".to_string()];
        assert_eq!(build_xdotool_chord(&media), "XF86AudioPlay");
        assert_eq!(build_wtype_args(&media), vec!["-k", "XF86AudioPlay"]);
    }
}
