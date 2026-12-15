use gpui::{Rgba, rgb};

/// Sarasa UI is Source Han Sans with an Iosevka-derived Latin, which keeps
/// Latin names and CJK display names on the same baseline.
pub const FONT: &str = "Sarasa UI SC";
pub const MONO: &str = "Sarasa Mono SC";

// Resonite's neutral palette.
pub const NEUTRALS_DARK: u32 = 0x11151d;
pub const NEUTRALS_MID: u32 = 0x2b2f35;
pub const NEUTRALS_MIDLIGHT: u32 = 0x86888b;
pub const NEUTRALS_LIGHT: u32 = 0xe1e1e0;

// Hero colours: bright, for interactive accents and important states.
pub const HERO_YELLOW: u32 = 0xf8f770;
pub const HERO_GREEN: u32 = 0x59eb5c;
pub const HERO_RED: u32 = 0xff7676;
pub const HERO_PURPLE: u32 = 0xba64f2;
pub const HERO_CYAN: u32 = 0x61d1fa;
pub const HERO_ORANGE: u32 = 0xe69e50;

// Mid colours: secondary illustration and semantic tones.
pub const MID_YELLOW: u32 = 0xa0a14e;
pub const MID_GREEN: u32 = 0x3f9e44;
pub const MID_RED: u32 = 0xae5458;
pub const MID_CYAN: u32 = 0x458fab;

// Sub colours: selected surfaces and quiet accent grounds.
pub const SUB_YELLOW: u32 = 0x484a2c;
pub const SUB_GREEN: u32 = 0x24512c;
pub const SUB_RED: u32 = 0x5d323a;
pub const SUB_PURPLE: u32 = 0x492f64;
pub const SUB_CYAN: u32 = 0x284c5d;
pub const SUB_ORANGE: u32 = 0x48392a;

// Dark colours: text and icons on top of hero colours.
pub const DARK_YELLOW: u32 = 0x2b2e26;
pub const DARK_GREEN: u32 = 0x192d24;
pub const DARK_RED: u32 = 0x1a1318;
pub const DARK_PURPLE: u32 = 0x241e35;
pub const DARK_CYAN: u32 = 0x1a2a36;
pub const DARK_ORANGE: u32 = 0x292423;

pub const BG: u32 = NEUTRALS_DARK;
pub const RAIL: u32 = 0x0e1219;
pub const PANEL: u32 = 0x171c25;
pub const PANEL_SOFT: u32 = 0x1b212a;
pub const CARD: u32 = 0x20262f;
pub const HOVER: u32 = 0x262d36;
pub const ACTIVE: u32 = NEUTRALS_MID;
pub const BORDER: u32 = NEUTRALS_MID;
pub const BORDER_STRONG: u32 = 0x3a4048;
pub const TEXT: u32 = NEUTRALS_LIGHT;
pub const TEXT_DIM: u32 = 0xb8b9ba;
pub const TEXT_MUTED: u32 = NEUTRALS_MIDLIGHT;
pub const TEXT_FAINT: u32 = 0x5b6068;

/// The one accent used by the shell. Kept in an atomic so switching it from
/// Settings takes effect on the next frame without threading a theme object
/// through every view.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Accent {
    Yellow,
    Green,
    Red,
    Purple,
    Cyan,
    Orange,
}

impl Accent {
    pub const ALL: [Self; 6] = [
        Self::Yellow,
        Self::Green,
        Self::Red,
        Self::Purple,
        Self::Cyan,
        Self::Orange,
    ];

    pub fn code(self) -> &'static str {
        match self {
            Self::Yellow => "yellow",
            Self::Green => "green",
            Self::Red => "red",
            Self::Purple => "purple",
            Self::Cyan => "cyan",
            Self::Orange => "orange",
        }
    }

    /// Accept the old four accent codes so existing `prefs.json` files keep
    /// their colour instead of falling back to the default.
    pub fn from_code(code: &str) -> Self {
        match code {
            "yellow" => Self::Yellow,
            "green" => Self::Green,
            "red" | "rose" => Self::Red,
            "purple" => Self::Purple,
            "cyan" | "blue" => Self::Cyan,
            "orange" | "amber" => Self::Orange,
            _ => Self::Orange,
        }
    }

    pub fn label_key(self) -> &'static str {
        match self {
            Self::Yellow => "appearance-accent-yellow",
            Self::Green => "appearance-accent-green",
            Self::Red => "appearance-accent-red",
            Self::Purple => "appearance-accent-purple",
            Self::Cyan => "appearance-accent-cyan",
            Self::Orange => "appearance-accent-orange",
        }
    }

    pub fn color(self) -> u32 {
        self.palette().0
    }

    fn palette(self) -> (u32, u32, u32, u32) {
        match self {
            Self::Yellow => (HERO_YELLOW, 0xd5d264, SUB_YELLOW, DARK_YELLOW),
            Self::Green => (HERO_GREEN, 0x4ccb50, SUB_GREEN, DARK_GREEN),
            Self::Red => (HERO_RED, 0xdb6868, SUB_RED, DARK_RED),
            Self::Purple => (HERO_PURPLE, 0xa25ad4, SUB_PURPLE, DARK_PURPLE),
            Self::Cyan => (HERO_CYAN, 0x56b8dd, SUB_CYAN, DARK_CYAN),
            Self::Orange => (HERO_ORANGE, 0xc98c4a, SUB_ORANGE, DARK_ORANGE),
        }
    }
}

