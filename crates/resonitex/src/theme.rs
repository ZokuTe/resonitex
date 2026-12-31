use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, Ordering};
use std::sync::{Arc, OnceLock, RwLock};

use cpui::{Appearance, BaseColor, Color, Theme};
use serde::Deserialize;

/// Sarasa UI is Source Han Sans with an Iosevka-derived Latin, which keeps
/// Latin names and CJK display names on the same baseline.
pub const FONT: &str = "Sarasa UI SC";
pub const MONO: &str = "Sarasa Mono SC";
/// Upper bound for a custom theme JSON file; theme files are tiny palettes.
pub const MAX_THEME_FILE_BYTES: usize = 256 * 1024;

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
// Unused Flexoki shade: kept so the palette stays a complete scale for custom themes and future views.
#[allow(dead_code)]
pub const BASE_700: u32 = 0x575653;
pub const BASE_800: u32 = 0x403e3c;
pub const BASE_850: u32 = 0x343331;
pub const BASE_900: u32 = 0x282726;
pub const BASE_950: u32 = 0x1c1b1a;
pub const BLACK: u32 = 0x100f0f;

// Unused Flexoki shade: kept so the palette stays a complete scale for custom themes and future views.
#[allow(dead_code)]
pub const RED_300: u32 = 0xe8705f;
pub const RED_400: u32 = 0xd14d41;
// Unused Flexoki shade: kept so the palette stays a complete scale for custom themes and future views.
#[allow(dead_code)]
pub const RED_500: u32 = 0xc03e35;
pub const RED_600: u32 = 0xaf3029;
// Unused Flexoki shade: kept so the palette stays a complete scale for custom themes and future views.
#[allow(dead_code)]
pub const RED_700: u32 = 0x942822;

// Unused Flexoki shade: kept so the palette stays a complete scale for custom themes and future views.
#[allow(dead_code)]
pub const ORANGE_300: u32 = 0xec8b49;
pub const ORANGE_400: u32 = 0xda702c;
// Unused Flexoki shade: kept so the palette stays a complete scale for custom themes and future views.
#[allow(dead_code)]
pub const ORANGE_500: u32 = 0xcb6120;
pub const ORANGE_600: u32 = 0xbc5215;
// Unused Flexoki shade: kept so the palette stays a complete scale for custom themes and future views.
#[allow(dead_code)]
pub const ORANGE_700: u32 = 0x9d4310;

// Unused Flexoki shade: kept so the palette stays a complete scale for custom themes and future views.
#[allow(dead_code)]
pub const YELLOW_300: u32 = 0xdfb431;
pub const YELLOW_400: u32 = 0xd0a215;
// Unused Flexoki shade: kept so the palette stays a complete scale for custom themes and future views.
#[allow(dead_code)]
pub const YELLOW_500: u32 = 0xbe9207;
pub const YELLOW_600: u32 = 0xad8301;
// Unused Flexoki shade: kept so the palette stays a complete scale for custom themes and future views.
#[allow(dead_code)]
pub const YELLOW_700: u32 = 0x8e6b01;

// Unused Flexoki shade: kept so the palette stays a complete scale for custom themes and future views.
#[allow(dead_code)]
pub const GREEN_300: u32 = 0xa0af54;
pub const GREEN_400: u32 = 0x879a39;
pub const GREEN_500: u32 = 0x768d21;
pub const GREEN_600: u32 = 0x66800b;
// Unused Flexoki shade: kept so the palette stays a complete scale for custom themes and future views.
#[allow(dead_code)]
pub const GREEN_700: u32 = 0x536907;

// Unused Flexoki shade: kept so the palette stays a complete scale for custom themes and future views.
#[allow(dead_code)]
pub const CYAN_300: u32 = 0x5abdac;
pub const CYAN_400: u32 = 0x3aa99f;
// Unused Flexoki shade: kept so the palette stays a complete scale for custom themes and future views.
#[allow(dead_code)]
pub const CYAN_500: u32 = 0x2f968d;
pub const CYAN_600: u32 = 0x24837b;
// Unused Flexoki shade: kept so the palette stays a complete scale for custom themes and future views.
#[allow(dead_code)]
pub const CYAN_700: u32 = 0x1c6c66;

// Unused Flexoki shade: kept so the palette stays a complete scale for custom themes and future views.
#[allow(dead_code)]
pub const BLUE_300: u32 = 0x66a0c8;
pub const BLUE_400: u32 = 0x4385be;
// Unused Flexoki shade: kept so the palette stays a complete scale for custom themes and future views.
#[allow(dead_code)]
pub const BLUE_500: u32 = 0x3171b2;
pub const BLUE_600: u32 = 0x205ea6;
pub const BLUE_700: u32 = 0x1a4f8c;

// Unused Flexoki shade: kept so the palette stays a complete scale for custom themes and future views.
#[allow(dead_code)]
pub const PURPLE_300: u32 = 0xa699d0;
pub const PURPLE_400: u32 = 0x8b7ec8;
// Unused Flexoki shade: kept so the palette stays a complete scale for custom themes and future views.
#[allow(dead_code)]
pub const PURPLE_500: u32 = 0x735eb5;
pub const PURPLE_600: u32 = 0x5e409d;
// Unused Flexoki shade: kept so the palette stays a complete scale for custom themes and future views.
#[allow(dead_code)]
pub const PURPLE_700: u32 = 0x4f3685;

// Surface tokens for the Flexoki palette. The dark values are used by rich
// text helpers that receive a raw `u32` colour; `rtf_label` resolves these to
// the active theme's dynamic colours so light mode stays readable.
// Unused surface token: kept for raw-colour helpers and custom themes that resolve Flexoki surfaces.
#[allow(dead_code)]
pub const BG: u32 = BASE_950;
// Unused surface token: kept for raw-colour helpers and custom themes that resolve Flexoki surfaces.
#[allow(dead_code)]
pub const RAIL: u32 = BLACK;
// Unused surface token: kept for raw-colour helpers and custom themes that resolve Flexoki surfaces.
#[allow(dead_code)]
pub const SIDEBAR_LIGHT: u32 = BASE_50;
// Unused surface token: kept for raw-colour helpers and custom themes that resolve Flexoki surfaces.
#[allow(dead_code)]
pub const FRAME_DARK: u32 = BLACK;
// Unused surface token: kept for raw-colour helpers and custom themes that resolve Flexoki surfaces.
#[allow(dead_code)]
pub const FRAME_LIGHT: u32 = BASE_100;
// Unused surface token: kept for raw-colour helpers and custom themes that resolve Flexoki surfaces.
#[allow(dead_code)]
pub const PANEL: u32 = BASE_900;
// Unused surface token: kept for raw-colour helpers and custom themes that resolve Flexoki surfaces.
#[allow(dead_code)]
pub const PANEL_SOFT: u32 = BASE_850;
// Unused surface token: kept for raw-colour helpers and custom themes that resolve Flexoki surfaces.
#[allow(dead_code)]
pub const CARD: u32 = BASE_900;
// Unused surface token: kept for raw-colour helpers and custom themes that resolve Flexoki surfaces.
#[allow(dead_code)]
pub const HOVER: u32 = BASE_850;
// Unused surface token: kept for raw-colour helpers and custom themes that resolve Flexoki surfaces.
#[allow(dead_code)]
pub const ACTIVE: u32 = BASE_800;
// Unused surface token: kept for raw-colour helpers and custom themes that resolve Flexoki surfaces.
#[allow(dead_code)]
pub const BORDER: u32 = BASE_850;
// Unused surface token: kept for raw-colour helpers and custom themes that resolve Flexoki surfaces.
#[allow(dead_code)]
pub const BORDER_STRONG: u32 = BASE_800;
pub const TEXT: u32 = BASE_200;
pub const TEXT_DIM: u32 = BASE_300;
pub const TEXT_MUTED: u32 = BASE_400;
pub const TEXT_FAINT: u32 = BASE_500;

// Unused neutral alias: kept for themes and callers that still speak the legacy neutral names.
#[allow(dead_code)]
pub const NEUTRALS_DARK: u32 = BG;
// Unused neutral alias: kept for themes and callers that still speak the legacy neutral names.
#[allow(dead_code)]
pub const NEUTRALS_MID: u32 = BORDER_STRONG;
// Unused neutral alias: kept for themes and callers that still speak the legacy neutral names.
#[allow(dead_code)]
pub const NEUTRALS_MIDLIGHT: u32 = TEXT_MUTED;
// Unused neutral alias: kept for themes and callers that still speak the legacy neutral names.
#[allow(dead_code)]
pub const NEUTRALS_LIGHT: u32 = TEXT;

