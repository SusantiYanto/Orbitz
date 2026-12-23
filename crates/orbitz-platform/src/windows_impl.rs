#![cfg(target_os = "windows")]

use crate::{HookConfig, OverlaySurface, PlatformInputEvent, PopupSurface, PopupWindowEvent};
use crossbeam_channel::{Receiver, Sender, unbounded};
use orbitz_core::{MonitorRect, Point2D, TriggerSpec};
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::thread;
use tiny_skia::Pixmap;
use windows::Win32::Foundation::{
    COLORREF, CloseHandle, HANDLE, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM,
};
use windows::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION,
    CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC,
    GetMonitorInfoW, HBITMAP, HDC, HGDIOBJ, HMONITOR, MONITOR_DEFAULTTOPRIMARY,
    MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint, ReleaseDC, SelectObject,
};
use windows::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::{SETPROCESSWORKINGSETSIZEEX_FLAGS, SetProcessWorkingSetSizeEx};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE, REG_SZ, RegCloseKey, RegDeleteValueW, RegOpenKeyExW,
    RegSetValueExW,
};
use windows::Win32::System::Threading::{
    CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, CreateWaitableTimerExW, GetCurrentProcess, INFINITE,
    SetWaitableTimer, WaitForSingleObject,
};
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForMonitor, MDT_EFFECTIVE_DPI,
    SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY,
    KEYEVENTF_KEYUP, SendInput, VIRTUAL_KEY, VK_CONTROL, VK_ESCAPE, VK_LCONTROL, VK_LMENU,
    VK_LSHIFT, VK_LWIN, VK_MBUTTON, VK_MENU, VK_RCONTROL, VK_RMENU, VK_RSHIFT, VK_RWIN, VK_SHIFT,
    VK_XBUTTON1, VK_XBUTTON2,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetCursorPos,
    GetMessageW, HHOOK, KBDLLHOOKSTRUCT, LLKHF_INJECTED, LLMHF_INJECTED, MSG, MSLLHOOKSTRUCT,
    PM_REMOVE, PeekMessageW, RegisterClassW, SW_HIDE, SW_SHOW, SW_SHOWNOACTIVATE,
    SetForegroundWindow, SetWindowsHookExW, ShowWindow, TranslateMessage, ULW_ALPHA,
    UpdateLayeredWindow, WH_KEYBOARD_LL, WH_MOUSE_LL, WM_ACTIVATE, WM_KEYDOWN, WM_KEYUP,
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONDOWN, WM_MBUTTONUP, WM_MOUSEMOVE, WM_RBUTTONDOWN,
    WM_SYSKEYDOWN, WM_SYSKEYUP, WM_XBUTTONDOWN, WM_XBUTTONUP, WNDCLASSW, WS_EX_LAYERED,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};
use windows::core::{PCWSTR, w};

struct HookSharedState {
    tx: Sender<PlatformInputEvent>,
    cfg: HookConfig,
    wheel_trigger_held: bool,
    held_mouse_vk: Option<VIRTUAL_KEY>,
    held_kbd_vk: Option<u32>,
    held_kbd_has_mod: bool,
}

static HOOK_STATE: OnceLock<Mutex<HookSharedState>> = OnceLock::new();
static OVERLAY_CLASS_REGISTERED: OnceLock<()> = OnceLock::new();
static POPUP_CLASS_REGISTERED: OnceLock<()> = OnceLock::new();
static POPUP_TX: OnceLock<Mutex<Option<Sender<PopupWindowEvent>>>> = OnceLock::new();
/// Lock-free hot-path guards: while false, `WM_MOUSEMOVE` & normal clicks touch ZERO locks/channels!
static WHEEL_ACTIVE: AtomicBool = AtomicBool::new(false);
static SWALLOW_CLICKS: AtomicBool = AtomicBool::new(false);

pub struct WindowsRuntime {
    hi_res_timer: Option<HANDLE>,
}

impl WindowsRuntime {
    pub fn init(hook_cfg: HookConfig) -> Result<(Self, Receiver<PlatformInputEvent>), String> {
        unsafe {
            let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        }

        let (tx, rx) = unbounded::<PlatformInputEvent>();
        if let Some(lock) = HOOK_STATE.get() {
            if let Ok(mut guard) = lock.lock() {
                guard.tx = tx;
                guard.cfg = hook_cfg;
                guard.wheel_trigger_held = false;
                guard.held_mouse_vk = None;
                guard.held_kbd_vk = None;
                guard.held_kbd_has_mod = false;
            }
        } else {
            let _ = HOOK_STATE.set(Mutex::new(HookSharedState {
                tx,
                cfg: hook_cfg,
                wheel_trigger_held: false,
                held_mouse_vk: None,
                held_kbd_vk: None,
                held_kbd_has_mod: false,
            }));
            spawn_hook_thread();
        }

        register_overlay_class()?;
        // High-resolution waitable timer (Win10 1803+/Win11): 0.5ms accurate frame pacing
        // without changing global system timer resolution or draining battery when idle!
        let hi_res_timer = unsafe {
            CreateWaitableTimerExW(
                None,
                PCWSTR::null(),
                CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
                0x001F_0003, // TIMER_ALL_ACCESS
            )
            .ok()
        };
        Ok((Self { hi_res_timer }, rx))
    }

