#![cfg(target_os = "macos")]

use crate::{HookConfig, OverlaySurface, PlatformInputEvent, PopupSurface, PopupWindowEvent};
use crossbeam_channel::{Receiver, Sender, unbounded};
use objc2::msg_send;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSBackingStoreType, NSColor, NSEventMask,
    NSWindow, NSWindowCollectionBehavior, NSWindowStyleMask,
};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_foundation::{MainThreadMarker, NSDate, NSDefaultRunLoopMode};
use orbitz_core::{MonitorRect, Point2D, TriggerSpec};
use std::ffi::c_void;
use std::ptr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use tiny_skia::Pixmap;

type CGEventRef = *mut c_void;
type CGEventTapProxy = *mut c_void;
type CFMachPortRef = *mut c_void;
type CFRunLoopRef = *mut c_void;
type CFRunLoopSourceRef = *mut c_void;
type CFStringRef = *const c_void;
type CGDisplayModeRef = *mut c_void;
type CGColorSpaceRef = *mut c_void;
type CGDataProviderRef = *mut c_void;
type CGImageRef = *mut c_void;

type CGEventTapCallBack = unsafe extern "C" fn(
    proxy: CGEventTapProxy,
    event_type: u32,
    event: CGEventRef,
    user_info: *mut c_void,
) -> CGEventRef;

type CGDataProviderReleaseDataCallback =
    unsafe extern "C" fn(info: *mut c_void, data: *const c_void, size: usize);

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXIsProcessTrusted() -> bool;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    static kCFRunLoopCommonModes: CFStringRef;
    fn CFMachPortCreateRunLoopSource(
        allocator: *const c_void,
        port: CFMachPortRef,
        order: isize,
    ) -> CFRunLoopSourceRef;
    fn CFRunLoopGetCurrent() -> CFRunLoopRef;
    fn CFRunLoopAddSource(rl: CFRunLoopRef, source: CFRunLoopSourceRef, mode: CFStringRef);
    fn CFRunLoopRun();
    fn CFRelease(cf: *const c_void);
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGMainDisplayID() -> u32;
    fn CGGetActiveDisplayList(
        max_displays: u32,
        active_displays: *mut u32,
        display_count: *mut u32,
    ) -> i32;
    fn CGGetDisplaysWithPoint(
        point: CGPoint,
        max_displays: u32,
        displays: *mut u32,
        matching_display_count: *mut u32,
    ) -> i32;
    fn CGDisplayBounds(display: u32) -> CGRect;
    fn CGDisplayCopyDisplayMode(display: u32) -> CGDisplayModeRef;
    fn CGDisplayModeGetWidth(mode: CGDisplayModeRef) -> usize;
    fn CGDisplayModeGetPixelWidth(mode: CGDisplayModeRef) -> usize;
    fn CGDisplayModeRelease(mode: CGDisplayModeRef);

    fn CGEventCreate(source: *const c_void) -> CGEventRef;
    fn CGEventGetLocation(event: CGEventRef) -> CGPoint;
    fn CGEventGetFlags(event: CGEventRef) -> u64;
    fn CGEventGetIntegerValueField(event: CGEventRef, field: u32) -> i64;
    fn CGEventSetIntegerValueField(event: CGEventRef, field: u32, value: i64);
    fn CGEventCreateKeyboardEvent(
        source: *const c_void,
        virtual_key: u16,
        key_down: bool,
    ) -> CGEventRef;
    fn CGEventSetFlags(event: CGEventRef, flags: u64);
    fn CGEventPost(tap: u32, event: CGEventRef);

    fn CGEventTapCreate(
        tap: u32,
        place: u32,
        options: u32,
        events_of_interest: u64,
        callback: CGEventTapCallBack,
        user_info: *mut c_void,
    ) -> CFMachPortRef;
    fn CGEventTapEnable(tap: CFMachPortRef, enable: bool);

    fn CGColorSpaceCreateDeviceRGB() -> CGColorSpaceRef;
    fn CGColorSpaceRelease(space: CGColorSpaceRef);
    fn CGDataProviderCreateWithData(
        info: *mut c_void,
        data: *const c_void,
        size: usize,
        release_data: Option<CGDataProviderReleaseDataCallback>,
    ) -> CGDataProviderRef;
    fn CGDataProviderRelease(provider: CGDataProviderRef);
    fn CGImageCreate(
        width: usize,
        height: usize,
        bits_per_component: usize,
        bits_per_pixel: usize,
        bytes_per_row: usize,
        space: CGColorSpaceRef,
        bitmap_info: u32,
        provider: CGDataProviderRef,
        decode: *const f64,
        should_interpolate: bool,
        intent: u32,
    ) -> CGImageRef;
    fn CGImageRelease(image: CGImageRef);
}

