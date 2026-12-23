use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ThemeId {
    #[default]
    #[serde(rename = "astral-01")]
    Astral01,
    #[serde(rename = "solar-ink")]
    SolarInk,
    #[serde(rename = "astrolabe")]
    Astrolabe,
    #[serde(rename = "yorha-02")]
    Yorha02,
    #[serde(rename = "schale-sky")]
    SchaleSky,
    #[serde(rename = "sakura", alias = "nerv-magi")]
    SakuraKamon,
    #[serde(rename = "verdant", alias = "resonance")]
    VerdantRelic,
}

impl ThemeId {
    pub const ALL: [ThemeId; 7] = [
        ThemeId::Astral01,
        ThemeId::SolarInk,
        ThemeId::Astrolabe,
        ThemeId::Yorha02,
        ThemeId::SchaleSky,
        ThemeId::SakuraKamon,
        ThemeId::VerdantRelic,
    ];

    pub fn display_name(self) -> &'static str {
        match self {
            Self::Astral01 => "ASTRAL-01 // ENDFIELD HUD",
            Self::SolarInk => "SOLAR-INK // P5 x ZZZ POP",
            Self::Astrolabe => "ASTROLABE // STAR-CHART",
            Self::Yorha02 => "YORHA-02 // AUTOMATA OS",
            Self::SchaleSky => "SCHALE // KIVOTOS HUD",
            Self::SakuraKamon => "SAKURA // INAZUMA KAMON",
            Self::VerdantRelic => "VERDANT // AKASHA JADE",
        }
    }

    pub fn short_name(self) -> &'static str {
        match self {
            Self::Astral01 => "ASTRAL-01",
            Self::SolarInk => "SOLAR-INK",
            Self::Astrolabe => "ASTROLABE",
            Self::Yorha02 => "YORHA-02",
            Self::SchaleSky => "SCHALE",
            Self::SakuraKamon => "SAKURA",
            Self::VerdantRelic => "VERDANT",
        }
    }

    pub fn subtitle(self) -> &'static str {
        match self {
            Self::Astral01 => "ENDFIELD HUD",
            Self::SolarInk => "P5 / ZZZ POP",
            Self::Astrolabe => "STAR-CHART",
            Self::Yorha02 => "NIER OS",
            Self::SchaleSky => "BLUE ARCHIVE",
            Self::SakuraKamon => "SAKURA KAMON",
            Self::VerdantRelic => "AKASHA / ZONAI",
        }
    }

    pub fn preview_swatches(self) -> [ColorRgba; 3] {
        match self {
            Self::Astral01 => [
                ColorRgba::rgb(0x13, 0x17, 0x1E),
                ColorRgba::rgb(0xF3, 0xEF, 0xE6),
                ColorRgba::rgb(0xFF, 0x3D, 0x1F),
            ],
            Self::SolarInk => [
                ColorRgba::rgb(0xFA, 0xFA, 0xF5),
                ColorRgba::rgb(0xE6, 0x2E, 0x2D),
                ColorRgba::rgb(0xC8, 0xFF, 0x00),
            ],
            Self::Astrolabe => [
                ColorRgba::rgb(0x0E, 0x13, 0x20),
                ColorRgba::rgb(0xE2, 0xC4, 0x8D),
                ColorRgba::rgb(0xF6, 0xF2, 0xE8),
            ],
            Self::Yorha02 => [
                ColorRgba::rgb(0xD8, 0xD1, 0xB8),
                ColorRgba::rgb(0x3B, 0x37, 0x2F),
                ColorRgba::rgb(0xD8, 0x5A, 0x36),
            ],
            Self::SchaleSky => [
                ColorRgba::rgb(0xF6, 0xFA, 0xFF),
                ColorRgba::rgb(0x0E, 0x8B, 0xF7),
                ColorRgba::rgb(0x18, 0xB8, 0xFF),
            ],
            Self::SakuraKamon => [
                ColorRgba::rgb(0x21, 0x13, 0x22),
                ColorRgba::rgb(0xFF, 0xF1, 0xF5),
                ColorRgba::rgb(0xFF, 0x66, 0x99),
            ],
            Self::VerdantRelic => [
                ColorRgba::rgb(0x0B, 0x1D, 0x18),
                ColorRgba::rgb(0xD8, 0xBA, 0x72),
                ColorRgba::rgb(0x2E, 0xE5, 0x9D),
            ],
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Astral01 => Self::SolarInk,
            Self::SolarInk => Self::Astrolabe,
            Self::Astrolabe => Self::Yorha02,
            Self::Yorha02 => Self::SchaleSky,
            Self::SchaleSky => Self::SakuraKamon,
            Self::SakuraKamon => Self::VerdantRelic,
            Self::VerdantRelic => Self::Astral01,
        }
    }
}