    pub fn update_hook_config(&self, cfg: HookConfig) {
        if let Some(lock) = HOOK_STATE.get()
            && let Ok(mut guard) = lock.lock()
        {
            let paused = cfg.paused;
            guard.cfg = cfg;
            guard.wheel_trigger_held = false;
            guard.held_mouse_vk = None;
            guard.held_kbd_vk = None;
            guard.held_kbd_has_mod = false;
            if paused {
                WHEEL_ACTIVE.store(false, Ordering::Relaxed);
                SWALLOW_CLICKS.store(false, Ordering::Relaxed);
            }
        }
    }

    pub fn set_wheel_state(&self, active: bool, swallow_clicks: bool) {
        WHEEL_ACTIVE.store(active, Ordering::Relaxed);
        SWALLOW_CLICKS.store(active && swallow_clicks, Ordering::Relaxed);
    }

    pub fn create_overlay(&self, _name: &str) -> Result<Box<dyn OverlaySurface>, String> {
        let overlay = Win32LayeredOverlay::new()?;
        Ok(Box::new(overlay))
    }

    pub fn create_tray_popup(&self) -> Result<Box<dyn PopupSurface>, String> {
        let popup = Win32LayeredPopup::new()?;
        Ok(Box::new(popup))
    }

    pub fn pump_events(&self) {
        unsafe {
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, HWND::default(), 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }

    pub fn cursor_position(&self) -> Point2D {
        get_cursor_pos_win32()
    }

    pub fn monitor_at_point(&self, pt: Point2D) -> MonitorRect {
        monitor_rect_from_point(pt)
    }

    pub fn primary_monitor(&self) -> MonitorRect {
        unsafe {
            let hmon = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
            monitor_info_to_rect(hmon)
        }
    }

    pub fn send_hotkey_chord(&self, keys: &[String]) {
        let owned = keys.to_vec();
        thread::spawn(move || {
            let needs_alt = owned
                .iter()
                .any(|k| matches!(k.trim().to_ascii_lowercase().as_str(), "alt" | "option"));
            if !needs_alt {
                // Wait briefly for Alt (from `Alt+Q` trigger) to lift so `Win+Shift+S` & `Win+.` fire cleanly!
                for _ in 0..20 {
                    if !is_vk_down(VK_MENU) {
                        break;
                    }
                    thread::sleep(std::time::Duration::from_millis(10));
                }
            }
            send_key_chord_win32(&owned);
        });
    }

    pub fn trim_idle_memory(&self) {
        unsafe {
            let _ = SetProcessWorkingSetSizeEx(
                GetCurrentProcess(),
                usize::MAX,
                usize::MAX,
                SETPROCESSWORKINGSETSIZEEX_FLAGS(0),
            );
        }
    }

    pub fn sleep_high_res(&self, dur: std::time::Duration) {
        if dur.is_zero() {
            return;
        }
        if let Some(timer) = self.hi_res_timer {
            let due_100ns = -((dur.as_nanos() / 100).max(1) as i64);
            unsafe {
                if SetWaitableTimer(timer, &due_100ns, 0, None, None, false).is_ok() {
                    let _ = WaitForSingleObject(timer, INFINITE);
                    return;
                }
            }
        }
        thread::sleep(dur);
    }
}

impl Drop for WindowsRuntime {
    fn drop(&mut self) {
        if let Some(timer) = self.hi_res_timer.take() {
            unsafe {
                let _ = CloseHandle(timer);
            }
        }
    }
}

fn spawn_hook_thread() {
    let _ = thread::Builder::new()
        .name("orbitz-win32-hooks".to_string())
        .spawn(|| unsafe {
            let hmod: HINSTANCE = GetModuleHandleW(PCWSTR::null())
                .map(|m| m.into())
                .unwrap_or_default();
            let _mouse_hook = SetWindowsHookExW(WH_MOUSE_LL, Some(low_level_mouse_proc), hmod, 0);
            let _kbd_hook = SetWindowsHookExW(WH_KEYBOARD_LL, Some(low_level_kbd_proc), hmod, 0);
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, HWND::default(), 0, 0).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        });
}

fn get_cursor_pos_win32() -> Point2D {
    unsafe {
        let mut pt = POINT::default();
        if GetCursorPos(&mut pt).is_ok() {
            Point2D::new(pt.x as f32, pt.y as f32)
        } else {
            Point2D::default()
        }
    }
}

