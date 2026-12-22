use std::sync::atomic::{AtomicU8, Ordering};

use cpui::{Appearance, BaseColor, Color, Theme};

/// Sarasa UI is Source Han Sans with an Iosevka-derived Latin, which keeps
/// Latin names and CJK display names on the same baseline.
pub const FONT: &str = "Sarasa UI SC";
pub const MONO: &str = "Sarasa Mono SC";

// Flexoki palette by Steph Ango (MIT): https://github.com/kepano/flexoki
// https://stephango.com/flexoki
pub const PAPER: u32 = 0xfffcf0;
pub const BASE_50: u32 = 0xf2f0e5;
pub const BASE_100: u32 = 0xe6e4d9;
pub const BASE_150: u32 = 0xdad8ce;
pub const BASE_200: u32 = 0xcecdc3;
pub const BASE_300: u32 = 0xb7b5ac;
pub const BASE_400: u32 = 0x9f9d96;
pub const BASE_500: u32 = 0x878580;
pub const BASE_600: u32 = 0x6f6e69;
pub const BASE_700: u32 = 0x575653;
pub const BASE_800: u32 = 0x403e3c;
pub const BASE_850: u32 = 0x343331;
pub const BASE_900: u32 = 0x282726;
pub const BASE_950: u32 = 0x1c1b1a;
pub const BLACK: u32 = 0x100f0f;

pub const RED_300: u32 = 0xe8705f;
pub const RED_400: u32 = 0xd14d41;
pub const RED_500: u32 = 0xc03e35;
pub const RED_600: u32 = 0xaf3029;
pub const RED_700: u32 = 0x942822;

pub const ORANGE_300: u32 = 0xec8b49;
pub const ORANGE_400: u32 = 0xda702c;
pub const ORANGE_500: u32 = 0xcb6120;
pub const ORANGE_600: u32 = 0xbc5215;
pub const ORANGE_700: u32 = 0x9d4310;

pub const YELLOW_300: u32 = 0xdfb431;
pub const YELLOW_400: u32 = 0xd0a215;
pub const YELLOW_500: u32 = 0xbe9207;
pub const YELLOW_600: u32 = 0xad8301;
pub const YELLOW_700: u32 = 0x8e6b01;

pub const GREEN_300: u32 = 0xa0af54;
pub const GREEN_400: u32 = 0x879a39;
pub const GREEN_500: u32 = 0x768d21;
pub const GREEN_600: u32 = 0x66800b;
pub const GREEN_700: u32 = 0x536907;

pub const CYAN_300: u32 = 0x5abdac;
pub const CYAN_400: u32 = 0x3aa99f;
pub const CYAN_500: u32 = 0x2f968d;
pub const CYAN_600: u32 = 0x24837b;
pub const CYAN_700: u32 = 0x1c6c66;

pub const BLUE_300: u32 = 0x66a0c8;
pub const BLUE_400: u32 = 0x4385be;
pub const BLUE_500: u32 = 0x3171b2;
pub const BLUE_600: u32 = 0x205ea6;
pub const BLUE_700: u32 = 0x1a4f8c;

pub const PURPLE_300: u32 = 0xa699d0;
pub const PURPLE_400: u32 = 0x8b7ec8;
pub const PURPLE_500: u32 = 0x735eb5;
pub const PURPLE_600: u32 = 0x5e409d;
pub const PURPLE_700: u32 = 0x4f3685;

// Surface tokens for the Flexoki palette. The dark values are used by rich
// text helpers that receive a raw `u32` colour; `rtf_label` resolves these to
// the active theme's dynamic colours so light mode stays readable.
pub const BG: u32 = BASE_950;
pub const RAIL: u32 = BLACK;
pub const SIDEBAR_LIGHT: u32 = BASE_50;
pub const FRAME_DARK: u32 = BLACK;
pub const FRAME_LIGHT: u32 = BASE_100;
pub const PANEL: u32 = BASE_900;
pub const PANEL_SOFT: u32 = BASE_850;
pub const CARD: u32 = BASE_900;
pub const HOVER: u32 = BASE_850;
pub const ACTIVE: u32 = BASE_800;
pub const BORDER: u32 = BASE_850;
pub const BORDER_STRONG: u32 = BASE_800;
pub const TEXT: u32 = BASE_200;
pub const TEXT_DIM: u32 = BASE_300;
pub const TEXT_MUTED: u32 = BASE_400;
pub const TEXT_FAINT: u32 = BASE_500;

pub const NEUTRALS_DARK: u32 = BG;
pub const NEUTRALS_MID: u32 = BORDER_STRONG;
pub const NEUTRALS_MIDLIGHT: u32 = TEXT_MUTED;
pub const NEUTRALS_LIGHT: u32 = TEXT;

// Flexoki accent shades: 400 for dark surfaces, 600 for light surfaces.
pub const HERO_YELLOW: u32 = YELLOW_400;
pub const HERO_GREEN: u32 = GREEN_400;
pub const HERO_RED: u32 = RED_400;
pub const HERO_PURPLE: u32 = PURPLE_400;
pub const HERO_CYAN: u32 = CYAN_400;
pub const HERO_ORANGE: u32 = ORANGE_400;

