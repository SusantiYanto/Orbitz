#![cfg(target_os = "windows")]

use crate::{HookConfig, OverlaySurface, PlatformInputEvent, PopupSurface, PopupWindowEvent};
use crossbeam_channel::{Receiver, Sender, unbounded};
use orbitz_core::{MonitorRect, Point2D, TriggerSpec};
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::Duration;
use tiny_skia::Pixmap;
use windows::Win32::Foundation::{
    COLORREF, CloseHandle, HANDLE, HGLOBAL, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, SIZE,
    WPARAM,
};
use windows::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION,
    CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC,
    GetMonitorInfoW, HBITMAP, HDC, HGDIOBJ, HMONITOR, MONITOR_DEFAULTTOPRIMARY,
    MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint, ReleaseDC, SelectObject,
};
use windows::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, SetClipboardData,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::{
    GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock, SETPROCESSWORKINGSETSIZEEX_FLAGS,
    SetProcessWorkingSetSizeEx,
};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_SZ, RegCloseKey, RegDeleteValueW,
    RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
};
use windows::Win32::System::Shutdown::LockWorkStation;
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
    KEYEVENTF_KEYUP, MAPVK_VK_TO_VSC, MapVirtualKeyW, SendInput, TME_LEAVE, TRACKMOUSEEVENT,
    TrackMouseEvent, VIRTUAL_KEY, VK_CONTROL, VK_ESCAPE, VK_LCONTROL, VK_LMENU, VK_LSHIFT,
    VK_LWIN, VK_MBUTTON, VK_MEDIA_NEXT_TRACK, VK_MEDIA_PLAY_PAUSE, VK_MEDIA_PREV_TRACK, VK_MENU,
    VK_RCONTROL, VK_RMENU, VK_RSHIFT, VK_RWIN, VK_SHIFT, VK_VOLUME_DOWN, VK_VOLUME_MUTE,
    VK_VOLUME_UP, VK_XBUTTON1, VK_XBUTTON2,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, FindWindowW,
    GetCursorPos, GetMessageW, HHOOK, IDC_ARROW, IDC_HAND, KBDLLHOOKSTRUCT, LLKHF_INJECTED,
    LLMHF_INJECTED, LoadCursorW, MSG, MSLLHOOKSTRUCT, PM_REMOVE, PeekMessageW, RegisterClassW,
    SW_HIDE, SW_RESTORE, SW_SHOW, SW_SHOWNOACTIVATE, SetCursor, SetForegroundWindow,
    SetWindowsHookExW, ShowWindow, TranslateMessage, ULW_ALPHA, UpdateLayeredWindow,
    WH_KEYBOARD_LL, WH_MOUSE_LL, WM_ACTIVATE, WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MBUTTONDOWN, WM_MBUTTONUP, WM_MOUSEMOVE, WM_RBUTTONDOWN, WM_RBUTTONUP,
    WM_SETCURSOR, WM_SYSKEYDOWN, WM_SYSKEYUP, WM_XBUTTONDOWN, WM_XBUTTONUP, WNDCLASSW,
    WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};
use windows::core::{PCWSTR, w};

const WM_MOUSELEAVE_MSG: u32 = 0x02A3;

const MOD_CTRL: u8 = 1 << 0;
const MOD_ALT: u8 = 1 << 1;
const MOD_SHIFT: u8 = 1 << 2;
const MOD_META: u8 = 1 << 3;

struct HookSharedState {
    tx: Sender<PlatformInputEvent>,
    cfg: HookConfig,
    wheel_trigger_held: bool,
    held_kbd_vk: Option<u32>,
    held_kbd_mods: u8,
    /// Continues swallowing key-repeat & key-up of the chord's trigger key even if the user
    /// releases the modifier (`Alt`/`Ctrl`) or cancels (`Esc`/`Right-Click`) before lifting the key!
    swallow_kbd_vk_until_up: Option<u32>,
}

