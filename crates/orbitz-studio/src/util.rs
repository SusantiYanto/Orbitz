use winit::keyboard::{Key, KeyCode, NamedKey, PhysicalKey};

/// Maps physical key codes FIRST (so `Shift+.`, `Ctrl+Shift+1`, `Delete`, `PrintScreen`,
/// `Media*`, `F1..F24`, etc. record accurately without shifted-symbol distortion!),
/// with a clean fallback to logical keys.
pub(crate) fn key_event_to_token(physical: PhysicalKey, logical: &Key) -> Option<String> {
    if let PhysicalKey::Code(code) = physical {
        let mapped = match code {
            KeyCode::KeyA => Some("A"),
            KeyCode::KeyB => Some("B"),
            KeyCode::KeyC => Some("C"),
            KeyCode::KeyD => Some("D"),
            KeyCode::KeyE => Some("E"),
            KeyCode::KeyF => Some("F"),
            KeyCode::KeyG => Some("G"),
            KeyCode::KeyH => Some("H"),
            KeyCode::KeyI => Some("I"),
            KeyCode::KeyJ => Some("J"),
            KeyCode::KeyK => Some("K"),
            KeyCode::KeyL => Some("L"),
            KeyCode::KeyM => Some("M"),
            KeyCode::KeyN => Some("N"),
            KeyCode::KeyO => Some("O"),
            KeyCode::KeyP => Some("P"),
            KeyCode::KeyQ => Some("Q"),
            KeyCode::KeyR => Some("R"),
            KeyCode::KeyS => Some("S"),
            KeyCode::KeyT => Some("T"),
            KeyCode::KeyU => Some("U"),
            KeyCode::KeyV => Some("V"),
            KeyCode::KeyW => Some("W"),
            KeyCode::KeyX => Some("X"),
            KeyCode::KeyY => Some("Y"),
            KeyCode::KeyZ => Some("Z"),
            KeyCode::Digit0 => Some("0"),
            KeyCode::Digit1 => Some("1"),
            KeyCode::Digit2 => Some("2"),
            KeyCode::Digit3 => Some("3"),
            KeyCode::Digit4 => Some("4"),
            KeyCode::Digit5 => Some("5"),
            KeyCode::Digit6 => Some("6"),
            KeyCode::Digit7 => Some("7"),
            KeyCode::Digit8 => Some("8"),
            KeyCode::Digit9 => Some("9"),
            KeyCode::Space => Some("Space"),
            KeyCode::Tab => Some("Tab"),
            KeyCode::Enter | KeyCode::NumpadEnter => Some("Enter"),
            KeyCode::Backspace => Some("Backspace"),
            KeyCode::Delete => Some("Delete"),
            KeyCode::Insert => Some("Insert"),
            KeyCode::Home => Some("Home"),
            KeyCode::End => Some("End"),
            KeyCode::PageUp => Some("PageUp"),
            KeyCode::PageDown => Some("PageDown"),
            KeyCode::PrintScreen => Some("PrintScreen"),
            KeyCode::ArrowUp => Some("Up"),
            KeyCode::ArrowDown => Some("Down"),
            KeyCode::ArrowLeft => Some("Left"),
            KeyCode::ArrowRight => Some("Right"),
            KeyCode::Period => Some("."),
            KeyCode::Comma => Some(","),
            KeyCode::Minus => Some("-"),
            KeyCode::Equal => Some("="),
            KeyCode::Slash => Some("/"),
            KeyCode::Backslash => Some("\\"),
            KeyCode::Quote => Some("'"),
            KeyCode::Backquote => Some("`"),
            KeyCode::Semicolon => Some(";"),
            KeyCode::BracketLeft => Some("["),
            KeyCode::BracketRight => Some("]"),
            KeyCode::F1 => Some("F1"),
            KeyCode::F2 => Some("F2"),
            KeyCode::F3 => Some("F3"),
            KeyCode::F4 => Some("F4"),
            KeyCode::F5 => Some("F5"),
            KeyCode::F6 => Some("F6"),
            KeyCode::F7 => Some("F7"),
            KeyCode::F8 => Some("F8"),
            KeyCode::F9 => Some("F9"),
            KeyCode::F10 => Some("F10"),
            KeyCode::F11 => Some("F11"),
            KeyCode::F12 => Some("F12"),
            KeyCode::F13 => Some("F13"),
            KeyCode::F14 => Some("F14"),
            KeyCode::F15 => Some("F15"),
            KeyCode::F16 => Some("F16"),
            KeyCode::MediaPlayPause => Some("MEDIA_PLAY_PAUSE"),
            KeyCode::MediaTrackNext => Some("MEDIA_NEXT"),
            KeyCode::MediaTrackPrevious => Some("MEDIA_PREV"),
            KeyCode::AudioVolumeUp => Some("VOLUME_UP"),
            KeyCode::AudioVolumeDown => Some("VOLUME_DOWN"),
            KeyCode::AudioVolumeMute => Some("VOLUME_MUTE"),
            _ => None,
        };
        if let Some(tok) = mapped {
            return Some(tok.to_string());
        }
    }

    match logical {
        Key::Character(s) => {
            let trimmed = s.trim();
            if trimmed.len() == 1 {
                let ch = trimmed.chars().next()?;
                if ch.is_ascii_alphanumeric() {
                    return Some(ch.to_ascii_uppercase().to_string());
                }
            }
            None
        }
        Key::Named(NamedKey::Space) => Some("Space".to_string()),
        Key::Named(NamedKey::Tab) => Some("Tab".to_string()),
        Key::Named(NamedKey::Enter) => Some("Enter".to_string()),
        _ => None,
    }
}