fn monitor_rect_from_point(pt: Point2D) -> MonitorRect {
    unsafe {
        let hmon = MonitorFromPoint(
            POINT {
                x: pt.x.round() as i32,
                y: pt.y.round() as i32,
            },
            MONITOR_DEFAULTTONEAREST,
        );
        monitor_info_to_rect(hmon)
    }
}

unsafe fn monitor_info_to_rect(hmon: HMONITOR) -> MonitorRect {
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let mut dpi_x = 96u32;
    let mut dpi_y = 96u32;
    let _ = unsafe { GetDpiForMonitor(hmon, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y) };
    let scale_x100 = ((dpi_x as f32 / 96.0) * 100.0).round() as u32;

    if unsafe { GetMonitorInfoW(hmon, &mut info).as_bool() } {
        let r: RECT = info.rcMonitor;
        MonitorRect {
            x: r.left,
            y: r.top,
            width: r.right - r.left,
            height: r.bottom - r.top,
            scale_factor_x100: scale_x100.max(100),
        }
    } else {
        MonitorRect::default()
    }
}

fn is_mouse_trigger_match(
    trigger: &TriggerSpec,
    msg: u32,
    mouse_data: u32,
) -> Option<(bool, VIRTUAL_KEY)> {
    let xbutton = ((mouse_data >> 16) & 0xFFFF) as u16;
    match trigger {
        TriggerSpec::Mouse4 => match msg {
            WM_XBUTTONDOWN if xbutton == 1 => Some((true, VK_XBUTTON1)),
            WM_XBUTTONUP if xbutton == 1 => Some((false, VK_XBUTTON1)),
            _ => None,
        },
        TriggerSpec::Mouse5 => match msg {
            WM_XBUTTONDOWN if xbutton == 2 => Some((true, VK_XBUTTON2)),
            WM_XBUTTONUP if xbutton == 2 => Some((false, VK_XBUTTON2)),
            _ => None,
        },
        TriggerSpec::MouseMiddle => match msg {
            WM_MBUTTONDOWN => Some((true, VK_MBUTTON)),
            WM_MBUTTONUP => Some((false, VK_MBUTTON)),
            _ => None,
        },
        TriggerSpec::KeyChord { .. } => None,
    }
}