// Flexoki accent shades: 400 for dark surfaces, 600 for light surfaces.
// Unused hero accent: kept for celebration and empty-state artwork.
#[allow(dead_code)]
pub const HERO_YELLOW: u32 = YELLOW_400;
// Unused hero accent: kept for celebration and empty-state artwork.
#[allow(dead_code)]
pub const HERO_GREEN: u32 = GREEN_400;
// Unused hero accent: kept for celebration and empty-state artwork.
#[allow(dead_code)]
pub const HERO_RED: u32 = RED_400;
// Unused hero accent: kept for celebration and empty-state artwork.
#[allow(dead_code)]
pub const HERO_PURPLE: u32 = PURPLE_400;
// Unused hero accent: kept for celebration and empty-state artwork.
#[allow(dead_code)]
pub const HERO_CYAN: u32 = CYAN_400;
// Unused hero accent: kept for celebration and empty-state artwork.
#[allow(dead_code)]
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
// Unused chat/overlay tone: kept for bubble and scrim helpers.
#[allow(dead_code)]
pub const INCOMING: u32 = PANEL;
// Unused chat/overlay tone: kept for bubble and scrim helpers.
#[allow(dead_code)]
pub const OVERLAY: u32 = BLACK;

// Functional inventory colours: owned folders use Flexoki yellow, shared and
// other folders and links use blue, and public shared folders carry a cyan
// corner mark. Tokens that collide with legacy colour constants use dedicated
// sentinel values so `resolved_color` can tell them apart.
pub const FOLDER_OWN_BG: u32 = 0x241e08;
pub const FOLDER_OWN_BORDER: u32 = 0x503d02;
pub const FOLDER_OWN_HOVER: u32 = 0x3a2d04;
pub const FOLDER_OWN_FG: u32 = YELLOW_400;
pub const FOLDER_OTHER_BG: u32 = 0x101a24;
pub const FOLDER_OTHER_BORDER: u32 = 0x133051;
pub const FOLDER_OTHER_HOVER: u32 = 0x12253b;
pub const FOLDER_OTHER_FG: u32 = 0xffff_ff01;
pub const FOLDER_OWN_BG_LIGHT: u32 = 0xfaeec6;
pub const FOLDER_OWN_BORDER_LIGHT: u32 = 0xf1d67e;
pub const FOLDER_OWN_HOVER_LIGHT: u32 = 0xf6e2a0;
pub const FOLDER_OWN_FG_LIGHT: u32 = 0xffff_ff02;
pub const FOLDER_OTHER_BG_LIGHT: u32 = 0xe1eceb;
pub const FOLDER_OTHER_BORDER_LIGHT: u32 = 0xabcfe2;
pub const FOLDER_OTHER_HOVER_LIGHT: u32 = 0xc6dde8;
pub const FOLDER_OTHER_FG_LIGHT: u32 = BLUE_600;
pub const FOLDER_LABEL_DARK: u32 = BASE_100;
pub const FOLDER_OWN_LABEL_LIGHT: u32 = 0xffff_ff03;
pub const FOLDER_OTHER_LABEL_LIGHT: u32 = BLUE_700;
pub const SHARED_MARK: u32 = CYAN_400;
pub const SHARED_MARK_LIGHT: u32 = CYAN_600;

// Unused layout metric: kept as part of the shared size-type and control-height scale.
#[allow(dead_code)]
pub const TITLEBAR_HEIGHT: f32 = 40.0;
// Unused layout metric: kept as part of the shared size-type and control-height scale.
#[allow(dead_code)]
pub const HEADER_HEIGHT: f32 = 88.0;
// Unused layout metric: kept as part of the shared size-type and control-height scale.
#[allow(dead_code)]
pub const CHAT_HEADER_HEIGHT: f32 = 72.0;
// Unused layout metric: kept as part of the shared size-type and control-height scale.
#[allow(dead_code)]
pub const COMPACT_HEADER_HEIGHT: f32 = 56.0;
// Unused layout metric: kept as part of the shared size-type and control-height scale.
#[allow(dead_code)]
pub const FS_MICRO: f32 = 10.5;
pub const FS_SMALL: f32 = 12.2;
pub const FS_BODY: f32 = 13.4;
// Unused layout metric: kept as part of the shared size-type and control-height scale.
#[allow(dead_code)]
pub const FS_PAGE_TITLE: f32 = 21.0;
// Unused layout metric: kept as part of the shared size-type and control-height scale.
#[allow(dead_code)]
pub const PAGE_TITLE_LINE: f32 = 26.0;
// Unused layout metric: kept as part of the shared size-type and control-height scale.
#[allow(dead_code)]
pub const FS_PAGE_SUBTITLE: f32 = 11.2;
// Unused layout metric: kept as part of the shared size-type and control-height scale.
#[allow(dead_code)]
pub const CONTROL_HEIGHT: f32 = 40.0;

// Unused corner radius: kept so every surface stays on the shared radius scale.
#[allow(dead_code)]
pub const RADIUS_ISLAND: f32 = 12.0;
// Unused corner radius: kept so every surface stays on the shared radius scale.
#[allow(dead_code)]
pub const RADIUS_CARD: f32 = 12.0;
// Unused corner radius: kept so every surface stays on the shared radius scale.
#[allow(dead_code)]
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

    /// The accent hue in `palette`.
    pub fn hue(self, palette: &Palette) -> u32 {
        match self {
            Self::Yellow => palette.yellow,
            Self::Green => palette.green,
            Self::Red => palette.red,
            Self::Purple => palette.purple,
            Self::Cyan => palette.cyan,
            Self::Orange => palette.orange,
        }
    }

    /// The accent colour for the active palette and appearance.
    pub fn color_for(self, dark: bool) -> u32 {
        let def = active_theme();
        let palette = if dark { &def.dark } else { &def.light };
        self.hue(palette)
    }

    /// The accent colour on the active dark palette, used for theme-independent
    /// accents such as the tray icon.
    // Kept for theme-independent accents (tray icon); no caller reads it yet.
    #[allow(dead_code)]
    pub fn color(self) -> u32 {
        self.color_for(true)
    }
}

static ACCENT: AtomicU8 = AtomicU8::new(0);
static DARK: AtomicBool = AtomicBool::new(true);
static PANEL_OPACITY: AtomicU32 = AtomicU32::new(0x3f80_0000); // 1.0f32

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

/// The resolved appearance (dark or light) of the active CPUI theme. Updated
/// every frame so legacy token lookups follow system appearance changes.
pub fn set_dark(dark: bool) {
    DARK.store(dark, Ordering::Relaxed);
}

fn current_dark() -> bool {
    DARK.load(Ordering::Relaxed)
}

/// Opacity of the background cards one layer above the window backdrop
/// (the sidebar card and the main content panes).
pub fn set_panel_opacity(opacity: f32) {
    PANEL_OPACITY.store(opacity.clamp(0.0, 1.0).to_bits(), Ordering::Relaxed);
}

pub fn panel_opacity() -> f32 {
    f32::from_bits(PANEL_OPACITY.load(Ordering::Relaxed)).clamp(0.0, 1.0)
}

/// The active theme background tinted with the background-card opacity.
pub fn panel_bg(theme: &Theme) -> Color {
    theme.background.alpha(panel_opacity())
}

pub fn accent() -> u32 {
    let def = active_theme();
    let palette = if current_dark() {
        &def.dark
    } else {
        &def.light
    };
    current_accent().hue(palette)
}

/// A complete semantic colour palette for one appearance variant.
#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub background: u32,
    pub surface: u32,
    pub muted: u32,
    pub border: u32,
    pub border_strong: u32,
    pub foreground: u32,
    pub muted_foreground: u32,
    pub red: u32,
    pub orange: u32,
    pub yellow: u32,
    pub green: u32,
    pub cyan: u32,
    pub blue: u32,
    pub purple: u32,
}

impl Palette {
    fn frame(&self, dark: bool) -> u32 {
        if dark {
            mix_hex(self.background, 0x000000, 0.35)
        } else {
            mix_hex(self.background, self.foreground, 0.08)
        }
    }
}

/// A named theme with dark and light palettes.
#[derive(Debug, Clone)]
pub struct ThemeDef {
    pub id: String,
    pub name: String,
    pub dark: Palette,
    pub light: Palette,
    dark_folders: FolderColors,
    light_folders: FolderColors,
}

/// A theme entry shown in the settings picker.
#[derive(Debug, Clone)]
pub struct ThemeChoice {
    pub id: String,
    pub name: String,
}

const FLEXOKI_DARK: Palette = Palette {
    background: BASE_950,
    surface: BASE_900,
    muted: BASE_850,
    border: BASE_850,
    border_strong: BASE_800,
    foreground: BASE_200,
    muted_foreground: BASE_500,
    red: RED_400,
    orange: ORANGE_400,
    yellow: YELLOW_400,
    green: GREEN_400,
    cyan: CYAN_400,
    blue: BLUE_400,
    purple: PURPLE_400,
};

const FLEXOKI_LIGHT: Palette = Palette {
    background: PAPER,
    surface: BASE_50,
    muted: BASE_100,
    border: BASE_150,
    border_strong: BASE_300,
    foreground: BLACK,
    muted_foreground: BASE_600,
    red: RED_600,
    orange: ORANGE_600,
    yellow: YELLOW_600,
    green: GREEN_600,
    cyan: CYAN_600,
    blue: BLUE_600,
    purple: PURPLE_600,
};