// CoreGraphics event type constants
const CG_EVENT_LEFT_MOUSE_DOWN: u32 = 1;
const CG_EVENT_LEFT_MOUSE_UP: u32 = 2;
const CG_EVENT_RIGHT_MOUSE_DOWN: u32 = 3;
const CG_EVENT_RIGHT_MOUSE_UP: u32 = 4;
const CG_EVENT_MOUSE_MOVED: u32 = 5;
const CG_EVENT_LEFT_MOUSE_DRAGGED: u32 = 6;
const CG_EVENT_RIGHT_MOUSE_DRAGGED: u32 = 7;
const CG_EVENT_KEY_DOWN: u32 = 10;
const CG_EVENT_KEY_UP: u32 = 11;
const CG_EVENT_FLAGS_CHANGED: u32 = 12;
const CG_EVENT_OTHER_MOUSE_DOWN: u32 = 25;
const CG_EVENT_OTHER_MOUSE_UP: u32 = 26;
const CG_EVENT_OTHER_MOUSE_DRAGGED: u32 = 27;
const CG_EVENT_TAP_DISABLED_BY_TIMEOUT: u32 = 0xFFFF_FFFE;
const CG_EVENT_TAP_DISABLED_BY_USER_INPUT: u32 = 0xFFFF_FFFF;

// CoreGraphics event fields & modifier flags
const CG_MOUSE_EVENT_BUTTON_NUMBER: u32 = 3;
const CG_KEYBOARD_EVENT_KEYCODE: u32 = 9;
const CG_EVENT_SOURCE_USER_DATA: u32 = 42;
const ORBITZ_SYNTHETIC_EVENT_TAG: i64 = 0x4F52_425A; // "ORBZ"
const CG_FLAG_SHIFT: u64 = 0x0002_0000;
const CG_FLAG_CTRL: u64 = 0x0004_0000;
const CG_FLAG_ALT: u64 = 0x0008_0000;
const CG_FLAG_CMD: u64 = 0x0010_0000;

const CG_HID_EVENT_TAP: u32 = 0;
const CG_HEAD_INSERT_EVENT_TAP: u32 = 0;
const CG_EVENT_TAP_OPTION_DEFAULT: u32 = 0;

// kCGBitmapByteOrder32Big (0 << 12) | kCGImageAlphaPremultipliedLast (1)
// Matches tiny_skia::Pixmap premultiplied RGBA8888 directly with zero byte swizzling!
const CG_BITMAP_INFO_RGBA_PREMUL: u32 = 1;
const CG_STATUS_WINDOW_LEVEL: isize = 25;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ActiveTrigger {
    Primary,
    Fallback,
}

struct TapContext {
    tx: Sender<PlatformInputEvent>,
    cfg: Arc<Mutex<HookConfig>>,
    wheel_active: Arc<AtomicBool>,
    swallowed_lbtn: AtomicBool,
    swallowed_rbtn: AtomicBool,
    tap_port: Mutex<usize>,
    active_trigger: Mutex<Option<ActiveTrigger>>,
}

pub struct MacosRuntime {
    hook_cfg: Arc<Mutex<HookConfig>>,
    wheel_active: Arc<AtomicBool>,
    swallow_clicks: Arc<AtomicBool>,
}

