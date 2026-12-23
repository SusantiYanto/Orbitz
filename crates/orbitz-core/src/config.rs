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
    2
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TriggerMode {
    #[default]
    Hold,
    Toggle,
}

/// Parsed trigger binding supporting side mouse buttons and arbitrary keyboard chords.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TriggerSpec {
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
    pub fn parse(raw: &str) -> Self {
        let trimmed = raw.trim();
        let lower = trimmed.to_ascii_lowercase();
        match lower.as_str() {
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

        for part in trimmed.split('+') {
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

        if key.is_empty() {
            Self::KeyChord {
                ctrl: false,
                alt: true,
                shift: false,
                meta: false,
                key: "Q".to_string(),
            }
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
    pub start_at_login: bool,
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
            start_at_login: false,
            sfx_enabled: true,
            sfx_volume: 0.35,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WheelConfig {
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
            radius_inner: default_radius_inner(),
            radius_outer: default_radius_outer(),
            expert_flick_ms: default_expert_flick_ms(),
            expert_flick_dist: default_expert_flick_dist(),
            show_telemetry_ring: true,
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
}

impl ActionConfig {
    pub fn tag(&self) -> &'static str {
        match self {
            Self::LaunchApp { .. } => "APP",
            Self::OpenUrl { .. } => "URL",
            Self::OpenFolder { .. } => "DIR",
            Self::Hotkey { .. } => "KEY",
        }
    }

    /// Returns a single editable string representation for Orbitz Studio.
    pub fn target_display(&self) -> String {
        match self {
            Self::LaunchApp { command, .. } => command.clone(),
            Self::OpenUrl { url } => url.clone(),
            Self::OpenFolder { path } => path.clone(),
            Self::Hotkey { keys } => keys.join("+"),
        }
    }

    /// Updates the target string in-place while preserving the action variant and existing args.
    pub fn set_target_string(&mut self, value: String) {
        match self {
            Self::LaunchApp { command, .. } => {
                *command = value;
            }
            Self::OpenUrl { url } => *url = value,
            Self::OpenFolder { path } => *path = value,
            Self::Hotkey { keys } => {
                *keys = value
                    .split('+')
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect();
            }
        }
    }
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

/// Default 8-slice ergonomic clock-face layout (symmetrical functional grouping):
/// Cardinals (fastest flicks): 01 N YOUTUBE | 03 E EXPLORER | 05 S CMD | 07 W NOTEPAD
/// Diagonals (paired tools):   02 NE CAPTURE | 04 SE SETTING | 06 SW TASK MGR | 08 NW EMOJI
pub fn default_slices() -> Vec<SliceConfig> {
    let (cmd_app, setting_action, explorer_action, taskmgr_app, notepad_app, capture_keys, emoji_keys) =
        if cfg!(target_os = "windows") {
            (
                "cmd.exe".to_string(),
                ActionConfig::OpenUrl {
                    url: "ms-settings:".to_string(),
                },
                ActionConfig::LaunchApp {
                    command: "explorer.exe".to_string(),
                    args: vec![],
                },
                "taskmgr.exe".to_string(),
                "notepad.exe".to_string(),
                vec!["Win".to_string(), "Shift".to_string(), "S".to_string()],
                vec!["Win".to_string(), ".".to_string()],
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
                "/System/Applications/Utilities/Activity Monitor.app".to_string(),
                "/System/Applications/Notes.app".to_string(),
                vec!["Cmd".to_string(), "Shift".to_string(), "4".to_string()],
                vec!["Ctrl".to_string(), "Cmd".to_string(), "Space".to_string()],
            )
        } else {
            #[cfg(target_os = "linux")]
            let (term, settings, monitor, editor) = {
                let env_term = std::env::var("TERMINAL").unwrap_or_default();
                let term_cands = [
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
                ];
                let term = find_linux_executable(&term_cands, "xterm");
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
                let monitor = find_linux_executable(
                    &[
                        "plasma-systemmonitor",
                        "gnome-system-monitor",
                        "xfce4-taskmanager",
                        "missioncenter",
                        "ksysguard",
                    ],
                    "gnome-system-monitor",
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
                (term, settings, monitor, editor)
            };
            #[cfg(not(target_os = "linux"))]
            let (term, settings, monitor, editor) = (
                "xterm".to_string(),
                "gnome-control-center".to_string(),
                "gnome-system-monitor".to_string(),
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
                monitor,
                editor,
                vec!["Win".to_string(), "Shift".to_string(), "S".to_string()],
                vec!["Ctrl".to_string(), ".".to_string()],
            )
        };

    vec![
        // 01 — North (12:00): Media / Web
        SliceConfig {
            label: "YOUTUBE".to_string(),
            icon: "play".to_string(),
            action: ActionConfig::OpenUrl {
                url: "https://www.youtube.com".to_string(),
            },
        },
        // 02 — North-East (1:30): Quick Capture Hotkey
        SliceConfig {
            label: "CAPTURE".to_string(),
            icon: "camera".to_string(),
            action: ActionConfig::Hotkey { keys: capture_keys },
        },
        // 03 — East (3:00): Everyday File Explorer
        SliceConfig {
            label: "EXPLORER".to_string(),
            icon: "folder".to_string(),
            action: explorer_action,
        },
        // 04 — South-East (4:30): System Settings
        SliceConfig {
            label: "SETTING".to_string(),
            icon: "sliders".to_string(),
            action: setting_action,
        },
        // 05 — South (6:00): Power Terminal
        SliceConfig {
            label: "CMD".to_string(),
            icon: "terminal".to_string(),
            action: ActionConfig::LaunchApp {
                command: cmd_app,
                args: vec![],
            },
        },
        // 06 — South-West (7:30): System Monitor (paired with SETTING)
        SliceConfig {
            label: "TASK MGR".to_string(),
            icon: "grid".to_string(),
            action: ActionConfig::LaunchApp {
                command: taskmgr_app,
                args: vec![],
            },
        },
        // 07 — West (9:00): Quick Notes (paired with EXPLORER)
        SliceConfig {
            label: "NOTEPAD".to_string(),
            icon: "clipboard".to_string(),
            action: ActionConfig::LaunchApp {
                command: notepad_app,
                args: vec![],
            },
        },
        // 08 — North-West (10:30): Quick Emoji Hotkey (paired with CAPTURE)
        SliceConfig {
            label: "EMOJI".to_string(),
            icon: "spark".to_string(),
            action: ActionConfig::Hotkey { keys: emoji_keys },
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
        let cfg: Self = toml::from_str(&raw)?;
        cfg.validate()?;
        Ok(cfg)
    }

    pub fn save_to_path(&self, path: &Path) -> Result<(), ConfigError> {
        self.validate()?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let content = toml::to_string_pretty(self)?;
        let tmp = path.with_extension("toml.tmp");
        fs::write(&tmp, &content)?;
        // Retry briefly in case a file watcher or AV transiently locks the target on Windows.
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
        if self.wheel.radius_inner < 16.0 || self.wheel.radius_inner >= self.wheel.radius_outer {
            return Err(ConfigError::Validation(
                "wheel.radius_inner must be >= 16 and < wheel.radius_outer".to_string(),
            ));
        }
        if !self.general.sfx_volume.is_finite() {
            return Err(ConfigError::Validation(
                "general.sfx_volume must be a finite number".to_string(),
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
    fn trigger_parsing() {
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
    }
}
