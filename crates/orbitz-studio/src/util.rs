use winit::keyboard::{Key, NamedKey};

pub(crate) fn logical_key_to_token(key: &Key) -> Option<String> {
    match key {
        Key::Character(s) => {
            let trimmed = s.trim();
            if trimmed.len() == 1 {
                let ch = trimmed.chars().next()?;
                if ch.is_ascii_alphanumeric()
                    || matches!(ch, '.' | ',' | '-' | '=' | '/' | '`' | ';' | '[' | ']')
                {
                    return Some(ch.to_ascii_uppercase().to_string());
                }
            }
            None
        }
        Key::Named(n) => match n {
            NamedKey::Space => Some("Space".to_string()),
            NamedKey::Tab => Some("Tab".to_string()),
            NamedKey::Enter => Some("Enter".to_string()),
            NamedKey::ArrowUp => Some("Up".to_string()),
            NamedKey::ArrowDown => Some("Down".to_string()),
            NamedKey::ArrowLeft => Some("Left".to_string()),
            NamedKey::ArrowRight => Some("Right".to_string()),
            NamedKey::F1 => Some("F1".to_string()),
            NamedKey::F2 => Some("F2".to_string()),
            NamedKey::F3 => Some("F3".to_string()),
            NamedKey::F4 => Some("F4".to_string()),
            NamedKey::F5 => Some("F5".to_string()),
            NamedKey::F6 => Some("F6".to_string()),
            NamedKey::F7 => Some("F7".to_string()),
            NamedKey::F8 => Some("F8".to_string()),
            NamedKey::F9 => Some("F9".to_string()),
            NamedKey::F10 => Some("F10".to_string()),
            NamedKey::F11 => Some("F11".to_string()),
            NamedKey::F12 => Some("F12".to_string()),
            _ => None,
        },
        _ => None,
    }
}

pub(crate) fn domain_label_from_url(raw: &str) -> String {
    let stripped = raw
        .trim()
        .strip_prefix("https://")
        .or_else(|| raw.trim().strip_prefix("http://"))
        .unwrap_or(raw.trim());
    let host = stripped.split('/').next().unwrap_or("WEB");
    let host = host.strip_prefix("www.").unwrap_or(host);
    let main = host.split('.').next().unwrap_or("WEB");
    let out: String = main
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .take(10)
        .map(|c| c.to_ascii_uppercase())
        .collect();
    if out.is_empty() {
        "WEBSITE".to_string()
    } else {
        out
    }
}

/// Zero-dependency native OS clipboard text reader for instant 1-click `PASTE URL` / `Ctrl+V`.
pub(crate) fn read_system_clipboard_text() -> Option<String> {
    #[cfg(target_os = "windows")]
    {
        use std::ffi::c_void;
        const CF_UNICODETEXT: u32 = 13;
        #[link(name = "user32")]
        unsafe extern "system" {
            fn OpenClipboard(hwnd: *mut c_void) -> i32;
            fn CloseClipboard() -> i32;
            fn GetClipboardData(format: u32) -> *mut c_void;
        }
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GlobalLock(hmem: *mut c_void) -> *const u16;
            fn GlobalUnlock(hmem: *mut c_void) -> i32;
        }
        unsafe {
            if OpenClipboard(std::ptr::null_mut()) == 0 {
                return None;
            }
            let handle = GetClipboardData(CF_UNICODETEXT);
            let out = if !handle.is_null() {
                let ptr = GlobalLock(handle);
                if !ptr.is_null() {
                    let mut len = 0usize;
                    while *ptr.add(len) != 0 && len < 65_536 {
                        len += 1;
                    }
                    let slice = std::slice::from_raw_parts(ptr, len);
                    let text = String::from_utf16_lossy(slice).trim().to_string();
                    GlobalUnlock(handle);
                    if text.is_empty() { None } else { Some(text) }
                } else {
                    None
                }
            } else {
                None
            };
            CloseClipboard();
            out
        }
    }
    #[cfg(target_os = "macos")]
    {
        let out = std::process::Command::new("pbpaste").output().ok()?;
        let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if s.is_empty() { None } else { Some(s) }
    }
    #[cfg(target_os = "linux")]
    {
        for (cmd, args) in [
            ("wl-paste", &["-n"][..]),
            ("xclip", &["-o", "-selection", "clipboard"][..]),
            ("xsel", &["-ob"][..]),
        ] {
            if let Ok(out) = std::process::Command::new(cmd).args(args).output()
                && out.status.success()
            {
                let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
                if !s.is_empty() {
                    return Some(s);
                }
            }
        }
        None
    }
}

pub(crate) fn truncate_left(s: &str, max_chars: usize) -> String {
    let count = s.chars().count();
    if count <= max_chars {
        s.to_string()
    } else {
        let tail: String = s.chars().skip(count - (max_chars - 3)).collect();
        format!("...{tail}")
    }
}

/// Maps a slot index on an N-slice wheel (0 = 12 o'clock North, clockwise) to its 8-way compass label.
pub(crate) fn compass_dir_label(index: usize, count: usize) -> &'static str {
    const DIRS: [&str; 8] = ["N", "NE", "E", "SE", "S", "SW", "W", "NW"];
    if count == 0 {
        return "N";
    }
    let deg = (index as f32 * 360.0 / count as f32) % 360.0;
    let octant = ((deg + 22.5) / 45.0).floor() as usize % 8;
    DIRS[octant]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_clean_domain_labels() {
        assert_eq!(domain_label_from_url("https://www.youtube.com/watch?v=1"), "YOUTUBE");
        assert_eq!(domain_label_from_url("http://github.com/rust-lang"), "GITHUB");
        assert_eq!(domain_label_from_url("chatgpt.com"), "CHATGPT");
        assert_eq!(domain_label_from_url("   "), "WEBSITE");
    }

    #[test]
    fn truncates_long_paths_from_left() {
        assert_eq!(truncate_left("notepad.exe", 20), "notepad.exe");
        assert_eq!(
            truncate_left(r"C:\Program Files\VeryLongVendor\app.exe", 18),
            "...gVendor\\app.exe"
        );
    }

    #[test]
    fn maps_wheel_slots_to_compass_directions() {
        assert_eq!(compass_dir_label(0, 8), "N");
        assert_eq!(compass_dir_label(1, 8), "NE");
        assert_eq!(compass_dir_label(2, 8), "E");
        assert_eq!(compass_dir_label(4, 8), "S");
        assert_eq!(compass_dir_label(6, 8), "W");
        assert_eq!(compass_dir_label(1, 4), "E");
        assert_eq!(compass_dir_label(2, 4), "S");
    }
}