static HOOK_STATE: OnceLock<Mutex<HookSharedState>> = OnceLock::new();
static OVERLAY_CLASS_REGISTERED: OnceLock<()> = OnceLock::new();
static POPUP_CLASS_REGISTERED: OnceLock<()> = OnceLock::new();
static POPUP_TX: OnceLock<Mutex<Option<Sender<PopupWindowEvent>>>> = OnceLock::new();
static POPUP_HAND_CURSOR: AtomicBool = AtomicBool::new(false);
static POPUP_TRACKING_LEAVE: AtomicBool = AtomicBool::new(false);
static POPUP_LBTN_DOWN_INSIDE: AtomicBool = AtomicBool::new(false);

/// Lock-free hot-path guards: while false, `WM_MOUSEMOVE` & normal clicks touch ZERO locks/channels!
static WHEEL_ACTIVE: AtomicBool = AtomicBool::new(false);
static SWALLOW_CLICKS: AtomicBool = AtomicBool::new(false);
/// Paired DOWN/UP click-swallow latches so `WM_RBUTTONUP` NEVER leaks OS context menus on cancel
/// and `WM_LBUTTONUP` NEVER leaks orphaned releases to background apps!
static SWALLOWED_LBTN: AtomicBool = AtomicBool::new(false);
static SWALLOWED_RBTN: AtomicBool = AtomicBool::new(false);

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
                guard.held_kbd_vk = None;
                guard.held_kbd_mods = 0;
                guard.swallow_kbd_vk_until_up = None;
            }
        } else {
            let _ = HOOK_STATE.set(Mutex::new(HookSharedState {
                tx,
                cfg: hook_cfg,
                wheel_trigger_held: false,
                held_kbd_vk: None,
                held_kbd_mods: 0,
                swallow_kbd_vk_until_up: None,
            }));
            spawn_hook_thread();
        }

        register_overlay_class()?;
        let hi_res_timer = unsafe {
            CreateWaitableTimerExW(
                None,
                PCWSTR::null(),
                CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
                0x001F_0003,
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
            guard.held_kbd_vk = None;
            guard.held_kbd_mods = 0;
            guard.swallow_kbd_vk_until_up = None;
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
        send_hotkey_chord_standalone(keys);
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

    pub fn sleep_high_res(&self, dur: Duration) {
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

pub(crate) fn send_hotkey_chord_standalone(keys: &[String]) {
    let owned = keys.to_vec();
    thread::spawn(move || {
        // Wait for ANY physical modifier key NOT part of the target chord to lift first!
        // Fixes e.g. `Ctrl+Space` trigger -> `Win+Shift+S` hotkey firing as `Ctrl+Win+Shift+S`.
        let lower: Vec<String> = owned.iter().map(|k| k.trim().to_ascii_lowercase()).collect();
        let needs_ctrl = lower.iter().any(|k| matches!(k.as_str(), "ctrl" | "control"));
        let needs_alt = lower
            .iter()
            .any(|k| matches!(k.as_str(), "alt" | "option" | "opt"));
        let needs_shift = lower.iter().any(|k| k == "shift");
        let needs_win = lower
            .iter()
            .any(|k| matches!(k.as_str(), "win" | "meta" | "super" | "cmd"));

        for _ in 0..24 {
            let conflict = (!needs_ctrl && is_vk_down(VK_CONTROL))
                || (!needs_alt && is_vk_down(VK_MENU))
                || (!needs_shift && is_vk_down(VK_SHIFT))
                || (!needs_win && is_win_down());
            if !conflict {
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }
        send_key_chord_win32(&owned);
    });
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
        TriggerSpec::None | TriggerSpec::KeyChord { .. } => None,
    }
}

unsafe extern "system" fn low_level_mouse_proc(
    code: i32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if code >= 0 {
        let msg = wparam.0 as u32;

        // Always swallow the matching BUTTONUP of a previously swallowed BUTTONDOWN,
        // even if the wheel has already closed! Eliminates phantom Windows context menus & stray releases.
        if msg == WM_LBUTTONUP && SWALLOWED_LBTN.swap(false, Ordering::AcqRel) {
            return LRESULT(1);
        }
        if msg == WM_RBUTTONUP && SWALLOWED_RBTN.swap(false, Ordering::AcqRel) {
            return LRESULT(1);
        }

        let active = WHEEL_ACTIVE.load(Ordering::Relaxed);

        // Ultra-fast idle short-circuit: on 1000Hz–8000Hz gaming mice, normal cursor motion
        // and left/right clicks bypass ALL mutexes and channels completely!
        if !active
            && matches!(
                msg,
                WM_MOUSEMOVE | WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_LBUTTONUP | WM_RBUTTONUP
            )
        {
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
            // NOTE: Never poll `GetAsyncKeyState` on a swallowed trigger button!
            // Returning `LRESULT(1)` from WH_MOUSE_LL prevents Windows from setting the
            // async key-down bit, so polling it would falsely fire `Released` on the first
            // mouse move! We track button hold strictly via paired DOWN/UP hook events.
            let trigger_match =
                is_mouse_trigger_match(&guard.cfg.primary_trigger, msg, info.mouseData).or_else(
                    || is_mouse_trigger_match(&guard.cfg.fallback_trigger, msg, info.mouseData),
                );

            if let Some((pressed, _btn_vk)) = trigger_match {
                if pressed && !guard.wheel_trigger_held {
                    guard.wheel_trigger_held = true;
                    guard.held_kbd_vk = None;
                    guard.held_kbd_mods = 0;
                    WHEEL_ACTIVE.store(true, Ordering::Relaxed);
                    let monitor = monitor_rect_from_point(cursor);
                    let _ = guard
                        .tx
                        .try_send(PlatformInputEvent::WheelTriggerPressed { cursor, monitor });
                } else if !pressed && guard.wheel_trigger_held && guard.held_kbd_vk.is_none() {
                    guard.wheel_trigger_held = false;
                    let _ = guard
                        .tx
                        .try_send(PlatformInputEvent::WheelTriggerReleased { cursor });
                }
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
                            SWALLOWED_LBTN.store(true, Ordering::Release);
                            return LRESULT(1);
                        }
                    }
                    WM_RBUTTONDOWN => {
                        let _ = guard
                            .tx
                            .try_send(PlatformInputEvent::RightClicked { cursor });
                        if active || SWALLOW_CLICKS.load(Ordering::Relaxed) {
                            SWALLOWED_RBTN.store(true, Ordering::Release);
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

fn modifier_bit_for_vk(vk_code: u32) -> u8 {
    match VIRTUAL_KEY(vk_code as u16) {
        VK_CONTROL | VK_LCONTROL | VK_RCONTROL => MOD_CTRL,
        VK_MENU | VK_LMENU | VK_RMENU => MOD_ALT,
        VK_SHIFT | VK_LSHIFT | VK_RSHIFT => MOD_SHIFT,
        VK_LWIN | VK_RWIN => MOD_META,
        _ => 0,
    }
}

/// Injects a harmless unassigned key (0xE8, standard AutoHotkey/PowerToys MenuMaskKey)
/// so releasing `Alt` after an `Alt+Q` trigger NEVER activates the foreground window's menu bar!
fn inject_alt_menu_mask() {
    let inputs = [
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VIRTUAL_KEY(0xE8),
                    ..Default::default()
                },
            },
        },
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VIRTUAL_KEY(0xE8),
                    dwFlags: KEYEVENTF_KEYUP,
                    ..Default::default()
                },
            },
        },
    ];
    unsafe {
        let _ = SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
    }
}

fn key_chord_matches(spec: &TriggerSpec, vk_code: u32) -> Option<(u8, bool)> {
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
        let mut mask = 0u8;
        if *ctrl {
            mask |= MOD_CTRL;
        }
        if *alt {
            mask |= MOD_ALT;
        }
        if *shift {
            mask |= MOD_SHIFT;
        }
        if *meta {
            mask |= MOD_META;
        }
        Some((mask, *alt))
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
            // Swallow residual key-repeat / key-up of trigger key after modifier lift or cancel!
            if let Some(sw_vk) = guard.swallow_kbd_vk_until_up
                && info.vkCode == sw_vk
            {
                if is_up {
                    guard.swallow_kbd_vk_until_up = None;
                }
                return LRESULT(1);
            }

            if is_down
                && info.vkCode == VK_ESCAPE.0 as u32
                && WHEEL_ACTIVE.load(Ordering::Relaxed)
            {
                let prev_vk = guard.held_kbd_vk;
                guard.wheel_trigger_held = false;
                guard.held_kbd_vk = None;
                guard.held_kbd_mods = 0;
                if prev_vk.is_some() {
                    guard.swallow_kbd_vk_until_up = prev_vk;
                }
                let _ = guard.tx.try_send(PlatformInputEvent::CancelPressed);
                return LRESULT(1);
            }

            // Swallow ALL OS keyboard auto-repeat events while the trigger key is held down!
            // NOTE: Never poll `GetAsyncKeyState(held_vk)` here because swallowing the initial
            // `WM_KEYDOWN` means Windows never marks `held_vk` down in its async key table.
            if is_down && guard.wheel_trigger_held && guard.held_kbd_vk == Some(info.vkCode) {
                return LRESULT(1);
            }

            let matched = key_chord_matches(&guard.cfg.primary_trigger, info.vkCode)
                .or_else(|| key_chord_matches(&guard.cfg.fallback_trigger, info.vkCode));

            if is_down
                && let Some((mods_mask, uses_alt)) = matched
                && !guard.wheel_trigger_held
            {
                guard.wheel_trigger_held = true;
                guard.held_kbd_vk = Some(info.vkCode);
                guard.held_kbd_mods = mods_mask;
                WHEEL_ACTIVE.store(true, Ordering::Relaxed);
                if uses_alt {
                    inject_alt_menu_mask();
                }
                let cursor = get_cursor_pos_win32();
                let monitor = monitor_rect_from_point(cursor);
                let _ = guard
                    .tx
                    .try_send(PlatformInputEvent::WheelTriggerPressed { cursor, monitor });
                return LRESULT(1);
            } else if is_up && guard.wheel_trigger_held && guard.held_kbd_vk.is_some() {
                let key_lifted = guard.held_kbd_vk == Some(info.vkCode);
                let mod_lifted = (guard.held_kbd_mods & modifier_bit_for_vk(info.vkCode)) != 0;
                if key_lifted || mod_lifted {
                    let prev_vk = guard.held_kbd_vk;
                    guard.wheel_trigger_held = false;
                    guard.held_kbd_vk = None;
                    guard.held_kbd_mods = 0;
                    if mod_lifted && !key_lifted {
                        // Keep swallowing the letter key until the user physically lifts it!
                        guard.swallow_kbd_vk_until_up = prev_vk;
                    }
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
        "ALT" | "OPTION" | "OPT" => Some(VK_MENU),
        "SHIFT" => Some(VK_SHIFT),
        "WIN" | "META" | "SUPER" | "CMD" => Some(VK_LWIN),
        "SPACE" => Some(VIRTUAL_KEY(0x20)),
        "ENTER" | "RETURN" => Some(VIRTUAL_KEY(0x0D)),
        "TAB" => Some(VIRTUAL_KEY(0x09)),
        "ESC" | "ESCAPE" => Some(VK_ESCAPE),
        "BACKSPACE" | "BKSP" => Some(VIRTUAL_KEY(0x08)),
        "DELETE" | "DEL" => Some(VIRTUAL_KEY(0x2E)),
        "INSERT" | "INS" => Some(VIRTUAL_KEY(0x2D)),
        "HOME" => Some(VIRTUAL_KEY(0x24)),
        "END" => Some(VIRTUAL_KEY(0x23)),
        "PAGEUP" | "PGUP" => Some(VIRTUAL_KEY(0x21)),
        "PAGEDOWN" | "PGDN" => Some(VIRTUAL_KEY(0x22)),
        "PRINTSCREEN" | "PRTSC" => Some(VIRTUAL_KEY(0x2C)),
        "UP" => Some(VIRTUAL_KEY(0x26)),
        "DOWN" => Some(VIRTUAL_KEY(0x28)),
        "LEFT" => Some(VIRTUAL_KEY(0x25)),
        "RIGHT" => Some(VIRTUAL_KEY(0x27)),
        "." | "PERIOD" | "DOT" => Some(VIRTUAL_KEY(0xBE)),
        "," | "COMMA" => Some(VIRTUAL_KEY(0xBC)),
        "-" | "MINUS" => Some(VIRTUAL_KEY(0xBD)),
        "=" | "EQUALS" | "PLUS" | "+" => Some(VIRTUAL_KEY(0xBB)),
        "/" | "SLASH" => Some(VIRTUAL_KEY(0xBF)),
        "\\" | "BACKSLASH" => Some(VIRTUAL_KEY(0xDC)),
        "'" | "QUOTE" => Some(VIRTUAL_KEY(0xDE)),
        "`" | "BACKQUOTE" | "TILDE" => Some(VIRTUAL_KEY(0xC0)),
        ";" | "SEMICOLON" => Some(VIRTUAL_KEY(0xBA)),
        "[" | "LBRACKET" => Some(VIRTUAL_KEY(0xDB)),
        "]" | "RBRACKET" => Some(VIRTUAL_KEY(0xDD)),
        "MEDIA_PLAY_PAUSE" | "PLAYPAUSE" => Some(VK_MEDIA_PLAY_PAUSE),
        "MEDIA_NEXT" | "NEXTTRACK" => Some(VK_MEDIA_NEXT_TRACK),
        "MEDIA_PREV" | "PREVTRACK" => Some(VK_MEDIA_PREV_TRACK),
        "VOLUME_UP" | "VOLUP" => Some(VK_VOLUME_UP),
        "VOLUME_DOWN" | "VOLDOWN" => Some(VK_VOLUME_DOWN),
        "VOLUME_MUTE" | "VOLMUTE" => Some(VK_VOLUME_MUTE),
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
        "F13" => Some(VIRTUAL_KEY(0x7C)),
        "F14" => Some(VIRTUAL_KEY(0x7D)),
        "F15" => Some(VIRTUAL_KEY(0x7E)),
        "F16" => Some(VIRTUAL_KEY(0x7F)),
        "F17" => Some(VIRTUAL_KEY(0x80)),
        "F18" => Some(VIRTUAL_KEY(0x81)),
        "F19" => Some(VIRTUAL_KEY(0x82)),
        "F20" => Some(VIRTUAL_KEY(0x83)),
        "F21" => Some(VIRTUAL_KEY(0x84)),
        "F22" => Some(VIRTUAL_KEY(0x85)),
        "F23" => Some(VIRTUAL_KEY(0x86)),
        "F24" => Some(VIRTUAL_KEY(0x87)),
        _ => None,
    }
}

fn is_extended_vk(vk: VIRTUAL_KEY) -> bool {
    matches!(
        vk.0,
        0x21..=0x28 | 0x2C..=0x2E | 0x5B | 0x5C | 0xAD..=0xB3
    )
}

fn send_key_chord_win32(keys: &[String]) {
    let vks: Vec<VIRTUAL_KEY> = keys.iter().filter_map(|k| parse_vk_name(k)).collect();
    if vks.is_empty() {
        return;
    }
    let mut downs = Vec::with_capacity(vks.len());
    let mut ups = Vec::with_capacity(vks.len());
    for &vk in &vks {
        let scan = unsafe { MapVirtualKeyW(vk.0 as u32, MAPVK_VK_TO_VSC) as u16 };
        let flags = if is_extended_vk(vk) {
            KEYEVENTF_EXTENDEDKEY
        } else {
            Default::default()
        };
        downs.push(INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    wScan: scan,
                    dwFlags: flags,
                    ..Default::default()
                },
            },
        });
    }
    for &vk in vks.iter().rev() {
        let scan = unsafe { MapVirtualKeyW(vk.0 as u32, MAPVK_VK_TO_VSC) as u16 };
        let mut flags = KEYEVENTF_KEYUP;
        if is_extended_vk(vk) {
            flags |= KEYEVENTF_EXTENDEDKEY;
        }
        ups.push(INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    wScan: scan,
                    dwFlags: flags,
                    ..Default::default()
                },
            },
        });
    }
    unsafe {
        let _ = SendInput(&downs, std::mem::size_of::<INPUT>() as i32);
    }
    thread::sleep(Duration::from_millis(12));
    unsafe {
        let _ = SendInput(&ups, std::mem::size_of::<INPUT>() as i32);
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
                    biHeight: -height,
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

                // Update bitmap & coordinates BEFORE ShowWindow so the overlay NEVER flashes at its old position!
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
                if !self.visible {
                    let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
                    self.visible = true;
                }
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
        let arrow = LoadCursorW(None, IDC_ARROW).unwrap_or_default();
        let wc = WNDCLASSW {
            lpfnWndProc: Some(popup_wnd_proc),
            hInstance: hmod,
            hCursor: arrow,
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
            if !POPUP_TRACKING_LEAVE.swap(true, Ordering::AcqRel) {
                let mut tme = TRACKMOUSEEVENT {
                    cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                unsafe {
                    let _ = TrackMouseEvent(&mut tme);
                }
            }
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            send_ev(PopupWindowEvent::HoverMoved {
                local_px_x: x,
                local_px_y: y,
            });
            return LRESULT(0);
        }
        WM_MOUSELEAVE_MSG => {
            POPUP_TRACKING_LEAVE.store(false, Ordering::Release);
            POPUP_HAND_CURSOR.store(false, Ordering::Release);
            POPUP_LBTN_DOWN_INSIDE.store(false, Ordering::Release);
            send_ev(PopupWindowEvent::HoverLeft);
            return LRESULT(0);
        }
        WM_SETCURSOR => {
            let cursor_id = if POPUP_HAND_CURSOR.load(Ordering::Relaxed) {
                IDC_HAND
            } else {
                IDC_ARROW
            };
            unsafe {
                if let Ok(cur) = LoadCursorW(None, cursor_id) {
                    SetCursor(cur);
                }
            }
            return LRESULT(1);
        }
        WM_LBUTTONDOWN => {
            POPUP_LBTN_DOWN_INSIDE.store(true, Ordering::Release);
            return LRESULT(0);
        }
        WM_LBUTTONUP => {
            if POPUP_LBTN_DOWN_INSIDE.swap(false, Ordering::AcqRel) {
                let x = (lparam.0 & 0xFFFF) as i16 as i32;
                let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                send_ev(PopupWindowEvent::LeftClicked {
                    local_px_x: x,
                    local_px_y: y,
                });
            }
            return LRESULT(0);
        }
        WM_ACTIVATE if (wparam.0 & 0xFFFF) == 0 => {
            POPUP_TRACKING_LEAVE.store(false, Ordering::Release);
            POPUP_LBTN_DOWN_INSIDE.store(false, Ordering::Release);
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

                // UpdateLayeredWindow BEFORE ShowWindow eliminates first-frame flicker!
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
                if activate || !self.visible {
                    let _ = ShowWindow(self.hwnd, SW_SHOW);
                    let _ = SetForegroundWindow(self.hwnd);
                    self.visible = true;
                }
            }
            let _ = ReleaseDC(HWND::default(), screen_dc);
        }
    }
}