unsafe extern "system" fn low_level_mouse_proc(
    code: i32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if code >= 0 {
        let msg = wparam.0 as u32;
        let active = WHEEL_ACTIVE.load(Ordering::Relaxed);

        // Ultra-fast idle short-circuit: on 1000Hz–8000Hz gaming mice, normal cursor motion
        // and left/right clicks bypass ALL mutexes and channels completely!
        if !active && matches!(msg, WM_MOUSEMOVE | WM_LBUTTONDOWN | WM_RBUTTONDOWN) {
            return unsafe { CallNextHookEx(HHOOK::default(), code, wparam, lparam) };
        }

        let info = unsafe { &*(lparam.0 as *const MSLLHOOKSTRUCT) };
        if (info.flags & LLMHF_INJECTED) != 0 {
            return unsafe { CallNextHookEx(HHOOK::default(), code, wparam, lparam) };
        }
        let cursor = Point2D::new(info.pt.x as f32, info.pt.y as f32);

        if let Some(lock) = HOOK_STATE.get()
            && let Ok(mut guard) = lock.try_lock()
            && !guard.cfg.paused
        {
            // Self-heal if Windows dropped a mouse-up over an elevated (Admin/UAC) window!
            if guard.wheel_trigger_held
                && let Some(held_vk) = guard.held_mouse_vk
                && !is_vk_down(held_vk)
            {
                guard.wheel_trigger_held = false;
                guard.held_mouse_vk = None;
                let _ = guard
                    .tx
                    .try_send(PlatformInputEvent::WheelTriggerReleased { cursor });
            }

            let trigger_match =
                is_mouse_trigger_match(&guard.cfg.primary_trigger, msg, info.mouseData).or_else(
                    || is_mouse_trigger_match(&guard.cfg.fallback_trigger, msg, info.mouseData),
                );

            if let Some((pressed, btn_vk)) = trigger_match {
                if pressed && !guard.wheel_trigger_held {
                    guard.wheel_trigger_held = true;
                    guard.held_mouse_vk = Some(btn_vk);
                    WHEEL_ACTIVE.store(true, Ordering::Relaxed);
                    let monitor = monitor_rect_from_point(cursor);
                    let _ = guard
                        .tx
                        .try_send(PlatformInputEvent::WheelTriggerPressed { cursor, monitor });
                } else if !pressed && guard.wheel_trigger_held {
                    guard.wheel_trigger_held = false;
                    guard.held_mouse_vk = None;
                    let _ = guard
                        .tx
                        .try_send(PlatformInputEvent::WheelTriggerReleased { cursor });
                }
                // Swallow Mouse4/Mouse5 when bound to Orbitz so browsers don't navigate Back/Forward!
                return LRESULT(1);
            }

            if active || guard.wheel_trigger_held {
                match msg {
                    WM_MOUSEMOVE => {
                        let _ = guard
                            .tx
                            .try_send(PlatformInputEvent::PointerMoved { cursor });
                    }
                    WM_LBUTTONDOWN => {
                        let _ = guard
                            .tx
                            .try_send(PlatformInputEvent::LeftClicked { cursor });
                        if active || SWALLOW_CLICKS.load(Ordering::Relaxed) {
                            return LRESULT(1);
                        }
                    }
                    WM_RBUTTONDOWN => {
                        guard.wheel_trigger_held = false;
                        guard.held_mouse_vk = None;
                        guard.held_kbd_vk = None;
                        guard.held_kbd_has_mod = false;
                        let _ = guard.tx.try_send(PlatformInputEvent::CancelPressed);
                        if active || SWALLOW_CLICKS.load(Ordering::Relaxed) {
                            return LRESULT(1);
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    unsafe { CallNextHookEx(HHOOK::default(), code, wparam, lparam) }
}

fn is_vk_down(vk: VIRTUAL_KEY) -> bool {
    unsafe { (GetAsyncKeyState(vk.0 as i32) as u16 & 0x8000) != 0 }
}

fn is_win_down() -> bool {
    is_vk_down(VK_LWIN) || is_vk_down(VK_RWIN)
}

fn is_modifier_vk(vk_code: u32) -> bool {
    matches!(
        VIRTUAL_KEY(vk_code as u16),
        VK_MENU
            | VK_LMENU
            | VK_RMENU
            | VK_CONTROL
            | VK_LCONTROL
            | VK_RCONTROL
            | VK_SHIFT
            | VK_LSHIFT
            | VK_RSHIFT
            | VK_LWIN
            | VK_RWIN
    )
}

fn key_chord_matches(spec: &TriggerSpec, vk_code: u32) -> Option<bool> {
    let TriggerSpec::KeyChord {
        ctrl,
        alt,
        shift,
        meta,
        key,
    } = spec
    else {
        return None;
    };
    let expected_vk = parse_vk_name(key)?;
    if expected_vk.0 as u32 != vk_code {
        return None;
    }
    if is_vk_down(VK_CONTROL) == *ctrl
        && is_vk_down(VK_MENU) == *alt
        && is_vk_down(VK_SHIFT) == *shift
        && is_win_down() == *meta
    {
        Some(*ctrl || *alt || *shift || *meta)
    } else {
        None
    }
}

unsafe extern "system" fn low_level_kbd_proc(
    code: i32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if code >= 0 {
        let info = unsafe { &*(lparam.0 as *const KBDLLHOOKSTRUCT) };
        // Ignore synthetic/injected keystrokes (e.g., Orbitz's own `SendInput` hotkey chords!)
        if (info.flags.0 & LLKHF_INJECTED.0) != 0 {
            return unsafe { CallNextHookEx(HHOOK::default(), code, wparam, lparam) };
        }
        let msg = wparam.0 as u32;
        let is_down = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
        let is_up = msg == WM_KEYUP || msg == WM_SYSKEYUP;

        if let Some(lock) = HOOK_STATE.get()
            && let Ok(mut guard) = lock.try_lock()
            && !guard.cfg.paused
        {
            if is_down
                && info.vkCode == VK_ESCAPE.0 as u32
                && WHEEL_ACTIVE.load(Ordering::Relaxed)
            {
                guard.wheel_trigger_held = false;
                guard.held_mouse_vk = None;
                guard.held_kbd_vk = None;
                guard.held_kbd_has_mod = false;
                let _ = guard.tx.try_send(PlatformInputEvent::CancelPressed);
                return LRESULT(1);
            }

            // Self-heal if Windows dropped a WM_KEYUP (e.g., UAC/elevated window or Win+L lock screen)
            if guard.wheel_trigger_held
                && let Some(held_vk) = guard.held_kbd_vk
                && !is_vk_down(VIRTUAL_KEY(held_vk as u16))
            {
                guard.wheel_trigger_held = false;
                guard.held_kbd_vk = None;
                guard.held_kbd_has_mod = false;
            }

            // Swallow OS key-repeat while the keyboard wheel trigger is held (no `qqqq` spam!)
            if is_down && guard.wheel_trigger_held && guard.held_kbd_vk == Some(info.vkCode) {
                return LRESULT(1);
            }

            let matched_has_mod = key_chord_matches(&guard.cfg.primary_trigger, info.vkCode)
                .or_else(|| key_chord_matches(&guard.cfg.fallback_trigger, info.vkCode));

            if is_down
                && let Some(has_mod) = matched_has_mod
                && !guard.wheel_trigger_held
            {
                guard.wheel_trigger_held = true;
                guard.held_kbd_vk = Some(info.vkCode);
                guard.held_kbd_has_mod = has_mod;
                WHEEL_ACTIVE.store(true, Ordering::Relaxed);
                let cursor = get_cursor_pos_win32();
                let monitor = monitor_rect_from_point(cursor);
                let _ = guard
                    .tx
                    .try_send(PlatformInputEvent::WheelTriggerPressed { cursor, monitor });
                return LRESULT(1);
            } else if is_up && guard.wheel_trigger_held && guard.held_kbd_vk.is_some() {
                // Release cleanly whether the letter key OR its modifier (when chord uses one) lifts first!
                let key_lifted = guard.held_kbd_vk == Some(info.vkCode);
                let mod_lifted = guard.held_kbd_has_mod && is_modifier_vk(info.vkCode);
                if key_lifted || mod_lifted {
                    guard.wheel_trigger_held = false;
                    guard.held_kbd_vk = None;
                    guard.held_kbd_has_mod = false;
                    let cursor = get_cursor_pos_win32();
                    let _ = guard
                        .tx
                        .try_send(PlatformInputEvent::WheelTriggerReleased { cursor });
                    if key_lifted {
                        return LRESULT(1);
                    }
                }
            }
        }
    }
    unsafe { CallNextHookEx(HHOOK::default(), code, wparam, lparam) }
}

fn parse_vk_name(name: &str) -> Option<VIRTUAL_KEY> {
    let up = name.trim().to_ascii_uppercase();
    if up.len() == 1 {
        let ch = up.as_bytes()[0];
        if ch.is_ascii_alphanumeric() {
            return Some(VIRTUAL_KEY(ch as u16));
        }
    }
    match up.as_str() {
        "CTRL" | "CONTROL" => Some(VK_CONTROL),
        "ALT" | "OPTION" => Some(VK_MENU),
        "SHIFT" => Some(VK_SHIFT),
        "WIN" | "META" | "SUPER" | "CMD" => Some(VK_LWIN),
        "SPACE" => Some(VIRTUAL_KEY(0x20)),
        "ENTER" | "RETURN" => Some(VIRTUAL_KEY(0x0D)),
        "TAB" => Some(VIRTUAL_KEY(0x09)),
        "ESC" | "ESCAPE" => Some(VK_ESCAPE),
        "UP" => Some(VIRTUAL_KEY(0x26)),
        "DOWN" => Some(VIRTUAL_KEY(0x28)),
        "LEFT" => Some(VIRTUAL_KEY(0x25)),
        "RIGHT" => Some(VIRTUAL_KEY(0x27)),
        "." | "PERIOD" | "DOT" => Some(VIRTUAL_KEY(0xBE)),
        "," | "COMMA" => Some(VIRTUAL_KEY(0xBC)),
        "-" | "MINUS" => Some(VIRTUAL_KEY(0xBD)),
        "=" | "EQUALS" | "PLUS" => Some(VIRTUAL_KEY(0xBB)),
        "/" | "SLASH" => Some(VIRTUAL_KEY(0xBF)),
        "`" | "BACKQUOTE" | "TILDE" => Some(VIRTUAL_KEY(0xC0)),
        ";" | "SEMICOLON" => Some(VIRTUAL_KEY(0xBA)),
        "[" | "LBRACKET" => Some(VIRTUAL_KEY(0xDB)),
        "]" | "RBRACKET" => Some(VIRTUAL_KEY(0xDD)),
        "BACKSPACE" => Some(VIRTUAL_KEY(0x08)),
        "DELETE" | "DEL" => Some(VIRTUAL_KEY(0x2E)),
        "F1" => Some(VIRTUAL_KEY(0x70)),
        "F2" => Some(VIRTUAL_KEY(0x71)),
        "F3" => Some(VIRTUAL_KEY(0x72)),
        "F4" => Some(VIRTUAL_KEY(0x73)),
        "F5" => Some(VIRTUAL_KEY(0x74)),
        "F6" => Some(VIRTUAL_KEY(0x75)),
        "F7" => Some(VIRTUAL_KEY(0x76)),
        "F8" => Some(VIRTUAL_KEY(0x77)),
        "F9" => Some(VIRTUAL_KEY(0x78)),
        "F10" => Some(VIRTUAL_KEY(0x79)),
        "F11" => Some(VIRTUAL_KEY(0x7A)),
        "F12" => Some(VIRTUAL_KEY(0x7B)),
        _ => None,
    }
}

fn is_extended_vk(vk: VIRTUAL_KEY) -> bool {
    matches!(vk.0, 0x25..=0x28 | 0x2E | 0x5B | 0x5C)
}

fn send_key_chord_win32(keys: &[String]) {
    let vks: Vec<VIRTUAL_KEY> = keys.iter().filter_map(|k| parse_vk_name(k)).collect();
    if vks.is_empty() {
        return;
    }
    let mut inputs = Vec::with_capacity(vks.len() * 2);
    for &vk in &vks {
        let flags = if is_extended_vk(vk) {
            KEYEVENTF_EXTENDEDKEY
        } else {
            Default::default()
        };
        inputs.push(INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    dwFlags: flags,
                    ..Default::default()
                },
            },
        });
    }
    for &vk in vks.iter().rev() {
        let mut flags = KEYEVENTF_KEYUP;
        if is_extended_vk(vk) {
            flags |= KEYEVENTF_EXTENDEDKEY;
        }
        inputs.push(INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    dwFlags: flags,
                    ..Default::default()
                },
            },
        });
    }
    unsafe {
        let _ = SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
    }
}

