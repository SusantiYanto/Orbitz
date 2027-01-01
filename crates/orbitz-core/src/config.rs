use crate::theme::ThemeId;
use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("I/O error while accessing config: {0}")]
    Io(#[from] std::io::Error),
    #[error("Failed to parse orbitz.toml: {0}")]
    Parse(#[from] toml::de::Error),
    #[error("Failed to serialize orbitz.toml: {0}")]
    Serialize(#[from] toml::ser::Error),
    #[error("Invalid configuration: {0}")]
    Validation(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OrbitzConfig {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    #[serde(default)]
    pub general: GeneralConfig,
    #[serde(default)]
    pub wheel: WheelConfig,
    #[serde(default = "default_slices")]
    pub slices: Vec<SliceConfig>,
}

fn default_schema_version() -> u32 {
    3
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TriggerMode {
    #[default]
    Hold,
    Toggle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConfirmAction {
    #[default]
    Release,
    LeftClick,
    RightClick,
}

/// Parsed trigger binding supporting side mouse buttons, arbitrary keyboard chords, or disabled (`None`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TriggerSpec {
    None,
    Mouse4,
    Mouse5,
    MouseMiddle,
    KeyChord {
        ctrl: bool,
        alt: bool,
        shift: bool,
        meta: bool,
        key: String,
    },
}

impl TriggerSpec {
    pub fn is_none(&self) -> bool {
        matches!(self, Self::None)
    }

    pub fn parse(raw: &str) -> Self {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Self::None;
        }
        let lower = trimmed.to_ascii_lowercase();
        match lower.as_str() {
            "none" | "disabled" | "off" | "unbound" => return Self::None,
            "mouse4" | "xbutton1" | "back" => return Self::Mouse4,
            "mouse5" | "xbutton2" | "forward" => return Self::Mouse5,
            "middle" | "mousemiddle" | "mouse3" => return Self::MouseMiddle,
            _ => {}
        }

        let mut ctrl = false;
        let mut alt = false;
        let mut shift = false;
        let mut meta = false;
        let mut key = String::new();

        // Handle literal '+' key in chords like "Ctrl++" or "Alt+Shift++"
        let (prefix, trailing_plus) = if let Some(stripped) = trimmed.strip_suffix("++") {
            (stripped, true)
        } else if trimmed == "+" {
            ("", true)
        } else {
            (trimmed, false)
        };

        for part in prefix.split('+') {
            let token = part.trim();
            match token.to_ascii_lowercase().as_str() {
                "ctrl" | "control" => ctrl = true,
                "alt" | "option" | "opt" => alt = true,
                "shift" => shift = true,
                "win" | "meta" | "cmd" | "super" => meta = true,
                _ if !token.is_empty() => key = token.to_ascii_uppercase(),
                _ => {}
            }
        }

        if trailing_plus {
            key = "PLUS".to_string();
        }

        if key.is_empty() {
            // Modifier-only or unparseable trigger -> safely disabled rather than silently hijacking Alt+Q!
            Self::None
        } else {
            Self::KeyChord {
                ctrl,
                alt,
                shift,
                meta,
                key,
            }
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GeneralConfig {
    #[serde(default)]
    pub theme: ThemeId,
    #[serde(default = "default_trigger")]
    pub trigger: String,
    #[serde(default = "default_fallback_trigger")]
    pub fallback_trigger: String,
    #[serde(default)]
    pub mode: TriggerMode,
    #[serde(default)]
    pub confirm: ConfirmAction,
    #[serde(default)]
    pub start_at_login: bool,
    #[serde(default = "default_true")]
    pub auto_save: bool,
    #[serde(default = "default_true")]
    pub sfx_enabled: bool,
    #[serde(default = "default_sfx_volume")]
    pub sfx_volume: f32,
}

fn default_trigger() -> String {
    "Mouse4".to_string()
}
fn default_fallback_trigger() -> String {
    "Alt+Q".to_string()
}
fn default_true() -> bool {
    true
}
fn default_sfx_volume() -> f32 {
    0.35
}

impl Default for GeneralConfig {
    fn default() -> Self {
        Self {
            theme: ThemeId::Astral01,
            trigger: default_trigger(),
            fallback_trigger: default_fallback_trigger(),
            mode: TriggerMode::Hold,
            confirm: ConfirmAction::Release,
            start_at_login: false,
            auto_save: true,
            sfx_enabled: true,
            sfx_volume: 0.35,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WheelConfig {
    #[serde(default = "default_wheel_scale")]
    pub scale: f32,
    #[serde(default = "default_radius_inner")]
    pub radius_inner: f32,
    #[serde(default = "default_radius_outer")]
    pub radius_outer: f32,
    #[serde(default = "default_expert_flick_ms")]
    pub expert_flick_ms: u64,
    #[serde(default = "default_expert_flick_dist")]
    pub expert_flick_dist: f32,
    #[serde(default = "default_true")]
    pub show_telemetry_ring: bool,
    #[serde(default = "default_true")]
    pub show_action_pill: bool,
    #[serde(default = "default_true")]
    pub show_cursor_tether: bool,
}

fn default_wheel_scale() -> f32 {
    1.0
}
fn default_radius_inner() -> f32 {
    40.0
}
fn default_radius_outer() -> f32 {
    140.0
}
fn default_expert_flick_ms() -> u64 {
    140
}
fn default_expert_flick_dist() -> f32 {
    55.0
}

impl Default for WheelConfig {
    fn default() -> Self {
        Self {
            scale: default_wheel_scale(),
            radius_inner: default_radius_inner(),
            radius_outer: default_radius_outer(),
            expert_flick_ms: default_expert_flick_ms(),
            expert_flick_dist: default_expert_flick_dist(),
            show_telemetry_ring: true,
            show_action_pill: true,
            show_cursor_tether: true,
        }
    }
}

impl WheelConfig {
    /// Combined physical render scale (`monitor_dpi * user wheel.scale`), clamped safely.
    pub fn effective_scale(&self, monitor_dpi_scale: f32) -> f32 {
        (monitor_dpi_scale.clamp(1.0, 3.0) * self.scale.clamp(0.60, 1.60)).clamp(0.5, 4.0)
    }

    /// Dynamic logical half-extent around the wheel center, scaling automatically with
    /// `radius_outer` so outer rings, active crests, and the bottom nameplate pill NEVER clip or collide.
    pub fn half_extent(&self) -> f32 {
        (self.radius_outer.clamp(96.0, 180.0) + 96.0).ceil()
    }

    /// Dynamic square logical canvas size for the radial wheel overlay surface.
    pub fn surface_logical_size(&self) -> f32 {
        self.half_extent() * 2.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MediaAction {
    #[default]
    PlayPause,
    NextTrack,
    PrevTrack,
    VolumeUp,
    VolumeDown,
    VolumeMute,
}

impl MediaAction {
    pub const ALL: [Self; 6] = [
        Self::PlayPause,
        Self::NextTrack,
        Self::PrevTrack,
        Self::VolumeUp,
        Self::VolumeDown,
        Self::VolumeMute,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::PlayPause => "Play / Pause",
            Self::NextTrack => "Next Track",
            Self::PrevTrack => "Previous Track",
            Self::VolumeUp => "Volume Up",
            Self::VolumeDown => "Volume Down",
            Self::VolumeMute => "Mute Audio",
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            Self::PlayPause => "Play/Pause",
            Self::NextTrack => "Next",
            Self::PrevTrack => "Prev",
            Self::VolumeUp => "Vol +",
            Self::VolumeDown => "Vol -",
            Self::VolumeMute => "Mute",
        }
    }

    pub fn default_icon(self) -> &'static str {
        match self {
            Self::PlayPause => "play",
            Self::NextTrack => "skip-forward",
            Self::PrevTrack => "skip-back",
            Self::VolumeUp => "volume-up",
            Self::VolumeDown => "volume-down",
            Self::VolumeMute => "volume-x",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SystemAction {
    #[default]
    Screenshot,
    LockScreen,
    EmojiPicker,
    TaskManager,
    SnapLeft,
    SnapRight,
    MuteMic,
    Sleep,
}

impl SystemAction {
    pub const ALL: [Self; 8] = [
        Self::Screenshot,
        Self::LockScreen,
        Self::EmojiPicker,
        Self::TaskManager,
        Self::SnapLeft,
        Self::SnapRight,
        Self::MuteMic,
        Self::Sleep,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Screenshot => "Screenshot",
            Self::LockScreen => "Lock Screen",
            Self::EmojiPicker => "Emoji Picker",
            Self::TaskManager => "Task Manager",
            Self::SnapLeft => "Snap Left",
            Self::SnapRight => "Snap Right",
            Self::MuteMic => "Mute Mic",
            Self::Sleep => "Sleep PC",
        }
    }

    pub fn default_icon(self) -> &'static str {
        match self {
            Self::Screenshot => "camera",
            Self::LockScreen => "lock",
            Self::EmojiPicker => "spark",
            Self::TaskManager => "grid",
            Self::SnapLeft => "snap-left",
            Self::SnapRight => "snap-right",
            Self::MuteMic => "mic-off",
            Self::Sleep => "moon",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SliceConfig {
    pub label: String,
    #[serde(default = "default_icon")]
    pub icon: String,
    pub action: ActionConfig,
}

fn default_icon() -> String {
    "spark".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ActionConfig {
    LaunchApp {
        command: String,
        #[serde(default)]
        args: Vec<String>,
    },
    OpenUrl {
        url: String,
    },
    OpenFolder {
        path: String,
    },
    Hotkey {
        keys: Vec<String>,
    },
    Media {
        command: MediaAction,
    },
    Snippet {
        text: String,
        #[serde(default = "default_true")]
        restore_clipboard: bool,
    },
    System {
        command: SystemAction,
    },
    SubMenu {
        #[serde(default)]
        items: Vec<SliceConfig>,
    },
}

impl ActionConfig {
    pub fn tag(&self) -> &'static str {
        match self {
            Self::LaunchApp { .. } => "APP",
            Self::OpenUrl { .. } => "URL",
            Self::OpenFolder { .. } => "DIR",
            Self::Hotkey { .. } => "KEY",
            Self::Media { .. } => "MED",
            Self::Snippet { .. } => "TXT",
            Self::System { .. } => "SYS",
            Self::SubMenu { .. } => "SUB",
        }
    }

    /// Concise human-readable preview of what this action will actually execute
    /// (shown on the radial wheel's bottom HUD nameplate instead of repeating the slot label!).
    pub fn subtitle_preview(&self) -> String {
        match self {
            Self::LaunchApp { command, args } => {
                let name = Path::new(command.trim())
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or(command.trim());
                if name.is_empty() {
                    "Not configured".to_string()
                } else if args.is_empty() {
                    name.to_string()
                } else {
                    format!("{name} {}", args.join(" "))
                }
            }
            Self::OpenUrl { url } => {
                let s = url.trim();
                let cleaned = s
                    .strip_prefix("https://")
                    .or_else(|| s.strip_prefix("http://"))
                    .unwrap_or(s);
                let cleaned = cleaned.strip_prefix("www.").unwrap_or(cleaned);
                if cleaned.is_empty() {
                    "Not configured".to_string()
                } else {
                    cleaned.trim_end_matches('/').to_string()
                }
            }
            Self::OpenFolder { path } => {
                let s = path.trim();
                if s.is_empty() {
                    "Not configured".to_string()
                } else {
                    s.to_string()
                }
            }
            Self::Hotkey { keys } => {
                if keys.is_empty() {
                    "No keys set".to_string()
                } else {
                    keys.join("+")
                }
            }
            Self::Media { command } => command.label().to_string(),
            Self::Snippet { text, .. } => {
                let single_line = text.trim().replace(['\r', '\n'], " ");
                if single_line.is_empty() {
                    "Empty snippet".to_string()
                } else {
                    single_line
                }
            }
            Self::System { command } => command.label().to_string(),
            Self::SubMenu { items } => format!("{} slots", items.len()),
        }
    }

    /// Returns a single editable string representation for Orbitz Studio.
    pub fn target_display(&self) -> String {
        match self {
            Self::LaunchApp { command, .. } => command.clone(),
            Self::OpenUrl { url } => url.clone(),
            Self::OpenFolder { path } => path.clone(),
            Self::Hotkey { keys } => keys.join("+"),
            Self::Media { command } => command.label().to_string(),
            Self::Snippet { text, .. } => text.clone(),
            Self::System { command } => command.label().to_string(),
            Self::SubMenu { items } => format!("{} sub-slots", items.len()),
        }
    }

    pub fn args_display(&self) -> String {
        match self {
            Self::LaunchApp { args, .. } => args.join(" "),
            _ => String::new(),
        }
    }

    pub fn set_args_string(&mut self, value: &str) {
        if let Self::LaunchApp { args, .. } = self {
            *args = split_shell_args(value);
        }
    }

    /// Updates the target string in-place while preserving the action variant and existing args.
    pub fn set_target_string(&mut self, value: String) {
        match self {
            Self::LaunchApp { command, .. } => *command = value,
            Self::OpenUrl { url } => *url = value,
            Self::OpenFolder { path } => *path = value,
            Self::Hotkey { keys } => {
                *keys = value
                    .split('+')
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect();
            }
            Self::Snippet { text, .. } => *text = value,
            Self::Media { .. } | Self::System { .. } | Self::SubMenu { .. } => {}
        }
    }
}

/// Splits a simple argument string honoring double/single quotes.
pub fn split_shell_args(raw: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    for ch in raw.chars() {
        match (quote, ch) {
            (Some(q), c) if c == q => {
                quote = None;
            }
            (None, '"' | '\'') => {
                quote = Some(ch);
            }
            (None, c) if c.is_whitespace() => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            }
            _ => cur.push(ch),
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

#[cfg(target_os = "linux")]
fn find_linux_executable(candidates: &[&str], fallback: &str) -> String {
    let path_var = std::env::var_os("PATH").unwrap_or_default();
    for &cand in candidates {
        if cand.is_empty() {
            continue;
        }
        if cand.contains('/') {
            if Path::new(cand).is_file() {
                return cand.to_string();
            }
            continue;
        }
        for dir in std::env::split_paths(&path_var) {
            if dir.join(cand).is_file() {
                return cand.to_string();
            }
        }
    }
    fallback.to_string()
}

/// Balanced, genuinely useful default 8-slice clock-face layout showcasing Orbitz's core capabilities.
pub fn default_slices() -> Vec<SliceConfig> {
    let (term_app, setting_action, explorer_action, notes_app) = if cfg!(target_os = "windows") {
        (
            "cmd.exe".to_string(),
            ActionConfig::OpenUrl {
                url: "ms-settings:".to_string(),
            },
            ActionConfig::LaunchApp {
                command: "explorer.exe".to_string(),
                args: vec![],
            },
            "notepad.exe".to_string(),
        )
    } else if cfg!(target_os = "macos") {
        (
            "/System/Applications/Utilities/Terminal.app".to_string(),
            ActionConfig::LaunchApp {
                command: "/System/Applications/System Settings.app".to_string(),
                args: vec![],
            },
            ActionConfig::LaunchApp {
                command: "/System/Library/CoreServices/Finder.app".to_string(),
                args: vec![],
            },
            "/System/Applications/Notes.app".to_string(),
        )
    } else {
        #[cfg(target_os = "linux")]
        let (term, settings, editor) = {
            let env_term = std::env::var("TERMINAL").unwrap_or_default();
            let term = find_linux_executable(
                &[
                    env_term.as_str(),
                    "xdg-terminal-exec",
                    "ghostty",
                    "kitty",
                    "alacritty",
                    "wezterm",
                    "foot",
                    "konsole",
                    "kgx",
                    "gnome-terminal",
                    "xfce4-terminal",
                    "x-terminal-emulator",
                    "xterm",
                ],
                "xterm",
            );
            let settings = find_linux_executable(
                &[
                    "systemsettings",
                    "gnome-control-center",
                    "xfce4-settings-manager",
                    "cinnamon-settings",
                    "cosmic-settings",
                ],
                "gnome-control-center",
            );
            let editor = find_linux_executable(
                &[
                    "gnome-text-editor",
                    "kate",
                    "kwrite",
                    "mousepad",
                    "xed",
                    "pluma",
                    "gedit",
                    "featherpad",
                ],
                "gnome-text-editor",
            );
            (term, settings, editor)
        };
        #[cfg(not(target_os = "linux"))]
        let (term, settings, editor) = (
            "xterm".to_string(),
            "gnome-control-center".to_string(),
            "gnome-text-editor".to_string(),
        );
        (
            term,
            ActionConfig::LaunchApp {
                command: settings,
                args: vec![],
            },
            ActionConfig::OpenFolder {
                path: "~".to_string(),
            },
            editor,
        )
    };

    vec![
        // 01 — N (12:00): Media Sub-Menu / Play
        SliceConfig {
            label: "Media".to_string(),
            icon: "music".to_string(),
            action: ActionConfig::SubMenu {
                items: vec![
                    SliceConfig {
                        label: "Play/Pause".to_string(),
                        icon: "play".to_string(),
                        action: ActionConfig::Media {
                            command: MediaAction::PlayPause,
                        },
                    },
                    SliceConfig {
                        label: "Next".to_string(),
                        icon: "skip-forward".to_string(),
                        action: ActionConfig::Media {
                            command: MediaAction::NextTrack,
                        },
                    },
                    SliceConfig {
                        label: "Vol +".to_string(),
                        icon: "volume-up".to_string(),
                        action: ActionConfig::Media {
                            command: MediaAction::VolumeUp,
                        },
                    },
                    SliceConfig {
                        label: "Mute".to_string(),
                        icon: "volume-x".to_string(),
                        action: ActionConfig::Media {
                            command: MediaAction::VolumeMute,
                        },
                    },
                    SliceConfig {
                        label: "Vol -".to_string(),
                        icon: "volume-down".to_string(),
                        action: ActionConfig::Media {
                            command: MediaAction::VolumeDown,
                        },
                    },
                    SliceConfig {
                        label: "Prev".to_string(),
                        icon: "skip-back".to_string(),
                        action: ActionConfig::Media {
                            command: MediaAction::PrevTrack,
                        },
                    },
                ],
            },
        },
        // 02 — NE (1:30): Screenshot
        SliceConfig {
            label: "Capture".to_string(),
            icon: "camera".to_string(),
            action: ActionConfig::System {
                command: SystemAction::Screenshot,
            },
        },
        // 03 — E (3:00): Explorer / Files
        SliceConfig {
            label: "Files".to_string(),
            icon: "folder".to_string(),
            action: explorer_action,
        },
        // 04 — SE (4:30): Settings
        SliceConfig {
            label: "Settings".to_string(),
            icon: "sliders".to_string(),
            action: setting_action,
        },
        // 05 — S (6:00): Terminal
        SliceConfig {
            label: "Terminal".to_string(),
            icon: "terminal".to_string(),
            action: ActionConfig::LaunchApp {
                command: term_app,
                args: vec![],
            },
        },
        // 06 — SW (7:30): Task Manager
        SliceConfig {
            label: "Task Mgr".to_string(),
            icon: "grid".to_string(),
            action: ActionConfig::System {
                command: SystemAction::TaskManager,
            },
        },
        // 07 — W (9:00): Quick Notes
        SliceConfig {
            label: "Notes".to_string(),
            icon: "clipboard".to_string(),
            action: ActionConfig::LaunchApp {
                command: notes_app,
                args: vec![],
            },
        },
        // 08 — NW (10:30): Emoji Picker
        SliceConfig {
            label: "Emoji".to_string(),
            icon: "spark".to_string(),
            action: ActionConfig::System {
                command: SystemAction::EmojiPicker,
            },
        },
    ]
}

impl Default for OrbitzConfig {
    fn default() -> Self {
        Self {
            schema_version: default_schema_version(),
            general: GeneralConfig::default(),
            wheel: WheelConfig::default(),
            slices: default_slices(),
        }
    }
}

impl OrbitzConfig {
    pub fn default_config_path() -> PathBuf {
        if let Some(proj) = ProjectDirs::from("dev", "orbitz", "orbitz") {
            proj.config_dir().join("orbitz.toml")
        } else {
            PathBuf::from("orbitz.toml")
        }
    }

    pub fn load_or_create(path: &Path) -> Result<Self, ConfigError> {
        if path.exists() {
            Self::load_from_path(path)
        } else {
            let cfg = Self::default();
            cfg.save_to_path(path)?;
            Ok(cfg)
        }
    }

    pub fn load_from_path(path: &Path) -> Result<Self, ConfigError> {
        let raw = fs::read_to_string(path)?;
        let mut cfg: Self = toml::from_str(&raw)?;
        cfg.sanitize();
        cfg.validate()?;
        Ok(cfg)
    }

    /// Normalizes float rounding and enforces safe geometric invariants before saving/applying.
    pub fn sanitize(&mut self) {
        // Round to clean decimal values so TOML never writes `0.4000000059604645`
        if !self.general.sfx_volume.is_finite() {
            self.general.sfx_volume = default_sfx_volume();
        }
        self.general.sfx_volume = (self.general.sfx_volume.clamp(0.0, 1.0) * 100.0).round() / 100.0;

        if !self.wheel.scale.is_finite() {
            self.wheel.scale = default_wheel_scale();
        }
        self.wheel.scale = (self.wheel.scale.clamp(0.60, 1.60) * 100.0).round() / 100.0;

        if !self.wheel.radius_inner.is_finite() {
            self.wheel.radius_inner = default_radius_inner();
        }
        if !self.wheel.radius_outer.is_finite() {
            self.wheel.radius_outer = default_radius_outer();
        }
        self.wheel.radius_inner = self.wheel.radius_inner.clamp(24.0, 64.0).round();
        self.wheel.radius_outer = self.wheel.radius_outer.clamp(108.0, 176.0).round();
        if self.wheel.radius_outer - self.wheel.radius_inner < 60.0 {
            self.wheel.radius_outer = (self.wheel.radius_inner + 60.0).min(176.0);
            self.wheel.radius_inner = (self.wheel.radius_outer - 60.0).max(24.0);
        }
        self.wheel.expert_flick_ms = self.wheel.expert_flick_ms.clamp(60, 350);
        if !self.wheel.expert_flick_dist.is_finite() {
            self.wheel.expert_flick_dist = default_expert_flick_dist();
        }
        self.wheel.expert_flick_dist = self.wheel.expert_flick_dist.clamp(25.0, 140.0).round();
    }

    pub fn save_to_path(&self, path: &Path) -> Result<(), ConfigError> {
        let mut clean = self.clone();
        clean.sanitize();
        clean.validate()?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let content = toml::to_string_pretty(&clean)?;
        let tmp = path.with_extension("toml.tmp");
        fs::write(&tmp, &content)?;
        let mut last_err = None;
        for attempt in 0..3 {
            match fs::rename(&tmp, path) {
                Ok(()) => return Ok(()),
                Err(err) => {
                    last_err = Some(err);
                    if attempt < 2 {
                        std::thread::sleep(std::time::Duration::from_millis(15));
                    }
                }
            }
        }
        let _ = fs::remove_file(&tmp);
        if let Err(err) = fs::write(path, content) {
            return Err(ConfigError::Io(last_err.unwrap_or(err)));
        }
        Ok(())
    }

    pub fn validate(&self) -> Result<(), ConfigError> {
        if self.slices.is_empty() || self.slices.len() > 8 {
            return Err(ConfigError::Validation(format!(
                "Wheel must have 1..=8 slices (found {})",
                self.slices.len()
            )));
        }
        for (idx, slice) in self.slices.iter().enumerate() {
            if let ActionConfig::SubMenu { items } = &slice.action {
                if items.len() > 8 {
                    return Err(ConfigError::Validation(format!(
                        "SubMenu at slot {} cannot exceed 8 items (found {})",
                        idx + 1,
                        items.len()
                    )));
                }
                if items
                    .iter()
                    .any(|child| matches!(child.action, ActionConfig::SubMenu { .. }))
                {
                    return Err(ConfigError::Validation(format!(
                        "SubMenu at slot {} cannot contain nested SubMenus",
                        idx + 1
                    )));
                }
            }
        }
        if !self.wheel.scale.is_finite() || !(0.60..=1.60).contains(&self.wheel.scale) {
            return Err(ConfigError::Validation(
                "wheel.scale must be within 0.60..=1.60".to_string(),
            ));
        }
        if !self.wheel.radius_inner.is_finite()
            || !self.wheel.radius_outer.is_finite()
            || self.wheel.radius_inner < 20.0
            || self.wheel.radius_outer > 180.0
            || (self.wheel.radius_outer - self.wheel.radius_inner) < 56.0
        {
            return Err(ConfigError::Validation(
                "wheel radii must satisfy 20 <= radius_inner, radius_outer <= 180, and radius_outer - radius_inner >= 56"
                    .to_string(),
            ));
        }
        if !self.general.sfx_volume.is_finite()
            || !(0.0..=1.0).contains(&self.general.sfx_volume)
        {
            return Err(ConfigError::Validation(
                "general.sfx_volume must be within 0.0..=1.0".to_string(),
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_roundtrip() {
        let cfg = OrbitzConfig::default();
        cfg.validate().unwrap();
        let serialized = toml::to_string_pretty(&cfg).unwrap();
        let parsed: OrbitzConfig = toml::from_str(&serialized).unwrap();
        assert_eq!(parsed.slices.len(), 8);
        assert_eq!(parsed.general.theme, ThemeId::Astral01);
    }

    #[test]
    fn trigger_parsing_handles_none_chords_and_plus() {
        assert_eq!(TriggerSpec::parse(""), TriggerSpec::None);
        assert_eq!(TriggerSpec::parse("None"), TriggerSpec::None);
        assert_eq!(TriggerSpec::parse("Shift"), TriggerSpec::None);
        assert_eq!(TriggerSpec::parse("Mouse4"), TriggerSpec::Mouse4);
        assert_eq!(TriggerSpec::parse("xbutton2"), TriggerSpec::Mouse5);
        assert_eq!(
            TriggerSpec::parse("Ctrl+Space"),
            TriggerSpec::KeyChord {
                ctrl: true,
                alt: false,
                shift: false,
                meta: false,
                key: "SPACE".to_string(),
            }
        );
        assert_eq!(
            TriggerSpec::parse("Ctrl++"),
            TriggerSpec::KeyChord {
                ctrl: true,
                alt: false,
                shift: false,
                meta: false,
                key: "PLUS".to_string(),
            }
        );
    }

    #[test]
    fn validation_rejects_out_of_bounds_radii_and_volume() {
        let mut cfg = OrbitzConfig::default();
        cfg.wheel.radius_outer = 500.0;
        assert!(cfg.validate().is_err());

        let mut cfg2 = OrbitzConfig::default();
        cfg2.wheel.radius_inner = 60.0;
        cfg2.wheel.radius_outer = 100.0; // gap 40 < 56
        assert!(cfg2.validate().is_err());

        let mut cfg3 = OrbitzConfig::default();
        cfg3.general.sfx_volume = -0.5;
        assert!(cfg3.validate().is_err());
    }

    #[test]
    fn sanitize_fixes_float_noise_and_crushed_ring() {
        let mut cfg = OrbitzConfig::default();
        cfg.general.sfx_volume = 0.4001_f32;
        cfg.wheel.radius_inner = 58.0;
        cfg.wheel.radius_outer = 112.0; // gap 54 -> expanded to 60
        cfg.sanitize();
        cfg.validate().unwrap();
        assert_eq!(cfg.general.sfx_volume, 0.4);
        assert!(cfg.wheel.radius_outer - cfg.wheel.radius_inner >= 60.0);
    }

    #[test]
    fn v2_legacy_toml_loads_cleanly() {
        let legacy = r#"
schema_version = 2
[general]
theme = "yorha-02"
trigger = "Ctrl+Space"
fallback_trigger = ""
mode = "toggle"
sfx_volume = 0.4

[wheel]
radius_inner = 46.0
radius_outer = 140.0

[[slices]]
label = "YOUTUBE"
icon = "play"
[slices.action]
type = "open_url"
url = "https://www.youtube.com"
"#;
        let mut cfg: OrbitzConfig = toml::from_str(legacy).unwrap();
        cfg.sanitize();
        cfg.validate().unwrap();
        assert_eq!(TriggerSpec::parse(&cfg.general.fallback_trigger), TriggerSpec::None);
        assert!(cfg.general.auto_save);
    }
}