impl PopupSurface for Win32LayeredPopup {
    fn show_pixmap(&mut self, screen_x: i32, screen_y: i32, pixmap: &Pixmap) {
        POPUP_TRACKING_LEAVE.store(false, Ordering::Release);
        POPUP_HAND_CURSOR.store(false, Ordering::Release);
        POPUP_LBTN_DOWN_INSIDE.store(false, Ordering::Release);
        self.present_pixmap(screen_x, screen_y, pixmap, true);
    }

    fn update_pixmap(&mut self, screen_x: i32, screen_y: i32, pixmap: &Pixmap) {
        if self.visible {
            self.present_pixmap(screen_x, screen_y, pixmap, false);
        }
    }

    fn set_pointer_cursor(&mut self, hand: bool) {
        let prev = POPUP_HAND_CURSOR.swap(hand, Ordering::AcqRel);
        if prev != hand && self.visible {
            unsafe {
                let id = if hand { IDC_HAND } else { IDC_ARROW };
                if let Ok(cur) = LoadCursorW(None, id) {
                    SetCursor(cur);
                }
            }
        }
    }

    fn hide(&mut self) {
        if self.visible {
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_HIDE);
            }
            self.visible = false;
        }
        POPUP_TRACKING_LEAVE.store(false, Ordering::Release);
        POPUP_HAND_CURSOR.store(false, Ordering::Release);
        POPUP_LBTN_DOWN_INSIDE.store(false, Ordering::Release);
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