static ACCENT: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

pub fn set_accent(accent: Accent) {
    let id = match accent {
        Accent::Orange => 0,
        Accent::Yellow => 1,
        Accent::Green => 2,
        Accent::Red => 3,
        Accent::Purple => 4,
        Accent::Cyan => 5,
    };
    ACCENT.store(id, std::sync::atomic::Ordering::Relaxed);
}

fn current_accent() -> Accent {
    match ACCENT.load(std::sync::atomic::Ordering::Relaxed) {
        1 => Accent::Yellow,
        2 => Accent::Green,
        3 => Accent::Red,
        4 => Accent::Purple,
        5 => Accent::Cyan,
        _ => Accent::Orange,
    }
}

pub fn accent() -> u32 {
    current_accent().palette().0
}

pub fn accent_hover() -> u32 {
    current_accent().palette().1
}

pub fn accent_dim() -> u32 {
    current_accent().palette().2
}

pub fn on_accent() -> u32 {
    current_accent().palette().3
}

/// A quiet, solid accent wash for selected rows.
pub fn accent_wash() -> u32 {
    mix(PANEL, accent(), 0.12)
}

/// A restrained accent border for selected cards.
pub fn accent_line() -> Rgba {
    alpha(accent(), 0.45)
}

/// Outgoing message surfaces follow the chosen accent instead of staying amber.
pub fn outgoing() -> Rgba {
    alpha(accent(), 0.10)
}

pub fn outgoing_border() -> Rgba {
    alpha(accent(), 0.22)
}

fn mix(a: u32, b: u32, t: f32) -> u32 {
    let channel = |shift: u32| {
        let a = ((a >> shift) & 0xff) as f32;
        let b = ((b >> shift) & 0xff) as f32;
        ((a + (b - a) * t).round() as u32) & 0xff
    };
    (channel(16) << 16) | (channel(8) << 8) | channel(0)
}

pub const GREEN: u32 = MID_GREEN;
pub const YELLOW: u32 = MID_YELLOW;
pub const RED: u32 = MID_RED;
pub const BLUE: u32 = MID_CYAN;
pub const INCOMING: u32 = 0x1a2029;
pub const OVERLAY: u32 = 0x000000;

pub fn c(hex: u32) -> Rgba {
    rgb(hex)
}

pub fn alpha(hex: u32, alpha: f32) -> Rgba {
    let mut color = rgb(hex);
    color.a = alpha;
    color
}

pub const TITLEBAR_HEIGHT: f32 = 44.0;
pub const WINDOW_RADIUS: f32 = 12.0;
pub const HEADER_HEIGHT: f32 = 88.0;
pub const CHAT_HEADER_HEIGHT: f32 = 72.0;
pub const COMPACT_HEADER_HEIGHT: f32 = 56.0;
pub const FS_MICRO: f32 = 10.5;
pub const FS_SMALL: f32 = 12.2;
pub const FS_BODY: f32 = 13.4;
pub const FS_PAGE_TITLE: f32 = 21.0;
pub const PAGE_TITLE_LINE: f32 = 26.0;
pub const FS_PAGE_SUBTITLE: f32 = 11.2;
pub const RADIUS_SM: f32 = 10.0;
pub const RADIUS_MD: f32 = 16.0;
pub const RADIUS_LG: f32 = 20.0;
pub const RADIUS_XL: f32 = 24.0;
pub const CONTROL_HEIGHT: f32 = 40.0;

pub fn presence_color(status: Option<&crate::state::PresenceView>) -> Rgba {
    match status {
        Some(p) if p.online => match p.status {
            resonite_api::models::OnlineStatus::Away => c(YELLOW),
            resonite_api::models::OnlineStatus::Busy => c(RED),
            _ => c(GREEN),
        },
        _ => c(TEXT_FAINT),
    }
}

/// A stable, muted color per user, used for fallback avatars.
pub fn avatar_tint(id: &str) -> Rgba {
    const TINTS: [u32; 8] = [
        0x4b5d70, 0x675844, 0x486451, 0x6a4b55, 0x5b5170, 0x64613f, 0x46616e, 0x62534a,
    ];
    let sum = id
        .bytes()
        .fold(0u32, |acc, b| acc.wrapping_mul(31).wrapping_add(b as u32));
    c(TINTS[(sum as usize) % TINTS.len()])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accent_codes_round_trip_and_accept_legacy_names() {
        for accent in Accent::ALL {
            assert_eq!(Accent::from_code(accent.code()), accent);
        }
        assert_eq!(Accent::from_code("amber"), Accent::Orange);
        assert_eq!(Accent::from_code("blue"), Accent::Cyan);
        assert_eq!(Accent::from_code("rose"), Accent::Red);
    }
}
