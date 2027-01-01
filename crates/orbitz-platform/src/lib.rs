pub mod actions;
pub mod ipc;

#[cfg(target_os = "windows")]
mod windows_impl;
#[cfg(target_os = "linux")]
mod linux_impl;
#[cfg(target_os = "macos")]
mod macos_impl;

use crossbeam_channel::Receiver;
use orbitz_core::{MonitorRect, Point2D, TriggerSpec};
use tiny_skia::Pixmap;

/// Platform-normalized global input events sent from the low-level OS hook thread.
#[derive(Debug, Clone, Copy)]
pub enum PlatformInputEvent {
    WheelTriggerPressed { cursor: Point2D, monitor: MonitorRect },
    WheelTriggerReleased { cursor: Point2D },
    PointerMoved { cursor: Point2D },
    LeftClicked { cursor: Point2D },
    RightClicked { cursor: Point2D },
    CancelPressed,
}

/// Active trigger configuration mirrored to the OS input hook thread.
#[derive(Debug, Clone)]
pub struct HookConfig {
    pub primary_trigger: TriggerSpec,
    pub fallback_trigger: TriggerSpec,
    pub paused: bool,
}

/// Interactive events emitted by the custom floating taskbar popup window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PopupWindowEvent {
    HoverMoved { local_px_x: i32, local_px_y: i32 },
    HoverLeft,
    LeftClicked { local_px_x: i32, local_px_y: i32 },
    Dismissed,
}

/// Handle to a clickable, hoverable, auto-dismissing layered floating taskbar popup.
pub trait PopupSurface {
    fn show_pixmap(&mut self, screen_x: i32, screen_y: i32, pixmap: &Pixmap);
    fn update_pixmap(&mut self, screen_x: i32, screen_y: i32, pixmap: &Pixmap);
    fn set_pointer_cursor(&mut self, hand: bool);
    fn hide(&mut self);
    fn is_visible(&self) -> bool;
    fn poll_event(&mut self) -> Option<PopupWindowEvent>;
}

/// Handle to a transparent, frameless, always-on-top, click-through, non-activating overlay window.
pub trait OverlaySurface {
    fn show_pixmap(&mut self, screen_x: i32, screen_y: i32, pixmap: &Pixmap);
    fn hide(&mut self);
    fn is_visible(&self) -> bool;
}

/// Cross-platform OS runtime handle.
pub struct PlatformRuntime {
    #[cfg(target_os = "windows")]
    inner: windows_impl::WindowsRuntime,
    #[cfg(target_os = "linux")]
    inner: linux_impl::LinuxRuntime,
    #[cfg(target_os = "macos")]
    inner: macos_impl::MacosRuntime,
}

impl PlatformRuntime {
    pub fn init(hook_cfg: HookConfig) -> Result<(Self, Receiver<PlatformInputEvent>), String> {
        #[cfg(target_os = "windows")]
        {
            let (inner, rx) = windows_impl::WindowsRuntime::init(hook_cfg)?;
            Ok((Self { inner }, rx))
        }
        #[cfg(target_os = "linux")]
        {
            let (inner, rx) = linux_impl::LinuxRuntime::init(hook_cfg)?;
            Ok((Self { inner }, rx))
        }
        #[cfg(target_os = "macos")]
        {
            let (inner, rx) = macos_impl::MacosRuntime::init(hook_cfg)?;
            Ok((Self { inner }, rx))
        }
    }

    pub fn update_hook_config(&self, cfg: HookConfig) {
        self.inner.update_hook_config(cfg);
    }

    /// Updates lock-free hook state so mouse moves & clicks incur 0 overhead while idle,
    /// and clicks are swallowed while the wheel is actively capturing input.
    pub fn set_wheel_state(&self, active: bool, swallow_clicks: bool) {
        self.inner.set_wheel_state(active, swallow_clicks);
    }

    pub fn create_overlay(&self, name: &str) -> Result<Box<dyn OverlaySurface>, String> {
        self.inner.create_overlay(name)
    }

    pub fn create_tray_popup(&self) -> Result<Box<dyn PopupSurface>, String> {
        self.inner.create_tray_popup()
    }