pub(crate) fn lock_workstation() {
    unsafe {
        let _ = LockWorkStation();
    }
}

pub(crate) fn focus_existing_studio_window() -> bool {
    unsafe {
        if let Ok(hwnd) = FindWindowW(PCWSTR::null(), w!("Orbitz Studio"))
            && !hwnd.is_invalid()
        {
            let _ = ShowWindow(hwnd, SW_RESTORE);
            let _ = SetForegroundWindow(hwnd);
            return true;
        }
    }
    false
}

/// Calls native Win32 `ShellExecuteW` directly — ~1ms latency, ZERO PowerShell spawn,
/// and NEVER falls back to `explorer.exe <app>` (which hijacks the browser!).
pub(crate) fn shell_execute_open_win32(target: &str, params: Option<&str>) -> bool {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;

    #[link(name = "shell32")]
    unsafe extern "system" {
        fn ShellExecuteW(
            hwnd: HWND,
            lp_operation: *const u16,
            lp_file: *const u16,
            lp_parameters: *const u16,
            lp_directory: *const u16,
            n_show_cmd: i32,
        ) -> isize;
    }

    let op: Vec<u16> = OsStr::new("open").encode_wide().chain(std::iter::once(0)).collect();
    let file: Vec<u16> = OsStr::new(target).encode_wide().chain(std::iter::once(0)).collect();
    let params_w: Option<Vec<u16>> = params
        .filter(|p| !p.trim().is_empty())
        .map(|p| OsStr::new(p).encode_wide().chain(std::iter::once(0)).collect());
    let dir_w: Option<Vec<u16>> = std::path::Path::new(target)
        .parent()
        .filter(|p| p.exists())
        .map(|p| OsStr::new(p).encode_wide().chain(std::iter::once(0)).collect());

    let res = unsafe {
        ShellExecuteW(
            HWND::default(),
            op.as_ptr(),
            file.as_ptr(),
            params_w.as_ref().map_or(std::ptr::null(), |v| v.as_ptr()),
            dir_w.as_ref().map_or(std::ptr::null(), |v| v.as_ptr()),
            SW_SHOW.0,
        )
    };
    res > 32
}