// Semantic tones that remain legible on both Flexoki paper and ink surfaces.
pub const MID_YELLOW: u32 = YELLOW_600;
pub const MID_GREEN: u32 = GREEN_500;
pub const MID_RED: u32 = RED_400;
pub const MID_CYAN: u32 = BLUE_400;

pub const GREEN: u32 = MID_GREEN;
pub const YELLOW: u32 = MID_YELLOW;
pub const RED: u32 = MID_RED;
pub const BLUE: u32 = MID_CYAN;
pub const INCOMING: u32 = PANEL;
pub const OVERLAY: u32 = BLACK;

// Functional inventory colours: owned folders use Flexoki yellow, shared and
// other folders and links use blue, and public shared folders carry a cyan
// corner mark.
pub const FOLDER_OWN_BG: u32 = 0x241e08;
pub const FOLDER_OWN_BORDER: u32 = 0x503d02;
pub const FOLDER_OWN_HOVER: u32 = 0x3a2d04;
pub const FOLDER_OWN_FG: u32 = YELLOW_400;
pub const FOLDER_OTHER_BG: u32 = 0x101a24;
pub const FOLDER_OTHER_BORDER: u32 = 0x133051;
pub const FOLDER_OTHER_HOVER: u32 = 0x12253b;
pub const FOLDER_OTHER_FG: u32 = BLUE_400;
pub const FOLDER_OWN_BG_LIGHT: u32 = 0xfaeec6;
pub const FOLDER_OWN_BORDER_LIGHT: u32 = 0xf1d67e;
pub const FOLDER_OWN_HOVER_LIGHT: u32 = 0xf6e2a0;
pub const FOLDER_OWN_FG_LIGHT: u32 = YELLOW_600;
pub const FOLDER_OTHER_BG_LIGHT: u32 = 0xe1eceb;
pub const FOLDER_OTHER_BORDER_LIGHT: u32 = 0xabcfe2;
pub const FOLDER_OTHER_HOVER_LIGHT: u32 = 0xc6dde8;
pub const FOLDER_OTHER_FG_LIGHT: u32 = BLUE_600;
pub const FOLDER_LABEL_DARK: u32 = BASE_100;
pub const FOLDER_OWN_LABEL_LIGHT: u32 = 0x503d02;
pub const FOLDER_OTHER_LABEL_LIGHT: u32 = BLUE_700;
pub const SHARED_MARK: u32 = CYAN_400;
pub const SHARED_MARK_LIGHT: u32 = CYAN_600;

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

#[derive(Debug, Clone, Copy)]
struct AccentShades {
    accent: u32,
    hover: u32,
    active: u32,
    foreground: u32,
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
            _ => Self::Purple,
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

    /// The bright Flexoki 400 shade, used for the tray icon and other
    /// theme-independent accents.
    pub fn color(self) -> u32 {
        self.dark().accent
    }

    /// The accent colour for the active appearance: 600 on light paper,
    /// 400 on dark ink.
    pub fn color_for(self, dark: bool) -> u32 {
        if dark {
            self.dark().accent
        } else {
            self.light().accent
        }
    }

    fn dark(self) -> AccentShades {
        match self {
            Self::Yellow => AccentShades {
                accent: YELLOW_400,
                hover: YELLOW_300,
                active: YELLOW_500,
                foreground: BLACK,
            },
            Self::Green => AccentShades {
                accent: GREEN_400,
                hover: GREEN_300,
                active: GREEN_500,
                foreground: BLACK,
            },
            Self::Red => AccentShades {
                accent: RED_400,
                hover: RED_300,
                active: RED_500,
                foreground: BLACK,
            },
            Self::Purple => AccentShades {
                accent: PURPLE_400,
                hover: PURPLE_300,
                active: PURPLE_500,
                foreground: BLACK,
            },
            Self::Cyan => AccentShades {
                accent: CYAN_400,
                hover: CYAN_300,
                active: CYAN_500,
                foreground: BLACK,
            },
            Self::Orange => AccentShades {
                accent: ORANGE_400,
                hover: ORANGE_300,
                active: ORANGE_500,
                foreground: BLACK,
            },
        }
    }

    fn light(self) -> AccentShades {
        match self {
            Self::Yellow => AccentShades {
                accent: YELLOW_600,
                hover: YELLOW_500,
                active: YELLOW_700,
                foreground: BLACK,
            },
            Self::Green => AccentShades {
                accent: GREEN_600,
                hover: GREEN_500,
                active: GREEN_700,
                foreground: PAPER,
            },
            Self::Red => AccentShades {
                accent: RED_600,
                hover: RED_500,
                active: RED_700,
                foreground: PAPER,
            },
            Self::Purple => AccentShades {
                accent: PURPLE_600,
                hover: PURPLE_500,
                active: PURPLE_700,
                foreground: PAPER,
            },
            Self::Cyan => AccentShades {
                accent: CYAN_600,
                hover: CYAN_500,
                active: CYAN_700,
                foreground: PAPER,
            },
            Self::Orange => AccentShades {
                accent: ORANGE_600,
                hover: ORANGE_500,
                active: ORANGE_700,
                foreground: PAPER,
            },
        }
    }
}