const ROSE_PINE_DARK: Palette = Palette {
    background: 0x191724,
    surface: 0x1f1d2e,
    muted: 0x21202e,
    border: 0x403d52,
    border_strong: 0x524f67,
    foreground: 0xe0def4,
    muted_foreground: 0x908caa,
    red: 0xeb6f92,
    orange: 0xebbcba,
    yellow: 0xf6c177,
    green: 0x31748f,
    cyan: 0x9ccfd8,
    blue: 0x31748f,
    purple: 0xc4a7e7,
};

const ROSE_PINE_LIGHT: Palette = Palette {
    background: 0xfaf4ed,
    surface: 0xfffaf3,
    muted: 0xf4ede8,
    border: 0xdfdad9,
    border_strong: 0xcecacd,
    foreground: 0x575279,
    muted_foreground: 0x797593,
    red: 0xb4637a,
    orange: 0xd7827e,
    yellow: 0xea9d34,
    green: 0x286983,
    cyan: 0x56949f,
    blue: 0x286983,
    purple: 0x907aa9,
};

const ROSE_PINE_MOON_DARK: Palette = Palette {
    background: 0x232136,
    surface: 0x2a273f,
    muted: 0x2a283e,
    border: 0x44415a,
    border_strong: 0x56526e,
    foreground: 0xe0def4,
    muted_foreground: 0x908caa,
    red: 0xeb6f92,
    orange: 0xea9a97,
    yellow: 0xf6c177,
    green: 0x3e8fb0,
    cyan: 0x9ccfd8,
    blue: 0x3e8fb0,
    purple: 0xc4a7e7,
};

const TOKYO_NIGHT_STORM_DARK: Palette = Palette {
    background: 0x24283b,
    surface: 0x1f2335,
    muted: 0x292e42,
    border: 0x1b1e2e,
    border_strong: 0x414868,
    foreground: 0xc0caf5,
    muted_foreground: 0x565f89,
    red: 0xf7768e,
    orange: 0xff9e64,
    yellow: 0xe0af68,
    green: 0x9ece6a,
    cyan: 0x7dcfff,
    blue: 0x7aa2f7,
    purple: 0xbb9af7,
};

const CATPPUCCIN_MACCHIATO_DARK: Palette = Palette {
    background: 0x24273a,
    surface: 0x363a4f,
    muted: 0x494d64,
    border: 0x494d64,
    border_strong: 0x5b6078,
    foreground: 0xcad3f5,
    muted_foreground: 0xa5adcb,
    red: 0xed8796,
    orange: 0xf5a97f,
    yellow: 0xeed49f,
    green: 0xa6da95,
    cyan: 0x8bd5ca,
    blue: 0x8aadf4,
    purple: 0xc6a0f6,
};

const CATPPUCCIN_FRAPPE_DARK: Palette = Palette {
    background: 0x303446,
    surface: 0x414559,
    muted: 0x51576d,
    border: 0x51576d,
    border_strong: 0x626880,
    foreground: 0xc6d0f5,
    muted_foreground: 0xa5adce,
    red: 0xe78284,
    orange: 0xef9f76,
    yellow: 0xe5c890,
    green: 0xa6d189,
    cyan: 0x81c8be,
    blue: 0x8caaee,
    purple: 0xca9ee6,
};

const TOKYO_NIGHT_DARK: Palette = Palette {
    background: 0x1a1b26,
    surface: 0x16161e,
    muted: 0x1e202e,
    border: 0x292e42,
    border_strong: 0x414868,
    foreground: 0xc0caf5,
    muted_foreground: 0x565f89,
    red: 0xf7768e,
    orange: 0xff9e64,
    yellow: 0xe0af68,
    green: 0x9ece6a,
    cyan: 0x7dcfff,
    blue: 0x7aa2f7,
    purple: 0xbb9af7,
};

const TOKYO_NIGHT_LIGHT: Palette = Palette {
    background: 0xe6e7ed,
    surface: 0xd6d8df,
    muted: 0xe1e2e8,
    border: 0xc1c2c7,
    border_strong: 0x9da0ab,
    foreground: 0x343b58,
    muted_foreground: 0x6c6e75,
    red: 0x8c4351,
    orange: 0x965027,
    yellow: 0x8f5e15,
    green: 0x385f0d,
    cyan: 0x006c86,
    blue: 0x2959aa,
    purple: 0x5a3e8e,
};

const ONE_DARK_PRO_DARKER: Palette = Palette {
    background: 0x000000,
    surface: 0x0e0e0e,
    muted: 0x171717,
    border: 0x1f1f1f,
    border_strong: 0x434852,
    foreground: 0xabb2bf,
    muted_foreground: 0x7f848e,
    red: 0xef596f,
    orange: 0xd19a66,
    yellow: 0xe5c07b,
    green: 0x89ca78,
    cyan: 0x2bbac5,
    blue: 0x61afef,
    purple: 0xd55fde,
};

const ONE_DARK_PRO_VIVID: Palette = Palette {
    background: 0x282c34,
    surface: 0x22252c,
    muted: 0x2e333c,
    border: 0x3b4048,
    border_strong: 0x5c6370,
    foreground: 0xabb2bf,
    muted_foreground: 0x7f848e,
    red: 0xef596f,
    orange: 0xd19a66,
    yellow: 0xe5c07b,
    green: 0x89ca78,
    cyan: 0x2bbac5,
    blue: 0x61afef,
    purple: 0xd55fde,
};

const ONE_DARK_PRO_VAPORWAVE: Palette = Palette {
    background: 0x222435,
    surface: 0x1d1f2d,
    muted: 0x2a2c41,
    border: 0x30334b,
    border_strong: 0x585b89,
    foreground: 0xb4b7cf,
    muted_foreground: 0x7679a7,
    red: 0xe16765,
    orange: 0xeaa041,
    yellow: 0xeae852,
    green: 0x75be78,
    cyan: 0x46a3af,
    blue: 0x25abe4,
    purple: 0xc678dd,
};

const MONOKAI_PRO_PRO_DARK: Palette = Palette {
    background: 0x2d2a2e,
    surface: 0x221f22,
    muted: 0x403e41,
    border: 0x403e41,
    border_strong: 0x939293,
    foreground: 0xfcfcfa,
    muted_foreground: 0x939293,
    red: 0xff6188,
    orange: 0xfc9867,
    yellow: 0xffd866,
    green: 0xa9dc76,
    cyan: 0x78dce8,
    blue: 0x78dce8,
    purple: 0xab9df2,
};

const MONOKAI_PRO_OCTAGON_DARK: Palette = Palette {
    background: 0x282a3a,
    surface: 0x1e1f2b,
    muted: 0x3a3d4b,
    border: 0x3a3d4b,
    border_strong: 0x888d94,
    foreground: 0xeaf2f1,
    muted_foreground: 0x888d94,
    red: 0xff657a,
    orange: 0xff9b5e,
    yellow: 0xffd76d,
    green: 0xbad761,
    cyan: 0x9cd1bb,
    blue: 0x9cd1bb,
    purple: 0xc39ac9,
};

const MONOKAI_PRO_MACHINE_DARK: Palette = Palette {
    background: 0x273136,
    surface: 0x1d2528,
    muted: 0x3a4449,
    border: 0x3a4449,
    border_strong: 0x8b9798,
    foreground: 0xf2fffc,
    muted_foreground: 0x8b9798,
    red: 0xff6d7e,
    orange: 0xffb270,
    yellow: 0xffed72,
    green: 0xa2e57b,
    cyan: 0x7cd5f1,
    blue: 0x7cd5f1,
    purple: 0xbaa0f8,
};

const MONOKAI_PRO_RISTRETTO_DARK: Palette = Palette {
    background: 0x2c2525,
    surface: 0x211c1c,
    muted: 0x403838,
    border: 0x403838,
    border_strong: 0x948a8b,
    foreground: 0xfff1f3,
    muted_foreground: 0x948a8b,
    red: 0xfd6883,
    orange: 0xf38d70,
    yellow: 0xf9cc6c,
    green: 0xadda78,
    cyan: 0x85dacc,
    blue: 0x85dacc,
    purple: 0xa8a9eb,
};

const MONOKAI_PRO_SPECTRUM_DARK: Palette = Palette {
    background: 0x222222,
    surface: 0x191919,
    muted: 0x363537,
    border: 0x363537,
    border_strong: 0x8b888f,
    foreground: 0xf7f1ff,
    muted_foreground: 0x8b888f,
    red: 0xfc618d,
    orange: 0xfd9353,
    yellow: 0xfce566,
    green: 0x7bd88f,
    cyan: 0x5ad4e6,
    blue: 0x5ad4e6,
    purple: 0x948ae3,
};

