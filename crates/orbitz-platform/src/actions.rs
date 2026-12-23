use crate::PlatformRuntime;
use orbitz_core::ActionConfig;
use std::process::Command;
use std::thread;

/// Normalizes a user-supplied URL or OS URI scheme so both bare domains (`youtube.com`,
/// `localhost:3000`) and native OS schemes (`ms-settings:`, `mailto:`, `steam:`) open cleanly.
pub fn normalize_url_target(raw: &str) -> String {
    let target = raw.trim();
    if target.is_empty() {
        return String::new();
    }
    if target.contains("://") {
        return target.to_string();
    }
    if let Some((scheme, rest)) = target.split_once(':') {
        let valid_scheme = !scheme.is_empty()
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
        if looks_like_host_port && scheme.eq_ignore_ascii_case("localhost") {
            return format!("http://{target}");
        }
    }
    format!("https://{target}")
}

/// Executes an Orbitz launcher or shortcut action without blocking the render/input loop.
pub fn execute_action(action: ActionConfig, platform: &PlatformRuntime) {
    match action {
        ActionConfig::LaunchApp { command, args } => {
            thread::spawn(move || {
                let trimmed = command.trim();
                if trimmed.is_empty() {
                    return;
                }
                // On Windows & macOS, try `open::that` first when no args are given so `.lnk`
                // shortcuts and `.app` bundles launch seamlessly. On Linux, prefer `Command::new`
                // so bare executables (e.g. `kitty`, `firefox`, `konsole`) don't trip `xdg-open`!
                #[cfg(not(target_os = "linux"))]
                if args.is_empty() && open::that(trimmed).is_ok() {
                    return;
                }
                #[cfg(target_os = "linux")]
                if args.is_empty() && trimmed.ends_with(".desktop") && open::that(trimmed).is_ok() {
                    return;
                }
                if let Err(err) = Command::new(trimmed).args(&args).spawn() {
                    #[cfg(target_os = "linux")]
                    if args.is_empty() && open::that(trimmed).is_ok() {
                        return;
                    }
                    log::error!("Failed to launch app '{trimmed}': {err}");
                }
            });
        }
        ActionConfig::OpenUrl { url } => {
            thread::spawn(move || {
                let normalized = normalize_url_target(&url);
                if normalized.is_empty() {
                    return;
                }
                if let Err(err) = open::that(&normalized) {
                    log::error!("Failed to open URL '{normalized}': {err}");
                }
            });
        }
        ActionConfig::OpenFolder { path } => {
            thread::spawn(move || {
                let raw = path.trim();
                if raw.is_empty() {
                    return;
                }
                let expanded = if raw == "~" || raw.starts_with("~/") {
                    if let Ok(home) = std::env::var("HOME").or_else(|_| std::env::var("USERPROFILE"))
                    {
                        if raw == "~" {
                            home
                        } else {
                            format!("{home}{}", &raw[1..])
                        }
                    } else {
                        raw.to_string()
                    }
                } else {
                    raw.to_string()
                };
                if let Err(err) = open::that(&expanded) {
                    log::error!("Failed to open folder '{expanded}': {err}");
                }
            });
        }
        ActionConfig::Hotkey { keys } => {
            platform.send_hotkey_chord(&keys);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_websites_and_preserves_os_uri_schemes() {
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
        assert_eq!(
            normalize_url_target("localhost:3000/app"),
            "http://localhost:3000/app"
        );
        assert_eq!(normalize_url_target("   "), "");
    }
}
