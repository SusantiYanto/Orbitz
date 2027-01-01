use crate::PlatformRuntime;
use orbitz_core::{ActionConfig, MediaAction, SystemAction};
use std::path::Path;
use std::process::Command;
use std::thread;
use std::time::Duration;

fn is_local_host_prefix(s: &str) -> bool {
    let host = s.split('/').next().unwrap_or(s);
    let host_no_port = if host.starts_with('[') {
        host.split(']').next().unwrap_or(host).trim_start_matches('[')
    } else {
        host.split(':').next().unwrap_or(host)
    };
    host_no_port.eq_ignore_ascii_case("localhost")
        || host_no_port == "::1"
        || host_no_port.starts_with("127.")
        || host_no_port.starts_with("192.168.")
        || host_no_port.starts_with("10.")
}

/// Normalizes a user-supplied URL or OS URI scheme so bare domains (`youtube.com`),
/// local dev addresses (`localhost`, `127.0.0.1:8080`), and native OS URI schemes
/// (`ms-settings:`, `mailto:`, `steam:`) all open cleanly without breaking Windows drive paths.
pub fn normalize_url_target(raw: &str) -> String {
    let target = raw.trim();
    if target.is_empty() {
        return String::new();
    }
    if target.contains("://") {
        let after = target.split_once("://").map(|(_, r)| r).unwrap_or("");
        if after.trim().is_empty() {
            return String::new();
        }
        return target.to_string();
    }
    // Never mistake a Windows drive path like `C:\Windows` for a URI scheme!
    let bytes = target.as_bytes();
    if bytes.len() >= 2
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && bytes.get(2).is_some_and(|&b| b == b'\\' || b == b'/')
    {
        return target.to_string();
    }
    if is_local_host_prefix(target) {
        return format!("http://{target}");
    }
    if let Some((scheme, rest)) = target.split_once(':') {
        let valid_scheme = scheme.len() >= 2
            && scheme.as_bytes()[0].is_ascii_alphabetic()
            && scheme
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.'));
        let looks_like_host_port = !rest.is_empty()
            && rest
                .split('/')
                .next()
                .map(|port| !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()))
                .unwrap_or(false);
        if valid_scheme && !looks_like_host_port {
            return target.to_string();
        }
    }
    format!("https://{target}")
}

/// Expands `~`, `~/`, `~\`, and Windows `%ENVVAR%` / Unix `$HOME` in folder paths.
pub fn expand_folder_path(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let home = std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .unwrap_or_default();

    let mut out = if trimmed == "~" {
        if !home.is_empty() {
            home.clone()
        } else {
            trimmed.to_string()
        }
    } else if (trimmed.starts_with("~/") || trimmed.starts_with("~\\")) && !home.is_empty() {
        format!("{home}{}", &trimmed[1..])
    } else {
        trimmed.to_string()
    };

    // Expand Windows `%VAR%` environment variables (e.g. `%USERPROFILE%\Desktop`, `%APPDATA%`)
    let mut expanded = String::with_capacity(out.len());
    let chars: Vec<char> = out.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '%'
            && let Some(end_rel) = chars[i + 1..].iter().position(|&c| c == '%')
            && end_rel > 0
        {
            let var_name: String = chars[i + 1..i + 1 + end_rel].iter().collect();
            if let Ok(val) = std::env::var(&var_name) {
                expanded.push_str(&val);
                i += end_rel + 2;
                continue;
            }
        }
        expanded.push(chars[i]);
        i += 1;
    }
    out = expanded;
    out
}

/// Splits a raw app command string when `args` is empty and the user typed inline flags
/// like `wt.exe -d C:\Projects`, while preserving full paths with spaces (`C:\Program Files\...\app.exe`).
pub fn resolve_app_command_and_args(command: &str, args: &[String]) -> (String, Vec<String>) {
    let trimmed = command.trim();
    if !args.is_empty() || trimmed.is_empty() {
        return (trimmed.to_string(), args.to_vec());
    }
    // If the entire string points to an existing file/shortcut, never split it!
    if Path::new(trimmed).exists() {
        return (trimmed.to_string(), Vec::new());
    }
    // Quoted executable + args: `"C:\Program Files\App\app.exe" --flag`
    if let Some(rest) = trimmed.strip_prefix('"')
        && let Some(end_q) = rest.find('"')
    {
        let exe = rest[..end_q].trim().to_string();
        let tail = rest[end_q + 1..].trim();
        let parsed_args = orbitz_core::config::split_shell_args(tail);
        return (exe, parsed_args);
    }
    if trimmed.contains(char::is_whitespace) {
        let parts = orbitz_core::config::split_shell_args(trimmed);
        if parts.len() > 1 {
            return (parts[0].clone(), parts[1..].to_vec());
        }
    }
    (trimmed.to_string(), Vec::new())
}