/// Resolves registered Windows application names (e.g. `chrome.exe`, `spotify.exe`, `winword.exe`)
/// via `HKCU` / `HKLM\Software\Microsoft\Windows\CurrentVersion\App Paths\`.
pub(crate) fn lookup_app_path_win32(name: &str) -> Option<String> {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::System::Registry::HKEY_LOCAL_MACHINE;

    if name.contains(['\\', '/']) {
        return None;
    }
    let candidates: Vec<String> = if name.to_ascii_lowercase().ends_with(".exe") {
        vec![name.to_string()]
    } else {
        vec![format!("{name}.exe"), name.to_string()]
    };

    for cand in candidates {
        let subkey_str = format!(r"Software\Microsoft\Windows\CurrentVersion\App Paths\{cand}");
        let subkey_w: Vec<u16> = OsStr::new(&subkey_str)
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();
        for root in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
            let mut hkey = HKEY::default();
            let opened = unsafe {
                RegOpenKeyExW(
                    root,
                    PCWSTR::from_raw(subkey_w.as_ptr()),
                    0,
                    KEY_QUERY_VALUE,
                    &mut hkey,
                )
            };
            if opened.is_err() {
                continue;
            }
            let mut bytes = 0u32;
            let q1 = unsafe {
                RegQueryValueExW(hkey, PCWSTR::null(), None, None, None, Some(&mut bytes))
            };
            let mut found = None;
            if q1.is_ok() && (2..=4096).contains(&bytes) {
                let mut buf = vec![0u16; (bytes as usize).div_ceil(2)];
                let q2 = unsafe {
                    RegQueryValueExW(
                        hkey,
                        PCWSTR::null(),
                        None,
                        None,
                        Some(buf.as_mut_ptr() as *mut u8),
                        Some(&mut bytes),
                    )
                };
                if q2.is_ok() {
                    while buf.last() == Some(&0) {
                        buf.pop();
                    }
                    let s = String::from_utf16_lossy(&buf).trim().trim_matches('"').to_string();
                    if !s.is_empty() {
                        found = Some(s);
                    }
                }
            }
            unsafe {
                let _ = RegCloseKey(hkey);
            }
            if found.is_some() {
                return found;
            }
        }
    }
    None
}