fn register_overlay_class() -> Result<(), String> {
    if OVERLAY_CLASS_REGISTERED.get().is_some() {
        return Ok(());
    }
    unsafe {
        let hmod: HINSTANCE = GetModuleHandleW(PCWSTR::null())
            .map(|m| m.into())
            .unwrap_or_default();
        let wc = WNDCLASSW {
            lpfnWndProc: Some(overlay_wnd_proc),
            hInstance: hmod,
            lpszClassName: w!("OrbitzLayeredOverlay"),
            ..Default::default()
        };
        let atom = RegisterClassW(&wc);
        if atom == 0 {
            return Err("Failed to register OrbitzLayeredOverlay window class".to_string());
        }
    }
    let _ = OVERLAY_CLASS_REGISTERED.set(());
    Ok(())
}

unsafe extern "system" fn overlay_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

struct CachedDib {
    mem_dc: HDC,
    hbitmap: HBITMAP,
    old_obj: HGDIOBJ,
    bits: *mut u8,
    width: i32,
    height: i32,
}

impl CachedDib {
    fn create(screen_dc: HDC, width: i32, height: i32) -> Option<Self> {
        unsafe {
            let mem_dc = CreateCompatibleDC(screen_dc);
            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: width,
                    biHeight: -height, // top-down DIB
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits: *mut c_void = std::ptr::null_mut();
            let Ok(hbitmap) = CreateDIBSection(mem_dc, &bmi, DIB_RGB_COLORS, &mut bits, None, 0)
            else {
                let _ = DeleteDC(mem_dc);
                return None;
            };
            if bits.is_null() {
                let _ = DeleteObject(hbitmap);
                let _ = DeleteDC(mem_dc);
                return None;
            }
            let old_obj = SelectObject(mem_dc, hbitmap);
            Some(Self {
                mem_dc,
                hbitmap,
                old_obj,
                bits: bits as *mut u8,
                width,
                height,
            })
        }
    }
}