/// Expands lightweight snippet template variables (`{{date}}`, `{{time}}`, `{{clipboard}}`).
pub fn expand_snippet_template(template: &str, current_clipboard: Option<&str>) -> String {
    let mut out = template.to_string();
    if out.contains("{{clipboard}}") {
        out = out.replace("{{clipboard}}", current_clipboard.unwrap_or(""));
    }
    if out.contains("{{date}}") || out.contains("{{time}}") {
        let (date_str, time_str) = current_local_date_time();
        out = out.replace("{{date}}", &date_str);
        out = out.replace("{{time}}", &time_str);
    }
    out
}

fn current_local_date_time() -> (String, String) {
    // Zero-dependency UTC/local approximation via std::time (ISO date/time)
    #[cfg(target_os = "windows")]
    {
        #[repr(C)]
        struct SystemTimeWin {
            year: u16,
            month: u16,
            day_of_week: u16,
            day: u16,
            hour: u16,
            minute: u16,
            second: u16,
            milliseconds: u16,
        }
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetLocalTime(lp_system_time: *mut SystemTimeWin);
        }
        let mut st = SystemTimeWin {
            year: 2026,
            month: 1,
            day_of_week: 0,
            day: 1,
            hour: 0,
            minute: 0,
            second: 0,
            milliseconds: 0,
        };
        unsafe { GetLocalTime(&mut st) };
        (
            format!("{:04}-{:02}-{:02}", st.year, st.month, st.day),
            format!("{:02}:{:02}", st.hour, st.minute),
        )
    }
    #[cfg(not(target_os = "windows"))]
    {
        let date = Command::new("date")
            .arg("+%Y-%m-%d")
            .output()
            .ok()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "2026-01-01".to_string());
        let time = Command::new("date")
            .arg("+%H:%M")
            .output()
            .ok()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "00:00".to_string());
        (date, time)
    }
}