pub(crate) fn read_clipboard_text() -> Option<String> {
    const CF_UNICODETEXT: u32 = 13;
    unsafe {
        if OpenClipboard(HWND::default()).is_err() {
            return None;
        }
        let out = if let Ok(handle) = GetClipboardData(CF_UNICODETEXT) {
            let hmem = HGLOBAL(handle.0);
            let ptr = GlobalLock(hmem) as *const u16;
            if !ptr.is_null() {
                let mut len = 0usize;
                while *ptr.add(len) != 0 && len < 65_536 {
                    len += 1;
                }
                let slice = std::slice::from_raw_parts(ptr, len);
                let text = String::from_utf16_lossy(slice);
                let _ = GlobalUnlock(hmem);
                if text.is_empty() { None } else { Some(text) }
            } else {
                None
            }
        } else {
            None
        };
        let _ = CloseClipboard();
        out
    }
}

pub(crate) fn write_clipboard_text(text: &str) -> bool {
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    const CF_UNICODETEXT: u32 = 13;

    let wide: Vec<u16> = OsStr::new(text)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let byte_len = wide.len() * 2;
    unsafe {
        if OpenClipboard(HWND::default()).is_err() {
            return false;
        }
        let _ = EmptyClipboard();
        let ok = if let Ok(hmem) = GlobalAlloc(GMEM_MOVEABLE, byte_len) {
            let dst = GlobalLock(hmem) as *mut u16;
            if !dst.is_null() {
                std::ptr::copy_nonoverlapping(wide.as_ptr(), dst, wide.len());
                let _ = GlobalUnlock(hmem);
                SetClipboardData(CF_UNICODETEXT, HANDLE(hmem.0)).is_ok()
            } else {
                false
            }
        } else {
            false
        };
        let _ = CloseClipboard();
        ok
    }
}

pub(crate) fn is_start_at_login_enabled() -> bool {
    let mut hkey = HKEY::default();
    let status = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Run"),
            0,
            KEY_QUERY_VALUE,
            &mut hkey,
        )
    };
    if status.is_err() {
        return false;
    }
    let exists = unsafe {
        RegQueryValueExW(hkey, w!("Orbitz"), None, None, None, None).is_ok()
    };
    unsafe {
        let _ = RegCloseKey(hkey);
    }
    exists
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
        let quoted = format!("\"{}\" --background", exe.display());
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