const VAGUE_DARK: Palette = Palette {
    background: 0x141415,
    surface: 0x1c1c24,
    muted: 0x252530,
    border: 0x333738,
    border_strong: 0x878787,
    foreground: 0xcdcdcd,
    muted_foreground: 0x606079,
    red: 0xd8647e,
    orange: 0xe0a363,
    yellow: 0xf3be7c,
    green: 0x7fa563,
    cyan: 0xb4d4cf,
    blue: 0x6e94b2,
    purple: 0xbb9dbd,
};

const ONE_DARK_PRO_DARK: Palette = Palette {
    background: 0x282c34,
    surface: 0x21252b,
    muted: 0x2d313b,
    border: 0x3b4048,
    border_strong: 0x5c6370,
    foreground: 0xabb2bf,
    muted_foreground: 0x7f848e,
    red: 0xe06c75,
    orange: 0xd19a66,
    yellow: 0xe5c07b,
    green: 0x98c379,
    cyan: 0x56b6c2,
    blue: 0x61afef,
    purple: 0xc678dd,
};

const ONE_DARK_PRO_LIGHT: Palette = Palette {
    background: 0xfafafa,
    surface: 0xefefef,
    muted: 0xf4f4f4,
    border: 0xe7e7e7,
    border_strong: 0xbebebe,
    foreground: 0x6a6a6a,
    muted_foreground: 0x9b9fa6,
    red: 0xe05661,
    orange: 0xee9025,
    yellow: 0xeea825,
    green: 0x1da912,
    cyan: 0x56b6c2,
    blue: 0x118dc3,
    purple: 0x9a77cf,
};

const MONOKAI_PRO_CLASSIC_DARK: Palette = Palette {
    background: 0x272822,
    surface: 0x1d1e19,
    muted: 0x3b3c35,
    border: 0x3b3c35,
    border_strong: 0x919288,
    foreground: 0xfdfff1,
    muted_foreground: 0x919288,
    red: 0xf92672,
    orange: 0xfd971f,
    yellow: 0xe6db74,
    green: 0xa6e22e,
    cyan: 0x66d9ef,
    blue: 0x66d9ef,
    purple: 0xae81ff,
};

const MONOKAI_PRO_LIGHT: Palette = Palette {
    background: 0xfaf4f2,
    surface: 0xede7e5,
    muted: 0xd3cdcc,
    border: 0xbfb9ba,
    border_strong: 0x918c8e,
    foreground: 0x29242a,
    muted_foreground: 0x918c8e,
    red: 0xe14775,
    orange: 0xe16032,
    yellow: 0xcc7a0a,
    green: 0x269d69,
    cyan: 0x1c8ca8,
    blue: 0x1c8ca8,
    purple: 0x7058be,
};

const CATPPUCCIN_DARK: Palette = Palette {
    background: 0x1e1e2e,
    surface: 0x313244,
    muted: 0x45475a,
    border: 0x45475a,
    border_strong: 0x585b70,
    foreground: 0xcdd6f4,
    muted_foreground: 0xa6adc8,
    red: 0xf38ba8,
    orange: 0xfab387,
    yellow: 0xf9e2af,
    green: 0xa6e3a1,
    cyan: 0x94e2d5,
    blue: 0x89b4fa,
    purple: 0xcba6f7,
};

const CATPPUCCIN_LIGHT: Palette = Palette {
    background: 0xeff1f5,
    surface: 0xccd0da,
    muted: 0xbcc0cc,
    border: 0xbcc0cc,
    border_strong: 0xacb0be,
    foreground: 0x4c4f69,
    muted_foreground: 0x6c6f85,
    red: 0xd20f39,
    orange: 0xfe640b,
    yellow: 0xdf8e1d,
    green: 0x40a02b,
    cyan: 0x179299,
    blue: 0x1e66f5,
    purple: 0x8839ef,
};

const NORD_DARK: Palette = Palette {
    background: 0x2e3440,
    surface: 0x3b4252,
    muted: 0x434c5e,
    border: 0x434c5e,
    border_strong: 0x4c566a,
    foreground: 0xd8dee9,
    muted_foreground: 0x8a94a7,
    red: 0xbf616a,
    orange: 0xd08770,
    yellow: 0xebcb8b,
    green: 0xa3be8c,
    cyan: 0x88c0d0,
    blue: 0x81a1c1,
    purple: 0xb48ead,
};

const NORD_LIGHT: Palette = Palette {
    background: 0xeceff4,
    surface: 0xe5e9f0,
    muted: 0xd8dee9,
    border: 0xd8dee9,
    border_strong: 0x4c566a,
    foreground: 0x2e3440,
    muted_foreground: 0x4c566a,
    red: 0xbf616a,
    orange: 0xd08770,
    yellow: 0xebcb8b,
    green: 0xa3be8c,
    cyan: 0x88c0d0,
    blue: 0x81a1c1,
    purple: 0xb48ead,
};

const ICEBERG_DARK: Palette = Palette {
    background: 0x161821,
    surface: 0x1e2132,
    muted: 0x272c42,
    border: 0x242940,
    border_strong: 0x3e445e,
    foreground: 0xc6c8d1,
    muted_foreground: 0x6b7089,
    red: 0xe27878,
    orange: 0xe2a478,
    yellow: 0xe2a478,
    green: 0xb4be82,
    cyan: 0x89b8c2,
    blue: 0x84a0c6,
    purple: 0xa093c7,
};

const ICEBERG_LIGHT: Palette = Palette {
    background: 0xe8e9ec,
    surface: 0xdcdfe7,
    muted: 0xc9cdd7,
    border: 0xcad0de,
    border_strong: 0xa7b2cd,
    foreground: 0x33374c,
    muted_foreground: 0x8389a3,
    red: 0xcc517a,
    orange: 0xc57339,
    yellow: 0xc57339,
    green: 0x668e3d,
    cyan: 0x3f83a6,
    blue: 0x2d539e,
    purple: 0x7759b4,
};

struct BuiltinTheme {
    id: &'static str,
    name: &'static str,
    dark: Palette,
    light: Palette,
}

