use gpui::{Rgba, rgb};

/// Sarasa UI is Source Han Sans with an Iosevka-derived Latin, which keeps
/// Latin names and CJK display names on the same baseline.
pub const FONT: &str = "Sarasa UI SC";
pub const MONO: &str = "Sarasa Mono SC";

pub const BG: u32 = 0x121316;
pub const RAIL: u32 = 0x0d0e10;
pub const PANEL: u32 = 0x17191e;
pub const PANEL_SOFT: u32 = 0x1c1f25;
pub const CARD: u32 = 0x22252c;
pub const HOVER: u32 = 0x282c34;
pub const ACTIVE: u32 = 0x2f343d;
pub const BORDER: u32 = 0x2a2e36;
pub const BORDER_STRONG: u32 = 0x3a3f4a;
pub const TEXT: u32 = 0xedeef1;
pub const TEXT_DIM: u32 = 0xb0b5be;
pub const TEXT_MUTED: u32 = 0x838994;
pub const TEXT_FAINT: u32 = 0x5b616c;
/// The one accent used by the shell. Kept in an atomic so switching it from
/// Settings takes effect on the next frame without threading a theme object
/// through every view.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Accent {
    Amber,
    Blue,
    Green,
    Rose,
}

impl Accent {
    pub const ALL: [Self; 4] = [Self::Amber, Self::Blue, Self::Green, Self::Rose];

    pub fn code(self) -> &'static str {
        match self {
            Self::Amber => "amber",
            Self::Blue => "blue",
            Self::Green => "green",
            Self::Rose => "rose",
        }
    }

    pub fn from_code(code: &str) -> Self {
        match code {
            "blue" => Self::Blue,
            "green" => Self::Green,
            "rose" => Self::Rose,
            _ => Self::Amber,
        }
    }

    pub fn label_key(self) -> &'static str {
        match self {
            Self::Amber => "appearance-accent-amber",
            Self::Blue => "appearance-accent-blue",
            Self::Green => "appearance-accent-green",
            Self::Rose => "appearance-accent-rose",
        }
    }

    pub fn color(self) -> u32 {
        self.palette().0
    }

    fn palette(self) -> (u32, u32, u32, u32) {
        match self {
            Self::Amber => (0xe3a35f, 0xf0b573, 0x3d2e1d, 0x1b1308),
            Self::Blue => (0x74a3d1, 0x8db8e0, 0x1d2b3b, 0x08121b),
            Self::Green => (0x67b184, 0x82c99d, 0x1e3226, 0x08140c),
            Self::Rose => (0xc8839a, 0xd99caf, 0x3a232c, 0x1a0b10),
        }
    }
}

static ACCENT: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

pub fn set_accent(accent: Accent) {
    let id = match accent {
        Accent::Amber => 0,
        Accent::Blue => 1,
        Accent::Green => 2,
        Accent::Rose => 3,
    };
    ACCENT.store(id, std::sync::atomic::Ordering::Relaxed);
}

fn current_accent() -> Accent {
    match ACCENT.load(std::sync::atomic::Ordering::Relaxed) {
        1 => Accent::Blue,
        2 => Accent::Green,
        3 => Accent::Rose,
        _ => Accent::Amber,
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
pub const GREEN: u32 = 0x67b184;
pub const YELLOW: u32 = 0xd3a24f;
pub const RED: u32 = 0xd07168;
pub const BLUE: u32 = 0x74a3d1;
pub const INCOMING: u32 = 0x1e2128;
pub const OUTGOING: u32 = 0x30271c;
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
pub const FS_MICRO: f32 = 10.5;
pub const FS_SMALL: f32 = 12.2;
pub const FS_BODY: f32 = 13.4;
pub const FS_TITLE: f32 = 15.5;
pub const RADIUS_SM: f32 = 6.0;
pub const RADIUS_MD: f32 = 9.0;
pub const RADIUS_LG: f32 = 12.0;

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
        0x6f7f9a, 0x8a7a6a, 0x6f8a7d, 0x8b7278, 0x7c789a, 0x8a8564, 0x6f8394, 0x86756f,
    ];
    let sum = id
        .bytes()
        .fold(0u32, |acc, b| acc.wrapping_mul(31).wrapping_add(b as u32));
    c(TINTS[(sum as usize) % TINTS.len()])
}