/// Launches a native Windows app cleanly via `CreateProcessW` / `App Paths` / `ShellExecuteW`,
/// NEVER falling back to `explorer.exe <name>` (which hijacks the default web browser!).
#[cfg(target_os = "windows")]
fn launch_app_windows(exe: &str, args: &[String]) {
    use std::os::windows::process::CommandExt;
    const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;
    const ERROR_ELEVATION_REQUIRED: i32 = 740;

    let lower = exe.to_ascii_lowercase();
    let args_joined = if args.is_empty() {
        None
    } else {
        let joined = args
            .iter()
            .map(|a| {
                if a.contains(char::is_whitespace) {
                    format!("\"{a}\"")
                } else {
                    a.clone()
                }
            })
            .collect::<Vec<_>>()
            .join(" ");
        Some(joined)
    };

    // 1. Shortcuts (.lnk / .url / .appref-ms) and Control Panel / MMC items: open directly via Win32 ShellExecuteW
    if lower.ends_with(".lnk")
        || lower.ends_with(".url")
        || lower.ends_with(".appref-ms")
        || lower.ends_with(".msc")
        || lower.ends_with(".cpl")
    {
        if !crate::windows_impl::shell_execute_open_win32(exe, args_joined.as_deref()) {
            log::error!("Failed to open Windows shortcut/item '{exe}'");
        }
        return;
    }

    // 2. Console shells (cmd.exe, powershell.exe, pwsh.exe) MUST get a visible console from GUI daemon!
    let base_name = Path::new(exe)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(exe)
        .to_ascii_lowercase();
    let is_console_shell = matches!(
        base_name.as_str(),
        "cmd" | "cmd.exe" | "powershell" | "powershell.exe" | "pwsh" | "pwsh.exe"
    );

    let mut cmd = Command::new(exe);
    cmd.args(args);
    if is_console_shell {
        cmd.creation_flags(CREATE_NEW_CONSOLE);
    }
    if let Some(parent) = Path::new(exe).parent().filter(|p| p.exists()) {
        cmd.current_dir(parent);
    }

    match cmd.spawn() {
        Ok(_) => return,
        Err(err) if err.raw_os_error() == Some(ERROR_ELEVATION_REQUIRED) => {
            // UAC-elevated apps like taskmgr.exe / regedit.exe require ShellExecuteW!
            if !crate::windows_impl::shell_execute_open_win32(exe, args_joined.as_deref()) {
                log::error!("Failed to launch elevated app '{exe}' via ShellExecuteW");
            }
            return;
        }
        Err(_) => {}
    }

    // 3. Look up Windows App Paths registry (handles chrome, spotify, firefox, winword, etc.)
    if let Some(resolved) = crate::windows_impl::lookup_app_path_win32(exe) {
        let mut reg_cmd = Command::new(&resolved);
        reg_cmd.args(args);
        if let Some(parent) = Path::new(&resolved).parent().filter(|p| p.exists()) {
            reg_cmd.current_dir(parent);
        }
        if reg_cmd.spawn().is_ok() {
            return;
        }
        if Path::new(&resolved).exists()
            && crate::windows_impl::shell_execute_open_win32(&resolved, args_joined.as_deref())
        {
            return;
        }
    }

    // 4. Direct existing file on disk or System32 binary (never pass unknown bare strings to ShellExecute/Explorer!)
    if Path::new(exe).exists() {
        if !crate::windows_impl::shell_execute_open_win32(exe, args_joined.as_deref()) {
            log::error!("Failed to open existing file '{exe}' via ShellExecuteW");
        }
        return;
    }

    if !exe.contains(['\\', '/'])
        && let Ok(windir) = std::env::var("WINDIR")
    {
        let sys_candidate = if lower.ends_with(".exe") {
            Path::new(&windir).join("System32").join(exe)
        } else {
            Path::new(&windir).join("System32").join(format!("{exe}.exe"))
        };
        if sys_candidate.exists()
            && let Some(full) = sys_candidate.to_str()
            && crate::windows_impl::shell_execute_open_win32(full, args_joined.as_deref())
        {
            return;
        }
    }

    log::error!("Could not find or launch Windows app '{exe}' (refusing browser fallback)");
}

/// Opens a local file or folder with the OS default handler (instant native Win32 on Windows,
/// xdg-open / LaunchServices on Linux & macOS).
pub fn open_path_default(path: &Path) {
    let owned = path.to_path_buf();
    thread::spawn(move || {
        let Some(target) = owned.to_str() else {
            return;
        };
        if target.trim().is_empty() {
            return;
        }
        #[cfg(target_os = "windows")]
        {
            if !crate::windows_impl::shell_execute_open_win32(target, None) {
                log::error!("Failed to open path '{target}' via ShellExecuteW");
            }
        }
        #[cfg(not(target_os = "windows"))]
        if let Err(err) = open::that(&owned) {
            log::error!("Failed to open path '{target}': {err}");
        }
    });
}

#[cfg(target_os = "linux")]
fn spawn_first_linux_cmd(candidates: &[(&str, &[&str])]) -> bool {
    for &(bin, args) in candidates {
        if Command::new(bin).args(args).spawn().is_ok() {
            return true;
        }
    }
    false
}