impl MacosRuntime {
    pub fn init(hook_cfg: HookConfig) -> Result<(Self, Receiver<PlatformInputEvent>), String> {
        // Initialize NSApplication as a menu-bar-only Accessory app (no Dock icon clutter)
        if let Some(mtm) = MainThreadMarker::new() {
            let app = NSApplication::sharedApplication(mtm);
            app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
            app.finishLaunching();
        }

        let trusted = unsafe { AXIsProcessTrusted() };
        if !trusted {
            log::warn!(
                "macOS Accessibility permission is not granted yet. Enable Orbitz under: \
                 System Settings -> Privacy & Security -> Accessibility."
            );
        }

        let (tx, rx) = unbounded::<PlatformInputEvent>();
        let shared_cfg = Arc::new(Mutex::new(hook_cfg));
        let wheel_active = Arc::new(AtomicBool::new(false));
        let swallow_clicks = Arc::new(AtomicBool::new(false));

        let ctx = Box::new(TapContext {
            tx,
            cfg: Arc::clone(&shared_cfg),
            wheel_active: Arc::clone(&wheel_active),
            swallowed_lbtn: AtomicBool::new(false),
            swallowed_rbtn: AtomicBool::new(false),
            tap_port: Mutex::new(0),
            active_trigger: Mutex::new(None),
        });
        let ctx_addr = Box::into_raw(ctx) as usize;

        let _ = thread::Builder::new()
            .name("orbitz-macos-tap".to_string())
            .spawn(move || run_event_tap_thread(ctx_addr));

        Ok((
            Self {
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
        Ok(Box::new(MacosPanelOverlay::new(name)?))
    }

    pub fn create_tray_popup(&self) -> Result<Box<dyn PopupSurface>, String> {
        Ok(Box::new(NoopPopupSurface))
    }

    pub fn pump_events(&self) {
        if let Some(mtm) = MainThreadMarker::new() {
            let app = NSApplication::sharedApplication(mtm);
            let distant_past = NSDate::distantPast();
            loop {
                let event = unsafe {
                    app.nextEventMatchingMask_untilDate_inMode_dequeue(
                        NSEventMask::Any,
                        Some(&distant_past),
                        NSDefaultRunLoopMode,
                        true,
                    )
                };
                match event {
                    Some(ev) => app.sendEvent(&ev),
                    None => break,
                }
            }
        }
    }

    pub fn cursor_position(&self) -> Point2D {
        query_cursor_position()
    }

    pub fn monitor_at_point(&self, pt: Point2D) -> MonitorRect {
        query_monitor_at_point(pt)
    }

    pub fn primary_monitor(&self) -> MonitorRect {
        query_display_rect(unsafe { CGMainDisplayID() })
    }

    pub fn send_hotkey_chord(&self, keys: &[String]) {
        send_cg_hotkey_chord(keys);
    }

    pub fn trim_idle_memory(&self) {}

    pub fn sleep_high_res(&self, dur: std::time::Duration) {
        std::thread::sleep(dur);
    }
}

fn query_display_scale(display_id: u32) -> f64 {
    unsafe {
        let mode = CGDisplayCopyDisplayMode(display_id);
        if !mode.is_null() {
            let w_pts = CGDisplayModeGetWidth(mode);
            let w_px = CGDisplayModeGetPixelWidth(mode);
            CGDisplayModeRelease(mode);
            if w_pts > 0 && w_px >= w_pts {
                return (w_px as f64 / w_pts as f64).clamp(1.0, 3.0);
            }
        }
        1.0
    }
}

fn query_display_id_at_point_pts(x_pts: f64, y_pts: f64) -> u32 {
    unsafe {
        let mut display_id: u32 = 0;
        let mut count: u32 = 0;
        let err = CGGetDisplaysWithPoint(CGPoint::new(x_pts, y_pts), 1, &mut display_id, &mut count);
        if err == 0 && count > 0 {
            display_id
        } else {
            CGMainDisplayID()
        }
    }
}

fn cg_point_to_physical_px(pt: CGPoint) -> Point2D {
    let display_id = query_display_id_at_point_pts(pt.x, pt.y);
    let scale = query_display_scale(display_id);
    Point2D::new((pt.x * scale) as f32, (pt.y * scale) as f32)
}

fn query_cursor_and_monitor() -> (Point2D, MonitorRect) {
    unsafe {
        let ev = CGEventCreate(ptr::null());
        if ev.is_null() {
            return (Point2D::new(720.0, 450.0), query_display_rect(CGMainDisplayID()));
        }
        let pt = CGEventGetLocation(ev);
        CFRelease(ev);
        let display_id = query_display_id_at_point_pts(pt.x, pt.y);
        let scale = query_display_scale(display_id);
        let cursor = Point2D::new((pt.x * scale) as f32, (pt.y * scale) as f32);
        let monitor = query_display_rect(display_id);
        (cursor, monitor)
    }
}

fn query_cursor_position() -> Point2D {
    query_cursor_and_monitor().0
}

fn query_display_rect(display_id: u32) -> MonitorRect {
    unsafe {
        let bounds = CGDisplayBounds(display_id);
        let scale = query_display_scale(display_id);
        let scale_x100 = (scale * 100.0).round().clamp(100.0, 300.0) as u32;
        MonitorRect {
            x: (bounds.origin.x * scale).round() as i32,
            y: (bounds.origin.y * scale).round() as i32,
            width: (bounds.size.width * scale).round().max(1.0) as i32,
            height: (bounds.size.height * scale).round().max(1.0) as i32,
            scale_factor_x100: scale_x100,
        }
    }
}

fn query_monitor_at_point(pt_px: Point2D) -> MonitorRect {
    let mut displays = [0u32; 16];
    let mut count: u32 = 0;
    let err = unsafe { CGGetActiveDisplayList(16, displays.as_mut_ptr(), &mut count) };
    if err == 0 {
        let px = pt_px.x.round() as i32;
        let py = pt_px.y.round() as i32;
        for &display_id in displays.iter().take(count as usize) {
            let rect = query_display_rect(display_id);
            if px >= rect.x
                && px < rect.x + rect.width
                && py >= rect.y
                && py < rect.y + rect.height
            {
                return rect;
            }
        }
    }
    query_cursor_and_monitor().1
}

/// Maps macOS virtual keycodes (`HIToolbox/Events.h`) to Orbitz key tokens.
fn mac_keycode_to_token(kc: u16) -> Option<&'static str> {
    match kc {
        0x00 => Some("A"),
        0x0B => Some("B"),
        0x08 => Some("C"),
        0x02 => Some("D"),
        0x0E => Some("E"),
        0x03 => Some("F"),
        0x05 => Some("G"),
        0x04 => Some("H"),
        0x22 => Some("I"),
        0x26 => Some("J"),
        0x28 => Some("K"),
        0x25 => Some("L"),
        0x2E => Some("M"),
        0x2D => Some("N"),
        0x1F => Some("O"),
        0x23 => Some("P"),
        0x0C => Some("Q"),
        0x0F => Some("R"),
        0x01 => Some("S"),
        0x11 => Some("T"),
        0x20 => Some("U"),
        0x09 => Some("V"),
        0x0D => Some("W"),
        0x07 => Some("X"),
        0x10 => Some("Y"),
        0x06 => Some("Z"),
        0x1D => Some("0"),
        0x12 => Some("1"),
        0x13 => Some("2"),
        0x14 => Some("3"),
        0x15 => Some("4"),
        0x17 => Some("5"),
        0x16 => Some("6"),
        0x1A => Some("7"),
        0x1C => Some("8"),
        0x19 => Some("9"),
        0x31 => Some("SPACE"),
        0x30 => Some("TAB"),
        0x24 => Some("ENTER"),
        0x35 => Some("ESC"),
        0x2F => Some("."),
        0x7A => Some("F1"),
        0x78 => Some("F2"),
        0x63 => Some("F3"),
        0x76 => Some("F4"),
        0x60 => Some("F5"),
        0x61 => Some("F6"),
        0x62 => Some("F7"),
        0x64 => Some("F8"),
        0x65 => Some("F9"),
        0x6D => Some("F10"),
        0x67 => Some("F11"),
        0x6F => Some("F12"),
        _ => None,
    }
}

fn token_to_mac_keycode(name: &str) -> Option<u16> {
    match name.trim().to_ascii_uppercase().as_str() {
        "A" => Some(0x00),
        "B" => Some(0x0B),
        "C" => Some(0x08),
        "D" => Some(0x02),
        "E" => Some(0x0E),
        "F" => Some(0x03),
        "G" => Some(0x05),
        "H" => Some(0x04),
        "I" => Some(0x22),
        "J" => Some(0x26),
        "K" => Some(0x28),
        "L" => Some(0x25),
        "M" => Some(0x2E),
        "N" => Some(0x2D),
        "O" => Some(0x1F),
        "P" => Some(0x23),
        "Q" => Some(0x0C),
        "R" => Some(0x0F),
        "S" => Some(0x01),
        "T" => Some(0x11),
        "U" => Some(0x20),
        "V" => Some(0x09),
        "W" => Some(0x0D),
        "X" => Some(0x07),
        "Y" => Some(0x10),
        "Z" => Some(0x06),
        "0" => Some(0x1D),
        "1" => Some(0x12),
        "2" => Some(0x13),
        "3" => Some(0x14),
        "4" => Some(0x15),
        "5" => Some(0x17),
        "6" => Some(0x16),
        "7" => Some(0x1A),
        "8" => Some(0x1C),
        "9" => Some(0x19),
        "SPACE" => Some(0x31),
        "TAB" => Some(0x30),
        "ENTER" | "RETURN" => Some(0x24),
        "ESC" | "ESCAPE" => Some(0x35),
        "." => Some(0x2F),
        "F1" => Some(0x7A),
        "F2" => Some(0x78),
        "F3" => Some(0x63),
        "F4" => Some(0x76),
        "F5" => Some(0x60),
        "F6" => Some(0x61),
        "F7" => Some(0x62),
        "F8" => Some(0x64),
        "F9" => Some(0x65),
        "F10" => Some(0x6D),
        "F11" => Some(0x67),
        "F12" => Some(0x6F),
        _ => None,
    }
}

fn send_cg_hotkey_chord(keys: &[String]) {
    if keys.is_empty() {
        return;
    }
    let mut flags: u64 = 0;
    let mut main_kc: Option<u16> = None;
    for k in keys {
        match k.trim().to_ascii_lowercase().as_str() {
            "cmd" | "command" | "meta" | "super" | "win" => flags |= CG_FLAG_CMD,
            "ctrl" | "control" => flags |= CG_FLAG_CTRL,
            "alt" | "option" | "opt" => flags |= CG_FLAG_ALT,
            "shift" => flags |= CG_FLAG_SHIFT,
            _ => {
                if let Some(kc) = token_to_mac_keycode(k) {
                    main_kc = Some(kc);
                }
            }
        }
    }
    let Some(kc) = main_kc else {
        return;
    };
    unsafe {
        let down = CGEventCreateKeyboardEvent(ptr::null(), kc, true);
        if !down.is_null() {
            CGEventSetFlags(down, flags);
            CGEventSetIntegerValueField(down, CG_EVENT_SOURCE_USER_DATA, ORBITZ_SYNTHETIC_EVENT_TAG);
            CGEventPost(CG_HID_EVENT_TAP, down);
            CFRelease(down);
        }
        let up = CGEventCreateKeyboardEvent(ptr::null(), kc, false);
        if !up.is_null() {
            CGEventSetFlags(up, flags);
            CGEventSetIntegerValueField(up, CG_EVENT_SOURCE_USER_DATA, ORBITZ_SYNTHETIC_EVENT_TAG);
            CGEventPost(CG_HID_EVENT_TAP, up);
            CFRelease(up);
        }
    }
}

fn match_mac_mouse_button(spec: &TriggerSpec, btn_num: i64) -> bool {
    matches!(
        (spec, btn_num),
        (TriggerSpec::MouseMiddle, 2) | (TriggerSpec::Mouse4, 3) | (TriggerSpec::Mouse5, 4)
    )
}

fn match_mac_chord(spec: &TriggerSpec, flags: u64, token: &str) -> bool {
    match spec {
        TriggerSpec::KeyChord {
            ctrl,
            alt,
            shift,
            meta,
            key,
        } => {
            *ctrl == ((flags & CG_FLAG_CTRL) != 0)
                && *alt == ((flags & CG_FLAG_ALT) != 0)
                && *shift == ((flags & CG_FLAG_SHIFT) != 0)
                && *meta == ((flags & CG_FLAG_CMD) != 0)
                && key.eq_ignore_ascii_case(token)
        }
        _ => false,
    }
}

fn run_event_tap_thread(ctx_addr: usize) {
    let ctx_ptr = ctx_addr as *mut TapContext;
    let mask: u64 = (1u64 << CG_EVENT_LEFT_MOUSE_DOWN)
        | (1u64 << CG_EVENT_LEFT_MOUSE_UP)
        | (1u64 << CG_EVENT_RIGHT_MOUSE_DOWN)
        | (1u64 << CG_EVENT_RIGHT_MOUSE_UP)
        | (1u64 << CG_EVENT_MOUSE_MOVED)
        | (1u64 << CG_EVENT_LEFT_MOUSE_DRAGGED)
        | (1u64 << CG_EVENT_RIGHT_MOUSE_DRAGGED)
        | (1u64 << CG_EVENT_KEY_DOWN)
        | (1u64 << CG_EVENT_KEY_UP)
        | (1u64 << CG_EVENT_FLAGS_CHANGED)
        | (1u64 << CG_EVENT_OTHER_MOUSE_DOWN)
        | (1u64 << CG_EVENT_OTHER_MOUSE_UP)
        | (1u64 << CG_EVENT_OTHER_MOUSE_DRAGGED);

    unsafe {
        let tap = CGEventTapCreate(
            CG_HID_EVENT_TAP,
            CG_HEAD_INSERT_EVENT_TAP,
            CG_EVENT_TAP_OPTION_DEFAULT,
            mask,
            event_tap_callback,
            ctx_ptr as *mut c_void,
        );
        if tap.is_null() {
            log::warn!(
                "Failed to create macOS CGEventTap (grant Accessibility permission to Orbitz)."
            );
            return;
        }
        if let Ok(mut guard) = (*ctx_ptr).tap_port.lock() {
            *guard = tap as usize;
        }
        let source = CFMachPortCreateRunLoopSource(ptr::null(), tap, 0);
        if !source.is_null() {
            let rl = CFRunLoopGetCurrent();
            CFRunLoopAddSource(rl, source, kCFRunLoopCommonModes);
            CGEventTapEnable(tap, true);
            CFRunLoopRun();
            CFRelease(source);
        }
        CFRelease(tap);
    }
}

unsafe extern "C" fn event_tap_callback(
    _proxy: CGEventTapProxy,
    event_type: u32,
    event: CGEventRef,
    user_info: *mut c_void,
) -> CGEventRef {
    if user_info.is_null() {
        return event;
    }
    let ctx = unsafe { &*(user_info as *const TapContext) };

    if event_type == CG_EVENT_TAP_DISABLED_BY_TIMEOUT
        || event_type == CG_EVENT_TAP_DISABLED_BY_USER_INPUT
    {
        if let Ok(guard) = ctx.tap_port.lock()
            && *guard != 0
        {
            unsafe { CGEventTapEnable(*guard as CFMachPortRef, true) };
        }
        return event;
    }

    // Ignore synthetic hotkey events injected by Orbitz itself!
    if unsafe { CGEventGetIntegerValueField(event, CG_EVENT_SOURCE_USER_DATA) }
        == ORBITZ_SYNTHETIC_EVENT_TAG
    {
        return event;
    }

    match event_type {
        CG_EVENT_MOUSE_MOVED
        | CG_EVENT_LEFT_MOUSE_DRAGGED
        | CG_EVENT_RIGHT_MOUSE_DRAGGED
        | CG_EVENT_OTHER_MOUSE_DRAGGED => {
            if ctx.wheel_active.load(Ordering::Relaxed) {
                let loc = unsafe { CGEventGetLocation(event) };
                let _ = ctx.tx.send(PlatformInputEvent::PointerMoved {
                    cursor: cg_point_to_physical_px(loc),
                });
            }
        }
        CG_EVENT_LEFT_MOUSE_DOWN => {
            if ctx.wheel_active.load(Ordering::Relaxed) {
                let loc = unsafe { CGEventGetLocation(event) };
                let _ = ctx.tx.send(PlatformInputEvent::LeftClicked {
                    cursor: cg_point_to_physical_px(loc),
                });
                ctx.swallowed_lbtn.store(true, Ordering::Release);
                return ptr::null_mut();
            }
        }
        CG_EVENT_LEFT_MOUSE_UP => {
            if ctx.swallowed_lbtn.swap(false, Ordering::AcqRel) {
                return ptr::null_mut();
            }
        }
        CG_EVENT_RIGHT_MOUSE_DOWN => {
            if ctx.wheel_active.load(Ordering::Relaxed) {
                let loc = unsafe { CGEventGetLocation(event) };
                let cursor = cg_point_to_physical_px(loc);
                let _ = ctx.tx.send(PlatformInputEvent::RightClicked { cursor });
                ctx.swallowed_rbtn.store(true, Ordering::Release);
                return ptr::null_mut();
            }
        }
        CG_EVENT_RIGHT_MOUSE_UP => {
            if ctx.swallowed_rbtn.swap(false, Ordering::AcqRel) {
                return ptr::null_mut();
            }
        }
        CG_EVENT_OTHER_MOUSE_DOWN => {
            let btn = unsafe { CGEventGetIntegerValueField(event, CG_MOUSE_EVENT_BUTTON_NUMBER) };
            let Ok(hook_cfg) = ctx.cfg.lock() else {
                return event;
            };
            if hook_cfg.paused {
                return event;
            }
            let matched = if match_mac_mouse_button(&hook_cfg.primary_trigger, btn) {
                Some(ActiveTrigger::Primary)
            } else if match_mac_mouse_button(&hook_cfg.fallback_trigger, btn) {
                Some(ActiveTrigger::Fallback)
            } else {
                None
            };
            drop(hook_cfg);
            if let Some(which) = matched {
                if let Ok(mut active) = ctx.active_trigger.lock()
                    && active.is_none()
                {
                    *active = Some(which);
                    ctx.wheel_active.store(true, Ordering::Relaxed);
                    let loc = unsafe { CGEventGetLocation(event) };
                    let cursor = cg_point_to_physical_px(loc);
                    let monitor = query_display_rect(query_display_id_at_point_pts(loc.x, loc.y));
                    let _ = ctx
                        .tx
                        .send(PlatformInputEvent::WheelTriggerPressed { cursor, monitor });
                }
                return ptr::null_mut();
            }
        }
        CG_EVENT_OTHER_MOUSE_UP => {
            let btn = unsafe { CGEventGetIntegerValueField(event, CG_MOUSE_EVENT_BUTTON_NUMBER) };
            if let Ok(mut active) = ctx.active_trigger.lock()
                && let Some(which) = *active
                && let Ok(hook_cfg) = ctx.cfg.lock()
            {
                let spec = match which {
                    ActiveTrigger::Primary => &hook_cfg.primary_trigger,
                    ActiveTrigger::Fallback => &hook_cfg.fallback_trigger,
                };
                if match_mac_mouse_button(spec, btn) {
                    *active = None;
                    let loc = unsafe { CGEventGetLocation(event) };
                    let _ = ctx.tx.send(PlatformInputEvent::WheelTriggerReleased {
                        cursor: cg_point_to_physical_px(loc),
                    });
                    return ptr::null_mut();
                }
            }
        }
        CG_EVENT_KEY_DOWN => {
            let kc = unsafe { CGEventGetIntegerValueField(event, CG_KEYBOARD_EVENT_KEYCODE) } as u16;
            let flags = unsafe { CGEventGetFlags(event) };
            if let Some(token) = mac_keycode_to_token(kc) {
                if token == "ESC" && ctx.wheel_active.load(Ordering::Relaxed) {
                    if let Ok(mut active) = ctx.active_trigger.lock() {
                        *active = None;
                    }
                    let _ = ctx.tx.send(PlatformInputEvent::CancelPressed);
                    return ptr::null_mut();
                }
                // Swallow key-repeat while the keyboard trigger is already held!
                if let Ok(active) = ctx.active_trigger.lock()
                    && let Some(which) = *active
                    && let Ok(hook_cfg) = ctx.cfg.lock()
                {
                    let spec = match which {
                        ActiveTrigger::Primary => &hook_cfg.primary_trigger,
                        ActiveTrigger::Fallback => &hook_cfg.fallback_trigger,
                    };
                    if let TriggerSpec::KeyChord { key, .. } = spec
                        && key.eq_ignore_ascii_case(token)
                    {
                        return ptr::null_mut();
                    }
                }
                if let Ok(hook_cfg) = ctx.cfg.lock()
                    && !hook_cfg.paused
                {
                    let matched = if match_mac_chord(&hook_cfg.primary_trigger, flags, token) {
                        Some(ActiveTrigger::Primary)
                    } else if match_mac_chord(&hook_cfg.fallback_trigger, flags, token) {
                        Some(ActiveTrigger::Fallback)
                    } else {
                        None
                    };
                    drop(hook_cfg);
                    if let Some(which) = matched
                        && let Ok(mut active) = ctx.active_trigger.lock()
                        && active.is_none()
                    {
                        *active = Some(which);
                        ctx.wheel_active.store(true, Ordering::Relaxed);
                        let (cursor, monitor) = query_cursor_and_monitor();
                        let _ = ctx
                            .tx
                            .send(PlatformInputEvent::WheelTriggerPressed { cursor, monitor });
                        return ptr::null_mut();
                    }
                }
            }
        }
        CG_EVENT_KEY_UP | CG_EVENT_FLAGS_CHANGED => {
            let kc = unsafe { CGEventGetIntegerValueField(event, CG_KEYBOARD_EVENT_KEYCODE) } as u16;
            let flags = unsafe { CGEventGetFlags(event) };
            if let Ok(mut active) = ctx.active_trigger.lock()
                && let Some(which) = *active
                && let Ok(hook_cfg) = ctx.cfg.lock()
            {
                let spec = match which {
                    ActiveTrigger::Primary => &hook_cfg.primary_trigger,
                    ActiveTrigger::Fallback => &hook_cfg.fallback_trigger,
                };
                let (release, swallow_key_up) = match spec {
                    TriggerSpec::KeyChord {
                        ctrl,
                        alt,
                        shift,
                        meta,
                        key,
                    } => {
                        if event_type == CG_EVENT_FLAGS_CHANGED {
                            let mod_lifted = (*ctrl && (flags & CG_FLAG_CTRL) == 0)
                                || (*alt && (flags & CG_FLAG_ALT) == 0)
                                || (*shift && (flags & CG_FLAG_SHIFT) == 0)
                                || (*meta && (flags & CG_FLAG_CMD) == 0);
                            (mod_lifted, false)
                        } else {
                            let key_lifted = mac_keycode_to_token(kc)
                                .map(|t| t.eq_ignore_ascii_case(key))
                                .unwrap_or(false);
                            (key_lifted, key_lifted)
                        }
                    }
                    _ => (false, false),
                };
                if release {
                    *active = None;
                    let cursor = query_cursor_position();
                    let _ = ctx
                        .tx
                        .send(PlatformInputEvent::WheelTriggerReleased { cursor });
                    if swallow_key_up {
                        return ptr::null_mut();
                    }
                }
            }
        }
        _ => {}
    }

    event
}

unsafe extern "C" fn release_boxed_rgba(info: *mut c_void, _data: *const c_void, _size: usize) {
    if !info.is_null() {
        let _ = unsafe { Box::from_raw(info as *mut Vec<u8>) };
    }
}

/// Native macOS borderless transparent, always-on-top, click-through `NSWindow` overlay
/// backed directly by Quartz Core (`CALayer.contents = CGImageRef`).
struct MacosPanelOverlay {
    window: Retained<NSWindow>,
    visible: bool,
}

impl MacosPanelOverlay {
    fn new(_name: &str) -> Result<Self, String> {
        let mtm = MainThreadMarker::new()
            .ok_or_else(|| "MacosPanelOverlay must be created on the main thread".to_string())?;
        let rect = CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(64.0, 64.0));
        let window = unsafe {
            NSWindow::initWithContentRect_styleMask_backing_defer(
                mtm.alloc::<NSWindow>(),
                rect,
                NSWindowStyleMask::Borderless,
                NSBackingStoreType::Buffered,
                false,
            )
        };
        window.setOpaque(false);
        let clear = NSColor::clearColor();
        window.setBackgroundColor(Some(&clear));
        window.setHasShadow(false);
        window.setIgnoresMouseEvents(true);
        window.setLevel(CG_STATUS_WINDOW_LEVEL);
        window.setCollectionBehavior(
            NSWindowCollectionBehavior::CanJoinAllSpaces
                | NSWindowCollectionBehavior::FullScreenAuxiliary
                | NSWindowCollectionBehavior::Stationary,
        );
        if let Some(view) = window.contentView() {
            view.setWantsLayer(true);
        }
        Ok(Self {
            window,
            visible: false,
        })
    }
}

impl OverlaySurface for MacosPanelOverlay {
    fn show_pixmap(&mut self, screen_x: i32, screen_y: i32, pixmap: &Pixmap) {
        // Recover the exact active-display DPI scale directly from the rendered wheel pixmap
        // so mixed-DPI multi-monitor setups (e.g., 2x Retina + 1x external) map 1:1 with zero drift!
        let scale = (pixmap.width() as f64
            / orbitz_core::fsm::WHEEL_SURFACE_LOGICAL_SIZE as f64)
            .clamp(1.0, 3.0);
        let primary_bounds_pts = unsafe { CGDisplayBounds(CGMainDisplayID()) };
        let primary_h_pts = primary_bounds_pts.size.height;

        // Convert physical-pixel top-left coordinates back into AppKit logical bottom-left points
        let logical_x = screen_x as f64 / scale;
        let logical_y_top = screen_y as f64 / scale;
        let logical_w = pixmap.width() as f64 / scale;
        let logical_h = pixmap.height() as f64 / scale;
        let origin_y = primary_h_pts - (logical_y_top + logical_h);

        let frame = CGRect::new(
            CGPoint::new(logical_x, origin_y),
            CGSize::new(logical_w, logical_h),
        );
        self.window.setFrame_display(frame, false);

        // Upload premultiplied RGBA8888 directly to CALayer.contents via CGImage (zero swizzle!)
        let owned = Box::new(pixmap.data().to_vec());
        let data_ptr = owned.as_ptr() as *const c_void;
        let byte_len = owned.len();
        let info_ptr = Box::into_raw(owned) as *mut c_void;

        unsafe {
            let space = CGColorSpaceCreateDeviceRGB();
            let provider = CGDataProviderCreateWithData(
                info_ptr,
                data_ptr,
                byte_len,
                Some(release_boxed_rgba),
            );
            let cg_img = CGImageCreate(
                pixmap.width() as usize,
                pixmap.height() as usize,
                8,
                32,
                pixmap.width() as usize * 4,
                space,
                CG_BITMAP_INFO_RGBA_PREMUL,
                provider,
                ptr::null(),
                true,
                0,
            );
            if !cg_img.is_null() {
                if let Some(view) = self.window.contentView()
                    && let Some(layer) = view.layer()
                {
                    let _: () = msg_send![&*layer, setContentsScale: scale];
                    let _: () = msg_send![&*layer, setContents: cg_img as *const AnyObject];
                }
                CGImageRelease(cg_img);
            }
            if !provider.is_null() {
                CGDataProviderRelease(provider);
            } else {
                let _ = Box::from_raw(info_ptr as *mut Vec<u8>);
            }
            if !space.is_null() {
                CGColorSpaceRelease(space);
            }
        }

        if !self.visible {
            self.window.orderFrontRegardless();
            self.visible = true;
        }
    }

