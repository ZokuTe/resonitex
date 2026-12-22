use std::sync::atomic::{AtomicU8, Ordering};

use cpui::{Appearance, BaseColor, Color, Theme};

/// Sarasa UI is Source Han Sans with an Iosevka-derived Latin, which keeps
/// Latin names and CJK display names on the same baseline.
pub const FONT: &str = "Sarasa UI SC";
pub const MONO: &str = "Sarasa Mono SC";

// Surface tokens for the warm neutral palette. The dark values are used by
// rich text helpers that receive a raw `u32` colour; `rtf_label` resolves these
// to the active theme's dynamic colours so light mode stays readable.
pub const BG: u32 = 0x1b1e24;
pub const RAIL: u32 = 0x1b1e24;
pub const SIDEBAR_LIGHT: u32 = 0xfbfbfc;
pub const FRAME_DARK: u32 = 0x15171c;
pub const FRAME_LIGHT: u32 = 0xe9ebef;
pub const PANEL: u32 = 0x23272e;
pub const PANEL_SOFT: u32 = 0x262a32;
pub const CARD: u32 = 0x20242a;
pub const HOVER: u32 = 0x2a2e36;
pub const ACTIVE: u32 = 0x323640;
pub const BORDER: u32 = 0x2b2f36;
pub const BORDER_STRONG: u32 = 0x3f444d;
pub const TEXT: u32 = 0xd4d8df;
pub const TEXT_DIM: u32 = 0xb0b6c0;
pub const TEXT_MUTED: u32 = 0x959ca8;
pub const TEXT_FAINT: u32 = 0x656c78;

pub const NEUTRALS_DARK: u32 = BG;
pub const NEUTRALS_MID: u32 = BORDER_STRONG;
pub const NEUTRALS_MIDLIGHT: u32 = TEXT_MUTED;
pub const NEUTRALS_LIGHT: u32 = TEXT;

// Hero colours: bright, for interactive accents and important states.
pub const HERO_YELLOW: u32 = 0xe6c05a;
pub const HERO_GREEN: u32 = 0x6fc495;
pub const HERO_RED: u32 = 0xe76a6f;
pub const HERO_PURPLE: u32 = 0xb693ee;
pub const HERO_CYAN: u32 = 0x5fc4e8;
pub const HERO_ORANGE: u32 = 0xe58e26;

// Semantic tones tuned to stay readable on both light and dark surfaces.
pub const MID_YELLOW: u32 = 0xd5a847;
pub const MID_GREEN: u32 = 0x5fbd8e;
pub const MID_RED: u32 = 0xe05f63;
pub const MID_CYAN: u32 = 0x5c9fe8;

pub const GREEN: u32 = MID_GREEN;
pub const YELLOW: u32 = MID_YELLOW;
pub const RED: u32 = MID_RED;
pub const BLUE: u32 = MID_CYAN;
pub const INCOMING: u32 = PANEL;
pub const OVERLAY: u32 = 0x000000;

// Functional inventory colours: owned folders are warm, shared/other folders
// and links are cool blue, and public shared folders carry a cyan corner mark.
// Functional inventory colours, dark and light variants. Owned folders stay
// warm gold; other folders and links stay cool blue; public shared folders keep
// a cyan corner mark.
pub const FOLDER_OWN_BG: u32 = 0x282115;
pub const FOLDER_OWN_BORDER: u32 = 0x4a3a1e;
pub const FOLDER_OWN_HOVER: u32 = 0x33291a;
pub const FOLDER_OWN_FG: u32 = 0xf0b429;
pub const FOLDER_OTHER_BG: u32 = 0x16222e;
pub const FOLDER_OTHER_BORDER: u32 = 0x253d54;
pub const FOLDER_OTHER_HOVER: u32 = 0x1d2d3e;
pub const FOLDER_OTHER_FG: u32 = 0x58a6ff;
pub const FOLDER_OWN_BG_LIGHT: u32 = 0xfef6e6;
pub const FOLDER_OWN_BORDER_LIGHT: u32 = 0xf3d399;
pub const FOLDER_OWN_HOVER_LIGHT: u32 = 0xfcebcb;
pub const FOLDER_OWN_FG_LIGHT: u32 = 0xc47f17;
pub const FOLDER_OTHER_BG_LIGHT: u32 = 0xebf4ff;
pub const FOLDER_OTHER_BORDER_LIGHT: u32 = 0xbbd8fa;
pub const FOLDER_OTHER_HOVER_LIGHT: u32 = 0xdcebff;
pub const FOLDER_OTHER_FG_LIGHT: u32 = 0x1f6feb;
pub const SHARED_MARK: u32 = 0x22d3ee;
pub const SHARED_MARK_LIGHT: u32 = 0x06b6d4;