/// Structural & ornamental visual grammar for each curated anime game theme.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeVisualStyle {
    /// Arknights: Endfield — Tactical chamfered panels + Gestalt corner lock ticks.
    TacticalEndfield,
    /// Persona 5 x Zenless Zone Zero — Stark chalk + hard comic ink shadow + italic kinetic labels.
    ComicPop,
    /// Honkai: Star Rail x Metaphor — Double filigree compass + 4-point cardinal stars.
    AstrolabeFiligree,
    /// NieR: Automata — Warm parchment OS + double inner hairlines + square pip markers + mono labels.
    YorhaTerminal,
    /// Blue Archive — Pristine daylight white + soft navy depth drop + 4-quadrant Kivotos halo arcs.
    SchaleDaylight,
    /// Japanese Sakura Kamon (Inazuma x Demon Slayer) — Notched cherry blossom petals, lacquer plum & gold leaf.
    SakuraKamon,
    /// Sumeru Akasha x Zelda Zonai — Carved ancient jade relic shields, emerald rune mandala & hexagonal core.
    VerdantRelic,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ColorRgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl ColorRgba {
    pub const fn new(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    pub fn with_alpha(self, alpha_f: f32) -> Self {
        let a = (self.a as f32 * alpha_f.clamp(0.0, 1.0)).round() as u8;
        Self { a, ..self }
    }

    pub fn parse_hex(hex: &str) -> Option<Self> {
        let s = hex.trim().trim_start_matches('#');
        match s.len() {
            6 => {
                let r = u8::from_str_radix(&s[0..2], 16).ok()?;
                let g = u8::from_str_radix(&s[2..4], 16).ok()?;
                let b = u8::from_str_radix(&s[4..6], 16).ok()?;
                Some(Self::new(r, g, b, 255))
            }
            8 => {
                let r = u8::from_str_radix(&s[0..2], 16).ok()?;
                let g = u8::from_str_radix(&s[2..4], 16).ok()?;
                let b = u8::from_str_radix(&s[4..6], 16).ok()?;
                let a = u8::from_str_radix(&s[6..8], 16).ok()?;
                Some(Self::new(r, g, b, a))
            }
            _ => None,
        }
    }

    pub fn to_hex(self) -> String {
        format!("#{:02X}{:02X}{:02X}", self.r, self.g, self.b)
    }
}

/// Visual tokens for an Orbitz theme. Deliberately engineered to avoid generic
/// neon-blur / purple-glassmorphism "AI slop" and provide dual-contrast legibility
/// over both light documents and dark games.
#[derive(Debug, Clone, Copy)]
pub struct ThemeSpec {
    pub id: ThemeId,
    pub style: ThemeVisualStyle,
    pub sector_fill: ColorRgba,
    pub sector_fill_inner: ColorRgba,
    pub sector_outline_outer: ColorRgba,
    pub sector_outline_inner: ColorRgba,
    pub sector_active_fill: ColorRgba,
    pub sector_active_text: ColorRgba,
    pub accent_primary: ColorRgba,
    pub accent_secondary: ColorRgba,
    pub text_primary: ColorRgba,
    pub text_muted: ColorRgba,
    pub hub_fill: ColorRgba,
    pub hub_ring: ColorRgba,
    pub hub_telemetry_color: ColorRgba,
    pub telemetry_ring: ColorRgba,
    pub pill_fill: ColorRgba,
    pub pill_border: ColorRgba,
    pub pill_tag_text: ColorRgba,
    pub pill_title_text: ColorRgba,
    /// Physical daylight gap between sectors in degrees.
    pub sector_gap_deg: f32,
    /// Outer chamfer cut depth in logical px.
    pub chamfer_px: f32,
    /// Radial outward spring detachment on active hover in logical px.
    pub active_detach_px: f32,
    /// Main border stroke width in logical px.
    pub border_width: f32,
    /// True for light/paper/daylight idle sectors (controls subtle bevel highlight polarity).
    pub is_light_surface: bool,
    /// Whether to draw cardinal diamond ornaments (Astrolabe style).
    pub diamond_cardinals: bool,
    /// Whether to apply comic ink hard drop-offset shadow (Solar-Ink style).
    pub ink_offset_shadow: bool,
}

impl ThemeSpec {
    pub fn from_id(id: ThemeId) -> Self {
        match id {
            ThemeId::Astral01 => Self {
                id,
                style: ThemeVisualStyle::TacticalEndfield,
                sector_fill: ColorRgba::new(0x13, 0x18, 0x20, 242),
                sector_fill_inner: ColorRgba::new(0x18, 0x1E, 0x28, 246),
                sector_outline_outer: ColorRgba::new(0x09, 0x0B, 0x0E, 255),
                sector_outline_inner: ColorRgba::new(0x6E, 0x7A, 0x8E, 145),
                sector_active_fill: ColorRgba::new(0xF3, 0xEF, 0xE6, 252),
                sector_active_text: ColorRgba::new(0x0D, 0x10, 0x15, 255),
                accent_primary: ColorRgba::new(0xFF, 0x3D, 0x1F, 255), // Signal Vermilion
                accent_secondary: ColorRgba::new(0xF3, 0xEF, 0xE6, 255), // Warm Alabaster
                text_primary: ColorRgba::new(0xF3, 0xEF, 0xE6, 255),
                text_muted: ColorRgba::new(0x8A, 0x95, 0xA8, 255),
                hub_fill: ColorRgba::new(0x0E, 0x11, 0x17, 248),
                hub_ring: ColorRgba::new(0xF3, 0xEF, 0xE6, 195),
                hub_telemetry_color: ColorRgba::new(0xFF, 0x3D, 0x1F, 255),
                telemetry_ring: ColorRgba::new(0x7C, 0x88, 0x9C, 190),
                pill_fill: ColorRgba::new(0x0E, 0x11, 0x17, 248),
                pill_border: ColorRgba::new(0xFF, 0x3D, 0x1F, 255),
                pill_tag_text: ColorRgba::rgb(0x0B, 0x0D, 0x11),
                pill_title_text: ColorRgba::rgb(0xF5, 0xF2, 0xEA),
                sector_gap_deg: 3.8,
                chamfer_px: 10.0,
                active_detach_px: 10.0,
                border_width: 1.5,
                is_light_surface: false,
                diamond_cardinals: false,
                ink_offset_shadow: false,
            },
            ThemeId::SolarInk => Self {
                id,
                style: ThemeVisualStyle::ComicPop,
                sector_fill: ColorRgba::new(0xFA, 0xFA, 0xF4, 252),
                sector_fill_inner: ColorRgba::new(0xF6, 0xF5, 0xEC, 252),
                sector_outline_outer: ColorRgba::new(0x0A, 0x0A, 0x0D, 255),
                sector_outline_inner: ColorRgba::new(0x0A, 0x0A, 0x0D, 255),
                sector_active_fill: ColorRgba::new(0xE8, 0x24, 0x29, 255), // Phantom Crimson
                sector_active_text: ColorRgba::new(0xFA, 0xFA, 0xF5, 255),
                accent_primary: ColorRgba::new(0xC8, 0xFF, 0x00, 255), // Acid Volt
                accent_secondary: ColorRgba::new(0xFA, 0xFA, 0xF5, 255), // Stark Chalk White
                text_primary: ColorRgba::new(0x0A, 0x0A, 0x0D, 255),
                text_muted: ColorRgba::new(0x4E, 0x50, 0x5A, 255),
                hub_fill: ColorRgba::new(0x0A, 0x0A, 0x0D, 254),
                hub_ring: ColorRgba::new(0xFA, 0xFA, 0xF5, 255),
                hub_telemetry_color: ColorRgba::new(0xC8, 0xFF, 0x00, 255),
                telemetry_ring: ColorRgba::new(0x0A, 0x0A, 0x0D, 235),
                pill_fill: ColorRgba::new(0x0A, 0x0A, 0x0D, 255),
                pill_border: ColorRgba::new(0xC8, 0xFF, 0x00, 255),
                pill_tag_text: ColorRgba::rgb(0x0A, 0x0A, 0x0D),
                pill_title_text: ColorRgba::rgb(0xFA, 0xFA, 0xF5),
                sector_gap_deg: 4.4,
                chamfer_px: 10.0,
                active_detach_px: 12.5,
                border_width: 2.6,
                is_light_surface: true,
                diamond_cardinals: false,
                ink_offset_shadow: true,
            },
            ThemeId::Astrolabe => Self {
                id,
                style: ThemeVisualStyle::AstrolabeFiligree,
                sector_fill: ColorRgba::new(0x0D, 0x12, 0x21, 244),
                sector_fill_inner: ColorRgba::new(0x13, 0x1A, 0x2E, 248),
                sector_outline_outer: ColorRgba::new(0x07, 0x09, 0x12, 255),
                sector_outline_inner: ColorRgba::new(0xE5, 0xC5, 0x84, 185),
                sector_active_fill: ColorRgba::new(0xE5, 0xC5, 0x84, 252), // Luminous Antique Brass
                sector_active_text: ColorRgba::new(0x0C, 0x10, 0x1C, 255),
                accent_primary: ColorRgba::new(0xE5, 0xC5, 0x84, 255),
                accent_secondary: ColorRgba::new(0xF8, 0xF4, 0xEA, 255),
                text_primary: ColorRgba::new(0xF8, 0xF4, 0xEA, 255),
                text_muted: ColorRgba::new(0xA4, 0xAE, 0xC4, 255),
                hub_fill: ColorRgba::new(0x0B, 0x0F, 0x1C, 250),
                hub_ring: ColorRgba::new(0xE5, 0xC5, 0x84, 245),
                hub_telemetry_color: ColorRgba::new(0xE5, 0xC5, 0x84, 255),
                telemetry_ring: ColorRgba::new(0xE5, 0xC5, 0x84, 205),
                pill_fill: ColorRgba::new(0x0B, 0x0F, 0x1C, 250),
                pill_border: ColorRgba::new(0xE5, 0xC5, 0x84, 255),
                pill_tag_text: ColorRgba::rgb(0x0B, 0x0F, 0x1C),
                pill_title_text: ColorRgba::rgb(0xF8, 0xF4, 0xEA),
                sector_gap_deg: 3.4,
                chamfer_px: 4.0,
                active_detach_px: 8.5,
                border_width: 1.35,
                is_light_surface: false,
                diamond_cardinals: true,
                ink_offset_shadow: false,
            },
            // NieR: Automata — Warm Parchment Beige & Olive-Charcoal Android OS
            ThemeId::Yorha02 => Self {
                id,
                style: ThemeVisualStyle::YorhaTerminal,
                sector_fill: ColorRgba::new(0xCE, 0xC7, 0xAC, 250),
                sector_fill_inner: ColorRgba::new(0xDC, 0xD5, 0xBC, 252),
                sector_outline_outer: ColorRgba::new(0x36, 0x32, 0x2A, 255),
                sector_outline_inner: ColorRgba::new(0x5A, 0x54, 0x47, 195),
                sector_active_fill: ColorRgba::new(0x38, 0x34, 0x2C, 254), // Signature dark-olive invert
                sector_active_text: ColorRgba::new(0xF3, 0xEE, 0xDC, 255),
                accent_primary: ColorRgba::new(0xCC, 0x4E, 0x2C, 255), // YoRHa Rust-Vermilion
                accent_secondary: ColorRgba::new(0xF3, 0xEE, 0xDC, 255), // Warm Parchment Ivory
                text_primary: ColorRgba::new(0x2B, 0x28, 0x21, 255),
                text_muted: ColorRgba::new(0x63, 0x5D, 0x4E, 255),
                hub_fill: ColorRgba::new(0x34, 0x30, 0x28, 252),
                hub_ring: ColorRgba::new(0xDC, 0xD5, 0xBC, 245),
                hub_telemetry_color: ColorRgba::new(0xE8, 0xDF, 0xC4, 255),
                telemetry_ring: ColorRgba::new(0x4A, 0x45, 0x3B, 235),
                pill_fill: ColorRgba::new(0x33, 0x30, 0x28, 252),
                pill_border: ColorRgba::new(0xDC, 0xD5, 0xBC, 255),
                pill_tag_text: ColorRgba::rgb(0xF5, 0xF1, 0xE3),
                pill_title_text: ColorRgba::rgb(0xF3, 0xEE, 0xDC),
                sector_gap_deg: 2.8,
                chamfer_px: 0.0,
                active_detach_px: 7.5,
                border_width: 1.4,
                is_light_surface: true,
                diamond_cardinals: false,
                ink_offset_shadow: false,
            },
            // Blue Archive — Pristine Daylight Ice-White, Academy Navy & Halo Sky-Azure
            ThemeId::SchaleSky => Self {
                id,
                style: ThemeVisualStyle::SchaleDaylight,
                sector_fill: ColorRgba::new(0xE8, 0xF1, 0xFC, 248),
                sector_fill_inner: ColorRgba::new(0xFA, 0xFC, 0xFF, 252),
                sector_outline_outer: ColorRgba::new(0x18, 0x29, 0x44, 245),
                sector_outline_inner: ColorRgba::new(0x88, 0xB7, 0xEC, 210),
                sector_active_fill: ColorRgba::new(0x0E, 0x8B, 0xF7, 252), // Kivotos Sky Azure
                sector_active_text: ColorRgba::new(0xFF, 0xFF, 0xFF, 255),
                accent_primary: ColorRgba::new(0x18, 0xB8, 0xFF, 255), // Halo Cyan-Sky
                accent_secondary: ColorRgba::new(0xFF, 0xFF, 0xFF, 255),
                text_primary: ColorRgba::new(0x16, 0x26, 0x40, 255),
                text_muted: ColorRgba::new(0x52, 0x70, 0x99, 255),
                hub_fill: ColorRgba::new(0x15, 0x24, 0x3D, 250),
                hub_ring: ColorRgba::new(0x38, 0xCA, 0xFF, 245),
                hub_telemetry_color: ColorRgba::new(0x45, 0xD6, 0xFF, 255),
                telemetry_ring: ColorRgba::new(0x28, 0x82, 0xE6, 215),
                pill_fill: ColorRgba::new(0x15, 0x24, 0x3D, 250),
                pill_border: ColorRgba::new(0x28, 0xC6, 0xFF, 255),
                pill_tag_text: ColorRgba::rgb(0x09, 0x16, 0x28),
                pill_title_text: ColorRgba::rgb(0xF8, 0xFB, 0xFF),
                sector_gap_deg: 3.8,
                chamfer_px: 11.0,
                active_detach_px: 10.0,
                border_width: 1.6,
                is_light_surface: true,
                diamond_cardinals: false,
                ink_offset_shadow: false,
            },
            // Inazuma x Demon Slayer — Japanese Sakura Kamon: Deep Lacquer Plum, Washi Blush, Sakura Pink & Gold Leaf
            ThemeId::SakuraKamon => Self {
                id,
                style: ThemeVisualStyle::SakuraKamon,
                sector_fill: ColorRgba::new(0x1B, 0x10, 0x1D, 246),
                sector_fill_inner: ColorRgba::new(0x23, 0x15, 0x25, 250),
                sector_outline_outer: ColorRgba::new(0x11, 0x09, 0x13, 255),
                sector_outline_inner: ColorRgba::new(0xF5, 0xB8, 0xCC, 180), // Soft Sakura Silk Trim
                sector_active_fill: ColorRgba::new(0xFF, 0x62, 0x96, 252),   // Vibrant Sakura Blossom Pink
                sector_active_text: ColorRgba::new(0xFF, 0xFA, 0xFC, 255),
                accent_primary: ColorRgba::new(0xFF, 0x6B, 0x9E, 255),       // Sakura Blossom Pink
                accent_secondary: ColorRgba::new(0xF6, 0xD6, 0x9B, 255),     // Gold-Leaf Kamon Trim
                text_primary: ColorRgba::new(0xFF, 0xF1, 0xF5, 255),         // Washi Blush Ivory
                text_muted: ColorRgba::new(0xC2, 0x9B, 0xB2, 255),
                hub_fill: ColorRgba::new(0x18, 0x0E, 0x1A, 252),
                hub_ring: ColorRgba::new(0xF6, 0xD6, 0x9B, 240),
                hub_telemetry_color: ColorRgba::new(0xFF, 0x8C, 0xB4, 255),
                telemetry_ring: ColorRgba::new(0xF0, 0x9A, 0xBA, 195),
                pill_fill: ColorRgba::new(0x1A, 0x0F, 0x1C, 252),
                pill_border: ColorRgba::new(0xF6, 0xD6, 0x9B, 255),
                pill_tag_text: ColorRgba::rgb(0x18, 0x0B, 0x16),
                pill_title_text: ColorRgba::rgb(0xFF, 0xF3, 0xF7),
                sector_gap_deg: 3.6,
                chamfer_px: 5.0,
                active_detach_px: 9.5,
                border_width: 1.45,
                is_light_surface: false,
                diamond_cardinals: false,
                ink_offset_shadow: false,
            },
            // Genshin: Sumeru Akasha x Zelda: Zonai — Ancient Carved Jade Relic, Luminous Emerald & Relic Bronze
            ThemeId::VerdantRelic => Self {
                id,
                style: ThemeVisualStyle::VerdantRelic,
                sector_fill: ColorRgba::new(0x0A, 0x1A, 0x16, 246),
                sector_fill_inner: ColorRgba::new(0x0E, 0x24, 0x1E, 250),
                sector_outline_outer: ColorRgba::new(0x05, 0x10, 0x0D, 255),
                sector_outline_inner: ColorRgba::new(0x34, 0xD4, 0x98, 175), // Carved Emerald Circuit Trim
                sector_active_fill: ColorRgba::new(0xE6, 0xF7, 0xEE, 252),   // Luminous Celadon Jade-Ivory
                sector_active_text: ColorRgba::new(0x09, 0x21, 0x19, 255),
                accent_primary: ColorRgba::new(0x2E, 0xE5, 0x9D, 255),       // Akasha Emerald Jade
                accent_secondary: ColorRgba::new(0xD8, 0xBA, 0x72, 255),     // Ancient Zonai Bronze-Gold
                text_primary: ColorRgba::new(0xE8, 0xF7, 0xF0, 255),
                text_muted: ColorRgba::new(0x78, 0xAD, 0x9A, 255),
                hub_fill: ColorRgba::new(0x09, 0x19, 0x15, 252),
                hub_ring: ColorRgba::new(0x2E, 0xE5, 0x9D, 240),
                hub_telemetry_color: ColorRgba::new(0x2E, 0xE5, 0x9D, 255),
                telemetry_ring: ColorRgba::new(0x2E, 0xE5, 0x9D, 195),
                pill_fill: ColorRgba::new(0x09, 0x19, 0x15, 252),
                pill_border: ColorRgba::new(0x2E, 0xE5, 0x9D, 255),
                pill_tag_text: ColorRgba::rgb(0x07, 0x18, 0x13),
                pill_title_text: ColorRgba::rgb(0xEC, 0xF9, 0xF2),
                sector_gap_deg: 3.4,
                chamfer_px: 7.0,
                active_detach_px: 9.0,
                border_width: 1.4,
                is_light_surface: false,
                diamond_cardinals: false,
                ink_offset_shadow: false,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_seven_themes_roundtrip_and_cycle() {
        #[derive(Serialize, Deserialize)]
        struct Wrapper {
            theme: ThemeId,
        }
        assert_eq!(ThemeId::ALL.len(), 7);
        let mut cur = ThemeId::ALL[0];
        for expected in ThemeId::ALL {
            assert_eq!(cur, expected);
            let spec = ThemeSpec::from_id(expected);
            assert_eq!(spec.id, expected);
            let encoded = toml::to_string(&Wrapper { theme: expected }).unwrap();
            let decoded: Wrapper = toml::from_str(&encoded).unwrap();
            assert_eq!(decoded.theme, expected);
            cur = cur.next();
        }
        assert_eq!(cur, ThemeId::ALL[0]);

        // Legacy TOML aliases keep existing user configs working seamlessly.
        let legacy_sakura: Wrapper = toml::from_str("theme = \"nerv-magi\"\n").unwrap();
        assert_eq!(legacy_sakura.theme, ThemeId::SakuraKamon);
        let legacy_verdant: Wrapper = toml::from_str("theme = \"resonance\"\n").unwrap();
        assert_eq!(legacy_verdant.theme, ThemeId::VerdantRelic);
    }
}