impl Drop for CachedDib {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.mem_dc, self.old_obj);
            let _ = DeleteObject(self.hbitmap);
            let _ = DeleteDC(self.mem_dc);
        }
    }
}

/// Ultra-lightweight Win32 `UpdateLayeredWindow` overlay with a cached DIB section:
/// ZERO heap allocations & ZERO GDI kernel allocations per animation frame,
/// and 100% buffer reclamation immediately on `hide()`.
struct Win32LayeredOverlay {
    hwnd: HWND,
    visible: bool,
    dib: Option<CachedDib>,
}

impl Win32LayeredOverlay {
    fn new() -> Result<Self, String> {
        unsafe {
            let hmod: HINSTANCE = GetModuleHandleW(PCWSTR::null())
                .map(|m| m.into())
                .unwrap_or_default();
            let ex_style = WS_EX_LAYERED
                | WS_EX_TRANSPARENT
                | WS_EX_TOPMOST
                | WS_EX_NOACTIVATE
                | WS_EX_TOOLWINDOW;
            let hwnd = CreateWindowExW(
                ex_style,
                w!("OrbitzLayeredOverlay"),
                w!("Orbitz"),
                WS_POPUP,
                0,
                0,
                64,
                64,
                HWND::default(),
                None,
                hmod,
                None,
            )
            .map_err(|e| format!("CreateWindowExW failed: {e}"))?;
            Ok(Self {
                hwnd,
                visible: false,
                dib: None,
            })
        }
    }
}