pub const TITLEBAR_HEIGHT: f32 = 40.0;
pub const HEADER_HEIGHT: f32 = 88.0;
pub const CHAT_HEADER_HEIGHT: f32 = 72.0;
pub const COMPACT_HEADER_HEIGHT: f32 = 56.0;
pub const FS_MICRO: f32 = 10.5;
pub const FS_SMALL: f32 = 12.2;
pub const FS_BODY: f32 = 13.4;
pub const FS_PAGE_TITLE: f32 = 21.0;
pub const PAGE_TITLE_LINE: f32 = 26.0;
pub const FS_PAGE_SUBTITLE: f32 = 11.2;
pub const CONTROL_HEIGHT: f32 = 40.0;

pub const RADIUS_ISLAND: f32 = 12.0;
pub const RADIUS_CARD: f32 = 12.0;
pub const RADIUS_CONTROL: f32 = 8.0;

/// The one accent used by the shell.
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

    fn palette(self) -> (u32, u32, u32) {
        match self {
            Self::Yellow => (HERO_YELLOW, 0xd4ad47, 0x1b1913),
            Self::Green => (HERO_GREEN, 0x5cb185, 0x101a14),
            Self::Red => (HERO_RED, 0xd6585d, 0x1c1112),
            Self::Purple => (HERO_PURPLE, 0xa07fda, 0x181323),
            Self::Cyan => (HERO_CYAN, 0x4bb5dd, 0x101c21),
            Self::Orange => (HERO_ORANGE, 0xd07b1f, 0x1b1309),
        }
    }
}

static ACCENT: AtomicU8 = AtomicU8::new(0);

pub fn set_accent(accent: Accent) {
    let id = match accent {
        Accent::Orange => 0,
        Accent::Yellow => 1,
        Accent::Green => 2,
        Accent::Red => 3,
        Accent::Purple => 4,
        Accent::Cyan => 5,
    };
    ACCENT.store(id, Ordering::Relaxed);
}