const BUILTINS: &[BuiltinTheme] = &[
    BuiltinTheme {
        id: "flexoki",
        name: "Flexoki",
        dark: FLEXOKI_DARK,
        light: FLEXOKI_LIGHT,
    },
    BuiltinTheme {
        id: "rose-pine",
        name: "Rosé Pine",
        dark: ROSE_PINE_DARK,
        light: ROSE_PINE_LIGHT,
    },
    BuiltinTheme {
        id: "rose-pine-moon",
        name: "Rosé Pine Moon",
        dark: ROSE_PINE_MOON_DARK,
        light: ROSE_PINE_MOON_DARK,
    },
    BuiltinTheme {
        id: "rose-pine-dawn",
        name: "Rosé Pine Dawn",
        dark: ROSE_PINE_LIGHT,
        light: ROSE_PINE_LIGHT,
    },
    BuiltinTheme {
        id: "tokyo-night",
        name: "Tokyo Night",
        dark: TOKYO_NIGHT_DARK,
        light: TOKYO_NIGHT_LIGHT,
    },
    BuiltinTheme {
        id: "tokyo-night-storm",
        name: "Tokyo Night Storm",
        dark: TOKYO_NIGHT_STORM_DARK,
        light: TOKYO_NIGHT_STORM_DARK,
    },
    BuiltinTheme {
        id: "tokyo-night-day",
        name: "Tokyo Night Day",
        dark: TOKYO_NIGHT_LIGHT,
        light: TOKYO_NIGHT_LIGHT,
    },
    BuiltinTheme {
        id: "catppuccin",
        name: "Catppuccin",
        dark: CATPPUCCIN_DARK,
        light: CATPPUCCIN_LIGHT,
    },
    BuiltinTheme {
        id: "catppuccin-mocha",
        name: "Catppuccin Mocha",
        dark: CATPPUCCIN_DARK,
        light: CATPPUCCIN_DARK,
    },
    BuiltinTheme {
        id: "catppuccin-macchiato",
        name: "Catppuccin Macchiato",
        dark: CATPPUCCIN_MACCHIATO_DARK,
        light: CATPPUCCIN_MACCHIATO_DARK,
    },
    BuiltinTheme {
        id: "catppuccin-frappe",
        name: "Catppuccin Frappé",
        dark: CATPPUCCIN_FRAPPE_DARK,
        light: CATPPUCCIN_FRAPPE_DARK,
    },
    BuiltinTheme {
        id: "catppuccin-latte",
        name: "Catppuccin Latte",
        dark: CATPPUCCIN_LIGHT,
        light: CATPPUCCIN_LIGHT,
    },
    BuiltinTheme {
        id: "nord",
        name: "Nord",
        dark: NORD_DARK,
        light: NORD_LIGHT,
    },
    BuiltinTheme {
        id: "iceberg",
        name: "Iceberg",
        dark: ICEBERG_DARK,
        light: ICEBERG_LIGHT,
    },
    BuiltinTheme {
        id: "vague",
        name: "Vague",
        dark: VAGUE_DARK,
        light: VAGUE_DARK,
    },
    BuiltinTheme {
        id: "one-dark-pro",
        name: "One Dark Pro",
        dark: ONE_DARK_PRO_DARK,
        light: ONE_DARK_PRO_LIGHT,
    },
    BuiltinTheme {
        id: "one-dark-pro-darker",
        name: "One Dark Pro Darker",
        dark: ONE_DARK_PRO_DARKER,
        light: ONE_DARK_PRO_DARKER,
    },
    BuiltinTheme {
        id: "one-dark-pro-vivid",
        name: "One Dark Pro Vivid",
        dark: ONE_DARK_PRO_VIVID,
        light: ONE_DARK_PRO_VIVID,
    },
    BuiltinTheme {
        id: "one-dark-pro-vaporwave",
        name: "One Dark Pro Vaporwave",
        dark: ONE_DARK_PRO_VAPORWAVE,
        light: ONE_DARK_PRO_VAPORWAVE,
    },
    BuiltinTheme {
        id: "one-dark-pro-light",
        name: "One Dark Pro Light",
        dark: ONE_DARK_PRO_LIGHT,
        light: ONE_DARK_PRO_LIGHT,
    },
    BuiltinTheme {
        id: "monokai-pro",
        name: "Monokai Pro",
        dark: MONOKAI_PRO_PRO_DARK,
        light: MONOKAI_PRO_LIGHT,
    },
    BuiltinTheme {
        id: "monokai-pro-classic",
        name: "Monokai Pro Classic",
        dark: MONOKAI_PRO_CLASSIC_DARK,
        light: MONOKAI_PRO_CLASSIC_DARK,
    },
    BuiltinTheme {
        id: "monokai-pro-light",
        name: "Monokai Pro Light",
        dark: MONOKAI_PRO_LIGHT,
        light: MONOKAI_PRO_LIGHT,
    },
    BuiltinTheme {
        id: "monokai-pro-octagon",
        name: "Monokai Pro Octagon",
        dark: MONOKAI_PRO_OCTAGON_DARK,
        light: MONOKAI_PRO_OCTAGON_DARK,
    },
    BuiltinTheme {
        id: "monokai-pro-machine",
        name: "Monokai Pro Machine",
        dark: MONOKAI_PRO_MACHINE_DARK,
        light: MONOKAI_PRO_MACHINE_DARK,
    },
    BuiltinTheme {
        id: "monokai-pro-ristretto",
        name: "Monokai Pro Ristretto",
        dark: MONOKAI_PRO_RISTRETTO_DARK,
        light: MONOKAI_PRO_RISTRETTO_DARK,
    },
    BuiltinTheme {
        id: "monokai-pro-spectrum",
        name: "Monokai Pro Spectrum",
        dark: MONOKAI_PRO_SPECTRUM_DARK,
        light: MONOKAI_PRO_SPECTRUM_DARK,
    },
];

fn builtin_def(theme: &BuiltinTheme) -> ThemeDef {
    let dark = theme.dark;
    let light = theme.light;
    ThemeDef {
        id: theme.id.to_string(),
        name: theme.name.to_string(),
        dark,
        light,
        dark_folders: folder_colors(&dark, true),
        light_folders: folder_colors(&light, false),
    }
}

fn flexoki_def() -> ThemeDef {
    builtin_def(&BUILTINS[0])
}

static ACTIVE_THEME: OnceLock<RwLock<Arc<ThemeDef>>> = OnceLock::new();

fn active_theme() -> Arc<ThemeDef> {
    ACTIVE_THEME
        .get_or_init(|| RwLock::new(Arc::new(flexoki_def())))
        .read()
        .map(|guard| guard.clone())
        .unwrap_or_else(|_| Arc::new(flexoki_def()))
}

pub fn active_theme_id() -> String {
    active_theme().id.clone()
}

/// The directory where custom theme JSON files are read from.
pub fn themes_dir() -> PathBuf {
    config_dir().join("themes")
}

fn config_dir() -> PathBuf {
    crate::prefs::Prefs::path()
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."))
}

fn valid_theme_stem(stem: &str) -> bool {
    !stem.is_empty()
        && stem != "."
        && stem != ".."
        && !stem.chars().any(|c| matches!(c, '/' | '\\' | '\0' | ':'))
}

fn custom_theme_path(stem: &str, themes_dir: &Path, config_dir: &Path) -> Option<PathBuf> {
    if !valid_theme_stem(stem) {
        return None;
    }
    let themes_path = themes_dir.join(format!("{stem}.json"));
    if themes_path.exists() {
        return Some(themes_path);
    }
    let config_path = config_dir.join(format!("{stem}.theme.json"));
    if config_path.exists() {
        return Some(config_path);
    }
    None
}

fn custom_theme_paths(themes_dir: &Path, config_dir: &Path) -> BTreeMap<String, PathBuf> {
    let mut paths = BTreeMap::new();
    if let Ok(entries) = std::fs::read_dir(themes_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|ext| ext.to_str()) != Some("json") {
                continue;
            }
            let Some(stem) = path.file_stem().and_then(|stem| stem.to_str()) else {
                continue;
            };
            paths.insert(stem.to_string(), path);
        }
    }
    // Also accept `<name>.theme.json` directly in the config directory.
    if let Ok(entries) = std::fs::read_dir(config_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
                continue;
            };
            let Some(stem) = name.strip_suffix(".theme.json") else {
                continue;
            };
            paths.entry(stem.to_string()).or_insert(path);
        }
    }
    paths
}

fn parse_hex(raw: &str) -> Option<u32> {
    let raw = raw.trim().trim_start_matches('#');
    if raw.len() != 6 {
        return None;
    }
    u32::from_str_radix(raw, 16).ok()
}

fn mix_hex(a: u32, b: u32, t: f32) -> u32 {
    let t = t.clamp(0.0, 1.0);
    let mix = |shift: u32| {
        let ca = ((a >> shift) & 0xff) as f32;
        let cb = ((b >> shift) & 0xff) as f32;
        ((ca + (cb - ca) * t).round() as u32).clamp(0, 255)
    };
    (mix(16) << 16) | (mix(8) << 8) | mix(0)
}

fn contrast_hex(hex: u32) -> u32 {
    if luminance_hex(hex) > 0.45 {
        0x000000
    } else {
        0xffffff
    }
}

#[derive(Debug, Deserialize)]
struct ThemeFile {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    dark: Option<PaletteFile>,
    #[serde(default)]
    light: Option<PaletteFile>,
}

#[derive(Debug, Deserialize)]
struct PaletteFile {
    background: String,
    foreground: String,
    #[serde(default)]
    surface: Option<String>,
    #[serde(default)]
    muted: Option<String>,
    #[serde(default)]
    border: Option<String>,
    #[serde(default)]
    border_strong: Option<String>,
    #[serde(default)]
    muted_foreground: Option<String>,
    #[serde(default)]
    red: Option<String>,
    #[serde(default)]
    orange: Option<String>,
    #[serde(default)]
    yellow: Option<String>,
    #[serde(default)]
    green: Option<String>,
    #[serde(default)]
    cyan: Option<String>,
    #[serde(default)]
    blue: Option<String>,
    #[serde(default)]
    purple: Option<String>,
}

impl PaletteFile {
    fn resolve(&self, fallback: &Palette) -> Option<Palette> {
        let background = parse_hex(&self.background)?;
        let foreground = parse_hex(&self.foreground)?;
        let opt = |value: &Option<String>, default: u32| {
            value.as_deref().and_then(parse_hex).unwrap_or(default)
        };
        Some(Palette {
            background,
            foreground,
            surface: opt(&self.surface, mix_hex(background, foreground, 0.05)),
            muted: opt(&self.muted, mix_hex(background, foreground, 0.10)),
            border: opt(&self.border, mix_hex(background, foreground, 0.14)),
            border_strong: opt(&self.border_strong, mix_hex(background, foreground, 0.25)),
            muted_foreground: opt(
                &self.muted_foreground,
                mix_hex(foreground, background, 0.35),
            ),
            red: opt(&self.red, fallback.red),
            orange: opt(&self.orange, fallback.orange),
            yellow: opt(&self.yellow, fallback.yellow),
            green: opt(&self.green, fallback.green),
            cyan: opt(&self.cyan, fallback.cyan),
            blue: opt(&self.blue, fallback.blue),
            purple: opt(&self.purple, fallback.purple),
        })
    }
}