static ACCENT: AtomicU8 = AtomicU8::new(0);

pub fn set_accent(accent: Accent) {
    let id = match accent {
        Accent::Purple => 0,
        Accent::Orange => 1,
        Accent::Yellow => 2,
        Accent::Green => 3,
        Accent::Red => 4,
        Accent::Cyan => 5,
    };
    ACCENT.store(id, Ordering::Relaxed);
}

fn current_accent() -> Accent {
    match ACCENT.load(Ordering::Relaxed) {
        1 => Accent::Orange,
        2 => Accent::Yellow,
        3 => Accent::Green,
        4 => Accent::Red,
        5 => Accent::Cyan,
        _ => Accent::Purple,
    }
}

pub fn accent() -> u32 {
    current_accent().color()
}

pub fn accent_hover() -> u32 {
    current_accent().dark().hover
}

pub fn accent_dim() -> u32 {
    current_accent().dark().active
}

pub fn on_accent() -> u32 {
    current_accent().dark().foreground
}

pub fn c(hex: u32) -> Color {
    Color::hex(hex)
}

pub fn alpha(hex: u32, alpha: f32) -> Color {
    c(hex).alpha(alpha)
}

/// Resolves the legacy `theme::TEXT*` sentinels and the current accent used
/// by rich-text call sites against the active theme, so light and dark mode
/// both stay clear.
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
    } else if raw == accent() {
        t.accent
    } else {
        c(raw)
    }
}

fn flexoki_dark(
    accent: Color,
    accent_hover: Color,
    accent_active: Color,
    accent_fg: Color,
) -> Theme {
    let mut t = Theme::dark()
        .with_base_color(BaseColor::Zinc)
        .with_accent(accent)
        .with_font_size(13.0)
        .with_radius(6.0);
    t.background = c(BASE_950);
    t.surface = c(BASE_900);
    t.muted = c(BASE_850);
    t.foreground = c(BASE_200);
    t.muted_foreground = c(BASE_500);
    t.border = c(BASE_850);
    t.border_strong = c(BASE_800);
    t.accent = accent;
    t.accent_hover = accent_hover;
    t.accent_active = accent_active;
    t.accent_foreground = accent_fg;
    t.secondary = c(BASE_800);
    t.secondary_foreground = c(BASE_200);
    t.danger = c(RED_400);
    t.danger_hover = c(RED_300);
    t.danger_active = c(RED_500);
    t.danger_foreground = c(BLACK);
    t.success = c(GREEN_400);
    t.success_foreground = c(BLACK);
    t.warning = c(ORANGE_400);
    t.warning_foreground = c(BLACK);
    t.ring = accent;
    t.shadow = c(BLACK).alpha(0.65);
    t.scrim = c(BLACK).alpha(0.68);
    t.tooltip = c(BASE_800);
    t.tooltip_foreground = c(BASE_50);
    t.selection = accent.alpha(0.24);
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

fn flexoki_light(
    accent: Color,
    accent_hover: Color,
    accent_active: Color,
    accent_fg: Color,
) -> Theme {
    let mut t = Theme::light()
        .with_base_color(BaseColor::Zinc)
        .with_accent(accent)
        .with_font_size(13.0)
        .with_radius(6.0);
    t.background = c(PAPER);
    t.surface = c(BASE_50);
    t.muted = c(BASE_100);
    t.foreground = c(BLACK);
    t.muted_foreground = c(BASE_600);
    t.border = c(BASE_150);
    t.border_strong = c(BASE_300);
    t.accent = accent;
    t.accent_hover = accent_hover;
    t.accent_active = accent_active;
    t.accent_foreground = accent_fg;
    t.secondary = c(BASE_100);
    t.secondary_foreground = c(BASE_800);
    t.danger = c(RED_600);
    t.danger_hover = c(RED_500);
    t.danger_active = c(RED_700);
    t.danger_foreground = c(PAPER);
    t.success = c(GREEN_600);
    t.success_foreground = c(PAPER);
    t.warning = c(ORANGE_600);
    t.warning_foreground = c(PAPER);
    t.ring = accent;
    t.shadow = c(BLACK).alpha(0.12);
    t.scrim = c(BLACK).alpha(0.32);
    t.tooltip = c(BASE_900);
    t.tooltip_foreground = c(PAPER);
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
    let light = current_accent().light();
    let dark = current_accent().dark();
    (
        flexoki_light(
            c(light.accent),
            c(light.hover),
            c(light.active),
            c(light.foreground),
        ),
        flexoki_dark(
            c(dark.accent),
            c(dark.hover),
            c(dark.active),
            c(dark.foreground),
        ),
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
        0x133051, 0x59290d, 0x3a2d04, 0x313d07, 0x143f3c, 0x31234e, 0x4f1b39, 0x551b18,
    ];
    let sum = id
        .bytes()
        .fold(0u32, |acc, b| acc.wrapping_mul(31).wrapping_add(b as u32));
    c(TINTS[(sum as usize) % TINTS.len()])
}