fn current_accent() -> Accent {
    match ACCENT.load(Ordering::Relaxed) {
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
    current_accent().palette().1
}

pub fn on_accent() -> u32 {
    current_accent().palette().2
}

pub fn c(hex: u32) -> Color {
    Color::hex(hex)
}

pub fn alpha(hex: u32, alpha: f32) -> Color {
    c(hex).alpha(alpha)
}

/// Resolves the legacy `theme::TEXT*` sentinels used by rich-text call sites
/// against the currently active theme, so light and dark mode both stay clear.
pub fn rtf_color(ui: &cpui::Ui<'_>, raw: u32) -> Color {
    let t = ui.theme();
    if raw == TEXT {
        t.foreground
    } else if raw == TEXT_DIM {
        t.foreground.alpha(0.82)
    } else if raw == TEXT_MUTED {
        t.muted_foreground
    } else if raw == TEXT_FAINT {
        t.muted_foreground.alpha(0.68)
    } else {
        c(raw)
    }
}

fn warm_dark(accent: Color, accent_hover: Color, accent_active: Color, accent_fg: Color) -> Theme {
    let mut t = Theme::dark()
        .with_base_color(BaseColor::Zinc)
        .with_accent(accent)
        .with_font_size(13.0)
        .with_radius(6.0);
    let white = Color::hex(0xffffff);
    t.background = c(0x1b1e24);
    t.surface = c(0x23272e);
    t.muted = c(0x262a32);
    t.foreground = c(0xd4d8df);
    t.muted_foreground = c(0x959ca8);
    t.border = white.alpha(0.07);
    t.border_strong = white.alpha(0.14);
    t.accent = accent;
    t.accent_hover = accent_hover;
    t.accent_active = accent_active;
    t.accent_foreground = accent_fg;
    t.secondary = c(0x2a2d34);
    t.secondary_foreground = c(TEXT_DIM);
    t.danger = c(0xf07f7f);
    t.danger_hover = c(0xf48f8f);
    t.danger_active = c(0xd96c6c);
    t.danger_foreground = c(0x1b1112);
    t.success = c(0x62b58a);
    t.success_foreground = c(0x0b1a12);
    t.warning = c(0xe2ba6a);
    t.warning_foreground = c(0x1d1708);
    t.ring = accent;
    t.shadow = c(0x000000).alpha(0.5);
    t.scrim = c(0x000000).alpha(0.62);
    t.tooltip = c(0x2a2d33);
    t.tooltip_foreground = c(0xf1f3f5);
    t.selection = accent.alpha(0.24);
    t.switch_thumb_off = c(0x9ca3af);
    t.radius_sm = 4.0;
    t.radius = 6.0;
    t.radius_lg = 10.0;
    t.control_height_sm = 28.0;
    t.control_height = 32.0;
    t.control_height_lg = 36.0;
    t.row_height = 32.0;
    t.spacing = 7.0;
    t.motion = 0.14;
    t
}

fn warm_light(accent: Color, accent_hover: Color, accent_active: Color, accent_fg: Color) -> Theme {
    let mut t = Theme::light()
        .with_base_color(BaseColor::Zinc)
        .with_accent(accent)
        .with_font_size(13.0)
        .with_radius(6.0);
    let black = Color::hex(0x000000);
    t.background = c(0xfbfbfc);
    t.surface = c(0xffffff);
    t.muted = c(0xf1f3f5);
    t.foreground = c(0x24272e);
    t.muted_foreground = c(0x5c6370);
    t.border = black.alpha(0.09);
    t.border_strong = black.alpha(0.16);
    t.accent = accent;
    t.accent_hover = accent_hover;
    t.accent_active = accent_active;
    t.accent_foreground = accent_fg;
    t.secondary = c(0xf1f3f6);
    t.secondary_foreground = c(0x3e454e);
    t.danger = c(0xc2373a);
    t.danger_hover = c(0xd24346);
    t.danger_active = c(0xa72d30);
    t.danger_foreground = c(0xffffff);
    t.success = c(0x2e8b57);
    t.success_foreground = c(0xffffff);
    t.warning = c(0x9a6200);
    t.warning_foreground = c(0xffffff);
    t.ring = accent;
    t.shadow = c(0x000000).alpha(0.12);
    t.scrim = c(0x1f2328).alpha(0.32);
    t.tooltip = c(0x24292f);
    t.tooltip_foreground = c(0xf6f8fa);
    t.selection = accent.alpha(0.22);
    t.radius_sm = 4.0;
    t.radius = 6.0;
    t.radius_lg = 10.0;
    t.control_height_sm = 28.0;
    t.control_height = 32.0;
    t.control_height_lg = 36.0;
    t.row_height = 32.0;
    t.spacing = 7.0;
    t.motion = 0.14;
    t
}

/// Both appearance variants for the active accent.
pub fn cpui_themes() -> (Theme, Theme) {
    let accent = c(accent());
    let hover = c(accent_hover());
    let active = c(accent_hover()).alpha(1.0);
    let fg = c(on_accent());
    (
        warm_light(accent, hover, active, fg),
        warm_dark(accent, hover, active, fg),
    )
}

pub fn appearance_from_code(code: Option<&str>) -> Appearance {
    match code {
        Some("light") => Appearance::Light,
        Some("dark") => Appearance::Dark,
        _ => Appearance::System,
    }
}

pub fn frame_color(theme: &Theme) -> Color {
    if theme.is_dark() {
        c(FRAME_DARK)
    } else {
        c(FRAME_LIGHT)
    }
}

pub fn presence_color(status: Option<&crate::state::PresenceView>) -> Color {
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
pub fn avatar_tint(id: &str) -> Color {
    const TINTS: [u32; 8] = [
        0x4b5568, 0x66584a, 0x4a6355, 0x684e58, 0x5a5270, 0x636044, 0x48606d, 0x62554b,
    ];
    let sum = id
        .bytes()
        .fold(0u32, |acc, b| acc.wrapping_mul(31).wrapping_add(b as u32));
    c(TINTS[(sum as usize) % TINTS.len()])
}