    fn hide(&mut self) {
        if self.visible {
            self.window.orderOut(None);
            self.visible = false;
        }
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
    send_cg_hotkey_chord(keys);
}

pub(crate) fn lock_workstation() {
    let _ = std::process::Command::new("pmset")
        .arg("displaysleepnow")
        .spawn();
}

pub(crate) fn read_clipboard_text() -> Option<String> {
    let out = std::process::Command::new("pbpaste").output().ok()?;
    let s = String::from_utf8_lossy(&out.stdout).to_string();
    if s.is_empty() { None } else { Some(s) }
}

pub(crate) fn write_clipboard_text(text: &str) -> bool {
    use std::io::Write;
    if let Ok(mut child) = std::process::Command::new("pbcopy")
        .stdin(std::process::Stdio::piped())
        .spawn()
    {
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(text.as_bytes());
        }
        return child.wait().map(|s| s.success()).unwrap_or(false);
    }
    false
}

pub(crate) fn is_start_at_login_enabled() -> bool {
    if let Ok(home) = std::env::var("HOME") {
        std::path::PathBuf::from(home)
            .join("Library/LaunchAgents/dev.orbitz.app.plist")
            .exists()
    } else {
        false
    }
}

pub(crate) fn sync_start_at_login(enabled: bool) -> Result<(), String> {
    let home = std::env::var("HOME").map_err(|_| "HOME environment variable not set".to_string())?;
    let agents_dir = std::path::PathBuf::from(home).join("Library/LaunchAgents");
    let plist_path = agents_dir.join("dev.orbitz.app.plist");
    if enabled {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        std::fs::create_dir_all(&agents_dir).map_err(|e| e.to_string())?;
        let escaped = exe
            .to_string_lossy()
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;");
        let plist = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>Label</key>
    <string>dev.orbitz.app</string>
    <key>ProgramArguments</key>
    <array>
        <string>{escaped}</string>
        <string>--background</string>
    </array>
    <key>RunAtLoad</key>
    <true/>
</dict>
</plist>
"#
        );
        std::fs::write(&plist_path, plist).map_err(|e| e.to_string())?;
    } else if plist_path.exists() {
        let _ = std::fs::remove_file(&plist_path);
    }
    Ok(())
}