    pub fn pump_events(&self) {
        self.inner.pump_events();
    }

    pub fn cursor_position(&self) -> Point2D {
        self.inner.cursor_position()
    }

    pub fn monitor_at_point(&self, pt: Point2D) -> MonitorRect {
        self.inner.monitor_at_point(pt)
    }

    pub fn primary_monitor(&self) -> MonitorRect {
        self.inner.primary_monitor()
    }

    pub fn send_hotkey_chord(&self, keys: &[String]) {
        self.inner.send_hotkey_chord(keys);
    }

    /// Hints the OS to reclaim unused/freed heap pages from the process working set while idle.
    pub fn trim_idle_memory(&self) {
        self.inner.trim_idle_memory();
    }

    /// Sub-millisecond frame-pacing sleep used ONLY while actively animating.
    pub fn sleep_high_res(&self, dur: std::time::Duration) {
        self.inner.sleep_high_res(dur);
    }
}

/// Attaches to the parent console on Windows release builds (`windows_subsystem = "windows"`)
/// so CLI subcommands (`--help`, `bench`, `trigger`, `quit`, etc.) print cleanly to terminals.
pub fn attach_parent_console() {
    #[cfg(target_os = "windows")]
    windows_impl::attach_parent_console();
}

/// Synchronizes OS auto-start registration with `general.start_at_login` in `orbitz.toml`.
pub fn sync_start_at_login(enabled: bool) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        windows_impl::sync_start_at_login(enabled)
    }
    #[cfg(target_os = "linux")]
    {
        linux_impl::sync_start_at_login(enabled)
    }
    #[cfg(target_os = "macos")]
    {
        macos_impl::sync_start_at_login(enabled)
    }
}

/// Checks whether OS auto-start is already registered (e.g. via the installer checkbox).
pub fn is_start_at_login_enabled() -> bool {
    #[cfg(target_os = "windows")]
    {
        windows_impl::is_start_at_login_enabled()
    }
    #[cfg(target_os = "linux")]
    {
        linux_impl::is_start_at_login_enabled()
    }
    #[cfg(target_os = "macos")]
    {
        macos_impl::is_start_at_login_enabled()
    }
}

/// Standalone OS hotkey chord synthesis (works both from daemon and from Orbitz Studio Test Run).
pub fn send_hotkey_chord_standalone(keys: &[String]) {
    #[cfg(target_os = "windows")]
    windows_impl::send_hotkey_chord_standalone(keys);
    #[cfg(target_os = "linux")]
    linux_impl::send_hotkey_chord_standalone(keys);
    #[cfg(target_os = "macos")]
    macos_impl::send_hotkey_chord_standalone(keys);
}

/// Locks the user's workstation natively.
pub fn lock_workstation() {
    #[cfg(target_os = "windows")]
    windows_impl::lock_workstation();
    #[cfg(target_os = "linux")]
    linux_impl::lock_workstation();
    #[cfg(target_os = "macos")]
    macos_impl::lock_workstation();
}

/// Reads plain UTF-8 text from the OS clipboard.
pub fn read_clipboard_text() -> Option<String> {
    #[cfg(target_os = "windows")]
    {
        windows_impl::read_clipboard_text()
    }
    #[cfg(target_os = "linux")]
    {
        linux_impl::read_clipboard_text()
    }
    #[cfg(target_os = "macos")]
    {
        macos_impl::read_clipboard_text()
    }
}

/// Writes plain UTF-8 text to the OS clipboard.
pub fn write_clipboard_text(text: &str) -> bool {
    #[cfg(target_os = "windows")]
    {
        windows_impl::write_clipboard_text(text)
    }
    #[cfg(target_os = "linux")]
    {
        linux_impl::write_clipboard_text(text)
    }
    #[cfg(target_os = "macos")]
    {
        macos_impl::write_clipboard_text(text)
    }
}

/// Attempts to bring an already-open Orbitz Studio window to the foreground.
pub fn focus_existing_studio_window() -> bool {
    #[cfg(target_os = "windows")]
    {
        windows_impl::focus_existing_studio_window()
    }
    #[cfg(target_os = "linux")]
    {
        linux_impl::focus_existing_studio_window()
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        false
    }
}