pub(crate) fn domain_label_from_url(raw: &str) -> String {
    let stripped = raw
        .trim()
        .strip_prefix("https://")
        .or_else(|| raw.trim().strip_prefix("http://"))
        .unwrap_or(raw.trim());
    let host = stripped.split('/').next().unwrap_or("Web");
    let host = host.strip_prefix("www.").unwrap_or(host);
    let main = host.split('.').next().unwrap_or("Web");
    let mut chars = main.chars().filter(|c| c.is_ascii_alphanumeric()).take(12);
    let mut out = String::new();
    if let Some(first) = chars.next() {
        out.push(first.to_ascii_uppercase());
        for c in chars {
            out.push(c);
        }
    }
    if out.is_empty() {
        "Website".to_string()
    } else {
        out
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

/// Native single-line text editing helper supporting caret cursor, selection range,
/// word-backspace, delete, copy/cut/paste, and char-boundary safety.
#[derive(Debug, Clone, Default)]
pub(crate) struct TextEditCursor {
    pub caret: usize,
    pub anchor: Option<usize>,
}

impl TextEditCursor {
    pub fn clamp(&mut self, text: &str) {
        let len = text.chars().count();
        self.caret = self.caret.min(len);
        if let Some(a) = self.anchor {
            let a = a.min(len);
            self.anchor = if a == self.caret { None } else { Some(a) };
        }
    }

    pub fn set_end(&mut self, text: &str) {
        self.caret = text.chars().count();
        self.anchor = None;
    }

    pub fn select_all(&mut self, text: &str) {
        let len = text.chars().count();
        if len > 0 {
            self.anchor = Some(0);
            self.caret = len;
        } else {
            self.anchor = None;
            self.caret = 0;
        }
    }

    pub fn selection_range(&self) -> Option<(usize, usize)> {
        let a = self.anchor?;
        if a == self.caret {
            None
        } else if a < self.caret {
            Some((a, self.caret))
        } else {
            Some((self.caret, a))
        }
    }

    pub fn selected_text(&self, text: &str) -> Option<String> {
        let (lo, hi) = self.selection_range()?;
        Some(text.chars().skip(lo).take(hi - lo).collect())
    }

    pub fn delete_selection(&mut self, text: &mut String) -> bool {
        let Some((lo, hi)) = self.selection_range() else {
            return false;
        };
        let b0 = char_to_byte(text, lo);
        let b1 = char_to_byte(text, hi);
        text.replace_range(b0..b1, "");
        self.caret = lo;
        self.anchor = None;
        true
    }

    pub fn insert_str(&mut self, text: &mut String, s: &str, max_chars: Option<usize>) -> bool {
        self.clamp(text);
        self.delete_selection(text);
        let cur_len = text.chars().count();
        let allowed = match max_chars {
            Some(max) => max.saturating_sub(cur_len),
            None => usize::MAX,
        };
        if allowed == 0 {
            return false;
        }
        let clean: String = s
            .chars()
            .filter(|c| !c.is_control())
            .take(allowed)
            .collect();
        if clean.is_empty() {
            return false;
        }
        let b = char_to_byte(text, self.caret);
        text.insert_str(b, &clean);
        self.caret += clean.chars().count();
        self.anchor = None;
        true
    }

    pub fn backspace(&mut self, text: &mut String, whole_word: bool) -> bool {
        self.clamp(text);
        if self.delete_selection(text) {
            return true;
        }
        if self.caret == 0 {
            return false;
        }
        let target = if whole_word {
            prev_word_boundary(text, self.caret)
        } else {
            self.caret - 1
        };
        let b0 = char_to_byte(text, target);
        let b1 = char_to_byte(text, self.caret);
        text.replace_range(b0..b1, "");
        self.caret = target;
        true
    }

    pub fn delete_forward(&mut self, text: &mut String) -> bool {
        self.clamp(text);
        if self.delete_selection(text) {
            return true;
        }
        let len = text.chars().count();
        if self.caret >= len {
            return false;
        }
        let b0 = char_to_byte(text, self.caret);
        let b1 = char_to_byte(text, self.caret + 1);
        text.replace_range(b0..b1, "");
        true
    }

    pub fn move_left(&mut self, text: &str, shift: bool, word: bool) {
        self.clamp(text);
        if !shift && let Some((lo, _)) = self.selection_range() {
            self.caret = lo;
            self.anchor = None;
            return;
        }
        if shift && self.anchor.is_none() {
            self.anchor = Some(self.caret);
        }
        if word {
            self.caret = prev_word_boundary(text, self.caret);
        } else {
            self.caret = self.caret.saturating_sub(1);
        }
        if !shift || self.anchor == Some(self.caret) {
            self.anchor = None;
        }
    }

    pub fn move_right(&mut self, text: &str, shift: bool, word: bool) {
        self.clamp(text);
        let len = text.chars().count();
        if !shift && let Some((_, hi)) = self.selection_range() {
            self.caret = hi;
            self.anchor = None;
            return;
        }
        if shift && self.anchor.is_none() {
            self.anchor = Some(self.caret);
        }
        if word {
            self.caret = next_word_boundary(text, self.caret);
        } else {
            self.caret = (self.caret + 1).min(len);
        }
        if !shift || self.anchor == Some(self.caret) {
            self.anchor = None;
        }
    }

    pub fn move_home(&mut self, shift: bool) {
        if shift && self.anchor.is_none() {
            self.anchor = Some(self.caret);
        }
        self.caret = 0;
        if !shift || self.anchor == Some(0) {
            self.anchor = None;
        }
    }

    pub fn move_end(&mut self, text: &str, shift: bool) {
        let len = text.chars().count();
        if shift && self.anchor.is_none() {
            self.anchor = Some(self.caret);
        }
        self.caret = len;
        if !shift || self.anchor == Some(len) {
            self.anchor = None;
        }
    }
}

pub(crate) fn char_to_byte(s: &str, char_idx: usize) -> usize {
    s.char_indices()
        .nth(char_idx)
        .map(|(b, _)| b)
        .unwrap_or(s.len())
}

fn prev_word_boundary(s: &str, pos: usize) -> usize {
    let chars: Vec<char> = s.chars().collect();
    let mut i = pos.min(chars.len());
    while i > 0 && chars[i - 1].is_whitespace() {
        i -= 1;
    }
    while i > 0 && !chars[i - 1].is_whitespace() && !matches!(chars[i - 1], '/' | '\\' | '.') {
        i -= 1;
    }
    i
}

fn next_word_boundary(s: &str, pos: usize) -> usize {
    let chars: Vec<char> = s.chars().collect();
    let len = chars.len();
    let mut i = pos.min(len);
    while i < len && !chars[i].is_whitespace() {
        i += 1;
    }
    while i < len && chars[i].is_whitespace() {
        i += 1;
    }
    i
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn physical_keys_record_shifted_symbols_and_media() {
        assert_eq!(
            key_event_to_token(PhysicalKey::Code(KeyCode::Period), &Key::Character(">".into())),
            Some(".".to_string())
        );
        assert_eq!(
            key_event_to_token(PhysicalKey::Code(KeyCode::Digit1), &Key::Character("!".into())),
            Some("1".to_string())
        );
        assert_eq!(
            key_event_to_token(PhysicalKey::Code(KeyCode::Delete), &Key::Named(NamedKey::Delete)),
            Some("Delete".to_string())
        );
        assert_eq!(
            key_event_to_token(
                PhysicalKey::Code(KeyCode::MediaPlayPause),
                &Key::Named(NamedKey::MediaPlayPause)
            ),
            Some("MEDIA_PLAY_PAUSE".to_string())
        );
    }

    #[test]
    fn text_edit_cursor_supports_navigation_selection_and_editing() {
        let mut s = "Hello World".to_string();
        let mut cur = TextEditCursor::default();
        cur.set_end(&s);
        cur.move_left(&s, false, true); // before "World"
        assert_eq!(cur.caret, 6);
        cur.insert_str(&mut s, "Rust ", None);
        assert_eq!(s, "Hello Rust World");
        cur.select_all(&s);
        assert_eq!(cur.selected_text(&s).as_deref(), Some("Hello Rust World"));
        cur.backspace(&mut s, false);
        assert_eq!(s, "");
    }

    #[test]
    fn extracts_clean_domain_labels() {
        assert_eq!(domain_label_from_url("https://www.youtube.com/watch?v=1"), "Youtube");
        assert_eq!(domain_label_from_url("http://github.com/rust-lang"), "Github");
        assert_eq!(domain_label_from_url("   "), "Website");
    }

    #[test]
    fn maps_wheel_slots_to_compass_directions() {
        assert_eq!(compass_dir_label(0, 8), "N");
        assert_eq!(compass_dir_label(1, 8), "NE");
        assert_eq!(compass_dir_label(2, 8), "E");
        assert_eq!(compass_dir_label(4, 8), "S");
        assert_eq!(compass_dir_label(6, 8), "W");
    }
}