#[cfg(target_os = "linux")]
fn execute_media_action_linux(command: MediaAction) {
    thread::spawn(move || {
        let handled = match command {
            MediaAction::PlayPause => {
                spawn_first_linux_cmd(&[("playerctl", &["play-pause"])])
            }
            MediaAction::NextTrack => {
                spawn_first_linux_cmd(&[("playerctl", &["next"])])
            }
            MediaAction::PrevTrack => {
                spawn_first_linux_cmd(&[("playerctl", &["previous"])])
            }
            MediaAction::VolumeUp => spawn_first_linux_cmd(&[
                ("wpctl", &["set-volume", "-l", "1.5", "@DEFAULT_AUDIO_SINK@", "5%+"]),
                ("pactl", &["set-sink-volume", "@DEFAULT_SINK@", "+5%"]),
            ]),
            MediaAction::VolumeDown => spawn_first_linux_cmd(&[
                ("wpctl", &["set-volume", "@DEFAULT_AUDIO_SINK@", "5%-"]),
                ("pactl", &["set-sink-volume", "@DEFAULT_SINK@", "-5%"]),
            ]),
            MediaAction::VolumeMute => spawn_first_linux_cmd(&[
                ("wpctl", &["set-mute", "@DEFAULT_AUDIO_SINK@", "toggle"]),
                ("pactl", &["set-sink-mute", "@DEFAULT_SINK@", "toggle"]),
            ]),
        };
        if !handled {
            let key = match command {
                MediaAction::PlayPause => "MEDIA_PLAY_PAUSE",
                MediaAction::NextTrack => "MEDIA_NEXT",
                MediaAction::PrevTrack => "MEDIA_PREV",
                MediaAction::VolumeUp => "VOLUME_UP",
                MediaAction::VolumeDown => "VOLUME_DOWN",
                MediaAction::VolumeMute => "VOLUME_MUTE",
            };
            crate::send_hotkey_chord_standalone(&[key.to_string()]);
        }
    });
}

/// Executes an Orbitz launcher or shortcut action without blocking the render/input loop.
pub fn execute_action(action: ActionConfig, platform: &PlatformRuntime) {
    match action {
        ActionConfig::Hotkey { keys } => platform.send_hotkey_chord(&keys),
        other => execute_action_standalone(other),
    }
}