fn read_custom_theme_file(path: &Path) -> Option<String> {
    let file = match std::fs::File::open(path) {
        Ok(file) => file,
        Err(error) => {
            tracing::warn!(%error, path = %path.display(), "could not read custom theme");
            return None;
        }
    };
    if let Ok(metadata) = file.metadata() {
        if metadata.len() > MAX_THEME_FILE_BYTES as u64 {
            tracing::warn!(
                path = %path.display(),
                bytes = metadata.len(),
                limit = MAX_THEME_FILE_BYTES,
                "custom theme file is too large"
            );
            return None;
        }
    }
    let mut bytes = Vec::new();
    if let Err(error) = file
        .take(MAX_THEME_FILE_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
    {
        tracing::warn!(%error, path = %path.display(), "could not read custom theme");
        return None;
    }
    if bytes.len() > MAX_THEME_FILE_BYTES {
        tracing::warn!(
            path = %path.display(),
            limit = MAX_THEME_FILE_BYTES,
            "custom theme file is too large"
        );
        return None;
    }
    match String::from_utf8(bytes) {
        Ok(text) => Some(text),
        Err(error) => {
            tracing::warn!(%error, path = %path.display(), "could not read custom theme");
            None
        }
    }
}

fn load_custom_theme(stem: &str, path: &Path) -> Option<ThemeDef> {
    let text = read_custom_theme_file(path)?;
    let file: ThemeFile = match serde_json::from_str(&text) {
        Ok(file) => file,
        Err(error) => {
            tracing::warn!(%error, path = %path.display(), "could not parse custom theme");
            return None;
        }
    };
    let dark = file
        .dark
        .as_ref()
        .and_then(|palette| palette.resolve(&FLEXOKI_DARK));
    let light = file
        .light
        .as_ref()
        .and_then(|palette| palette.resolve(&FLEXOKI_LIGHT));
    let (dark, light) = match (dark, light) {
        (Some(dark), Some(light)) => (dark, light),
        (Some(dark), None) => (dark, dark),
        (None, Some(light)) => (light, light),
        (None, None) => {
            tracing::warn!(path = %path.display(), "custom theme has no valid palette");
            return None;
        }
    };
    Some(ThemeDef {
        id: format!("custom:{stem}"),
        name: file.name.unwrap_or_else(|| stem.to_string()),
        dark,
        light,
        dark_folders: folder_colors(&dark, true),
        light_folders: folder_colors(&light, false),
    })
}

fn custom_theme_choices(themes_dir: &Path, config_dir: &Path) -> Vec<ThemeChoice> {
    let mut custom: Vec<ThemeChoice> = custom_theme_paths(themes_dir, config_dir)
        .into_iter()
        .filter_map(|(stem, path)| {
            let def = load_custom_theme(&stem, &path)?;
            Some(ThemeChoice {
                id: def.id,
                name: def.name,
            })
        })
        .collect();
    custom.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    custom
}

/// Built-in themes only. This never touches the filesystem, so it is safe to
/// use while constructing the app before the settings page is opened.
pub fn builtin_theme_choices() -> Vec<ThemeChoice> {
    BUILTINS
        .iter()
        .map(|theme| ThemeChoice {
            id: theme.id.to_string(),
            name: theme.name.to_string(),
        })
        .collect()
}

pub(crate) fn available_theme_choices_in(themes_dir: &Path, config_dir: &Path) -> Vec<ThemeChoice> {
    let mut choices = builtin_theme_choices();
    choices.extend(custom_theme_choices(themes_dir, config_dir));
    choices
}

/// All built-in and custom themes, in picker order.
pub fn available_theme_choices() -> Vec<ThemeChoice> {
    available_theme_choices_in(&themes_dir(), &config_dir())
}

fn find_theme_in(id: &str, themes_dir: &Path, config_dir: &Path) -> Option<ThemeDef> {
    if let Some(theme) = BUILTINS.iter().find(|theme| theme.id == id) {
        return Some(builtin_def(theme));
    }
    let stem = id.strip_prefix("custom:")?;
    let path = custom_theme_path(stem, themes_dir, config_dir)?;
    load_custom_theme(stem, &path)
}

pub fn find_theme(id: &str) -> Option<ThemeDef> {
    find_theme_in(id, &themes_dir(), &config_dir())
}

/// Switches the active palette. Returns false and falls back to Flexoki when
/// the requested theme no longer exists.
pub fn set_theme(id: &str) -> bool {
    let (def, found) = match find_theme(id) {
        Some(def) => (def, true),
        None => (flexoki_def(), false),
    };
    if let Some(lock) = ACTIVE_THEME.get() {
        if let Ok(mut guard) = lock.write() {
            *guard = Arc::new(def);
        }
    } else {
        let _ = ACTIVE_THEME.set(RwLock::new(Arc::new(def)));
    }
    found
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
        Color::hex(raw)
    }
}