impl OverlaySurface for Win32LayeredOverlay {
    fn show_pixmap(&mut self, screen_x: i32, screen_y: i32, pixmap: &Pixmap) {
        let w = pixmap.width() as i32;
        let h = pixmap.height() as i32;

        unsafe {
            let screen_dc = GetDC(HWND::default());

            // Reuse cached DIB across 144 FPS frames; only reallocate if dimensions change.
            let needs_new = self
                .dib
                .as_ref()
                .map(|d| d.width != w || d.height != h)
                .unwrap_or(true);
            if needs_new {
                self.dib = CachedDib::create(screen_dc, w, h);
            }

            if let Some(dib) = self.dib.as_ref() {
                // Direct zero-allocation premultiplied RGBA -> BGRA copy straight into DIB memory!
                let src = pixmap.data();
                let dst = std::slice::from_raw_parts_mut(dib.bits, src.len());
                let (dst_px, _) = dst.as_chunks_mut::<4>();
                let (src_px, _) = src.as_chunks::<4>();
                for (d, s) in dst_px.iter_mut().zip(src_px.iter()) {
                    d[0] = s[2]; // B
                    d[1] = s[1]; // G
                    d[2] = s[0]; // R
                    d[3] = s[3]; // A
                }

                let dst_pt = POINT {
                    x: screen_x,
                    y: screen_y,
                };
                let size = SIZE { cx: w, cy: h };
                let src_pt = POINT { x: 0, y: 0 };
                let blend = BLENDFUNCTION {
                    BlendOp: AC_SRC_OVER as u8,
                    BlendFlags: 0,
                    SourceConstantAlpha: 255,
                    AlphaFormat: AC_SRC_ALPHA as u8,
                };

                if !self.visible {
                    let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
                    self.visible = true;
                }
                let _ = UpdateLayeredWindow(
                    self.hwnd,
                    screen_dc,
                    Some(&dst_pt),
                    Some(&size),
                    dib.mem_dc,
                    Some(&src_pt),
                    COLORREF(0),
                    Some(&blend),
                    ULW_ALPHA,
                );
            }

            let _ = ReleaseDC(HWND::default(), screen_dc);
        }
    }

    fn hide(&mut self) {
        if self.visible {
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_HIDE);
            }
            self.visible = false;
        }
        // Release DIB memory immediately when hidden to enforce Zero-Window Idle RAM budget!
        self.dib = None;
    }

    fn is_visible(&self) -> bool {
        self.visible
    }
}

impl Drop for Win32LayeredOverlay {
    fn drop(&mut self) {
        self.dib = None;
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

fn register_popup_class() -> Result<(), String> {
    if POPUP_CLASS_REGISTERED.get().is_some() {
        return Ok(());
    }
    unsafe {
        let hmod: HINSTANCE = GetModuleHandleW(PCWSTR::null())
            .map(|m| m.into())
            .unwrap_or_default();
        let wc = WNDCLASSW {
            lpfnWndProc: Some(popup_wnd_proc),
            hInstance: hmod,
            lpszClassName: w!("OrbitzTaskbarPopup"),
            ..Default::default()
        };
        let atom = RegisterClassW(&wc);
        if atom == 0 {
            return Err("Failed to register OrbitzTaskbarPopup window class".to_string());
        }
    }
    let _ = POPUP_CLASS_REGISTERED.set(());
    Ok(())
}

unsafe extern "system" fn popup_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let send_ev = |ev: PopupWindowEvent| {
        if let Some(lock) = POPUP_TX.get()
            && let Ok(guard) = lock.lock()
            && let Some(tx) = guard.as_ref()
        {
            let _ = tx.try_send(ev);
        }
    };

    match msg {
        WM_MOUSEMOVE => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            send_ev(PopupWindowEvent::HoverMoved {
                local_px_x: x,
                local_px_y: y,
            });
            return LRESULT(0);
        }
        WM_LBUTTONUP => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            send_ev(PopupWindowEvent::LeftClicked {
                local_px_x: x,
                local_px_y: y,
            });
            return LRESULT(0);
        }
        WM_ACTIVATE if (wparam.0 & 0xFFFF) == 0 => {
            send_ev(PopupWindowEvent::Dismissed);
        }
        WM_KEYDOWN if wparam.0 == VK_ESCAPE.0 as usize => {
            send_ev(PopupWindowEvent::Dismissed);
            return LRESULT(0);
        }
        _ => {}
    }
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

/// Interactive, clickable, per-pixel-alpha Win32 layered taskbar popover.
/// Allocates its DIB ONLY while open and releases 100% of memory immediately on `hide()`.
struct Win32LayeredPopup {
    hwnd: HWND,
    visible: bool,
    dib: Option<CachedDib>,
    rx: Receiver<PopupWindowEvent>,
}