/// Executes any Orbitz action without requiring an active `PlatformRuntime` (used by daemon AND Studio Test Run).
pub fn execute_action_standalone(action: ActionConfig) {
    match action {
        ActionConfig::LaunchApp { command, args } => {
            thread::spawn(move || {
                let expanded_cmd = expand_folder_path(&command);
                let (exe, resolved_args) = resolve_app_command_and_args(&expanded_cmd, &args);
                if exe.is_empty() {
                    return;
                }
                #[cfg(target_os = "windows")]
                {
                    launch_app_windows(&exe, &resolved_args);
                }
                #[cfg(not(target_os = "windows"))]
                {
                    #[cfg(target_os = "macos")]
                    if resolved_args.is_empty() && open::that(&exe).is_ok() {
                        return;
                    }
                    #[cfg(target_os = "linux")]
                    if resolved_args.is_empty()
                        && exe.ends_with(".desktop")
                        && open::that(&exe).is_ok()
                    {
                        return;
                    }
                    if let Err(err) = Command::new(&exe).args(&resolved_args).spawn() {
                        #[cfg(target_os = "linux")]
                        if resolved_args.is_empty() && open::that(&exe).is_ok() {
                            return;
                        }
                        log::error!("Failed to launch app '{exe}': {err}");
                    }
                }
            });
        }
        ActionConfig::OpenUrl { url } => {
            thread::spawn(move || {
                let normalized = normalize_url_target(&url);
                if normalized.is_empty() {
                    return;
                }
                #[cfg(target_os = "windows")]
                {
                    if !crate::windows_impl::shell_execute_open_win32(&normalized, None) {
                        log::error!("Failed to open URL '{normalized}' via ShellExecuteW");
                    }
                }
                #[cfg(not(target_os = "windows"))]
                if let Err(err) = open::that(&normalized) {
                    log::error!("Failed to open URL '{normalized}': {err}");
                }
            });
        }
        ActionConfig::OpenFolder { path } => {
            thread::spawn(move || {
                let expanded = expand_folder_path(&path);
                if expanded.is_empty() {
                    return;
                }
                #[cfg(target_os = "windows")]
                {
                    if let Err(err) = Command::new("explorer.exe").arg(&expanded).spawn() {
                        log::error!("Failed to open folder '{expanded}': {err}");
                    }
                }
                #[cfg(not(target_os = "windows"))]
                if let Err(err) = open::that(&expanded) {
                    log::error!("Failed to open folder '{expanded}': {err}");
                }
            });
        }
        ActionConfig::Hotkey { keys } => {
            crate::send_hotkey_chord_standalone(&keys);
        }
        ActionConfig::Media { command } => {
            #[cfg(target_os = "linux")]
            {
                execute_media_action_linux(command);
            }
            #[cfg(not(target_os = "linux"))]
            {
                let key = match command {
                    MediaAction::PlayPause => "MEDIA_PLAY_PAUSE",
                    MediaAction::NextTrack => "MEDIA_NEXT",
                    MediaAction::PrevTrack => "MEDIA_PREV",
                    MediaAction::VolumeUp => "VOLUME_UP",
                    MediaAction::VolumeDown => "VOLUME_DOWN",
                    MediaAction::VolumeMute => "VOLUME_MUTE",
                };
                crate::send_hotkey_chord_standalone(&[key.to_string()]);
            }
        }
        ActionConfig::Snippet {
            text,
            restore_clipboard,
        } => {
            thread::spawn(move || {
                let prev = crate::read_clipboard_text();
                let expanded = expand_snippet_template(&text, prev.as_deref());
                if expanded.is_empty() {
                    return;
                }
                if !crate::write_clipboard_text(&expanded) {
                    log::error!("Failed to write snippet to clipboard");
                    return;
                }
                thread::sleep(Duration::from_millis(30));
                let paste_chord = if cfg!(target_os = "macos") {
                    vec!["Cmd".to_string(), "V".to_string()]
                } else {
                    vec!["Ctrl".to_string(), "V".to_string()]
                };
                crate::send_hotkey_chord_standalone(&paste_chord);
                if restore_clipboard && let Some(old) = prev {
                    thread::sleep(Duration::from_millis(180));
                    let _ = crate::write_clipboard_text(&old);
                }
            });
        }
        ActionConfig::System { command } => match command {
            SystemAction::LockScreen => {
                thread::spawn(crate::lock_workstation);
            }
            SystemAction::Screenshot => {
                #[cfg(target_os = "linux")]
                {
                    thread::spawn(|| {
                        let ok = spawn_first_linux_cmd(&[
                            ("gnome-screenshot", &["-i"]),
                            ("spectacle", &["-r"]),
                            ("xfce4-screenshooter", &[]),
                            ("flameshot", &["gui"]),
                            ("grimblast", &["copy", "area"]),
                            ("hyprshot", &["-m", "region"]),
                        ]);
                        if !ok {
                            crate::send_hotkey_chord_standalone(&["PRINT".to_string()]);
                        }
                    });
                }
                #[cfg(not(target_os = "linux"))]
                {
                    let keys = if cfg!(target_os = "macos") {
                        vec!["Cmd".into(), "Shift".into(), "4".into()]
                    } else {
                        vec!["Win".into(), "Shift".into(), "S".into()]
                    };
                    crate::send_hotkey_chord_standalone(&keys);
                }
            }
            SystemAction::EmojiPicker => {
                let keys = if cfg!(target_os = "macos") {
                    vec!["Ctrl".into(), "Cmd".into(), "Space".into()]
                } else if cfg!(target_os = "linux") {
                    vec!["Ctrl".into(), ".".into()]
                } else {
                    vec!["Win".into(), ".".into()]
                };
                crate::send_hotkey_chord_standalone(&keys);
            }
            SystemAction::TaskManager => {
                #[cfg(target_os = "linux")]
                {
                    thread::spawn(|| {
                        if !spawn_first_linux_cmd(&[
                            ("gnome-system-monitor", &[]),
                            ("plasma-systemmonitor", &[]),
                            ("ksysguard", &[]),
                            ("xfce4-taskmanager", &[]),
                            ("mate-system-monitor", &[]),
                            ("missioncenter", &[]),
                            ("resources", &[]),
                            ("lxtask", &[]),
                        ]) {
                            log::error!("No Linux system monitor found in PATH");
                        }
                    });
                }
                #[cfg(not(target_os = "linux"))]
                {
                    let cmd = if cfg!(target_os = "windows") {
                        "taskmgr.exe"
                    } else {
                        "/System/Applications/Utilities/Activity Monitor.app"
                    };
                    execute_action_standalone(ActionConfig::LaunchApp {
                        command: cmd.to_string(),
                        args: vec![],
                    });
                }
            }
            SystemAction::SnapLeft => {
                let keys = if cfg!(target_os = "macos") {
                    vec!["Ctrl".into(), "Alt".into(), "Left".into()]
                } else {
                    vec!["Win".into(), "Left".into()]
                };
                crate::send_hotkey_chord_standalone(&keys);
            }
            SystemAction::SnapRight => {
                let keys = if cfg!(target_os = "macos") {
                    vec!["Ctrl".into(), "Alt".into(), "Right".into()]
                } else {
                    vec!["Win".into(), "Right".into()]
                };
                crate::send_hotkey_chord_standalone(&keys);
            }
            SystemAction::MuteMic => {
                #[cfg(target_os = "linux")]
                {
                    thread::spawn(|| {
                        let ok = spawn_first_linux_cmd(&[
                            ("wpctl", &["set-mute", "@DEFAULT_AUDIO_SOURCE@", "toggle"]),
                            ("pactl", &["set-source-mute", "@DEFAULT_SOURCE@", "toggle"]),
                        ]);
                        if !ok {
                            crate::send_hotkey_chord_standalone(&["MIC_MUTE".to_string()]);
                        }
                    });
                }
                #[cfg(not(target_os = "linux"))]
                {
                    let keys = if cfg!(target_os = "windows") {
                        vec!["Win".into(), "Alt".into(), "K".into()]
                    } else {
                        vec!["Ctrl".into(), "Shift".into(), "M".into()]
                    };
                    crate::send_hotkey_chord_standalone(&keys);
                }
            }
            SystemAction::Sleep => {
                thread::spawn(|| {
                    #[cfg(target_os = "windows")]
                    {
                        let _ = Command::new("rundll32.exe")
                            .args(["powrprof.dll,SetSuspendState", "0,1,0"])
                            .spawn();
                    }
                    #[cfg(target_os = "linux")]
                    {
                        let _ = Command::new("systemctl").arg("suspend").spawn();
                    }
                    #[cfg(target_os = "macos")]
                    {
                        let _ = Command::new("pmset").arg("sleepnow").spawn();
                    }
                });
            }
        },
        ActionConfig::SubMenu { .. } => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_websites_local_ips_and_os_uri_schemes() {
        assert_eq!(normalize_url_target("ms-settings:"), "ms-settings:");
        assert_eq!(
            normalize_url_target("ms-settings:display"),
            "ms-settings:display"
        );
        assert_eq!(
            normalize_url_target("mailto:hello@example.com"),
            "mailto:hello@example.com"
        );
        assert_eq!(
            normalize_url_target("https://www.youtube.com"),
            "https://www.youtube.com"
        );
        assert_eq!(normalize_url_target("youtube.com"), "https://youtube.com");
        assert_eq!(normalize_url_target("localhost"), "http://localhost");
        assert_eq!(
            normalize_url_target("localhost:3000/app"),
            "http://localhost:3000/app"
        );
        assert_eq!(
            normalize_url_target("127.0.0.1:8080"),
            "http://127.0.0.1:8080"
        );
        assert_eq!(
            normalize_url_target("192.168.1.5:3000/admin"),
            "http://192.168.1.5:3000/admin"
        );
        assert_eq!(
            normalize_url_target(r"C:\Windows\System32"),
            r"C:\Windows\System32"
        );
        assert_eq!(normalize_url_target("   "), "");
        assert_eq!(normalize_url_target("https://"), "");
        assert_eq!(normalize_url_target("http://"), "");
    }

    #[test]
    fn resolves_inline_args_and_preserves_quoted_paths() {
        let (exe, args) = resolve_app_command_and_args("wt.exe -d C:\\Proyek", &[]);
        assert_eq!(exe, "wt.exe");
        assert_eq!(args, vec!["-d", "C:\\Proyek"]);

        let (exe2, args2) =
            resolve_app_command_and_args(r#""C:\Program Files\App\app.exe" --fast"#, &[]);
        assert_eq!(exe2, r"C:\Program Files\App\app.exe");
        assert_eq!(args2, vec!["--fast"]);
    }

    #[test]
    fn expands_home_backslash_and_env_vars() {
        let expanded = expand_folder_path("~");
        assert!(!expanded.is_empty());
        let expanded_bs = expand_folder_path(r"~\Documents");
        assert!(expanded_bs.ends_with(r"\Documents"));
    }

    #[test]
    fn expands_snippet_variables() {
        let s = expand_snippet_template("Clip={{clipboard}} Date={{date}} Time={{time}}", Some("hello"));
        assert!(s.contains("Clip=hello"));
        assert!(!s.contains("{{date}}"));
        assert!(!s.contains("{{time}}"));
    }
}