fn luminance_hex(hex: u32) -> f32 {
    let channel = |shift: u32| {
        let value = ((hex >> shift) & 0xff) as f32 / 255.0;
        if value <= 0.03928 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(16) + 0.7152 * channel(8) + 0.0722 * channel(0)
}

fn contrast_ratio(a: u32, b: u32) -> f32 {
    let (la, lb) = (luminance_hex(a), luminance_hex(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

fn readable_on(fg: u32, background: u32, refs: &[u32]) -> u32 {
    let worst = |candidate: u32| {
        refs.iter().fold(f32::INFINITY, |worst, reference| {
            worst.min(contrast_ratio(candidate, *reference))
        })
    };
    if worst(fg) >= 4.5 {
        return fg;
    }
    let target = if luminance_hex(background) < 0.5 {
        0xffffff
    } else {
        0x000000
    };
    let mut best = fg;
    for step in 1..=32 {
        let candidate = mix_hex(fg, target, step as f32 / 32.0);
        best = candidate;
        if worst(candidate) >= 4.5 {
            return candidate;
        }
    }
    best
}

/// Keeps secondary text readable on the window and card backgrounds.
fn readable_muted(fg: u32, background: u32, frame: u32, surface: u32) -> u32 {
    readable_on(fg, background, &[background, frame, surface])
}

fn luminance_color(color: Color) -> f32 {
    let channel = |value: f32| {
        if value <= 0.03928 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(color.r) + 0.7152 * channel(color.g) + 0.0722 * channel(color.b)
}

fn contrast_color(a: Color, b: Color) -> f32 {
    let (la, lb) = (luminance_color(a), luminance_color(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

/// Secondary copy derived from foreground/background with a 4.5:1 floor.
pub fn readable_secondary(theme: &Theme) -> Color {
    let base = theme.foreground.mix(theme.background, 0.28);
    let frame = frame_color(theme);
    let worst = |candidate: Color| {
        contrast_color(candidate, theme.background)
            .min(contrast_color(candidate, theme.surface))
            .min(contrast_color(candidate, frame))
    };
    if worst(base) >= 4.5 {
        return base;
    }
    let mut result = base;
    for step in 1..=20 {
        let candidate = base.mix(theme.foreground, step as f32 / 20.0);
        result = candidate;
        if worst(candidate) >= 4.5 {
            return candidate;
        }
    }
    result
}

fn build_theme(palette: &Palette, _dark: bool, accent: Accent) -> Theme {
    let dark = luminance_hex(palette.background) < 0.5;
    let accent_hex = readable_on(
        accent.hue(palette),
        palette.background,
        &[palette.background, palette.frame(dark), palette.surface],
    );
    let accent_color = Color::hex(accent_hex);
    let base = if dark { Theme::dark() } else { Theme::light() };
    let mut t = base
        .with_base_color(BaseColor::Zinc)
        .with_accent(accent_color)
        .with_font_size(13.0)
        .with_radius(6.0);
    t.background = Color::hex(palette.background);
    t.surface = Color::hex(palette.surface);
    t.muted = Color::hex(palette.muted);
    t.foreground = Color::hex(palette.foreground);
    t.muted_foreground = Color::hex(readable_muted(
        palette.muted_foreground,
        palette.background,
        palette.frame(dark),
        palette.surface,
    ));
    t.border = Color::hex(palette.border);
    t.border_strong = Color::hex(palette.border_strong);
    t.accent = accent_color;
    t.secondary = Color::hex(palette.muted);
    t.secondary_foreground = Color::hex(palette.foreground);
    let danger = readable_on(
        palette.red,
        palette.background,
        &[palette.background, palette.frame(dark), palette.surface],
    );
    t.danger = Color::hex(danger);
    t.danger_hover = Color::hex(mix_hex(
        danger,
        if dark { 0xffffff } else { 0x000000 },
        0.16,
    ));
    t.danger_active = Color::hex(mix_hex(danger, 0x000000, 0.16));
    t.danger_foreground = Color::hex(contrast_hex(danger));
    t.success = Color::hex(palette.green);
    t.success_foreground = Color::hex(contrast_hex(palette.green));
    t.warning = Color::hex(palette.orange);
    t.warning_foreground = Color::hex(contrast_hex(palette.orange));
    t.ring = accent_color;
    t.shadow = Color::hex(0x000000).alpha(if dark { 0.65 } else { 0.12 });
    t.scrim = Color::hex(0x000000).alpha(if dark { 0.68 } else { 0.32 });
    t.tooltip = Color::hex(if dark {
        mix_hex(palette.surface, palette.foreground, 0.12)
    } else {
        palette.foreground
    });
    t.tooltip_foreground = Color::hex(if dark {
        palette.foreground
    } else {
        palette.background
    });
    t.selection = accent_color.alpha(if dark { 0.24 } else { 0.22 });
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

/// Both appearance variants for the active palette and accent.
pub fn cpui_themes() -> (Theme, Theme) {
    let def = active_theme();
    let accent = current_accent();
    (
        build_theme(&def.light, false, accent),
        build_theme(&def.dark, true, accent),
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
    let def = active_theme();
    let dark = theme.is_dark();
    let palette = if dark { &def.dark } else { &def.light };
    Color::hex(palette.frame(dark))
}

/// The tray glyph colour, matching the active dark frame.
pub fn rail() -> u32 {
    active_theme().dark.frame(true)
}

#[derive(Debug, Clone, Copy)]
struct FolderColors {
    own_bg: u32,
    own_border: u32,
    own_hover: u32,
    own_fg: u32,
    other_bg: u32,
    other_border: u32,
    other_hover: u32,
    other_fg: u32,
    label: u32,
    own_label: u32,
    other_label: u32,
}

fn folder_colors(palette: &Palette, dark: bool) -> FolderColors {
    let (own_bg_t, own_border_t, own_hover_t, other_bg_t, other_border_t, other_hover_t) = if dark {
        (0.14, 0.38, 0.20, 0.14, 0.38, 0.20)
    } else {
        (0.18, 0.45, 0.28, 0.18, 0.45, 0.28)
    };
    FolderColors {
        own_bg: mix_hex(palette.background, palette.yellow, own_bg_t),
        own_border: mix_hex(palette.background, palette.yellow, own_border_t),
        own_hover: mix_hex(palette.background, palette.yellow, own_hover_t),
        own_fg: palette.yellow,
        other_bg: mix_hex(palette.background, palette.blue, other_bg_t),
        other_border: mix_hex(palette.background, palette.blue, other_border_t),
        other_hover: mix_hex(palette.background, palette.blue, other_hover_t),
        other_fg: palette.blue,
        label: palette.foreground,
        own_label: if dark {
            palette.foreground
        } else {
            mix_hex(palette.foreground, palette.yellow, 0.35)
        },
        other_label: if dark {
            palette.foreground
        } else {
            mix_hex(palette.foreground, palette.blue, 0.35)
        },
    }
}

fn resolved_color(theme: &ThemeDef, dark: bool, hex: u32) -> u32 {
    let palette = if dark { &theme.dark } else { &theme.light };
    match hex {
        TEXT => palette.foreground,
        TEXT_DIM => mix_hex(palette.foreground, palette.background, 0.18),
        TEXT_MUTED => palette.muted_foreground,
        TEXT_FAINT => mix_hex(palette.muted_foreground, palette.background, 0.35),
        RED => palette.red,
        GREEN => palette.green,
        YELLOW => palette.yellow,
        BLUE => palette.blue,
        SHARED_MARK => theme.dark.cyan,
        SHARED_MARK_LIGHT => theme.light.cyan,
        FOLDER_OWN_BG => theme.dark_folders.own_bg,
        FOLDER_OWN_BORDER => theme.dark_folders.own_border,
        FOLDER_OWN_HOVER => theme.dark_folders.own_hover,
        FOLDER_OWN_FG => theme.dark_folders.own_fg,
        FOLDER_OTHER_BG => theme.dark_folders.other_bg,
        FOLDER_OTHER_BORDER => theme.dark_folders.other_border,
        FOLDER_OTHER_HOVER => theme.dark_folders.other_hover,
        FOLDER_OTHER_FG => theme.dark_folders.other_fg,
        FOLDER_OWN_BG_LIGHT => theme.light_folders.own_bg,
        FOLDER_OWN_BORDER_LIGHT => theme.light_folders.own_border,
        FOLDER_OWN_HOVER_LIGHT => theme.light_folders.own_hover,
        FOLDER_OWN_FG_LIGHT => theme.light_folders.own_fg,
        FOLDER_OTHER_BG_LIGHT => theme.light_folders.other_bg,
        FOLDER_OTHER_BORDER_LIGHT => theme.light_folders.other_border,
        FOLDER_OTHER_HOVER_LIGHT => theme.light_folders.other_hover,
        FOLDER_OTHER_FG_LIGHT => theme.light_folders.other_fg,
        FOLDER_LABEL_DARK => theme.dark_folders.label,
        FOLDER_OWN_LABEL_LIGHT => theme.light_folders.own_label,
        FOLDER_OTHER_LABEL_LIGHT => theme.light_folders.other_label,
        _ => hex,
    }
}

/// Resolves the legacy Flexoki token constants to the active palette.
pub fn c(hex: u32) -> Color {
    Color::hex(resolved_color(&active_theme(), current_dark(), hex))
}

/// Flexoki tone for an online status: gray offline, red busy, yellow away,
/// green online, blue looking to socialize.
pub fn online_status_color(status: resonite_api::models::OnlineStatus, online: bool) -> Color {
    use resonite_api::models::OnlineStatus;
    if !online {
        return c(TEXT_FAINT);
    }
    match status {
        OnlineStatus::Busy => c(RED),
        OnlineStatus::Away => c(YELLOW),
        OnlineStatus::Sociable => c(BLUE),
        OnlineStatus::Online => c(GREEN),
        OnlineStatus::Offline | OnlineStatus::Invisible => c(TEXT_FAINT),
    }
}

pub fn presence_color(status: Option<&crate::state::PresenceView>) -> Color {
    match status {
        Some(p) => online_status_color(p.status, p.online),
        None => c(TEXT_FAINT),
    }
}

/// A stable, muted color per user, used for fallback avatars.
pub fn avatar_tint(id: &str) -> Color {
    let def = active_theme();
    let dark = current_dark();
    let palette = if dark { &def.dark } else { &def.light };
    let hues = [
        palette.blue,
        palette.orange,
        palette.yellow,
        palette.green,
        palette.cyan,
        palette.purple,
        palette.red,
        palette.red,
    ];
    let sum = id
        .bytes()
        .fold(0u32, |acc, b| acc.wrapping_mul(31).wrapping_add(b as u32));
    let hue = hues[(sum as usize) % hues.len()];
    Color::hex(mix_hex(
        palette.background,
        hue,
        if dark { 0.35 } else { 0.22 },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_choices_include_all_bundled_themes() {
        let dirs = TempThemeDirs::new("builtins");
        let choices = available_theme_choices_in(&dirs.themes, &dirs.config);
        for id in [
            "flexoki",
            "rose-pine",
            "rose-pine-moon",
            "rose-pine-dawn",
            "tokyo-night",
            "tokyo-night-storm",
            "tokyo-night-day",
            "catppuccin",
            "catppuccin-mocha",
            "catppuccin-macchiato",
            "catppuccin-frappe",
            "catppuccin-latte",
            "nord",
            "iceberg",
            "vague",
            "one-dark-pro",
            "one-dark-pro-darker",
            "one-dark-pro-vivid",
            "one-dark-pro-vaporwave",
            "one-dark-pro-light",
            "monokai-pro",
            "monokai-pro-classic",
            "monokai-pro-light",
            "monokai-pro-octagon",
            "monokai-pro-machine",
            "monokai-pro-ristretto",
            "monokai-pro-spectrum",
        ] {
            assert!(
                choices.iter().any(|choice| choice.id == id),
                "missing built-in theme {id}"
            );
            assert!(
                find_theme(id).is_some(),
                "could not find built-in theme {id}"
            );
        }
    }

    #[test]
    fn custom_theme_file_parses_and_fills_partial_palettes() {
        let path =
            std::env::temp_dir().join(format!("resonitex-theme-test-{}.json", std::process::id()));
        std::fs::write(
            &path,
            r##"{
                "name": "Test Theme",
                "dark": {
                    "background": "#101010",
                    "foreground": "#f0f0f0",
                    "red": "#ff0000"
                }
            }"##,
        )
        .unwrap();
        let theme = load_custom_theme("test-theme", &path).unwrap();
        assert_eq!(theme.id, "custom:test-theme");
        assert_eq!(theme.name, "Test Theme");
        assert_eq!(theme.dark.background, 0x101010);
        assert_eq!(theme.dark.red, 0xff0000);
        assert_eq!(theme.light.background, theme.dark.background);
        let _ = std::fs::remove_file(path);

        let missing =
            load_custom_theme("missing", &std::env::temp_dir().join("no-such-theme.json"));
        assert!(missing.is_none());
    }

    #[test]
    fn custom_theme_file_rejects_oversized_files() {
        let dirs = TempThemeDirs::new("oversized");
        let path = dirs.themes.join("big.json");
        let json = r##"{"name":"Big","dark":{"background":"#101010","foreground":"#f0f0f0"}}"##;
        let mut at_limit = String::with_capacity(MAX_THEME_FILE_BYTES);
        at_limit.push_str(json);
        at_limit.extend(std::iter::repeat_n(' ', MAX_THEME_FILE_BYTES - json.len()));
        assert_eq!(at_limit.len(), MAX_THEME_FILE_BYTES);
        std::fs::write(&path, &at_limit).unwrap();
        assert!(load_custom_theme("big", &path).is_some());

        at_limit.push(' ');
        std::fs::write(&path, &at_limit).unwrap();
        assert!(load_custom_theme("big", &path).is_none());
        assert!(
            custom_theme_choices(&dirs.themes, &dirs.config)
                .iter()
                .all(|choice| choice.id != "custom:big")
        );
    }

    #[test]
    fn custom_theme_file_rejects_invalid_and_truncated_json() {
        let dirs = TempThemeDirs::new("invalid");
        let path = dirs.themes.join("bad-colors.json");
        std::fs::write(
            &path,
            r##"{"name":"Bad","dark":{"background":"#xyzxyz","foreground":"#ffffff"}}"##,
        )
        .unwrap();
        assert!(load_custom_theme("bad-colors", &path).is_none());

        let path = dirs.themes.join("no-palette.json");
        std::fs::write(&path, r#"{"name":"Empty"}"#).unwrap();
        assert!(load_custom_theme("no-palette", &path).is_none());

        let path = dirs.themes.join("truncated.json");
        std::fs::write(
            &path,
            r##"{"name":"Cut","dark":{"background":"#101010","foreground":"#ffffff""##,
        )
        .unwrap();
        assert!(load_custom_theme("truncated", &path).is_none());
        assert!(custom_theme_choices(&dirs.themes, &dirs.config).is_empty());
    }

    #[test]
    fn custom_theme_listing_loads_valid_files_only() {
        let dirs = TempThemeDirs::new("listing");
        std::fs::write(
            dirs.themes.join("alpha.json"),
            r##"{"name":"Alpha","dark":{"background":"#101010","foreground":"#f0f0f0"}}"##,
        )
        .unwrap();
        let config_theme = dirs.config.join("beta.theme.json");
        std::fs::write(
            &config_theme,
            r##"{"name":"Beta","light":{"background":"#fafafa","foreground":"#202020"}}"##,
        )
        .unwrap();
        std::fs::write(dirs.themes.join("broken.json"), "{not json").unwrap();

        let choices = custom_theme_choices(&dirs.themes, &dirs.config);
        let ids: Vec<&str> = choices.iter().map(|choice| choice.id.as_str()).collect();
        assert_eq!(ids, ["custom:alpha", "custom:beta"]);
        assert_eq!(choices[0].name, "Alpha");
        assert_eq!(choices[1].name, "Beta");

        let alpha = find_theme_in("custom:alpha", &dirs.themes, &dirs.config).unwrap();
        assert_eq!(alpha.dark.background, 0x101010);
        assert_eq!(alpha.light.background, 0x101010);
        let beta = find_theme_in("custom:beta", &dirs.themes, &dirs.config).unwrap();
        assert_eq!(beta.light.background, 0xfafafa);
        assert_eq!(beta.dark.background, 0xfafafa);
        assert!(find_theme_in("custom:broken", &dirs.themes, &dirs.config).is_none());
    }

    #[test]
    fn custom_theme_is_reloaded_from_disk_without_cache() {
        let dirs = TempThemeDirs::new("reload");
        let path = dirs.themes.join("live.json");
        std::fs::write(
            &path,
            r##"{"name":"First","dark":{"background":"#101010","foreground":"#f0f0f0"}}"##,
        )
        .unwrap();
        let first = find_theme_in("custom:live", &dirs.themes, &dirs.config).unwrap();
        assert_eq!(first.name, "First");
        assert_eq!(first.dark.background, 0x101010);

        std::fs::write(
            &path,
            r##"{"name":"Second","dark":{"background":"#202020","foreground":"#e0e0e0"}}"##,
        )
        .unwrap();
        let second = find_theme_in("custom:live", &dirs.themes, &dirs.config).unwrap();
        assert_eq!(second.name, "Second");
        assert_eq!(second.dark.background, 0x202020);
        let choices = custom_theme_choices(&dirs.themes, &dirs.config);
        assert_eq!(choices.len(), 1);
        assert_eq!(choices[0].name, "Second");
    }

    #[test]
    fn invalid_palette_colors_are_rejected() {
        let bad: ThemeFile =
            serde_json::from_str(r##"{"dark":{"background":"#xyzxyz","foreground":"#ffffff"}}"##)
                .unwrap();
        assert!(
            bad.dark
                .as_ref()
                .and_then(|p| p.resolve(&FLEXOKI_DARK))
                .is_none()
        );
    }

    struct TempThemeDirs {
        root: PathBuf,
        themes: PathBuf,
        config: PathBuf,
    }

    impl TempThemeDirs {
        fn new(name: &str) -> Self {
            static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
            let root = std::env::temp_dir().join(format!(
                "resonitex-theme-test-{}-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
                name
            ));
            let _ = std::fs::remove_dir_all(&root);
            let themes = root.join("themes");
            let config = root.join("config");
            std::fs::create_dir_all(&themes).unwrap();
            std::fs::create_dir_all(&config).unwrap();
            Self {
                root,
                themes,
                config,
            }
        }
    }

    impl Drop for TempThemeDirs {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }

    #[test]
    fn custom_theme_path_prefers_themes_dir_and_validates_stems() {
        let dirs = TempThemeDirs::new("lookup");
        let split = dirs.themes.join("split.json");
        let split_config = dirs.config.join("split.theme.json");
        std::fs::write(&split, "{}").unwrap();
        std::fs::write(&split_config, "{}").unwrap();
        let only_config = dirs.config.join("config-only.theme.json");
        std::fs::write(&only_config, "{}").unwrap();

        assert_eq!(
            custom_theme_path("split", &dirs.themes, &dirs.config),
            Some(split.clone())
        );
        assert_eq!(
            custom_theme_path("config-only", &dirs.themes, &dirs.config),
            Some(only_config)
        );
        assert_eq!(
            custom_theme_path("missing", &dirs.themes, &dirs.config),
            None
        );

        std::fs::remove_file(&split).unwrap();
        assert_eq!(
            custom_theme_path("split", &dirs.themes, &dirs.config),
            Some(split_config)
        );

        for invalid in ["", ".", "..", "../x", "a/b", "a\\b", "C:foo"] {
            assert!(!valid_theme_stem(invalid), "{invalid:?} should be invalid");
            assert_eq!(
                custom_theme_path(invalid, &dirs.themes, &dirs.config),
                None,
                "{invalid:?} should not resolve"
            );
        }
        assert!(!valid_theme_stem("a\0b"));
        assert!(valid_theme_stem("my-theme_1"));
    }

    #[test]
    fn resolved_folder_tokens_use_cached_folder_colors() {
        let def = flexoki_def();
        let dark_folders = folder_colors(&def.dark, true);
        let light_folders = folder_colors(&def.light, false);
        let cases = [
            (FOLDER_OWN_BG, dark_folders.own_bg),
            (FOLDER_OWN_BORDER, dark_folders.own_border),
            (FOLDER_OWN_HOVER, dark_folders.own_hover),
            (FOLDER_OWN_FG, dark_folders.own_fg),
            (FOLDER_OTHER_BG, dark_folders.other_bg),
            (FOLDER_OTHER_BORDER, dark_folders.other_border),
            (FOLDER_OTHER_HOVER, dark_folders.other_hover),
            (FOLDER_OTHER_FG, dark_folders.other_fg),
            (FOLDER_OWN_BG_LIGHT, light_folders.own_bg),
            (FOLDER_OWN_BORDER_LIGHT, light_folders.own_border),
            (FOLDER_OWN_HOVER_LIGHT, light_folders.own_hover),
            (FOLDER_OWN_FG_LIGHT, light_folders.own_fg),
            (FOLDER_OTHER_BG_LIGHT, light_folders.other_bg),
            (FOLDER_OTHER_BORDER_LIGHT, light_folders.other_border),
            (FOLDER_OTHER_HOVER_LIGHT, light_folders.other_hover),
            (FOLDER_OTHER_FG_LIGHT, light_folders.other_fg),
            (FOLDER_LABEL_DARK, dark_folders.label),
            (FOLDER_OWN_LABEL_LIGHT, light_folders.own_label),
            (FOLDER_OTHER_LABEL_LIGHT, light_folders.other_label),
        ];
        assert_eq!(cases.len(), 19);
        for dark in [false, true] {
            for (token, expected) in cases {
                assert_eq!(
                    resolved_color(&def, dark, token),
                    expected,
                    "token {token:#x} dark={dark}"
                );
            }
        }
        assert_eq!(resolved_color(&def, true, TEXT), def.dark.foreground);
        assert_eq!(resolved_color(&def, false, TEXT), def.light.foreground);
    }
}