impl Win32LayeredPopup {
    fn new() -> Result<Self, String> {
        register_popup_class()?;
        let (tx, rx) = unbounded::<PopupWindowEvent>();
        let lock = POPUP_TX.get_or_init(|| Mutex::new(None));
        if let Ok(mut guard) = lock.lock() {
            *guard = Some(tx);
        }
        unsafe {
            let hmod: HINSTANCE = GetModuleHandleW(PCWSTR::null())
                .map(|m| m.into())
                .unwrap_or_default();
            let ex_style = WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW;
            let hwnd = CreateWindowExW(
                ex_style,
                w!("OrbitzTaskbarPopup"),
                w!("Orbitz Menu"),
                WS_POPUP,
                0,
                0,
                64,
                64,
                HWND::default(),
                None,
                hmod,
                None,
            )
            .map_err(|e| format!("CreateWindowExW popup failed: {e}"))?;
            Ok(Self {
                hwnd,
                visible: false,
                dib: None,
                rx,
            })
        }
    }

    fn present_pixmap(&mut self, screen_x: i32, screen_y: i32, pixmap: &Pixmap, activate: bool) {
        let w = pixmap.width() as i32;
        let h = pixmap.height() as i32;
        unsafe {
            let screen_dc = GetDC(HWND::default());
            let needs_new = self
                .dib
                .as_ref()
                .map(|d| d.width != w || d.height != h)
                .unwrap_or(true);
            if needs_new {
                self.dib = CachedDib::create(screen_dc, w, h);
            }
            if let Some(dib) = self.dib.as_ref() {
                let src = pixmap.data();
                let dst = std::slice::from_raw_parts_mut(dib.bits, src.len());
                let (dst_px, _) = dst.as_chunks_mut::<4>();
                let (src_px, _) = src.as_chunks::<4>();
                for (d, s) in dst_px.iter_mut().zip(src_px.iter()) {
                    d[0] = s[2];
                    d[1] = s[1];
                    d[2] = s[0];
                    d[3] = s[3];
                }

                let dst_pt = POINT {
                    x: screen_x,
                    y: screen_y,
                };
                let size = SIZE { cx: w, cy: h };
                let src_pt = POINT { x: 0, y: 0 };
                let blend = BLENDFUNCTION {
                    BlendOp: AC_SRC_OVER as u8,
                    BlendFlags: 0,
                    SourceConstantAlpha: 255,
                    AlphaFormat: AC_SRC_ALPHA as u8,
                };

                if activate || !self.visible {
                    let _ = ShowWindow(self.hwnd, SW_SHOW);
                    let _ = SetForegroundWindow(self.hwnd);
                    self.visible = true;
                }
                let _ = UpdateLayeredWindow(
                    self.hwnd,
                    screen_dc,
                    Some(&dst_pt),
                    Some(&size),
                    dib.mem_dc,
                    Some(&src_pt),
                    COLORREF(0),
                    Some(&blend),
                    ULW_ALPHA,
                );
            }
            let _ = ReleaseDC(HWND::default(), screen_dc);
        }
    }
}

impl PopupSurface for Win32LayeredPopup {
    fn show_pixmap(&mut self, screen_x: i32, screen_y: i32, pixmap: &Pixmap) {
        self.present_pixmap(screen_x, screen_y, pixmap, true);
    }

    fn update_pixmap(&mut self, screen_x: i32, screen_y: i32, pixmap: &Pixmap) {
        if self.visible {
            self.present_pixmap(screen_x, screen_y, pixmap, false);
        }
    }

    fn hide(&mut self) {
        if self.visible {
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_HIDE);
            }
            self.visible = false;
        }
        self.dib = None;
        while self.rx.try_recv().is_ok() {}
    }

    fn is_visible(&self) -> bool {
        self.visible
    }

    fn poll_event(&mut self) -> Option<PopupWindowEvent> {
        self.rx.try_recv().ok()
    }
}

impl Drop for Win32LayeredPopup {
    fn drop(&mut self) {
        self.dib = None;
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

pub(crate) fn attach_parent_console() {
    unsafe {
        let _ = AttachConsole(ATTACH_PARENT_PROCESS);
    }
}

pub(crate) fn sync_start_at_login(enabled: bool) -> Result<(), String> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;

    let mut hkey = HKEY::default();
    let status = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Run"),
            0,
            KEY_SET_VALUE,
            &mut hkey,
        )
    };
    if status.is_err() {
        return Err(format!("Failed to open HKCU Run registry key: {status:?}"));
    }

    let result = if enabled {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let quoted = format!("\"{}\"", exe.display());
        let wide: Vec<u16> = OsStr::new(&quoted)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        let bytes = unsafe {
            std::slice::from_raw_parts(wide.as_ptr() as *const u8, wide.len() * 2)
        };
        let st = unsafe { RegSetValueExW(hkey, w!("Orbitz"), 0, REG_SZ, Some(bytes)) };
        if st.is_ok() {
            Ok(())
        } else {
            Err(format!("Failed to write Orbitz autostart value: {st:?}"))
        }
    } else {
        let _ = unsafe { RegDeleteValueW(hkey, w!("Orbitz")) };
        Ok(())
    };

    unsafe {
        let _ = RegCloseKey(hkey);
    }
    result
}
