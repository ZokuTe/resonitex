---
version: alpha
name: Resonitex
description: A quiet, CPU-rendered desktop companion for Resonite — a dark-first, Flexoki-based, one-accent, hairline-ruled design system built on CPUI 0.5 with a rail + list + content + details pane architecture.
---

# Resonitex Design System

This document is the complete, normative design specification for **Resonitex** (version 1.0.0-beta.3), a native Rust desktop companion for [Resonite](https://resonite.com) rendered entirely on the CPU by the **CPUI 0.5** immediate-mode UI framework. It is written so that an agent that has never seen Resonitex or CPUI can reconstruct every screen, component, color, type size, spacing rule, motion curve and piece of copy from this file alone.

- **Reference screenshot** (demo mode, default Flexoki dark palette, purple accent): `@chat.png` (`docs/chat.png`).
- **Source of truth**: `crates/resonitex/src/theme.rs` (palettes, accents, CPUI theme construction), `crates/resonitex/src/views/*` (pages), `crates/resonitex/src/ui/*` (widgets, rich text, logo animation), `crates/resonitex/src/prefs.rs` (appearance defaults), `crates/resonitex/locales/en/main.ftl` (copy).
- **Platform contract**: CPUI 0.5 (`cpui`, `cpui-desktop`, `cpui-render`, `cpui-icons`, `cpui-notify`). The design tokens below are the normative values; the prose explains how to apply them. Where CPUI's own default widgets are used unchanged, this document describes their rendered appearance explicitly so no CPUI source is needed.
- **Scope**: every page (Login, Messages/Chats, Contacts, Worlds, Discover, Inventory, Mods, Activity, Server status, Settings, Command palette), every dialog/overlay, desktop integration (tray, notifications), the full token system (27 built-in palettes, 6 accent hues, light/dark), rich-text rendering policy, the icon map, copy rules and accessibility behavior.

**How to use this file**: read `## Overview` and `## Do's and Don'ts` first, then the token sections (`Colors`, `Typography`, `Layout`, `Elevation & Depth`, `Shapes`, `Motion & Micro-interaction`). The `Components` section gives the atoms, `## Page Specifications` gives every screen, and the appendices give the full theme catalogue, copy inventory, icon map and a replication checklist. All pixel values are **logical pixels** at a text scale of 1 (CPUI scales text and control heights with the system text size; spacing and radii do not scale).

---

## Overview

Resonitex is "a quiet desktop companion for Resonite": contacts, private notes, text messages, voice clips, desktop notifications, personal inventory, world discovery and Resonite mod management in one window. The visual language follows that sentence literally — **quiet, private, dense-but-calm, utilitarian, and deliberately plain**. It should feel like a well-made tool you leave open all day, not a consumer app competing for attention.

### Brand & personality

- **Quiet and understated.** A dark-first workspace of soft charcoal surfaces, low-chroma neutrals (Flexoki) and a **single accent hue** used sparingly for selection, badges, focus, links and the primary action. No gradients, no decorative backgrounds, no illustration, no emoji, no drop shadows on content. Depth is expressed by tonal layers and 1px hairline borders.
- **Personal and local-first.** Copy repeatedly reassures that notes, tags, drafts, history and settings stay on this device (`Notes stay on this device.`, `kept on this device`, `local-first storage, no telemetry`). Surfaces are matte and opaque; only the outermost window backdrop and the background card layer can be made translucent by the user (0–100% sliders), never the text or controls.
- **Native desktop tool.** Three-to-four-pane desktop layout: a narrow icon rail that can expand, a list pane, a main pane, and an optional right-hand details/profile pane. A slim custom title bar (40px) with a panel-toggle on the left and window controls on the right, and a 26px status bar at the bottom that always reports connection, presence, account, online friends, storage and version. Native system tray, freedesktop notifications, system file dialogs, keyboard-first navigation (F5 refresh, Alt+Left back, Ctrl/⌘+K command palette, Ctrl/⌘+F find in chat), and full keyboard focus rings.
- **Bilingual/CJK-aware typography.** The UI font is **Sarasa UI SC** (Source Han Sans with an Iosevka-derived Latin) so Latin usernames and CJK display names share one baseline; the mono font is **Sarasa Mono SC**. Three interface languages — English, 简体中文, 日本語 — switch instantly, including dates, relative times, plurals and validation errors.
- **Content is user content.** Resonite names, messages, world titles, bios and tags can contain rich text. Resonitex deliberately renders it with a fixed visual policy (never letting user content repaint the app): message bodies honor inline emphasis/colour/size-clamps/mark; names and chrome strip tags; bios allow emphasis only (see `## Rich Text Rendering Policy`).
- **One accent at a time.** Six accent hues (Yellow, Green, Red, Purple, Cyan, Orange) are derived from the active palette and auto-adjusted to at least 4.5:1 contrast against the window/frame/card backgrounds. Default: Flexoki palette + Purple accent, dark appearance following the system theme (default first-run is system → dark on most desktops; the reference screenshot is dark). 27 built-in palettes (Flexoki, Rosé Pine family, Tokyo Night family, Catppuccin family, Nord, Iceberg, Vague, One Dark Pro family, Monokai Pro family) plus user JSON themes in `$XDG_CONFIG_HOME/resonitex/themes/*.json` or `<config>/<name>.theme.json`.

### Design principles (apply to any new screen)

1. **Panels are cards on a frame.** The window frame is a dark tinted backdrop (Flexoki dark: `#121211`; light: `#ece9de`). Content sits in rounded 10px cards ("panes") with 1px borders, 6px outer margins and 6px gaps. The title bar and status bar sit directly on the frame backdrop, not inside cards.
2. **One accent, many neutrals.** Chrome, lists and cards are neutral (background/surface/muted/border/foreground). Accent marks only: active nav icon + 3px indicator bar, selected-row tint, focus rings, links, primary buttons, unread badges (actually warning/yellow badge — see Components), the sidebar resize handle, and key highlights. Destructive actions use danger red, warnings use yellow/orange, success/presence uses green, informational links/selection uses accent.
3. **Hairlines, not shadows.** Every card, input, pane, popup and menu has a 1px border in the palette's `border` colour (stronger `border_strong` on hover where relevant). CPUI popups/dialogs/toasts use the theme shadow token (black 65% dark / 12% light) only as a soft popup lift, never on cards. No gradients anywhere.
4. **Quiet hierarchy.** Titles are semibold (600) at 18–24px; body is 13.4px; metadata is 11–12.2px muted; section labels are uppercase 11.5px semibold. Muted text is guaranteed ≥4.5:1 contrast on background/frame/surface by the theme builder. Nothing is larger than 24px except the 24px login title and large stat numbers.
5. **Density with air.** Rows are 62–64px in the thread list, ~56–64px in cards/details, 32px for CPUI controls, 34px for nav rows (36px collapsed), while outer page padding is 16–30px and cards pad 12–14px. 4/6/8/10/12/14/16 spacing rhythm.
6. **Everything is reachable.** Icon-only buttons always carry a translated accessible name equal to their tooltip; text inputs have aria labels/field labels; disabled buttons that matter stay focusable with a tooltip and aria description explaining why; dialogs trap focus and close on Escape/scrim; the command palette and splitter are keyboard operable; tables expose native roles; hover-only actions also appear on focus/keyboard (the splitter reveals on focus).
7. **Motion is functional and brief.** Theme motion = 0.14 s (ease-out) for CPUI feedback; page reveal, 0.18 s sidebar expansion, a short fade-in for loaded thumbnails and a 1.25 s wave around the six-petal logomark while loading. Nothing else loops or animates decoratively. Setting CPUI `theme.motion = 0` disables all of it. The window pauses loading animation when unfocused.
8. **Every state has a sentence.** Empty, loading, and error states always pair a short title with a one-sentence explanation (and usually a recovery hint), never a bare spinner or blank pane. Errors begin "Could not …" and say what to try next.

---

## Colors

Resonitex colours come from a **semantic palette system**. The default edition is **Flexoki** (by Steph Ango, MIT) — a warm, low-chroma ink-and-paper palette: paper `#fffcf0`, ink `#100f0f`, and eight chromatic families. Each palette defines 14 semantic roles for dark and 14 for light: `background`, `surface`, `muted`, `border`, `border_strong`, `foreground`, `muted_foreground`, and seven hues `red`, `orange`, `yellow`, `green`, `cyan`, `blue`, `purple`. The theme builder derives everything else:

- **Frame**: dark = `mix(background, black, 0.35)`; light = `mix(background, foreground, 0.08)`.
- **Accent**: the chosen accent hue (one of six) pushed toward white/black in 1/32 steps until it reaches ≥4.5:1 contrast against all of `[background, frame, surface]`. In dark themes it lightens, in light themes it darkens. The default accent is **Purple**.
- **Accent states** (CPUI `Theme::with_accent`): dark hover = accent mixed 16% toward white, active = 16% toward black; light hover = 14% toward black, active = 28% toward black; text on accent = white or black, whichever has higher contrast (black on Flexoki dark accents; white on Flexoki light accents).
- **Readability floors**: `muted_foreground` and `danger` are pushed toward white (dark themes) or black (light themes) until they reach 4.5:1 against background, frame and surface. E.g. Flexoki dark muted foreground `#878580` becomes `#92908c`; purple `#8b7ec8` becomes the effective accent `#9286cb`; dark danger red `#d14d41` becomes `#da6e65`.
- **Danger**: `red` hue (readability-adjusted); hover mixes 16% toward white (dark) / 14% toward black (light); active mixes 16% toward black; foreground is black if danger luminance >0.45 else white (Flexoki: white).
- **Success** = palette green, **Warning** = palette orange, with foreground black/white by luminance. **Focus ring** = accent (full alpha). **Selection** = accent at 24% alpha (dark) / 22% (light). **Shadow** = black at 65% (dark) / 12% (light). **Scrim** = black at 68% (dark) / 32% (light) behind modal dialogs/palettes.
- **Tooltip**: dark = `mix(surface, foreground, 0.12)` with `foreground` text; light = `foreground` with `background` text.
- **Functional colours** (not from CPUI fields): presence (offline = faint foreground; online = green; away = yellow; busy = red; looking to socialize = blue); folders (own = yellow-tinted; other/shared links = blue-tinted; public shared corner mark = cyan); rich text named colours (see RTF policy).

### Default Flexoki palette (reference values)

| Role | Dark (Flexoki Ink) | Light (Flexoki Paper) |
|---|---|---|
| background | `#1c1b1a` (BASE_950) | `#fffcf0` (PAPER) |
| surface | `#282726` (BASE_900) | `#f2f0e5` (BASE_50) |
| muted / secondary | `#343331` (BASE_850) | `#e6e4d9` (BASE_100) |
| border | `#343331` (BASE_850) | `#dad8ce` (BASE_150) |
| border_strong | `#403e3c` (BASE_800) | `#b7b5ac` (BASE_300) |
| foreground | `#cecdc3` (BASE_200) | `#100f0f` (BLACK) |
| muted_foreground (raw → adjusted) | `#878580` → `#92908c` | `#6f6e69` → `#686762` |
| frame | `#121211` | `#ece9de` |
| red / danger (raw → adjusted) | `#d14d41` → `#da6e65` | `#af3029` |
| orange / warning | `#da702c` | `#bc5215` |
| yellow | `#d0a215` | `#ad8301` |
| green / success | `#879a39` | `#66800b` |
| cyan | `#3aa99f` | `#24837b` |
| blue | `#4385be` | `#205ea6` |
| purple (default accent, raw → adjusted) | `#8b7ec8` → `#9286cb` | `#5e409d` |

Effective accent hues after the 4.5:1 readability adjustment (Flexoki dark / light):

| Accent | Dark effective | Hover (dark) | Active (dark) | Text on accent | Light effective | Hover (light) | Active (light) | Text on accent |
|---|---|---|---|---|---|---|---|---|
| Yellow | `#d0a215` | `#d8b13a` | `#af8812` | `#000000` | `#826201` | `#705401` | `#5e4701` | `#ffffff` |
| Green | `#879a39` | `#9aaa59` | `#718130` | `#000000` | `#59700a` | `#4d6009` | `#405107` | `#ffffff` |
| Red | `#da6e65` | `#e0857e` | `#b75c55` | `#000000` | `#af3029` | `#972923` | `#7e231e` | `#ffffff` |
| Purple (default) | `#9286cb` | `#a399d3` | `#7b71ab` | `#000000` | `#5e409d` | `#513787` | `#442e71` | `#ffffff` |
| Cyan | `#3aa99f` | `#5ab7ae` | `#318e86` | `#000000` | `#20736c` | `#1c635d` | `#17534e` | `#ffffff` |
| Orange | `#db7433` | `#e18a54` | `#b8612b` | `#000000` | `#aa4a13` | `#924010` | `#7a350e` | `#ffffff` |

The full palette tables for all 27 built-in themes are in `## Appendix A — Theme Catalogue`. Custom themes load from JSON (schema in the same appendix).

### Functional colours (Flexoki default, applied through the active palette)

- **Presence / online status**: online green `#879a39`/light `#66800b`; away yellow `#d0a215`/`#ad8301`; busy red `#da6e65`/`#af3029`; looking to socialize blue `#4385be`/`#205ea6`; offline/invisible faint (resolved `TEXT_FAINT` = muted foreground mixed 35% into background: dark `#62605c`, light `#a1a098`). Presence dots are 6–8px circles with a 2px background-coloured ring on avatars (2.5px ring for avatars ≥48px).
- **Folders (inventory)**: own folders — dark bg `#352e19`, border `#604e18`, hover `#403619`, foreground yellow `#d0a215`; light bg `#f0e6c5`, border `#dac684`, hover `#e8daad`, fg `#ad8301`. Other/shared folders and links — dark bg `#212a31`, border `#2b4358`, hover `#24303b`, fg blue `#4385be`; light bg `#d7e0e3`, border `#9bb5cf`, hover `#c1d0db`, fg `#205ea6`. Public shared folders add a small **cyan** corner mark (`#3aa99f` dark / `#24837b` light). Labels: foreground on dark; on light, own label `#47380a`, other label `#162b44`.
- **Connection states** (status bar dot & label): Demo data (accented/dim); Connected (presence colour); Connecting/Reconnecting/Offline (danger or muted per state implementation); the status bar always shows `<connection> · <presence> · @username · users-icon Online friends: N` plus storage and version when signed in.
- **Folder sentinel constants** in `theme.rs` (`FOLDER_OWN_BG`, etc.) are legacy keys; always resolve through `theme::c()`, which computes from the active palette as above.

### Semantic colour token set (default Flexoki, normative YAML)

```yaml
colors:
  primary: "#9286cb"
  on-primary: "#000000"
  secondary: "#343331"
  tertiary: "#3aa99f"
  neutral: "#1c1b1a"
  error: "#da6e65"
  on-error: "#ffffff"
  success: "#879a39"
  warning: "#da702c"
  info: "#4385be"
  focus-ring: "#9286cb"
  scrim-dark: "rgba(0, 0, 0, 0.68)"
  scrim-light: "rgba(0, 0, 0, 0.32)"
  shadow-dark: "rgba(0, 0, 0, 0.65)"
  shadow-light: "rgba(0, 0, 0, 0.12)"
  selection-dark: "rgba(146, 134, 203, 0.24)"
  selection-light: "rgba(94, 64, 157, 0.22)"
  light:
    background: "#fffcf0"
    surface: "#f2f0e5"
    muted: "#e6e4d9"
    border: "#dad8ce"
    border-strong: "#b7b5ac"
    foreground: "#100f0f"
    muted-foreground: "#686762"
    frame: "#ece9de"
    accent: "#5e409d"
    accent-hover: "#513787"
    accent-active: "#442e71"
    accent-foreground: "#ffffff"
    danger: "#af3029"
    danger-hover: "#972923"
    danger-active: "#7e231e"
    danger-foreground: "#ffffff"
    success: "#66800b"
    success-foreground: "#ffffff"
    warning: "#bc5215"
    warning-foreground: "#ffffff"
    tooltip: "#100f0f"
    tooltip-foreground: "#fffcf0"
  dark:
    background: "#1c1b1a"
    surface: "#282726"
    muted: "#343331"
    border: "#343331"
    border-strong: "#403e3c"
    foreground: "#cecdc3"
    muted-foreground: "#92908c"
    frame: "#121211"
    accent: "#9286cb"
    accent-hover: "#a399d3"
    accent-active: "#7b71ab"
    accent-foreground: "#000000"
    danger: "#da6e65"
    danger-hover: "#e0857e"
    danger-active: "#b75c55"
    danger-foreground: "#ffffff"
    success: "#879a39"
    success-foreground: "#ffffff"
    warning: "#da702c"
    warning-foreground: "#ffffff"
    tooltip: "#3c3b39"
    tooltip-foreground: "#cecdc3"
  accent:
    dark:
      yellow: "#d0a215"
      green: "#879a39"
      red: "#da6e65"
      purple: "#9286cb"
      cyan: "#3aa99f"
      orange: "#db7433"
    light:
      yellow: "#826201"
      green: "#59700a"
      red: "#af3029"
      purple: "#5e409d"
      cyan: "#20736c"
      orange: "#aa4a13"
  tone:
    dark:
      accent-bg: "#2d2a33"
      accent-fg: "#988dca"
      success-bg: "#2b2d1e"
      success-fg: "#8e9f47"
      warning-bg: "#3a291d"
      warning-fg: "#d8834a"
      danger-bg: "#372725"
      danger-fg: "#d9786e"
    light:
      accent-bg: "#e8e2e4"
      accent-fg: "#5e409d"
      success-bg: "#eaebd0"
      success-fg: "#55690c"
      warning-bg: "#f4e1cd"
      warning-fg: "#9a4514"
      danger-bg: "#f4dfd4"
      danger-fg: "#af3029"
  presence:
    online: "#879a39"
    away: "#d0a215"
    busy: "#da6e65"
    sociable: "#4385be"
    offline-dark: "#62605c"
    offline-light: "#a1a098"
  folder:
    dark:
      own-bg: "#352e19"
      own-border: "#604e18"
      own-hover: "#403619"
      own-fg: "#d0a215"
      other-bg: "#212a31"
      other-border: "#2b4358"
      other-hover: "#24303b"
      other-fg: "#4385be"
      label: "#cecdc3"
      shared-mark: "#3aa99f"
    light:
      own-bg: "#f0e6c5"
      own-border: "#dac684"
      own-hover: "#e8daad"
      own-fg: "#ad8301"
      other-bg: "#d7e0e3"
      other-border: "#9bb5cf"
      other-hover: "#c1d0db"
      other-fg: "#205ea6"
      label: "#100f0f"
      own-label: "#47380a"
      other-label: "#162b44"
      shared-mark: "#24837b"
```

**Rules**: never hard-code a hex colour in a new view; use `ui.theme()` semantic fields, `theme::c(token)` for legacy Flexoki tokens, or `theme::panel_bg(theme)` for background cards. Use `t.background` for the outer backdrop/frame behind panes, `t.surface` for cards/settings cards/inputs, `t.muted` for hover fills and selected-neutral rows, `t.secondary` for pressed fills, `t.border`/`t.border_strong` for 1px hairlines, `t.foreground`/`t.muted_foreground` for text, `t.accent` for the single accent, `t.danger` for destructive/errors, `t.warning` for warning badges, `t.success` for success.

---

## Typography

Two font families are loaded via CPUI `FontSpec::Name` and resolved through fontconfig (the system must have them; if missing, fontconfig substitutes a fallback):

- **Sarasa UI SC** — all UI text. A Source Han Sans (CJK) + Iosevka-derived Latin superfamily, chosen so Latin usernames and CJK display names share the same baseline and x-height.
- **Sarasa Mono SC** — monospaced text (system font spec `mono_font`; monospace is used for identifiers/code-like values where a view requests it).

Weight usage is restrained: **Regular (400)** for body/labels, **Medium (500)** for selected names, row titles and emphasized small labels (`.font_medium()`), **Semibold (600)** for page titles, card/stat numbers, section headers and window-level headings. There is no bold 700+ or light 300. Numbers that align in columns (counts, timestamps, storage) use **tabular numerals** (`.tabular_nums(true)`). Long names, previews and messages are truncated with an ellipsis (U+2026); wrap is disabled for single-line rows. Section labels are rendered in **UPPERCASE** via the `section_label` helper (uppercasing the localized string, not CSS).

| Role | Size px | Weight | Line height | Colour | Used for |
|---|---|---|---|---|---|
| Page title (large) | 23.0 | 600 | ~1.25 | foreground | Settings page heading; login heading is 24.0; confirm dialogs use CPUI dialog title (heading ~17–18) |
| Page title | 21.0 | 600 | 26.0 | foreground | Main page header titles (Worlds, Discover, Inventory, Mods, Activity, Status, Contacts) |
| List pane title | 18.0 | 600 | ~22 | foreground | "Messages", "Address book"/Contacts, inventory/mod filter pane headings |
| Section header | 15.0 | 600 | ~19 | foreground | Chat header contact name; card/dialog section titles |
| Body | 13.4 (`FS_BODY`) | 400 | 18–20 | foreground | Messages, chat previews, list rows, descriptions, notes, dialog bodies |
| Body small | 12.2 (`FS_SMALL`) | 400 | ~16–18 | foreground / muted | Labels, secondary descriptions, form labels, short metadata |
| Caption | 11.0 | 400 | ~15 | muted / muted-foreground | Metadata, timestamps, subtitles, status lines, helper text |
| Micro | 10.5 | 400 | ~14 | muted | Dense metadata: thread-list timestamps, usernames in headers/footers, chip counters, palette subtitles |
| Section label | 11.5 | 600 | ~15 | muted-foreground | Uppercase group labels inside cards ("Color theme", "Window", "Status bar", group headers in settings/notifications) |
| Window title | 12.5 | 500 | ~16 | muted | Custom title bar page name; login side tagline; settings page subtitles (12.5) |
| Nav label | 12.2 | 400 / 500 active | ~16 | muted-foreground / foreground | Sidebar nav items; badge uses CPUI badge typography (~11–12) |
| Message text | 13.4 | 400 (+bold/italic from rich text) | 19–20 | foreground | Chat bubbles; line height follows clamped rich-text size |
| Composer input | 13.4 | 400 | 18 | foreground; placeholder muted | Composer and all single-line inputs (CPUI body 13) |
| Stat number | 18.0–20.0 | 600 | ~1.2 | foreground | Status page stat cards, settings big counters |
| Mono / IDs | 12.2 | 400 | ~16 | muted / foreground | `Sarasa Mono SC` for code-like values, hashes, record IDs where monospace is requested |

CPUI defaults applied by Resonitex's theme: `font_size = 13.0` (body), `font_size_sm ≈ 11.0`, `font_size_heading ≈ 17.0`, `font_size_title ≈ 22.0` (computed by `Theme::with_font_size(13.0)` on the platform base scale; text sizes set explicitly on widgets override these). All text scales with the system text size through CPUI's `text_scale`; control/row heights grow with it, radii and spacing do not.

```yaml
typography:
  page-title-xl:
    fontFamily: Sarasa UI SC
    fontSize: 24px
    fontWeight: 600
    lineHeight: 1.25
  page-title:
    fontFamily: Sarasa UI SC
    fontSize: 21px
    fontWeight: 600
    lineHeight: 26px
  pane-title:
    fontFamily: Sarasa UI SC
    fontSize: 18px
    fontWeight: 600
    lineHeight: 1.25
  section-title:
    fontFamily: Sarasa UI SC
    fontSize: 15px
    fontWeight: 600
    lineHeight: 1.3
  body:
    fontFamily: Sarasa UI SC
    fontSize: 13.4px
    fontWeight: 400
    lineHeight: 1.4
  body-strong:
    fontFamily: Sarasa UI SC
    fontSize: 13.4px
    fontWeight: 500
    lineHeight: 1.4
  body-sm:
    fontFamily: Sarasa UI SC
    fontSize: 12.2px
    fontWeight: 400
    lineHeight: 1.35
  caption:
    fontFamily: Sarasa UI SC
    fontSize: 11px
    fontWeight: 400
    lineHeight: 1.35
  micro:
    fontFamily: Sarasa UI SC
    fontSize: 10.5px
    fontWeight: 400
    lineHeight: 1.3
  section-label:
    fontFamily: Sarasa UI SC
    fontSize: 11.5px
    fontWeight: 600
    lineHeight: 1.3
  window-title:
    fontFamily: Sarasa UI SC
    fontSize: 12.5px
    fontWeight: 500
    lineHeight: 1.3
  stat:
    fontFamily: Sarasa UI SC
    fontSize: 20px
    fontWeight: 600
    lineHeight: 1.2
  control:
    fontFamily: Sarasa UI SC
    fontSize: 13px
    fontWeight: 400
    lineHeight: 1.3
  control-sm:
    fontFamily: Sarasa UI SC
    fontSize: 11px
    fontWeight: 400
    lineHeight: 1.3
  control-lg:
    fontFamily: Sarasa UI SC
    fontSize: 14px
    fontWeight: 400
    lineHeight: 1.3
  badge:
    fontFamily: Sarasa UI SC
    fontSize: 11px
    fontWeight: 400
    lineHeight: 1.2
  button:
    fontFamily: Sarasa UI SC
    fontSize: 13px
    fontWeight: 400
    lineHeight: 1.3
  mono:
    fontFamily: Sarasa Mono SC
    fontSize: 12.2px
    fontWeight: 400
    lineHeight: 1.35
```

---

## Layout

Resonitex uses a **fixed desktop window with flexible panes** — not a responsive web grid. The window opens at **1160 × 680** logical px, centered, with a **minimum of 860 × 540**. Default app id `com.resonitex.Resonitex`; single instance enforced via `cpui_desktop::SingleInstance`. The window is transparent only on non-Windows platforms or when the user sets either transparency slider below 100%; otherwise it is opaque. Decorations are drawn by the app by default (`WindowFrame::Custom`); system decorations are optional and, on Linux tiling compositors that hide decorations, automatic.

### Window skeleton (top to bottom)

1. **Frame backdrop**: full window, coloured `frame` (dark `#121211`, light `#ece9de`) at `window_opacity` (default 1.0). When the app draws its own frame, a 1px `t.border` outline wraps the whole window.
2. **Main row** (fills height above status bar): outer padding **left/right 6px, top 6px**, no bottom padding; gap 6px between the sidebar card and the main column (custom frame) .
   - **Sidebar card ("rail")**: from top margin to the status bar, 1px `t.border`, radius 10px, background `panel_bg(theme)` (theme background at the Background-card opacity slider), overflow hidden. Width animates between **52px collapsed** and **184px expanded** (default expanded), `ui.animate_with("sidebar-expansion", …, Motion::new(0.18))` (180 ms ease-out). Inner padding 8px, top 6px, items gap 2px.
   - **System-decoration handle** (only when system decorations are on): a 4px wide × full-height column with 1px horizontal margins, radius 2px, hover accent @ 50% alpha, active accent @ 75% alpha; clicking toggles the sidebar; pointer cursor on hover.
   - **Main column**: fills remaining width.
     - **Custom title bar** (only when app-drawn frame): **40px** tall, px 8, gap 4, items centered; opacity 0.72 when window unfocused, 1.0 when focused; drag window region; left: ghost icon-only `panel` button (tooltip "Collapse sidebar") + current page title at 12.5px medium muted + truncation; right: three ghost icon-only window buttons (minimize, maximize/restore, close; each 32px control height, tooltips, `tab_stop(false)`; close button requests window close, which honours Close to tray/Quit).
     - **Page content area** (fills the rest, min-height 0): every page renders into this, either as one full pane or as a row of panes with **6px gaps**. The page reveal wraps content in `ui.reveal(("page-body", page), true)` with opacity animating from 0.55 to 1.0 (0.55 + 0.45 × shown) — the whole new page fades in; background/minimized frames render statically at 1.0.
3. **Status bar**: **26px** tall full-width row directly on the frame backdrop (not a card), px 14, gap 7, items center, 11px text in `muted_foreground`, tabular numerals:
   - Signed out (Login screen): `Not signed in · api.resonite.com` left, `Resonitex <version>` right.
   - Signed in: 6px status dot (presence/connection colour) → connection label ("Connected", "Connecting", "Reconnecting in Ns", "Offline", "Demo data") → "·" → presence label (Online/Away/Busy/Looking to socialize/Invisible) → "·" → `@username` in `foreground` → "·" → users icon (12px) + `Online friends: N` → spacer → `<used> of <total>` storage text + 72px-wide storage progress bar (CPUI progress, `Tone::Danger` when ≥90% full) → version text.

### Pane system

Every content surface is a **pane**: a rounded card sitting directly on the frame backdrop.

- **Pane style** (`pane_style`): column, height fill, radius **10px**, background `panel_bg(theme)` (same as rail — the background card layer), 1px `t.border`, overflow hidden.
- **Pane frame** (`pane_frame_style`): row, fill, gap **6px**. The 6px gaps let the window backdrop show through. Multi-pane pages put panes side by side inside it; the gap between the rail card, list card, main card and detail card is always 6px (and the 6px outer margin around the whole layout).
- **Surface card** (`surface_card_style(t, padding, gap)`): column, width fill, radius 10px, `t.surface`, 1px border, padding typically 12–14px, gap 8–10px — used inside Settings and detail sections.
- There is **no enclosing card around the title bar + page area**; panes sit on the frame.

### Per-page layout grid

| Page | Left pane | Center/main | Right pane | Notes |
|---|---|---|---|---|
| Shell / Rail | 52 ↔ 184px rail card | page content | — | rail items 34px (expanded) / 36px (collapsed), icons 16/18px |
| Login | optional feature pane 360px | form pane, inner column max 460px centered, px 30 | — | top padding clamps between 16px and 160px based on window height; collapses to single pane below 860px width |
| Messages (Chats) | conversation list pane, default **304px**, resizable **220–460px**; 6px resize divider | chat pane (header + optional search bar + messages + composer) | profile pane **300px** when open and window ≥720px available | split pages have no extra gap; divider sits in a 6px column |
| Contacts | contact list pane, same splitter (default 304px) | contact detail pane, content max width 720px (list's inner max 720 at 305) | detail lives in same main pane? See Contacts page: list + main + optional panel; metrics in page spec | |
| Worlds | category sidebar pane **168px**? (uses 168 width rail for category list) | card grid + world details | details pane **380px**? | vertical split: filters 168, content rest |
| Discover | filter/sources sidebar **168px** (left) | main: search + card grid | detail pane **360px** | cards in virtualized list, row height ~132px |
| Inventory | main: toolbar + folder strip + grid/table | right details pane **300px** | | card max width ~396px details? see page spec |
| Mods | filter pane **?** + list column max 1000px | details pane **390px** | | row height 76px |
| Activity | page column max 860px centered | — | — | feed rows ~48px, event cards |
| Server status | page column max 1140px centered | — | — | stat grid + service cards |
| Settings | nav pane **188px** (title + 6 sidebar items) | content pane, inner column max **880px**, px 30, pt 24, pb 40, gap 16 | — | page title 23px + description 12.5px |

### Spacing scale (empirical, logical px)

The codebase uses a tight 2px rhythm with recurring values: **2, 4, 6, 8, 10, 12, 14, 16, 20, 24, 28, 30, 40**. CPUI's base spacing token is **7px** (`Theme::spacing`), which drives widget-internal gaps (form rows, menu padding); explicit layout uses the scale below. Typical usages:

- **2px** — label-to-input gap, tight stacked lines.
- **4px** — icon-to-label inside chips, small vertical gaps, tight rows.
- **6px** — gap between panes, between icon and title in list rows, between inline meta items, list row inner gap.
- **8px** — standard gap between form controls, sidebar inner padding, toolbar clusters.
- **10px** — thread-row horizontal padding, vertical gap between card rows, avatar-to-text gaps.
- **12px** — card padding, row inner padding, button row gaps.
- **14px** — surface card padding, section padding in settings sidebar.
- **16px** — page horizontal padding (list headers, chat header), content vertical gap between major blocks.
- **20–24px** — section blocks in settings (pt 24), larger card padding.
- **30px / 40px** — settings content side padding / bottom padding.
- **40px** — title bar height; **26px** status bar height; **32px** CPUI control height (buttons/inputs); **34px** expanded nav row; **36px** collapsed nav row; **62–64px** conversation list rows; **72px** estimated message row; **76px** mod list rows; **132px** discover/world grid row estimate; **42px** command-palette rows; **44px** account footer row (expanded) / 40px collapsed.

```yaml
spacing:
  base: 7px
  xxs: 2px
  xs: 4px
  sm: 6px
  md: 8px
  lg: 10px
  xl: 12px
  2xl: 14px
  3xl: 16px
  4xl: 20px
  5xl: 24px
  6xl: 30px
  7xl: 40px
  window-width: 1160px
  window-height: 680px
  window-min-width: 860px
  window-min-height: 540px
  frame-margin: 6px
  pane-gap: 6px
  titlebar-height: 40px
  statusbar-height: 26px
  header-height: 88px
  chat-header-height: 72px
  compact-header-height: 56px
  control-height: 32px
  control-height-sm: 28px
  control-height-lg: 36px
  rail-collapsed: 52px
  rail-expanded: 184px
  list-pane-width: 304px
  list-pane-min-width: 220px
  list-pane-max-width: 460px
  detail-pane-width: 300px
  settings-nav-width: 188px
  settings-content-max-width: 880px
  chat-column-max-width: 820px
  discover-sidebar-width: 160px
  worlds-detail-width: 380px
  mods-detail-width: 390px
  status-content-max-width: 1140px
  activity-content-max-width: 860px
  card-media-aspect: "16:9"
```

### Responsive / window-size rules

- Below **860px** width the login screen drops the feature pane and shows only the form pane; the app window itself cannot shrink below 860×540.
- The chat profile pane only appears when `detail_open` is true **and** the available width is **≥ 720px**; otherwise it is hidden and its profile-worlds state cleared.
- The chat message column is always centered with a **max width 820px**, horizontal padding 16px; composer also max 820px; dropped-file overlay covers the full window.
- Settings content is centered inside its pane with max width 880px and responsive inner rows (narrow variants use 68px action columns).
- Detail panes are fixed-width (chat 300px; contacts 260px profile card? see page; worlds 380px; inventory 300px; mods 390px) and the remaining width goes to the grid/list; grids use auto-fill columns with min card widths (Worlds/Discover around 168–200px; virtualized rows estimate 132px).
- Dialogs and command palette size against the window: palette width = clamp(window_w − 48, 320, 620), top = clamp(12% of height, 32px, 30% of height), list max height = max(50% of height, 160px), panel max height = max(window_h − top − 24, 160px). `ui.set_toast_insets(left 12, right 12, top 12, bottom 32)`.

---

## Elevation & Depth

Resonitex is **flat by construction**: no gradients, no decorative shadows, no blur/glass effects. Depth is communicated by three mechanisms only:

1. **Tonal layering** (dark theme shown; light is the palette equivalent):
   - L0 — **Window frame**: `#121211` (darkened background). Title bar and status bar sit directly here.
   - L1 — **Background cards ("panes")**: `background` `#1c1b1a` at the card-opacity slider (default 100%). The rail, every page pane, and panes' scroll areas share this level.
   - L2 — **Raised surface** (`surface`, `#282726`): settings cards, inputs, dialogs, popups, menus, toasts, hover cards, media cards.
   - L2 hover — `muted` `#343331` fills for hovered rows/cards/nav items, also the neutral selected fill.
   - L2 pressed — `secondary` `#343331` (same value in Flexoki; may differ in other palettes) for active/pressed rows and controls.
   - L3 — **Selected card**: `surface` mixed 7% toward the accent (`t.surface.mix(t.accent, 0.07)`) with a 1px **accent border** (Worlds/Discover/Inventory media cards, selected filters, selected conversation row uses accent @ 13% alpha instead).
   - Note the screenshot reads panes as slightly lighter than the frame, then bubbles/cards slightly lighter again; that is exactly the L0→L1→L2 hierarchy.
2. **1px hairline borders** in `t.border` (stronger `t.border_strong` for hover on interactive bordered elements, `t.accent` for selection/focus). Every pane, card, input, button, popup, menu, avatar ring and divider is separated by a 1px line, never by shadow. Horizontal separators are CPUI `ui.separator()` (1px, `border` colour).
3. **Overlays and scrims**: modal dialogs, command palette and image preview dim the window with `t.scrim` — black at 68% alpha in dark, 32% in light. Toast notifications float at the bottom-right with the standard CPUI toast surface. CPUI popups/menus/tooltips/dialogs use the theme shadow token (`shadow`: black 65% dark / 12% light) as a soft lift; content cards never do.

**Z-order (bottom → top)**: window frame → panes and their interactive children → page-level scrollbars → splitter handles → hover cards/tooltips → dropdown/context menus and popovers → toasts (framework-managed, inset 12/12/12/32) → dialogs/popconfirm → command palette and image-preview overlays (custom `ui.overlay(Place::Fill)` with scrim) → drag-and-drop overlay (accent 6% tint + dashed accent card) when files hover over an open conversation.

**Translucency rules**: only two user-controlled layers may become translucent: the **outermost window backdrop** (`window_opacity`, 0–100% where 0% is fully opaque) and the **background card layer** (`panel_opacity`, applies to the rail and panes; 0% fully opaque). Text, controls, foreground cards (surface), dialogs and popups stay opaque so contrast never collapses. While backgrounded/minimized, the app paints a flat frame-coloured rectangle only (no panes, spinners or animations).

---

## Shapes

The shape language is **soft-rectilinear**: small radii on controls, medium on cards/panes, and full pills only for badges, tags, avatars and dots. Corners are never sharp on interactive surfaces; the largest corner in the app is **12px**, shared by media/rich cards, overlays and every message bubble/card (no 14px bubble language remains).

| Token | px | Where |
|---|---|---|
| none | 0 | grids, full-width dividers, image fills, window frame |
| 1px | 1 | hairline rules, tiny separators, checkbox inner rims |
| xs | 2px | nav active indicator bar (3×15px), sidebar toggle strip (4px wide), splitter accent bar (4px), progress bars, tiny separators |
| — | 3px | splitter canvas hit/halo radius; slider track pill (h/2 = 3) |
| sm | 4px | CPUI `radius_sm`: checkboxes, radios, menu rows/indicators, sidebar items, tab cards, chips/tags, key caps, tooltips, small badges, segmented selected card, toast close ring |
| md | 6px | CPUI `radius`: buttons, inputs, selects, segmented controls, expanded nav rows, dialog/menu panel corners, inventory artifact cards, alert banners, message-hover menus, drop target hints |
| lg | 8px | collapsed rail items (36×36), inner media frame (card media), activity event rows, incoming-request banner, mod rows, prerequisites strip, reply bar, small status cards |
| xl | 10px | CPUI `radius_lg`: panes, rail card, settings/surface cards, conversation/person rows, inventory folder cards, media detail preview boxes, dialogs, popovers, hover cards, toasts, command palette result rows, image preview pill, folder cards (10) |
| 2xl | 12px | media card shells (`card_shell`), inventory file cards, event/community cards, **all message bubbles and rich message cards** (`MESSAGE_CARD_RADIUS = 12.0`: text bubbles, invite card + fallback, voice, object, meta), composer card, command palette panel, drop-hint card |
| full | 9999px | badges/pills, presence dots, avatars, switch tracks/thumbs, folder shared-mark dots, circular buttons |

CPUI theme values set by Resonitex: `radius_sm = 4.0`, `radius = 6.0`, `radius_lg = 10.0` (the framework derives radius_sm/radius_lg from `with_radius(6.0)` then Resonitex overrides to the same 4/10). Hand-written view code calls `.rounded(10.0)` for panes/cards, `.rounded(12.0)` for media shells, overlays, composer and **every chat message surface** (shared `MESSAGE_CARD_RADIUS` const in `views/chats.rs`; text bubbles were unified from 14px to 12px with the rich cards), `.rounded(8.0)` for collapsed nav rows, media inner frames and small cards, `.rounded(6.0)` for expanded nav rows and rows, `.rounded(4.0)`/`.rounded(2.0)` for indicators, and `.rounded(999.0)` for circles/pills.

```yaml
rounded:
  none: 0px
  xs: 2px
  sm: 4px
  md: 6px
  lg: 8px
  xl: 10px
  2xl: 12px
  full: 9999px
```

---

## Motion & Micro-interaction

Motion is **quick, functional, and mostly invisible**. CPUI's theme `motion` is set to **0.14 seconds** (140 ms), ease-out, with all four CPUI motion effects enabled: `Scroll` (wheel smoothing, smooth scrolling, scroll snap), `Reorder`, `Popup` (popups, menus, dialogs, toasts fade/slide in and out), and `Feedback` (hover, focus, press, selection changes). Setting `theme.motion = 0` disables all motion at the framework level (used by tests / reduced-motion setups). The app sets `.pause_loading_when_unfocused(true)` so loading animations stop when the window is unfocused or minimized.

| Interaction | What moves | Duration / curve | Implementation |
|---|---|---|---|
| Hover / press / focus on controls | background, border, ring, accent fills | CPUI feedback: `theme.motion` 140 ms ease-out | `Style::hover/active/focus`, native widgets |
| Popups, menus, tooltips, dialogs, toasts | fade/slide/scale in and out | CPUI popup: 140 ms ease-out for fades/popup; dialogs/drawers/sheets/toasts use REVEAL = 233 ms | CPUI `ui.dialog`, `dropdown_menu`, `tooltip`, `toast` |
| Scroll (wheel, list scrolling) | smooth scroll position | CPUI scroll motion (theme) | `ui.list(...).scrollbar(Auto)`, `ui.scroll()` |
| Page change (nav, palette jump, account) | whole page body opacity 0.55 → 1.0 (fade-in, no slide) | CPUI `ui.reveal` with REVEAL = 5/3 × 0.14 s = **233 ms** ease-out | `render_page_reveal` in `views/mod.rs`; keyed by page so re-entry restarts |
| Sidebar expand/collapse | rail width 52 ↔ 184 px, label opacity fades in after 55% expansion (text opacity ramps from 45%→90% of expansion), icons shrink 16→18px | **180 ms ease-out** (`Motion::new(0.18)`) | `ui.animate_with("sidebar-expansion", …)`; text hidden until expansion > 0.55 |
| Loaded media / thumbnails | opacity fade in 0 → 1 when bitmap arrives | theme motion (140 ms) | `ui.animate("card-media-fade", …)` in `card_media_state` |
| Loading logomark | six-petal mark with a wave of alpha travelling clockwise around petals; per-petal alpha = 0.18 + 0.82 × wave^1.35 | **1.25 s** loop, cosine wave | `paint_logo_at` in `ui/loading.rs`, custom-painted area only (damages just the logo square); static if motion disabled |
| Panorama drag (worlds) | 360° preview redraws while dragging, half-res previews capped ~60 fps, full-res on release | per-frame while dragging (coalesced; ~1 ms/frame CPU) | background worker + bitmap swap |
| Splitter drag | width follows pointer 1:1 clamped 220–460 px; accent strip appears on hover/press/focus with alpha 0.5 / 0.75 | immediate; 12px per arrow key press | custom canvas, grab offset preserved, persists on release |
| Progress bars / upload strips | value-driven bar width; spinner for indeterminate ops | CPUI native animation | `ui.progress`, `ui.spinner`, `.loading()` buttons |

**Restraint rules**: no looping decoration except the loading logomark and indeterminate spinners; no spring/overshoot; no page slide transitions; no animated gradients; no hover scaling; no parallax. CPUI buttons show a spinner in place of the label while `.loading(true)`. The app honors background/minimized states by skipping all animations and animations clocks (static frame at final values).

```yaml
motion:
  state-change:
    duration: 140ms
    delay: 0ms
    timingFunction: ease-out
  popup:
    duration: 140ms
    delay: 0ms
    timingFunction: ease-out
  page-reveal:
    duration: 233ms
    delay: 0ms
    timingFunction: ease-out
  dialog-reveal:
    duration: 233ms
    delay: 0ms
    timingFunction: ease-out
  sidebar-expand:
    duration: 180ms
    delay: 0ms
    timingFunction: ease-out
  card-media-fade:
    duration: 140ms
    delay: 0ms
    timingFunction: ease-out
  loading-wave:
    duration: 1250ms
    delay: 0ms
    timingFunction: cubic-bezier(0.37, 0, 0.63, 1)
  progress-indeterminate:
    duration: 1500ms
    delay: 0ms
    timingFunction: linear
```

---

## Voice & Content Strategy

Interface copy is part of the design system. Resonitex speaks in a **calm, precise, low-key, second-person** voice — a considerate desktop tool, never a marketing page. All strings live in `crates/resonitex/locales/<locale>/main.ftl` (Project Fluent); English is the source and fallback, with complete 简体中文 (`zh-CN`) and 日本語 (`ja`) translations. Changing language in Settings → Appearance applies immediately to chrome, dates, relative times, plurals, validation/network errors and re-localizes stored activity entries; the CPUI framework locale is set in step (`ui.set_locale(Locale::for_language(...))`) so framework-supplied strings (cut/copy/paste, dialog defaults, copy-button "Copied", calendar months, pagination labels) match.

### Tone of voice

- **Three adjectives:** **calm**, **plain-spoken**, **reassuring**. Write like a careful utility: short declaratives, no hype, no exclamation marks, no emoji, no slang, no "please".
- **Second person, direct address:** "your inventory", "you are up to date", "Check your connection and try again." Actions are imperative verb phrases: "Save profile", "Copy session link", "Create folder", "Send test notification".
- **Privacy is stated, not shouted:** notes/tags copy says "Notes stay on this device." / "Nothing yet. Notes stay on this device." / "These never leave the machine." Local data is described as "kept on this device".
- **Honest about failure and limits:** errors name what happened and what to do next ("Could not reach Resonite. Check your connection and try again."), disabled actions explain why ("This world has no resrec link to open.", "Type the confirmation phrase to delete.", "Wait for the running copy to finish."), unsupported content says "Unsupported message".
- **No filler and no vaguery:** buttons name outcomes ("Clear history", "Open release", "Reload themes"), not "OK/Submit"; destructive buttons say "Delete", "Remove contact", "Uninstall", "Sign out".

### Capitalization & punctuation

- **Sentence case everywhere**: page titles, headings, buttons, field labels, tabs, menu items, dialog titles, badges words (except explicit uppercase tokens below): "Messages", "Add contact", "Clear message history", "When closing the window", "Search conversations and messages", "Follow desktop", "Close to tray", "Check on startup".
- **All-caps only for designated status tokens** stored uppercase in the FTL: `DEMO`, `REQUEST`, `PENDING`, `SESSION INVITE`, `DELETE` (confirmation phrase), and the settings section labels which are uppercased in code by the `section_label` helper (e.g. "COLOR THEME", "WINDOW", "STATUS BAR", "PRESENCE", "TAGS", "PRIVATE NOTE", "DETAILS").
- **Terminal punctuation**: full sentences end with a period (`.`, `。`); labels, buttons, field labels, chips, tabs, column headers and tooltips have no trailing period; in-progress labels use the ellipsis glyph `…` ("Signing in…", "Checking…", "Saving…", "Searching…", "Refreshing contacts…", "Reconnecting in {seconds}s" has no ellipsis; "Connection lost. Reconnecting…" has both).
- **Quotes & apostrophes**: curly quotes only wrap user-supplied values: `Permanently delete “{name}” from your inventory?`, `Type “{phrase}” exactly to confirm.` Apostrophes are plain ASCII `'` ("Accepted {name}'s contact request", "Friends' sessions", "Don't auto-load home"). One em dash exists in the whole English file ("…folders are linked — verify the copy before deleting anything.").
- **Separators**: the middle dot ` · ` with surrounding spaces joins metadata fragments: "Session invite · {name}", "Item · {name}", "{online} online · {contacts} contacts · {requests} requests", "Updated {time}", "Downloading {filename} · {downloaded} / {total}", "↑↓ choose · Enter open · Esc close". The status bar composes the same "·" separators in code. Keyboard hints use words "Enter", "Esc", "choose", "open", "close"; arrow glyphs ↑ ↓ (not icons) and the minus sign − in "+ and − zoom · 0 resets · Esc closes".
- **Numbers, dates, units** (see also below): dates use locale-specific month names; files use binary units with a space ("1.50 MiB"); counts are bare integers; percentages use % with a space only in prose where required ("0% is fully opaque."); versions appear as "v{version}" in mods, bare "{version}" in update messages; usernames carry "@" with no space ("@mori", "Continue as @{name}").

### Terminology (canonical names)

| Use | Never / avoid | Notes |
|---|---|---|
| **Resonitex** (the app) vs **Resonite** (the game) | "the client", "Resonite X" | "`Unofficial client. Your session token is stored locally in your config directory.`" |
| **Messages** (page title) / **Conversations** (list subtitle) | "Chats" in UI (the nav label is "Messages"; internal id is chats) | Nav: Messages, Contacts, Worlds, Discover, Inventory, Mods, Activity, Server status, Settings |
| **Contacts** | "Friends" is used only in notification settings, "Online friends" status-bar count and "Friends' sessions" world category | Contact relation actions: Add, Accept, Ignore, Cancel request, Remove contact, Block, Unblock |
| **Worlds** / **Sessions** | "instances" only in the Server status stat "Instances" | "Open in Resonite", "Copy link", "Web page" |
| **Active sessions**, **Headless**, **Public/Private**, **Listed/Unlisted** | — | World card badges and filters |
| **Inventory** with **Items**, **Folders**, **Shared by {owner}**, **read only** | "files" for records | "Upload", "New folder", "Delete", "Download", "Copy link", "Open folder" |
| **Mods** / **Mod manifest** / **RML (ResoniteModLoader)** / **Harmony** | "ModLoader" alone where RML is meant | "Install", "Update", "Reinstall", "Uninstall", "Update all", "Discover installed", "Prerequisites" |
| **Activity** (feed) / **Events** (community calendar) | — | Tabs: Feed, Events; filters All, Presence, Contacts |
| **Server status** | "Status page" for the nav item (page title "Server status") | Sections: Platform/stats, Services, Incident history, Steam updates |
| **Sign in / Sign out / Signed in** | "Log in" | "Continue as @{name}", "Add another account", "Saved accounts" |
| **Panorama** | "360 viewer" | "Drag to look around" |
| **Command palette** | "Spotlight", "search box" | Placeholder: "Jump to a page, contact, world or setting…" |
| **Details** | — | Right panel toggle tooltip on Chats/Contacts |
| **Resonite record / resrec link / ressessions link** | — | "Copy link", "Open in Resonite", "Record ID" |
| **Demo data** / **DEMO** | "demo mode" in UI badges | Login/status text "Demo data" |
| **UniPocket**, **ResDex**, **Steam**, **GitHub Releases**, **Flexoki**, **CPUI** | — | Product names preserved verbatim |

*(Observed inconsistencies in the source translation file: British "colour" once in `appearance-accent-description` vs "Color theme" elsewhere; "cancelled/Cancelling…" in mods; contact/friend terminology overlap as noted. A faithful replica should keep the canonical forms above and may keep these exact strings verbatim.)*

### Button & action labels

- **Primary actions** are verb phrases: "Sign in", "Send" (icon-only paper-plane with tooltip "Send"), "Create folder", "Save profile", "Save", "Copy launch options", "Install", "Update", "Update all", "Check now", "Send test notification", "Continue as @{name}", "Open release", "Open folder", "Reload themes".
- **Secondary/neutral**: "Cancel", "Add", "Remove", "Retry", "Refresh", "Ignore", "Accept", "Message", "Block", "Unblock", "Copy ID", "Copy link", "Copy message", "Copy session link", "Reply", "Download", "Delete", "Sign out", "Back", "Use password only", "Use a two-factor code", "Show password"/"Hide password", "Search", "Upload", "Pin"/"Unpin", "Clear history".
- **Destructive** verbs are explicit: "Remove contact", "Delete", "Uninstall", "Clear history", "Sign out"; confirmations match the action ("Remove", "Clear history", "Uninstall" via popconfirm, "Delete").
- **In-progress labels** replace the label inside the button and show a spinner: "Signing in…", "Checking…", "Saving…", "Searching…", "Cancelling…", "Registering…", "Copying…", "Working…", or stage labels ("Preparing…", "Uploading…", "Reading…", "Saving…").
- **Icon-only buttons** use the action name as tooltip and accessible name: "Collapse sidebar", "Minimize", "Maximize"/"Restore", "Close", "Details", "Pin"/"Unpin", "Previous match", "Next match", "Close search", "Zoom in", "Zoom out", "Preview original image", "Copy image", "Save image", "Reply", "Download", "Copy message", "Add", "Edit", "Open folder", "Choose folder", "Auto-detect", "Previous page", "Next page", "Show password"/"Hide password".

### Empty, loading, error and success patterns

- **Empty states** are a short title plus a one-sentence body, often with a recovery hint, rendered through `ui.empty` (17px medium title, 40px muted icon tile, 11px muted description, centered, 21px padding): "No conversation selected" / "Pick a conversation on the left, or open a contact and send the first message."; "This folder is empty" / "Upload a file, create a folder, or select something else."; "Nothing found" / "Try a different term, source, or category."; "No worlds found" / "Try another category, clear the search, or refresh the list."; "No events found" / "There are no public events right now."; "No mods found" / "Try another filter or refresh the mod index."; "No favorite worlds yet" / "Open a world and use the star button to keep it here."; "No conversations yet. Open a contact and send a message." (single-string exception); "No contacts match this view."; "No messages with {name}" + "Send the first message below."
- **Loading states** pair a title and body (used in large panes) with a spinner or animated logomark: "Loading inventory" / "Fetching records from Resonite."; "Loading worlds" / "Fetching public worlds and live sessions from Resonite."; "Loading events" / "Fetching the public Resonite community calendar."; "Loading mods…" / "Fetching the Resonite Mod Manifest."; "Loading server status" / "Asking the Resonite API, status page and Steam for the latest state."; "Searching community indexes" / "Querying UniPocket and ResDex for public items."; "Loading public worlds…"; "Searching…"; "Loading audio…".
- **Error messages** state what failed and a next step: "Could not reach Resonite. Check your connection and try again.", "Could not load worlds", "Could not load events.", "Could not load public worlds.", "Community indexes are unavailable", "Could not reach the community indexes.", "Could not load mod index", "Check your network or custom manifest URL and try again.", "Could not check for updates.", "Resonite returned HTTP {status}.", "Could not save to the local database.", "The system could not open a file dialog.", "Could not save your profile."
- **Success confirmations** are short notices/toasts (sentence + period) or inline labels: "Signed in.", "Connected to Resonite.", "Note saved.", "Profile saved.", "Folder created.", "File uploaded to inventory.", "Item deleted.", "Link saved to this folder.", "Record link copied.", "Link copied.", "Added to favorites.", "Removed from favorites.", "Manifest URL saved", "Demonstration only" style notices; progress completion strings: "Installed {name} v{version}", "Updated {name} to v{version}", "Removed {name}", "Operation cancelled", "Discovered {count} installed mods".

### Numbers, dates, times, units

- **Clock**: 24-hour `HH:MM` local time everywhere (timestamps, message clock, chat header hover, status page "Updated {time}", events "HH:MM"). No AM/PM in Resonitex copy (CPUI's built-in calendar/time input may use locale defaults).
- **List timestamps** (`format::list_time_at`): today → "22:34"; yesterday → "Yesterday"; within the last 7 days → short localized weekday ("Mon"…"Sun", zh/ja equivalents); earlier this year → "6 May" (en) / "5月6日"; earlier years → "11 May 2025" / "2025年5月11日".
- **Day dividers** (`format::day_label`): "Today", "Yesterday", else full date "5 May 2025" / "2025年5月5日".
- **Relative time** (`format::ago`): "just now"; pluralized "N minute(s)/hour(s)/day(s)/week(s)/month(s)/year(s) ago" with Fluent plural categories (en one/other; zh/ja no plural variation). Used for last seen ("Last seen 3 minutes ago"), activity etc.
- **Full dates** (`format::full_date`): `%-d %B %Y` (en) e.g. "14 August 2021"; `YYYY年M月D日` (zh/ja).
- **File sizes** (`format::bytes`): binary units `B`, `KiB`, `MiB`, `GiB`, `TiB` separated by a space; <10 → 2 decimals ("1.50 MiB"), 10–99.9 → 1 decimal ("12.5 MiB"), ≥100 → integer ("512 MiB"); bytes have no decimals ("12 B"). Storage bar text "{used} of {total}" (e.g. "1.61 GiB of 5.00 GiB").
- **Large counts** (`format::number`): <1,000 raw; ≥1,000 → one-decimal "k" ("1.2k"); ≥10,000 → integer "k" ("12k"); ≥1,000,000 → one-decimal "M" ("1.5M"). Worlds/visits use their own compact formatting.
- **Pluralization** via Fluent select: e.g. `{count} conversation(s)`, `{count} cached message(s)`, "Users {count}+" minimum-user filter, "Total N sessions", "{users} players online · {sessions} sessions".
- **Version display** in status bar: "Resonitex 1.0.0-beta.3" (crate version).
- **Truncation limits**: conversation previews max 160 chars (`THREAD_PREVIEW_MAX_CHARS`), truncated with "…"; reply quotes 90 chars; message copy full; text inputs use `.max_length` where specified (TOTP 6 digits, tag/note/bio limits in state/store).

### Localization rules

- Locales: `en` (default/fallback), `zh-CN`, `ja`; detection from system locale (sys-locale) on first launch; user selection persisted per install (`prefs.language`) and applied immediately.
- All three `main.ftl` files must expose exactly the same keys (test enforced); missing keys fall back to English.
- Activity entries store the Fluent key + arguments, not rendered text, so changing language re-localizes history.
- Dates/times are composed with locale-specific patterns above; relative times and plural counts use Fluent.
- System-facing text (file dialog filter labels "Images"/"Audio"/"Select Resonite folder", notification copy, tray items "Show Resonitex"/"Quit Resonitex") is localized too; CPUI built-in strings follow the app locale.
- Never concatenate translated fragments; use Fluent variables (`{ $name }`, `{ $count }`) and full-sentence keys as done in `main.ftl`. English strings use `{ $name }` with spaces inside braces; Unicode curly quotes wrap interpolated user values.

---

## Components

Resonitex builds on **CPUI 0.5 native widgets** wherever possible (`ui.button`, `ui.text_input`, `ui.select`, `ui.segmented`, `ui.sidebar_item`, `ui.list`, `ui.breadcrumb`, `ui.description_list`, `ui.empty`, `ui.separator`, `ui.skeleton`, `ui.dialog`, `ui.alert_dialog`, `ui.popconfirm`, `ui.dropdown_menu`, `ui.context_menu`, `ui.toast`, `ui.tooltip`, `ui.hover_card`, `ui.progress`, `ui.slider`, `ui.switch`), styled by the theme tokens in `Colors`, `Typography`, `Shapes` and `Motion`. Resonitex's theme overrides CPUI's defaults as follows: `font_size = 13.0` (so `font_size_sm = 11`, `font_size_heading = 17`, `font_size_title = 22`), `radius_sm = 4`, `radius = 6`, `radius_lg = 10`, `control_height_sm = 28`, `control_height = 32`, `control_height_lg = 36`, `row_height = 32`, `spacing = 7`, `motion = 0.14`, all `motion_effects` on, `disabled_opacity = 0.5`. Component specs below describe the rendered result with those overrides; where a spec says "CPUI default" it is already adjusted to these values.

### State vocabulary (applies to every interactive control)

| State | Treatment |
|---|---|
| Normal | Base surface/background + 1px border where applicable. |
| Hover | Neutral controls: background blends to `muted` (or variant hover colour) over 0.14 s ease-out; bordered inputs: border blends `border → border_strong`; accent/primary/danger buttons: blend to their `-hover` colour. |
| Pressed | Background blends to `secondary` (neutral) / `accent_active` / `danger_active`; rows and ghost buttons use `muted.mix(foreground, 0.06)`; no scale/shrink. |
| Focus (keyboard) | 3px focus ring in `ring` (= accent, full alpha in Resonitex) with the control's corner radius, drawn inside the border when clipped by window/scroll edges; ring fades in/out over 0.14 s. Pointer focus does not show the ring. Focused controls respond to Space/Enter (activate), arrows (navigation/value), Home/End. |
| Selected | Neutral selection uses `muted` fill (nav rows, palette rows, sidebar items); accent selection uses accent tint (conversation row accent 13%, selected card surface mixed 7% + 1px accent border, selected segment card = surface + small shadow). |
| Disabled | Whole control/subtree at opacity 0.5, no pointer/keyboard interaction. Buttons may set `focusable_when_disabled(true)` to stay in the Tab order and show a tooltip/aria description explaining why (used for disabled delete/migration/join buttons). |
| Loading | Button shows a spinner (8 spokes, 1 turn/s) in place of its icon/leading edge, text stays (e.g., "Signing in…"), clicks ignored; not additionally dimmed. |

### Buttons

CPUI `ui.button(label)`; default variant **Secondary**, default size **Medium**. Variants: Primary (accent fill, `accent_foreground` text), Secondary (neutral fill `secondary`, `secondary_foreground` text), Outline (`surface` fill, 1px `border_strong`, `foreground` text; hover `muted`, pressed `muted.mix(foreground,0.06)`), Ghost (transparent; hover `muted`, pressed muted mixed 6% foreground), Danger (`danger` fill, `danger_foreground` text), Link (transparent, accent text blending toward `accent_hover` on hover, horizontal padding only 2px). Variants chain `.primary() .outline() .ghost() .danger() .link()`.

- **Sizes**: Small — height **28px**, horizontal padding **10px**, font **11px** (chat find controls, Copy ID, Sign out, popconfirm buttons, profile save). Medium — height **32px**, padding **14px**, font **13px** (default; login Sign in, dialogs, inventory/mod actions). Large — height **36px**, padding **18px**, font **14px**. Radius **6px**. Icon size = font + 2 (13/15/16px), gap 6px beside the label. `.icon_only()` makes a square button (height × height) with zero padding and no label; it **must** have a tooltip (debug-asserted) and keeps the label as accessible name. `.w_fill()` stretches. `.loading(bool)` swaps in a spinner and disables.
- **Icon buttons in Resonitex**: `icon_button(ui, name, label)` = ghost, icon-only, tooltip = accessible label, 32px hit; `icon_button_small` = ghost, small, icon-only, 28px hit. Used for: title-bar window controls and panel toggle, chat header Pin/Details, chat find prev/next/close, refresh icon on page headers, settings row folder/external icons, image preview zoom/original/save/close, mods detail close, palette and more. Close icon `X`; minimize `Minus`; maximize/restore `WindowMaximize`/`WindowRestore`.
- **Copy button**: CPUI `ui.copy_button(text).small()` (ghost, 28px, `Copy` icon, tooltip "Copy" → "Copied" for 2 s, icon becomes Check); Resonitex overrides the aria-label with "Copy message" / "Copy ID" where appropriate. In mod artifact rows and chat item cards it is the primary copy affordance.
- **Repeat on hold**: only CPUI number-input steppers (400ms delay, then 80ms).
- **Never** use the primary variant twice in one card/screen for competing actions; the single accent-filled button marks the main outcome. Destructive confirmation uses Danger.

### Text inputs, text areas and fields

- **TextInput** (`ui.text_input(&mut String)`): framed single-line field, height **32px** (Small 28, Large 36), horizontal padding **10px** (Small 7.14, Large 12.86 — CPUI's `Size::padding × 10/14` at spacing 7), radius **6px**, background `surface`, 1px `border`, text 13px `foreground`, placeholder `muted_foreground`. Hover border `border_strong`; keyboard focus border `accent` + 3px `ring` (accent); invalid/error border `danger` + danger ring. Caret 2px accent; selection background `selection` (accent 24% dark / 22% light); native editing keys, context menu Cut/Copy/Paste/Select All localized by CPUI locale. Placeholder shows while empty; `.reject_multiline_paste()` strips newlines on paste (every single-line input in Resonitex). `.multiline(3)` grows to 3 rows, wraps, scrolls beyond `max_rows`. `.password()` masks; Resonitex draws its own eye toggle (ghost small icon-only `Eye`/`EyeOff` button with tooltip "Show password"/"Hide password") inside a custom field row (see Login). `.max_length(6)` (TOTP), `.autofocus()`, `.bare()`/`.unframed()` (no frame, used inside the composer and password field wrapper).
- **Field** (`ui.field(label)`): column, gap **6px** (spacing 0.75), label **medium 13px `foreground`**, optional muted description 11px, optional danger error text 11px below; when `.error(text)` is set the field's control draws an invalid frame (`danger` border + danger focus ring) and the error is announced. `.required()` adds a danger asterisk. `.when_some(err, ...)` pattern is used on Login fields. Clicking the label focuses the control.
- **Login password special case**: a custom row 32px high, px 8, gap 4, radius 6, `surface` bg, 1px border; hover/focus-within update border/ring manually (danger when invalid); the unframed password input fills it and the eye toggle sits at the end.
- **Composer input**: unframed text input inside the composer card (see Chats page), 13.4px font, 18px line height; placeholder "Write a message".

### Select, Combobox, Segmented, Tabs

- **Select** (`ui.select(&mut value, &options)`): field like a button with height **32px**, horizontal padding **12px** (Size padding × 12/14), radius 6, `surface` bg, 1px border; hover border-strong, open/focus accent border + ring; value text 13px foreground; trailing 10×6px chevron (1.5px strokes, `muted_foreground`); optional clear ×. Opens a floating **panel** below the field (4px gap, panel style: `surface` bg, 1px border, radius 6, shadow 16/4) with a scrollable option list (max height 240px scaled, 4px inner padding, 32px rows). Option rows: text 13px foreground, 8px left padding, radius 4; the active (keyboard/hover) option is marked by a sliding `muted` indicator that moves over 0.233s; the selected option carries a 10×8px accent check mark. Disabled options dimmed 0.5 and skipped. Select navigates by arrows, Home/End, Enter, Escape, click. Used for Settings → Appearance → Color theme (width 240px) and Mods version selector.
- **Combobox / MultiCombobox** (`ui.combobox`): same field frame (height 32, px 12, radius 6) with text filter input; multi-select chips inside the field: height `field−6`, bg `muted`, radius 4, text 12px, trailing 12px × clear; chips wrap and field height eases over 0.233s; popup list same as Select (32px rows, sliding indicator, check on selected, "No results" muted row when empty).
- **Segmented** (`ui.segmented(&mut value)`, small in settings): height **28px**, outer `muted` background, radius **6px**, inner padding **3px**, gap 2px; selected segment is a `surface` card, radius **4px**, with a small shadow and text `foreground`; unselected text `muted_foreground`; hover lightens text; the selected card **slides** between segments over 0.233s. Used for: appearance mode (System/Light/Dark), language (System/English/中文/日本語), close action (Quit/Close to tray), window frame (Follow desktop/App frame/System decorations), friends threshold (Looking to socialize/Online/Away/Busy), Activity tabs (Feed/Events), Activity filters (All/Presence/Contacts), Discover sources (All sources/UniPocket/ResDex). Each has an aria-label.
- **Tabs** (`ui.tabs`): pill variant height 32px, `muted` bg, radius 6, inner padding 3px, sliding selected `surface` card radius 4 with 4/1 shadow; line variant 2px selected underline radius 1 in `foreground`. Not used for primary navigation in Resonitex (the rail and sidebar items are used instead).

### Checkbox, Radio, Switch, Slider, Progress

- **Checkbox** (`ui.checkbox(&mut bool, label)`): box = `font_size + 2 = 15px` square, radius **4px**, label 13px foreground, gap 8px; checked box fills accent, inner surface, and an accent_foreground 1.8px check stroke; unchecked shows a 1px border rim in `border_strong` (blending to muted foreground on hover); indeterminate shows a 1.8px dash. State transitions animate over 0.14s. Clicking the label toggles; Space/Enter toggle. `.label_left()` puts the label first and pushes the box right when `.w_fill()`.
- **Radio** (`ui.radio`): circle = 15px diameter, radius full, same rim/fill logic as checkbox; inner dot diameter 38% of box, accent_foreground colour; groups gap 16px horizontal (wrapping) or 8px vertical.
- **Switch** (`ui.switch(&mut bool, label)`): track **36 × 20px**, radius full; off track = `border_strong` mixed 30% toward muted foreground on hover; on track = accent (hover `accent_hover`); thumb diameter 16px (10% inset each side), colour `switch_thumb_off` (white) when off blending to `accent_foreground` when on; thumb translates across 16px and stretches horizontally by up to 4px while pressed; subtle knob shadow blur 2px, y-offset 1px, black 18%; label gap 8px, label 13px foreground; focus ring around the track; on/hover/press animate 0.14s. Small `.small()` = 28×16. In Settings → Notifications each row uses a label-less switch with aria-label + aria-description. `switch_row` helper = `ui.switch(value, label).label_left().w_fill()`.
- **Slider** (`ui.slider(&mut value, range)`): height 16px hit/track area; track 6px high, radius 3, colour `muted`; filled portion accent; thumb **16px circle** accent with a 6px `surface` inner core (rim 3px, thins to 2px on hover) and a 22px focus halo `ring`; value bubble (tooltip style) appears above the thumb on hover/drag/focus; keyboard arrows/Home/End; `.step(0.01)` for opacity sliders. Used only in Settings → Appearance for the two transparency sliders (value = 1 − opacity, readout "0%"…"100%" in a 40px-wide 11px muted label).
- **Progress** (`ui.progress(Option<f64>)`): bar height **6px**, rounded pill (`h/2`), track `muted`, fill `accent` (tone Danger → `danger`); `None` shows an indeterminate 40%-wide segment crossing in 1.5 s; known fractions ease over 0.14s. Used: status bar storage 72px wide (Danger tone when ≥90% full), settings migration progress, mods install progress, upload progress strip. **ProgressRing** exists in CPUI but is not used by Resonitex.

### Badges, pills, chips, key caps

- **Badge** (`ui.badge(text)`): pill radius 9999, padding px 8 / py 2, gap 4, font **11px** (CPUI `font_size_sm`), optional leading icon 12px. Tones: **Neutral** = bg `muted`, text `foreground` (e.g., "DEMO" badge in chat header and account row); **Warning** = bg warning at 16% alpha (opaque equivalent over background: dark #3a291d, light #f4e1cd), text readable warning (#d8834a dark / #9a4514 light) — used for unread counts in the rail and conversation list; **Accent** (accent tint 14%, readable accent text); **Success**/**Danger** tinted 14% with readable text; closable badges add a tiny circle × at the right (not used in app). Badges are non-interactive; unread counts are `min(99)` and never show "99+".
- **Tags/chips** (contact tags in Contacts): pill chip radius full, bg `muted`, text 11–12px foreground, padding ~3px 8px, with a trailing × icon-button (ghost tiny, label "Remove ...") to delete a tag; add-tag row uses an input (height 32) + small "Add" button.
- **Status pills** (Mods): small pill labels ("Installed", "Update available", "Not installed", "Unrecognized", "Deprecated") using CPUI badge tones; inline beside the mod title (see Mods page).
- **Kbd** (`ui.kbd(key)`): key cap height 19px (`font_size_sm + 8`), min-width 19px (square for single glyph), px 5, centered, bg `muted`, radius 4, text 11px medium `muted_foreground`. Used in the command palette footer chips (↑, ↓, Enter, Esc) and palette shortcut hint.

### Avatars, presence dots, hover cards

- **Avatars**: circular (`rounded 999`), sizes used: 28 (chat author gutter, collapsed footer, chat list placeholder), 36 (conversation rows, chat header, account footer expanded), 44 (settings account identity), 62 (contact detail header). Image covers the circle (center-cropped, 1px antialiased edge). Fallback: flat circle tinted by `avatar_tint(id)` = palette background mixed 35% (dark) / 22% (light) toward a hue picked by hashing the id (bytes folded `sum = sum*31 + byte`) over [blue, orange, yellow, green, cyan, purple, red, red]; initial(s) drawn in `foreground`, font size `0.4 × avatar size`, weight 500: first characters of the first two words (uppercased), or last two characters for CJK/Hangul names, first char otherwise; empty display name falls back to username, then "?". Avatar is `Role::Image` with the full display name (plain text) as accessible label.
- **Presence dot** on avatar: bottom-right, diameter `clamp(size × 0.3, 8, 16)` (28→8.4px, 36→10.8px, 44→13.2px, 62→16px), colour = presence colour (offline/invisible `TEXT_FAINT` resolved dark #62605c / light #a1a098; online green; away yellow; busy red; looking to socialize blue), ring 2px in `t.background` (2.5px when avatar ≥48px). Inline status dots elsewhere are 6×6 circles (chat header, contact panel) or 5–8px (account footer status). Presence labels: "Online", "Offline", "Away", "Busy", "Looking to socialize", "Invisible", "In {name}" / "In a session", "Last seen {relative}".
- **Avatar hover card**: after 500 ms hover (immediate on keyboard focus), a CPUI hover card (panel padding 14, gap 8, radius 10, `surface`, border, shadow 16/4) shows: display name (13px semibold), `@username` (11px muted), and a status row (6px dot + 11px muted status) if status non-empty; max width 240px; hidden entirely if all fields empty.

### Tooltips

`tooltip(text)` attaches to controls; appears on pointer rest after **100 ms** (or immediately for 500 ms after any tooltip was shown), immediately on keyboard focus, hides on Escape/click/activation or when a popup opens. Style: max-width 320px, padding x8/y4, bg `tooltip` (dark #3c3b39, light #100f0f), radius 4, text **11px** `tooltip_foreground`; optional shortcut appended after text in 11px at 60% alpha; no shadow/border. Every icon-only button in the app has a tooltip equal to its accessible label; disabled-reasons are exposed via tooltips on focusable-disabled buttons.

### Menus: dropdown, context, menu items

- Panel: `surface` background, 1px border, radius **6px**, padding **4px**, min-width **192px**, shadow 16/4, fade/scale in over 0.14s. Menu rows: min-height **32px**, horizontal padding 8px, gap 8px, radius 4px, text 13px foreground, optional 15px leading icon, optional description line 11px muted below the title, optional trailing shortcut 11px muted, optional submenu chevron (10px), optional check mark 10×8px accent (checked items keep the menu open by default). Hover/keyboard focus is shown by a single sliding `muted` indicator behind the active row (0.233s). Separator: 1px line `border` with 4px vertical padding. Group label: 11px medium `muted_foreground`, px 8, pt 6, pb 4. Danger items use `danger` text/icon.
- **Dropdown menu** (`ui.dropdown_menu(&trigger)`): anchored below the trigger (4px gap), opens on press, Up/Down navigate, Enter activates, Escape/outside click closes; used for the account footer menu (switch account list with checked active account, presence statuses with checked current, separator, "Add account…", "Copy user ID", "Sign out").
- **Context menu** (`ui.context_menu(&target)`): right-click targets; at pointer; used on chat messages (Copy message, Reply).

### Dialogs, alert dialogs, popconfirm

- **Dialog** (`ui.dialog(key)`): modal over the window with a `scrim` backdrop (black 68% dark / 32% light) and a centered panel: width **512px** default (min with window − 32px), padding **20px**, gap **16px**, radius **10px**, `surface`, 1px border, shadow 40/16 with doubled shadow alpha, rises 8px while fading in over 0.233s. Header title ~15px semibold (CPUI averages body/heading), optional muted description; content scrolls if taller than window. Escape or scrim click dismisses (only via `dialog_dismissed`); focus is trapped and restored; role Dialog modal. Resonitex dialogs: Add contact, New folder, Delete item (record/folder, with DELETE input), Confirm migration (with progress + typed phrase). Buttons right-aligned, gap 8px: Cancel = outline or ghost small/medium; confirm = primary or danger.
- **AlertDialog** (`ui.alert_dialog(key, title)`): width **420px**, same panel styling; title semibold, muted description, buttons right-aligned (Cancel outline, Confirm primary/danger; Medium 32px). Initial focus: Confirm normally, Cancel when danger; scrim click does **not** dismiss; Escape cancels. Used for Remove contact and Clear message history (both danger, confirm labels "Remove" / "Clear history").
- **Popconfirm** (`ui.popconfirm(&trigger, title)`): anchored popover panel width **260px** with title (medium 13px), optional description 11px muted, buttons right-aligned: Cancel outline Small (28px), Confirm primary/danger Small; initial focus Cancel when danger; click outside/Escape cancels. Used in Mods details for Uninstall confirmation. No scrim.
- **Popover / HoverCard**: generic CPUI popover panel padding 14px, gap 12px, radius 10, shadow 16/4 (used by hover cards).

### Toasts, alerts, banners, empty states

- **Toast** (`ui.toast(text)`): framework-managed bottom-right stack inset left/right 12px, top 12px, bottom 32px, width **360px** (or window-limited), panel padding 12px, gap 12px, radius **10px**, `surface`, 1px border, shadow 16/4; text 13px foreground, optional description 11px muted, optional leading tone icon 16px; Neutral has no icon, Danger shows the error icon and is announced assertively; fade/slide in over 0.233s; auto-dismiss after **4s** (8s with action); up to **3** visible stacked (older peek 10px behind, inset 12px each side); hover/focus pauses timers; Escape closes focused toast; close button 18px circle top-right with 10px ×, oriented on the border. Resonitex uses toasts for banners/notices: info toasts for successes (e.g., "Signed in.", "Note saved.", "Record link copied.", "Link copied.", "Profile saved.", "Switched to @name"), `.danger()` for errors ("Could not reach Resonite. Check your connection and try again.", "Could not save to the local database.", "The selected theme is missing or invalid; switched back to Flexoki."). The app's own `banner` state maps to a toast at the bottom; `BannerTone::Error` → danger, Info → default.
- **Alert** (`ui.alert(text)`, inline): full-width row, items-start, px 12, py 10, gap 10, radius **6px**, background = tone tint (Neutral: `muted`; Accent/Success/Danger 14% mix, Warning 16%), text/icon = tone's readable foreground, leading 16px icon aligned to first line (Neutral/Accent Info, Success Success, Warning Warning, Danger Error); optional bold title above body; optional closable ghost small ×. Used inline on Login for general sign-in errors (`.danger()`).
- **Empty** (`ui.empty(title)`): fills & centers its parent, padding 21px, inner column max width 400px centered: optional 40×40 rounded-10 icon tile in muted (icon 22px; tone colour if tone set), 16px gap, title **17px** medium foreground centered, 6px gap, description **11px** muted centered, optional 24px gap + action row gap 8px. Used for every "no selection / no results / no data" state; no illustration or CTA unless noted.

### Skeleton, spinner, loading logomark

- **Skeleton** (`ui.skeleton()`): `w_fill`, one line tall (glyph height), radius 6, colour = secondary at 75% ± 25% alpha pulsing in a 2s cosine cycle. Used inside media card frames while a thumbnail loads; static if motion off.
- **Spinner** (`ui.spinner().size(n)`): 8 spokes, 1 turn/second (spoke step every 125 ms), default 16px, colour `muted_foreground`; spokes alpha 1 → 0.15 around the ring. Used in buttons (`.loading`) and beside in-flight search/list states.
- **Loading logomark** (`loading_logo(ui, size)`): the six-petal Resonitex mark painted as a custom area (vector paths from `RSN_Logomark_White.svg`, 1080×1080 view box, 96% fit); petals ordered clockwise; alpha wave `0.18 + 0.82 × wave^1.35` travelling around petals over **1.25 s**; colour = theme foreground; sizes seen: 56px (large pane loading, e.g. Status, Worlds), 64px (tests); pauses when window unfocused/minimized; static when motion off; only the logo square is damaged each frame.

### Separators, breadcrumb, description list

- **Separator** (`ui.separator()`): 1px full-width line in `border`. Vertical variant 1px × fill. No decorative rules.
- **Breadcrumb** (`ui.breadcrumb()`): row that wraps; gap 4px; items 24px high, px 2, gap 6, radius 4; crumb text **11px**; separator = 12px ChevronRight in `muted_foreground`; link crumbs `muted_foreground` (hover blends to foreground) and are focusable buttons; current crumb `foreground` not clickable (aria-current=page). Used in Inventory for folder paths (trailing crumbs truncate with ellipsis at narrow widths).
- **DescriptionList** (`ui.description_list()`): vertical gap 12px; items in a two-column pair layout when wide, stacking when narrow; label = **medium 13px `muted_foreground`**, value = 13px `foreground` (wraps). Used for detail metadata in contact details, inventory panel, world details, mod details, settings etc. (Applications often build equivalent custom rows with 11px labels and 13px values in two-column grids; keep label muted, value foreground.)

### Scrollbars

CPUI scroll areas: thumb width **6px**, expands to **10px** while hovered/dragged, inset 2px from the edge, min thumb length 24px, radius = half width, colour = `foreground` at 30% alpha idle / 50% while wide, hiding 600ms after the last scroll. Scroll gutter reserves **14px** on virtualized lists (`.scrollbar_gutter()`); scrollbars appear on hover/scroll (`Scrollbar::Auto`), never permanently. Pages use `ui.scroll()` for detail/settings panels and `ui.list(...)` for rows/cards.

### Media cards, thumbnails, placeholder states

- **Card shell** (`card_shell`): column, `w_fill`, radius **12px**, padding **4px**, background `surface` (selected: `surface` mixed 7% accent), 1px border `border` (selected: `accent`), hover bg `muted`, pressed bg `secondary`. Content inside has 4px inset.
- **Inner media frame** (`card_media`): fixed **16:9** aspect, radius **8px**, background `background`, 1px border, overflow hidden; image drawn cover-cropped (center) fading in over 0.14 s when loaded; while loading a full-frame skeleton; placeholder icons on the plain `background`. Card titles sit below the frame inside the shell (body text, 1–2 lines) with muted metadata (11–12px).
- **Placeholder states** (Worlds/Discover/session thumbnails, inventory images): neutral placeholder shows a centered muted icon (e.g., Globe/Image/Package) on the card background — meaning "no thumbnail published"; **red alert placeholder** (danger icon / danger border or tint per page spec) means a thumbnail URL existed but failed after retries. Inventory image thumbnails: contain-fit, 0.84 padding, 512px source cap, CatmullRom resampling.
- **Folder tile** (Inventory): same width as item cards, half height, radius 10px, folder-specific colours: own = yellow-tinted (`folder.dark.own-bg #352e19`, border `#604e18`, hover `#403619`, fg `#d0a215`; light `#f0e6c5`/`#dac684`/`#e8daad`/`#ad8301`); other/links = blue-tinted (`#212a31`/`#2b4358`/`#24303b`/`#4385be`; light `#d7e0e3`/`#9bb5cf`/`#c1d0db`/`#205ea6`); public shared folders add an 8px cyan corner mark (`#3aa99f`/`#24837b`) at the top-right; label colours: foreground on dark, light own `#47380a`, light other `#162b44`. Folder name 12–13px with folder icon.

### Message bubbles (Chats)

- **Text bubble**: radius **12px** (shared `MESSAGE_CARD_RADIUS = 12.0` with invite/Voice/Object/meta cards — all message surfaces are unified at 12px), padding **9px vertical / 12px horizontal**, border 1px `border` (active find match: `accent`), background **`surface`** for incoming and **`muted`** for outgoing, text 13.2px / line-height 19.5px in `foreground`; selectable. Rich text Message mode applies inline bold/italic/underline/strike, colours, alpha, mark, and uniform size scaling (80–140% or 10–22px).
- **Author gutter**: incoming first-of-group = 28px avatar (no presence dot) at left; grouped rows show a 28px invisible spacer; outgoing rows have a spacer on the left. Gap 9px between gutter/bubble/actions. Header above first-of-group: display name (incoming only) + clock, 10.5px muted; grouped rows omit header. Row top margin 4px grouped / 12px new group; grouping threshold 300 s and same day.
- **Max widths**: message bubble column max 560px hard cap, computed from pane width minus avatar/action reserve; the message list column max **820px** centered; hover action rail 56px wide (two 28px slots) with 9px gap, reserved in layout; outgoing bubbles right-aligned.
- **Delivery row**: 10.5px label under the last outgoing bubble (and any non-Sent outgoing): "Sending…" muted, "Sent" muted, "Read" accent, "Not delivered" danger + inline `Retry` link small button (accent text). Status row right-aligned with bubble edge.
- **Day divider**: full-width row py 9, gap 10: left/right 1px `border` lines, centered label 10.5px muted ("Today", "Yesterday", or date).
- **Session invite card**: max width 326px (or column max), padding 12, gap 8, radius 12, `surface`, 1px border (accent when match); header row: 12px Globe icon accent + "SESSION INVITE" 10.5px accent; title 13.5px semibold; description 12.2px muted-82% in emphasis mode; meta 10.5px muted "@host · active/max · access"; "Copy session link" link button (small 28px, accent).
- **Voice bubble**: row, padding 8, gap 10, radius 12, items-center, `surface`; play/pause/reload ghost small icon button 28px; 8-bar waveform: each bar 2px wide, radius 1, heights [6,10,15,9,13,7,11,5], gap 2, accent when playing/paused else muted foreground 55%; title 12.2px medium; detail 10.5px muted ("Voice message" / "Loading audio…" / "MM:SS"); error line 10.5px danger.
- **Object card**: column, width image-derived 160–300px (clamped), radius 12, `surface`, border; thumbnail block height ≤300px (min 80), background `muted`, hover opacity .92, pressed .82, cursor zoom-in, opens image preview; placeholder row 76px tall with 36px package icon; footer padding 10 gap 2: title 12.2px medium message-mode rtf, meta 10.5px muted "Type · size", trailing small copy button.
- **Meta bubble**: row, padding 10, gap 8, radius 12, `surface`, border, leading 14px muted icon, title 12.2px medium: "Asked to join" (user-plus), "Credit transfer" (check), "Unsupported message" (alert).
- **Hover action rail**: visible when pointer is over bubble rect + 65px reserve; two ghost small 28px buttons right of bubble aligned to bottom: Copy (or Download for objects) and Reply; right-click opens context menu with "Copy message" and "Reply".

### Splitter / resize divider

Between the list pane and the main pane on Chats and Contacts: a **6px** full-height column with a focusable canvas; invisible at rest, draws a **4px wide** vertical accent strip centered with radius 2 at alpha **0.5** on hover/focus and **0.75** while pressed; cursor ResizeHorizontal; drag width clamped **220–460px** with grab offset preserved; keyboard Left/Right ±12px, Home=220, End=460; aria role Splitter, label "Resize conversation list", value current rounded width, range (220,460). Same accent-strip language as the sidebar toggle handle with system decorations.

### Window chrome, title bar, status bar

- **Custom title bar**: 40px high, px 8, gap 4, items center, opacity 0.72 unfocused; left: 32px ghost icon-only `Sidebar` panel toggle (tooltip "Collapse sidebar"), page title 12.5px medium muted truncate; right: minimize, maximize/restore, close ghost icon-only buttons 32px with tooltips "Minimize"/"Maximize"/"Restore"/"Close", `tab_stop(false)`, `maximize_button()` on maximize/restore; full strip `drag_window()`. Window buttons are 36px wide (CPUI window button width) × 32px high.
- **System-decoration handle**: 4px wide × full height column (1px side margins), radius 2, hover accent 50%, pressed accent 75%, cursor pointer, toggles sidebar.
- **Status bar**: 26px high, px 14, gap 7, text 11px muted tabular; dot 6px; separators "·"; username in foreground; 12px users icon; 72px storage bar (danger ≥90%); right-aligned version string.

### Image preview overlay (Chats)

Full-window custom overlay above panes/dialogs: scrim `t.scrim`; top toolbar area 56px: title/name left (plain title, 13px medium), zoom controls right (ghost small icon-only "Zoom out"/"Zoom in", "Preview original image", "Save image", close × with tooltip); image fitted centered inside 24px margins below toolbar, zoom range 0.25×–16× relative to fit; 1.25× per button/key step, wheel 200px doubles/halves; keys: +/− zoom, 0 reset, Esc close. Loading original state shows spinner + "Loading original image…"; failure shows "Could not load the original image".

### Drag-and-drop overlay (Chats)

When files hover over the window with an open conversation: full overlay with accent tint 6% over the whole area; centered dashed card: padding 14px / px 20px, gap 8px, radius 12px, `surface` bg, **1px dashed accent border**, 16px paperclip icon accent, text "Drop files here to attach" at 12.2px medium foreground. Accepts only supported media extensions; takes the first matching file.

### Rich-text rendering component

See `## Rich Text Rendering Policy`: Plain mode strips all tags; Emphasis keeps bold/italic/underline/strike/case; Message adds colour/alpha/mark/size (uniform clamp). The rendered run tree uses CPUI `RichText` spans; selectable when requested. Base colours resolve through the active theme so light/dark stay legible.

### Scrollable media/filters & miscellaneous

- **Vertical panes scroll** via `ui.scroll()` with auto scrollbars; **virtualized card/row lists** via `ui.list(n)` with estimated row heights (threads 64px, messages 72px, palette 42px, worlds/discover 132px, mods 76px, activity 48px) and `row_key` to preserve scroll on insert; `.stick_to_end()` on messages.
- **Tooltip-style value bubbles**, **context menus**, **popovers** follow CPUI panel geometry (padding 4 for menus, 14 for popovers, radius 6/10, shadow 16/4, panel surface/border).
- **Skeleton tiles**, **status dots**, **progress bars**, **switch rows**, **kbd chips**, **tags**, **statistic blocks**: as specified above and in the page specs.

### Component tokens (YAML)

Token note: the entries below describe the **dark** appearance of the default Flexoki palette; light counterparts use the `-light` suffix where listed or the `colors.light.*` group. Padding for two-axis spacing uses the dominant horizontal inset; prose above gives exact vertical/horizontal values. Component tokens reference the semantic tokens declared in `Colors`, `Typography` and `Shapes`; do not introduce hex literals in components.

```yaml
components:
  button-primary:
    backgroundColor: "{colors.dark.accent}"
    textColor: "{colors.dark.accent-foreground}"
    typography: "{typography.button}"
    rounded: "{rounded.md}"
    padding: 14px
    height: 32px
  button-primary-hover:
    backgroundColor: "{colors.dark.accent-hover}"
    textColor: "{colors.dark.accent-foreground}"
    rounded: "{rounded.md}"
    height: 32px
  button-primary-active:
    backgroundColor: "{colors.dark.accent-active}"
    textColor: "{colors.dark.accent-foreground}"
    rounded: "{rounded.md}"
    height: 32px
  button-primary-light:
    backgroundColor: "{colors.light.accent}"
    textColor: "{colors.light.accent-foreground}"
    typography: "{typography.button}"
    rounded: "{rounded.md}"
    padding: 14px
    height: 32px
  button-primary-light-hover:
    backgroundColor: "{colors.light.accent-hover}"
    textColor: "{colors.light.accent-foreground}"
    rounded: "{rounded.md}"
    height: 32px
  button-primary-light-active:
    backgroundColor: "{colors.light.accent-active}"
    textColor: "{colors.light.accent-foreground}"
    rounded: "{rounded.md}"
    height: 32px
  button-secondary:
    backgroundColor: "{colors.secondary}"
    textColor: "{colors.dark.foreground}"
    typography: "{typography.button}"
    rounded: "{rounded.md}"
    padding: 14px
    height: 32px
  button-secondary-light:
    backgroundColor: "{colors.light.muted}"
    textColor: "{colors.light.foreground}"
    typography: "{typography.button}"
    rounded: "{rounded.md}"
    padding: 14px
    height: 32px
  button-outline:
    backgroundColor: "{colors.dark.surface}"
    textColor: "{colors.dark.foreground}"
    typography: "{typography.button}"
    rounded: "{rounded.md}"
    padding: 14px
    height: 32px
  button-outline-light:
    backgroundColor: "{colors.light.surface}"
    textColor: "{colors.light.foreground}"
    typography: "{typography.button}"
    rounded: "{rounded.md}"
    padding: 14px
    height: 32px
  button-ghost:
    backgroundColor: "{colors.dark.surface}"
    textColor: "{colors.dark.foreground}"
    typography: "{typography.button}"
    rounded: "{rounded.md}"
    padding: 14px
    height: 32px
  button-danger:
    backgroundColor: "{colors.dark.danger}"
    textColor: "{colors.dark.danger-foreground}"
    typography: "{typography.button}"
    rounded: "{rounded.md}"
    padding: 14px
    height: 32px
  button-danger-hover:
    backgroundColor: "{colors.dark.danger-hover}"
    textColor: "{colors.dark.danger-foreground}"
    rounded: "{rounded.md}"
    height: 32px
  button-danger-active:
    backgroundColor: "{colors.dark.danger-active}"
    textColor: "{colors.dark.danger-foreground}"
    rounded: "{rounded.md}"
    height: 32px
  button-danger-light:
    backgroundColor: "{colors.light.danger}"
    textColor: "{colors.light.danger-foreground}"
    typography: "{typography.button}"
    rounded: "{rounded.md}"
    padding: 14px
    height: 32px
  button-link:
    backgroundColor: "{colors.dark.background}"
    textColor: "{colors.dark.accent}"
    typography: "{typography.control-sm}"
    rounded: "{rounded.md}"
    padding: 2px
    height: 28px
  button-small:
    typography: "{typography.control-sm}"
    rounded: "{rounded.md}"
    padding: 10px
    height: 28px
  button-large:
    typography: "{typography.control-lg}"
    rounded: "{rounded.md}"
    padding: 18px
    height: 36px
  button-icon:
    backgroundColor: "{colors.dark.surface}"
    textColor: "{colors.dark.foreground}"
    rounded: "{rounded.md}"
    width: 32px
    height: 32px
  button-icon-small:
    backgroundColor: "{colors.dark.surface}"
    textColor: "{colors.dark.muted-foreground}"
    rounded: "{rounded.md}"
    width: 28px
    height: 28px
  input:
    backgroundColor: "{colors.dark.surface}"
    textColor: "{colors.dark.foreground}"
    typography: "{typography.control}"
    rounded: "{rounded.md}"
    padding: 10px
    height: 32px
  input-light:
    backgroundColor: "{colors.light.surface}"
    textColor: "{colors.light.foreground}"
    typography: "{typography.control}"
    rounded: "{rounded.md}"
    padding: 10px
    height: 32px
  input-focused:
    backgroundColor: "{colors.dark.surface}"
    textColor: "{colors.dark.foreground}"
    rounded: "{rounded.md}"
    height: 32px
  textarea:
    backgroundColor: "{colors.dark.surface}"
    textColor: "{colors.dark.foreground}"
    typography: "{typography.body}"
    rounded: "{rounded.md}"
    padding: 10px
  select:
    backgroundColor: "{colors.dark.surface}"
    textColor: "{colors.dark.foreground}"
    typography: "{typography.control}"
    rounded: "{rounded.md}"
    padding: 12px
    height: 32px
  select-light:
    backgroundColor: "{colors.light.surface}"
    textColor: "{colors.light.foreground}"
    typography: "{typography.control}"
    rounded: "{rounded.md}"
    padding: 12px
    height: 32px
  segmented:
    backgroundColor: "{colors.dark.muted}"
    textColor: "{colors.dark.muted-foreground}"
    typography: "{typography.control-sm}"
    rounded: "{rounded.md}"
    padding: 3px
    height: 28px
  segmented-light:
    backgroundColor: "{colors.light.muted}"
    textColor: "{colors.light.muted-foreground}"
    typography: "{typography.control-sm}"
    rounded: "{rounded.md}"
    padding: 3px
    height: 28px
  segmented-selected:
    backgroundColor: "{colors.dark.surface}"
    textColor: "{colors.dark.foreground}"
    typography: "{typography.control-sm}"
    rounded: "{rounded.sm}"
    height: 28px
  segmented-selected-light:
    backgroundColor: "{colors.light.surface}"
    textColor: "{colors.light.foreground}"
    typography: "{typography.control-sm}"
    rounded: "{rounded.sm}"
    height: 28px
  sidebar-item:
    backgroundColor: "{colors.dark.muted}"
    textColor: "{colors.dark.muted-foreground}"
    typography: "{typography.control}"
    rounded: "{rounded.sm}"
    padding: 8px
    height: 32px
  sidebar-item-selected:
    backgroundColor: "{colors.dark.muted}"
    textColor: "{colors.dark.foreground}"
    typography: "{typography.control}"
    rounded: "{rounded.sm}"
    padding: 8px
    height: 32px
  nav-item:
    backgroundColor: "{colors.dark.background}"
    textColor: "{colors.dark.muted-foreground}"
    typography: "{typography.body-sm}"
    rounded: "{rounded.md}"
    padding: 8px
    height: 34px
  nav-item-active:
    backgroundColor: "{colors.dark.muted}"
    textColor: "{colors.dark.foreground}"
    typography: "{typography.body-sm}"
    rounded: "{rounded.md}"
    padding: 8px
    height: 34px
  list-row:
    backgroundColor: "{colors.dark.surface}"
    textColor: "{colors.dark.foreground}"
    typography: "{typography.body}"
    rounded: "{rounded.xl}"
    padding: 8px
    height: 62px
  conversation-row-selected:
    backgroundColor: "{colors.selection-dark}"
    textColor: "{colors.dark.foreground}"
    typography: "{typography.body}"
    rounded: "{rounded.xl}"
    padding: 8px
    height: 62px
  message-bubble-incoming:
    backgroundColor: "{colors.dark.surface}"
    textColor: "{colors.dark.foreground}"
    typography: "{typography.body}"
    rounded: "{rounded.2xl}"
    padding: 12px
  message-bubble-outgoing:
    backgroundColor: "{colors.dark.muted}"
    textColor: "{colors.dark.foreground}"
    typography: "{typography.body}"
    rounded: "{rounded.2xl}"
    padding: 12px
  message-bubble-incoming-light:
    backgroundColor: "{colors.light.surface}"
    textColor: "{colors.light.foreground}"
    typography: "{typography.body}"
    rounded: "{rounded.2xl}"
    padding: 12px
  message-bubble-outgoing-light:
    backgroundColor: "{colors.light.muted}"
    textColor: "{colors.light.foreground}"
    typography: "{typography.body}"
    rounded: "{rounded.2xl}"
    padding: 12px
  card:
    backgroundColor: "{colors.dark.surface}"
    textColor: "{colors.dark.foreground}"
    typography: "{typography.body}"
    rounded: "{rounded.xl}"
    padding: 12px
  card-light:
    backgroundColor: "{colors.light.surface}"
    textColor: "{colors.light.foreground}"
    rounded: "{rounded.xl}"
    padding: 12px
  media-card:
    backgroundColor: "{colors.dark.surface}"
    textColor: "{colors.dark.foreground}"
    typography: "{typography.body}"
    rounded: "{rounded.2xl}"
    padding: 4px
  media-card-light:
    backgroundColor: "{colors.light.surface}"
    textColor: "{colors.light.foreground}"
    rounded: "{rounded.2xl}"
    padding: 4px
  folder-card-own-dark:
    backgroundColor: "{colors.folder.dark.own-bg}"
    textColor: "{colors.folder.dark.own-fg}"
    typography: "{typography.body-sm}"
    rounded: "{rounded.xl}"
    padding: 8px
  folder-card-own-light:
    backgroundColor: "{colors.folder.light.own-bg}"
    textColor: "{colors.folder.light.own-fg}"
    typography: "{typography.body-sm}"
    rounded: "{rounded.xl}"
    padding: 8px
  folder-card-other-dark:
    backgroundColor: "{colors.folder.dark.other-bg}"
    textColor: "{colors.folder.dark.other-fg}"
    typography: "{typography.body-sm}"
    rounded: "{rounded.xl}"
    padding: 8px
  folder-card-other-light:
    backgroundColor: "{colors.folder.light.other-bg}"
    textColor: "{colors.folder.light.other-fg}"
    typography: "{typography.body-sm}"
    rounded: "{rounded.xl}"
    padding: 8px
  folder-shared-mark:
    backgroundColor: "{colors.folder.dark.shared-mark}"
    rounded: "{rounded.xs}"
    width: 8px
    height: 8px
  folder-shared-mark-light:
    backgroundColor: "{colors.folder.light.shared-mark}"
    rounded: "{rounded.xs}"
    width: 8px
    height: 8px
  badge-neutral:
    backgroundColor: "{colors.dark.muted}"
    textColor: "{colors.dark.foreground}"
    typography: "{typography.badge}"
    rounded: "{rounded.full}"
    padding: 8px
    height: 20px
  badge-warning:
    backgroundColor: "{colors.tone.dark.warning-bg}"
    textColor: "{colors.tone.dark.warning-fg}"
    typography: "{typography.badge}"
    rounded: "{rounded.full}"
    padding: 8px
    height: 20px
  badge-warning-light:
    backgroundColor: "{colors.tone.light.warning-bg}"
    textColor: "{colors.tone.light.warning-fg}"
    typography: "{typography.badge}"
    rounded: "{rounded.full}"
    padding: 8px
    height: 20px
  badge-accent:
    backgroundColor: "{colors.tone.dark.accent-bg}"
    textColor: "{colors.tone.dark.accent-fg}"
    typography: "{typography.badge}"
    rounded: "{rounded.full}"
    padding: 8px
    height: 20px
  badge-accent-light:
    backgroundColor: "{colors.tone.light.accent-bg}"
    textColor: "{colors.tone.light.accent-fg}"
    typography: "{typography.badge}"
    rounded: "{rounded.full}"
    padding: 8px
    height: 20px
  badge-success:
    backgroundColor: "{colors.tone.dark.success-bg}"
    textColor: "{colors.tone.dark.success-fg}"
    typography: "{typography.badge}"
    rounded: "{rounded.full}"
    padding: 8px
    height: 20px
  badge-success-light:
    backgroundColor: "{colors.tone.light.success-bg}"
    textColor: "{colors.tone.light.success-fg}"
    typography: "{typography.badge}"
    rounded: "{rounded.full}"
    padding: 8px
    height: 20px
  badge-danger:
    backgroundColor: "{colors.tone.dark.danger-bg}"
    textColor: "{colors.tone.dark.danger-fg}"
    typography: "{typography.badge}"
    rounded: "{rounded.full}"
    padding: 8px
    height: 20px
  badge-danger-light:
    backgroundColor: "{colors.tone.light.danger-bg}"
    textColor: "{colors.tone.light.danger-fg}"
    typography: "{typography.badge}"
    rounded: "{rounded.full}"
    padding: 8px
    height: 20px
  alert-success:
    backgroundColor: "{colors.tone.dark.success-bg}"
    textColor: "{colors.tone.dark.success-fg}"
    typography: "{typography.body-sm}"
    rounded: "{rounded.md}"
    padding: 12px
  alert-warning:
    backgroundColor: "{colors.tone.dark.warning-bg}"
    textColor: "{colors.tone.dark.warning-fg}"
    typography: "{typography.body-sm}"
    rounded: "{rounded.md}"
    padding: 12px
  alert-danger:
    backgroundColor: "{colors.tone.dark.danger-bg}"
    textColor: "{colors.tone.dark.danger-fg}"
    typography: "{typography.body-sm}"
    rounded: "{rounded.md}"
    padding: 12px
  alert-danger-light:
    backgroundColor: "{colors.tone.light.danger-bg}"
    textColor: "{colors.tone.light.danger-fg}"
    typography: "{typography.body-sm}"
    rounded: "{rounded.md}"
    padding: 12px
  tooltip:
    backgroundColor: "{colors.dark.tooltip}"
    textColor: "{colors.dark.tooltip-foreground}"
    typography: "{typography.control-sm}"
    rounded: "{rounded.sm}"
    padding: 8px
  tooltip-light:
    backgroundColor: "{colors.light.tooltip}"
    textColor: "{colors.light.tooltip-foreground}"
    typography: "{typography.control-sm}"
    rounded: "{rounded.sm}"
    padding: 8px
  kbd:
    backgroundColor: "{colors.dark.muted}"
    textColor: "{colors.dark.muted-foreground}"
    typography: "{typography.control-sm}"
    rounded: "{rounded.sm}"
    padding: 5px
    height: 19px
  dialog:
    backgroundColor: "{colors.dark.surface}"
    textColor: "{colors.dark.foreground}"
    typography: "{typography.body}"
    rounded: "{rounded.xl}"
    padding: 20px
    width: 512px
  alert-dialog:
    backgroundColor: "{colors.dark.surface}"
    textColor: "{colors.dark.foreground}"
    typography: "{typography.body}"
    rounded: "{rounded.xl}"
    padding: 20px
    width: 420px
  popconfirm:
    backgroundColor: "{colors.dark.surface}"
    textColor: "{colors.dark.foreground}"
    typography: "{typography.body}"
    rounded: "{rounded.xl}"
    padding: 14px
    width: 260px
  popover:
    backgroundColor: "{colors.dark.surface}"
    textColor: "{colors.dark.foreground}"
    typography: "{typography.body}"
    rounded: "{rounded.xl}"
    padding: 14px
  menu:
    backgroundColor: "{colors.dark.surface}"
    textColor: "{colors.dark.foreground}"
    typography: "{typography.control}"
    rounded: "{rounded.md}"
    padding: 4px
    width: 192px
  menu-item:
    backgroundColor: "{colors.dark.muted}"
    textColor: "{colors.dark.foreground}"
    typography: "{typography.control}"
    rounded: "{rounded.sm}"
    padding: 8px
    height: 32px
  toast:
    backgroundColor: "{colors.dark.surface}"
    textColor: "{colors.dark.foreground}"
    typography: "{typography.body}"
    rounded: "{rounded.xl}"
    padding: 12px
    width: 360px
  sidebar-card:
    backgroundColor: "{colors.dark.background}"
    textColor: "{colors.dark.foreground}"
    typography: "{typography.body}"
    rounded: "{rounded.xl}"
    padding: 8px
  pane:
    backgroundColor: "{colors.dark.background}"
    textColor: "{colors.dark.foreground}"
    typography: "{typography.body}"
    rounded: "{rounded.xl}"
  pane-light:
    backgroundColor: "{colors.light.background}"
    textColor: "{colors.light.foreground}"
    rounded: "{rounded.xl}"
  window-frame:
    backgroundColor: "{colors.dark.frame}"
    textColor: "{colors.dark.foreground}"
    rounded: "{rounded.none}"
  window-frame-light:
    backgroundColor: "{colors.light.frame}"
    textColor: "{colors.light.foreground}"
    rounded: "{rounded.none}"
  dialog-scrim:
    backgroundColor: "{colors.scrim-dark}"
  dialog-scrim-light:
    backgroundColor: "{colors.scrim-light}"
  window-shadow:
    backgroundColor: "{colors.shadow-dark}"
  window-shadow-light:
    backgroundColor: "{colors.shadow-light}"
  text-selection:
    backgroundColor: "{colors.selection-dark}"
    textColor: "{colors.dark.foreground}"
  text-selection-light:
    backgroundColor: "{colors.selection-light}"
    textColor: "{colors.light.foreground}"
  switch-track-on:
    backgroundColor: "{colors.dark.accent}"
    rounded: "{rounded.full}"
    width: 36px
    height: 20px
  switch-track-off:
    backgroundColor: "{colors.dark.border-strong}"
    rounded: "{rounded.full}"
    width: 36px
    height: 20px
  checkbox-box:
    backgroundColor: "{colors.dark.surface}"
    textColor: "{colors.dark.foreground}"
    rounded: "{rounded.sm}"
    size: 15px
  checkbox-checked:
    backgroundColor: "{colors.dark.accent}"
    textColor: "{colors.dark.accent-foreground}"
    rounded: "{rounded.sm}"
    size: 15px
  slider-thumb:
    backgroundColor: "{colors.dark.accent}"
    rounded: "{rounded.full}"
    size: 16px
  progress-bar:
    backgroundColor: "{colors.dark.muted}"
    typography: "{typography.micro}"
    rounded: "{rounded.full}"
    height: 6px
  progress-fill:
    backgroundColor: "{colors.dark.accent}"
    rounded: "{rounded.full}"
    height: 6px
  progress-fill-danger:
    backgroundColor: "{colors.dark.danger}"
    rounded: "{rounded.full}"
    height: 6px
  progress-fill-success:
    backgroundColor: "{colors.dark.success}"
    rounded: "{rounded.full}"
    height: 6px
  progress-fill-warning:
    backgroundColor: "{colors.dark.warning}"
    rounded: "{rounded.full}"
    height: 6px
  presence-dot-online:
    backgroundColor: "{colors.presence.online}"
    rounded: "{rounded.full}"
    size: 6px
  presence-dot-away:
    backgroundColor: "{colors.presence.away}"
    rounded: "{rounded.full}"
    size: 6px
  presence-dot-busy:
    backgroundColor: "{colors.presence.busy}"
    rounded: "{rounded.full}"
    size: 6px
  presence-dot-sociable:
    backgroundColor: "{colors.presence.sociable}"
    rounded: "{rounded.full}"
    size: 6px
  presence-dot-offline-dark:
    backgroundColor: "{colors.presence.offline-dark}"
    rounded: "{rounded.full}"
    size: 6px
  presence-dot-offline-light:
    backgroundColor: "{colors.presence.offline-light}"
    rounded: "{rounded.full}"
    size: 6px
  accent-swatch-yellow-dark:
    backgroundColor: "{colors.accent.dark.yellow}"
    rounded: "{rounded.full}"
    size: 10px
  accent-swatch-green-dark:
    backgroundColor: "{colors.accent.dark.green}"
    rounded: "{rounded.full}"
    size: 10px
  accent-swatch-red-dark:
    backgroundColor: "{colors.accent.dark.red}"
    rounded: "{rounded.full}"
    size: 10px
  accent-swatch-purple-dark:
    backgroundColor: "{colors.accent.dark.purple}"
    rounded: "{rounded.full}"
    size: 10px
  accent-swatch-cyan-dark:
    backgroundColor: "{colors.accent.dark.cyan}"
    rounded: "{rounded.full}"
    size: 10px
  accent-swatch-orange-dark:
    backgroundColor: "{colors.accent.dark.orange}"
    rounded: "{rounded.full}"
    size: 10px
  accent-swatch-yellow-light:
    backgroundColor: "{colors.accent.light.yellow}"
    rounded: "{rounded.full}"
    size: 10px
  accent-swatch-green-light:
    backgroundColor: "{colors.accent.light.green}"
    rounded: "{rounded.full}"
    size: 10px
  accent-swatch-red-light:
    backgroundColor: "{colors.accent.light.red}"
    rounded: "{rounded.full}"
    size: 10px
  accent-swatch-purple-light:
    backgroundColor: "{colors.accent.light.purple}"
    rounded: "{rounded.full}"
    size: 10px
  accent-swatch-cyan-light:
    backgroundColor: "{colors.accent.light.cyan}"
    rounded: "{rounded.full}"
    size: 10px
  accent-swatch-orange-light:
    backgroundColor: "{colors.accent.light.orange}"
    rounded: "{rounded.full}"
    size: 10px
  info-swatch:
    backgroundColor: "{colors.info}"
    rounded: "{rounded.full}"
    size: 6px
  neutral-swatch:
    backgroundColor: "{colors.neutral}"
    rounded: "{rounded.sm}"
    size: 8px
```

## Do's and Don'ts

### Do

- **Do use the active palette's semantic tokens everywhere.** Read colours from `ui.theme()` (`background`, `surface`, `muted`, `border`, `border_strong`, `foreground`, `muted_foreground`, `accent`, `accent_hover`, `accent_active`, `accent_foreground`, `danger`, `success`, `warning`, `tooltip`, `scrim`, `selection`) or `theme::c(...)` / `theme::panel_bg(&t)`; never hard-code a hex value or assume Flexoki's exact numbers — all 27 themes and custom JSON themes must work.
- **Do keep one accent.** The accent marks the active nav icon, focus, links, primary button, selected conversation tint, active match outline and the splitter/toggle handles — nowhere else. Unread counts use the warning badge; presence uses its own status colours.
- **Do keep the frame/panes/cards hierarchy.** Title bar and status bar on the frame; panes as 10px-radius bordered cards with 6px frame margins and 6px gaps; settings/detail blocks as 10px-radius `surface` cards; inputs and popups on `surface` with 1px `border`.
- **Do use 1px hairlines, 4/6/8/10/12/14/16 spacing and 32px controls.** Hit targets are at least 28px (small) / 32px (medium); icon-only buttons are 28 or 32px squares and always carry a tooltip + accessible label.
- **Do honour the type scale.** Page titles 21–24px semibold; pane/list titles 18px semibold; section headers 15px semibold; body 13.4px; small labels 12.2px; captions/meta 11px; micro 10.5px; uppercase section labels 11.5px semibold; tabular numerals for counts/times; truncate single-line rows with an ellipsis. Never introduce a size outside the documented ladder without a page-specific reason.
- **Do use CPUI's native widgets and their built-in behaviour** (buttons, fields, selects, comboboxes, segmented controls, switches, sliders, virtualized `ui.list`, breadcrumb, description list, empty, skeleton, dialog, alert dialog, popconfirm, dropdown/context menus, toast, tooltip, hover card, progress). Prefer composing them over hand-rolling custom canvases; when a custom canvas is needed (splitter, logo), give it an aria role/label/value/range and keyboard handling.
- **Do give every screen complete states**: a loading state (spinner/logomark + title + body), an empty state (`ui.empty` title + one-sentence body, often with a hint), an error state ("Could not …" + recovery), and a visible focus/keyboard path for every action. Show disabled reasons as focusable tooltips + aria-description.
- **Do follow the layout constants**: window 1160×680 min 860×540; title bar 40px; status bar 26px; rail 52↔184px; list pane default 304px clamped 220–460px; chat column max 820px; detail panes 300px (chat/inventory), 380px (worlds), 390px (mods), 260px (contact panel); settings nav 188px, content max 880px; page content widths 860px (activity) / 1140px (status).
- **Do format numbers, dates, times and sizes through the documented helpers** (24h clock, locale date patterns, relative time with Fluent plurals, binary units "1.50 MiB", "·" separators) and keep all copy in the Fluent files with the same key set in en / zh-CN / ja.
- **Do respect motion restraint**: 0.14s feedback/popup transitions, 0.18s sidebar expansion, 0.233s reveal for pages/dialogs (REVEAL 5/3 × 0.14), 1.25s loading logomark wave only while loading. With `theme.motion = 0` everything must still work statically; backgrounded/minimized frames render a flat static frame.
- **Do write calm, sentence-case copy**: active verb buttons naming the outcome, "Sign in" (not "Log in"), "Could not …" errors with a next step, paired title+body empty/loading states, no exclamation marks, no emoji, no filler, curly quotes only around user-supplied values, "·" between metadata fragments.
- **Do preserve opacity rules**: only the window frame (`window_opacity`) and background card layer (`panel_opacity`) may be translucent; text, controls, inputs, dialogs, menus, popups and media remain opaque. Default both to 100% opaque.
- **Do keep accessibility**: translated accessible names for icon-only buttons; aria-label on every input (or a `ui.field` label); role Splitter with value/range; Dialog/AlertDialog modal semantics and focus restore; live-region toasts (assertive for danger); keyboard activation on Space/Enter; Escape closes topmost overlays; focus rings visible on keyboard focus only.

### Don't

- **Don't add gradients, drop shadows on cards, glass/blur, decorative illustrations, background textures or drop-shadowed text.** (Only CPUI popups/dialogs/menus/toasts/tooltips use the theme shadow token; cards remain flat with 1px borders.)
- **Don't introduce a second accent hue or use accent for destructive actions.** Destructive = `danger`; warning = `warning`; success/presence = `success`.
- **Don't use solid saturated fills for chips, tabs or selected rows.** Selected chips use quiet accent tints or neutral `muted`; only primary/danger buttons and the unchecked/checked controls use solid fills.
- **Don't use pure white text on light backgrounds or flat grey text without the theme's readability adjustment.** Always use `muted_foreground` / `foreground` / tone foregrounds; `muted_foreground` is guaranteed ≥4.5:1 on background, frame and surface.
- **Don't hard-code pixel sizes for controls that CPUI sizes from the theme** (use `Size::Small/Medium/Large`, `control_height*`, `row_height`, `radius*`, `spacing`), and never scale radii or spacing with the system text scale.
- **Don't use borderless cards or shadows to separate panes** — panes on the frame are separated by the 6px gap and 1px border; toolbar/header rows inside panes are separated by `ui.separator()`.
- **Don't put the accent on every icon or label.** Inactive nav icons and labels are `muted_foreground`; only the active item's icon turns accent, plus a 3×15px accent bar at the left (expanded rail).
- **Don't use more than two font weights in a screen region** (regular for body, medium for emphasis/names, semibold for titles). Never use bold 700+ except CPUI's own statistic values/alert titles as documented.
- **Don't animate for decoration**; nothing loops except the loading logomark/spinner/skeleton; no parallax, hover scale, bounce, or slide-in pages. Page changes fade in place (opacity 0.55→1.0).
- **Don't abbreviate or rename canonical terms**: Messages, Contacts, Worlds, Sessions, Inventory, Mods, Activity, Events, Server status, Settings, Sign in/out, Resonitex vs Resonite, resrec/ressession links, RML/Harmony, UniPocket/ResDex, Flexoki, CPUI. Don't use "OK/Submit" as action labels; don't write "Log in".
- **Don't render raw user rich text where the policy says Plain** (names, previews, headers, statuses, lists); and don't let user colours/sizes escape the Message clamp (80–140% / 10–22px) or the Emphasis sanitizer (no colours/marks/sizes). Never let content repaint the app chrome.
- **Don't mix the light and dark token groups in one component tree.** One appearance is active per window; pick tokens by mode from the active theme, not a fixed group.
- **Don't remove tooltips/aria labels from icon-only controls** (CPUI debug-asserts icon-only buttons have tooltips), and don't hide critical actions behind hover-only affordances without a keyboard/context-menu path (chat actions also appear in right-click menu; splitter reveals on focus).
- **Don't use user pronouns or marketing language in system copy**, and don't leave a blank pane/spinner without a sentence.

---

## CPUI 0.5 Foundation (Platform & Rendering Contract)

Resonitex is a **CPUI 0.5** application. CPUI is an immediate-mode Rust desktop UI framework rendered entirely on the CPU (no GPU/Vulkan required). Everything in this design system ultimately maps onto CPUI concepts; this chapter gives an agent enough of CPUI's model, defaults, painting rules and theming hooks to rebuild Resonitex or a replica from scratch without reading CPUI's source.

### Application model

- **Immediate mode**: the UI is a function of application state. Widgets are declared by chaining builders on `Ui` (`ui.button("Save").primary().clicked()`), laid out, hit-tested, painted and described to accessibility in one pass; app data never syncs with widget objects. A frame paints only damaged regions; an idle window draws nothing. A full 800×600 frame costs ~0.1 ms.
- **App trait**: `impl App for Root` implements `ui(&mut self, ui: &mut Ui)` (per frame), optional `update(&mut self, app: &mut AppControl)` (window/lifecycle events, background wakeups, tray, quit), optional `paint(&mut self, tag, frame, rect)` (custom canvas painting, used for the animated logomark), optional `close_requested`. Resonitex's `main` builds a multi-threaded Tokio runtime (1 worker in demo, else `available_parallelism` clamped 2–8, max 16 blocking threads, 5s keep-alive), spawns the network actor and mod manager, forwards events through a single async channel into the UI thread (coalescing up to 32 events per wake), and runs `cpui::run(options, app)`.
- **Networking/threading**: the UI thread never awaits I/O. Network, mod installs, media decode, panorama projection, audio and SQLite media reads happen on workers/blocking threads; results arrive as `UiEvent` and wake CPUI via `Waker`. SQLite for account data is used only on the UI thread.
- **Window options** (`Options::new("Resonitex")`): `.size(1160, 680)`, `.min_size(860, 540)`, `.centered()`, `.app_id("com.resonitex.Resonitex")`, `.decorations(!system_decorations)`, `.transparent(!cfg!(windows) || window_opacity < 1.0 || panel_opacity < 1.0)`, `.font(FontSpec::Name("Sarasa UI SC"))`, `.mono_font(FontSpec::Name("Sarasa Mono SC"))`, `.icon(tray::app_icon())`, `.themes(light, dark)`, `.appearance(theme::appearance_from_code(...))` (`Some("light")` → Light, `Some("dark")` → Dark, else System), `.pause_loading_when_unfocused(true)`, and a `Keymap` binding `f5` & `mod-r` → `Refresh`, `alt-left` → `Back`, `mod-k` → `CommandPalette`, `mod-f` → `FindInChat`. Window controls use `tab_stop(false)` and maximize/restore buttons use `.maximize_button()`; custom frame drag via `.drag_window()`; single-instance via `cpui_desktop::SingleInstance::acquire("com.resonitex.Resonitex")` (wakes/focuses the running instance on activation, skipped in demo).
- **Focus/lifecycle**: `window_focused()` dims title bar to 0.72 and affects close/minimize; backgrounding (close to tray, hidden, minimized) renders only a flat frame-coloured rectangle (`render_background_frame`), skipping tick, animations and ensure/load work; `pause_loading_when_unfocused(true)` stops loading animations when unfocused. Changing account/window focus flushes game prefs.
- **Keymap/actions**: `cpui::actions! { pub(crate) enum AppCommand { Refresh = "refresh", Back = "back", CommandPalette = "command-palette", FindInChat = "find-in-chat" } }`; `ui.action(AppCommand::…)` returns true when the action's bound key was pressed; the command palette shows `ui.key_for(action)`. Alt+Left back clears conversation/contact selection (Chats/Contacts) or goes up a folder (Inventory). Page-level commands are ignored while image preview or command palette are open.

### Theme mechanics

CPUI's `Theme` is a flat struct of design tokens; `Theme::light()` and `Theme::dark()` provide defaults; Resonitex constructs both from its palette via `build_theme` (see Colors/Theme Catalogue). Fields (CPUI names): `background`, `foreground`, `surface`, `muted`, `muted_foreground`, `border`, `border_strong`, `accent`, `accent_hover`, `accent_active`, `accent_foreground`, `switch_thumb_off`, `secondary`, `secondary_foreground`, `danger`, `danger_hover`, `danger_active`, `danger_foreground`, `success`, `success_foreground`, `warning`, `warning_foreground`, `ring`, `shadow`, `scrim`, `tooltip`, `tooltip_foreground`, `selection`, `font_size`, `font_size_sm`, `font_size_heading`, `font_size_title`, `text_scale`, `radius_sm`, `radius`, `radius_lg`, `control_height_sm`, `control_height`, `control_height_lg`, `row_height`, `spacing`, `motion`, `motion_effects`, `disabled_opacity`.

- **CPUI default themes**: light = white bg `#ffffff`, fg `#18181b`, surface `#ffffff`, muted `#f4f4f5`, muted_fg `#6d6d76`, border `#e4e4e7`, border_strong `#c4c4cc`, accent `#2563eb`, accent_fg `#ffffff`, danger `#dc2626`, success `#16a34a`, warning `#d97706`, ring accent 28%, shadow black 7%, scrim black 32%, tooltip bg `#18181b` with fg `#fafafa`, selection accent 22%. Dark = bg `#18181b`, fg `#f4f4f5`, surface `#1f1f23`, muted `#27272a`, muted_fg `#a1a1aa`, border `#2e2e33`, border_strong `#46464e`, accent `#3b82f6`, accent_fg `#000000`, danger `#ef4444`, success `#22c55e`, warning `#f59e0b`, ring accent 40%, shadow black 35%, scrim black 60%, tooltip bg `#f4f4f5` with fg `#18181b`, selection accent 38%. Resonitex overrides every colour and size token as described in Colors/Typography/Shapes.
- **Theme helpers**: `Theme::is_dark()` = Rec.709 luminance(background) < 0.5. `with_accent(accent)` sets accent and derives hover/active (dark: +16% white / −16% black; light: −14% / −28% black), accent_foreground = white or black by contrast, ring and selection keep their alpha with the new accent. `with_base_color(BaseColor::{Neutral,Stone,Zinc,Gray,Slate})` resets the grays from Tailwind families (Resonitex calls `Zinc` then overwrites every field). `with_font_size(size)` scales font sizes proportionally to whole px (`font_size_sm/heading/title`) and grows control/row heights once body text is above 14px, keeping heights even; `with_text_scale(0.5..3.0)` applies a system text-size factor (smaller sizes scale proportionally, larger grow by body delta; control/row heights grow, radii and spacing stay); `with_radius(r)` derives `radius_sm = round(r×2/3)`, `radius_lg = round(r×5/3)`; `compact()` = 0.875× heights, 0.75× spacing. `with_motion_effect(effect, on)` toggles individual motion effects; `motion = 0` disables all motion. `theme.on_tooltip()` builds a tooltip-context theme. Resonitex directly mutates fields after `with_font_size(13.0).with_radius(6.0)` to set the final values.
- **Runtime theme switching**: `Ui::set_themes(light, dark)` / `ui.set_appearance(Appearance::{System,Light,Dark})`; theme colour changes cross-fade over 2×motion = 0.28 s (at Resonitex's 0.14), quadratic ease-out. Theme and appearance changes are applied on the next frame when prefs change (keyed by appearance+accent+theme id). `Ui::theme()` returns the active theme (including system text scale); containers can scope a theme with `ui.with_theme(theme, |ui| …)`.
- **Color type**: sRGB `r,g,b,a` floats 0–1, non-premultiplied; `Color::hex(0xRRGGBB)` opaque; `.alpha(a)`; `.mix(other, t)` linear in sRGB (not linear-light). Blending is 8-bit integer per channel in sRGB space (no gamma-correct blending for fills), with rounding via `div255`.
- **Style**: every node carries a chainable `Style` (44 fields) — `row()`/`column()`/`stack()`/`grid_cols(n)`/`grid(min)`; sizing `w/h/size/w_fill/h_fill/fill/min_w/max_w/min_h/max_h` with `Sizing::{Fit, Grow(f32), Fixed(px), Percent(0..1)}`; padding/margin `p/px/py/pt/pb/pl/pr/m/mx/my/mt/mb/ml`; `gap/gap_x/gap_y`; alignment `justify_*/items_*/self_*/justify_self_*/`.center()`; `wrap/flex_wrap`; `absolute()/top/right/bottom/left/offset/inset`; `aspect_ratio`; `layout_priority`, `col_span`; `bg`, `bg_gradient`, `rounded` (+ per-corner/side), `border(width, color)` (inside the box; 1 logical px → at least 1 physical px, whole physical pixels), `border_t/r/b/l`, `border_dashed`/`border_dotted`, `overflow_hidden`, `shadow(blur, offset_y, color)`, `box_shadow`, `ring(width, color)`, `opacity` (subtree), `hover(f)`, `active(f)`, `focus_within(f)` (CSS-like state diffs blended over motion), `when(cond, f)`, `when_some(opt, f)`. Fixed constants: `FOCUS_RING = 3.0`, `ITEM_PADDING = 8.0`. `Style::field_frame` blends border `border→border_strong→accent` with a 3px ring; invalid → `danger` border + danger ring. `Style::item(theme, lit)` = row, `w_fill`, `min_h(row_height)`, gap 8, px 8, radius `radius_sm`, bg `muted.alpha(lit)` (canonical menu/list/sidebar row). `Style::dimmed` = opacity 0.5.
- **Disabled / focus**: disabled subtrees render at `disabled_opacity = 0.5` and ignore interaction; `focusable_when_disabled` keeps a button in Tab order with its focus ring and tooltip but no activation. Keyboard focus shows a 3px ring in `ring` colour with the control's radius (drawn outside, or inset when clipped by window/scroll edges); pointer-origin focus shows no ring; ring fades over motion. Space/Enter activates focused controls; composites claim arrow keys/Home/End via key sets.

### Motion primitives (CPUI)

- `Motion { seconds, easing }`; `Motion::new(s)` = EaseOut. Easing: Linear (t), EaseIn (t²), EaseOut (1−(1−t)²), EaseInOut (2t² / 1−2(1−t)²), CubicBezier(x1,y1,x2,y2) solved via Newton+bisection. `Spring::critically_damped()` = frequency 25.0 rad/s, damping 1.0; springs settle at |Δ|≤0.001, |v|≤0.01.
- `MotionEffect::{Scroll, Reorder, Popup, Feedback}`; all on; individual effects toggled by theme; `theme.motion = 0` turns everything off (snap).
- Transition durations scale with distance for value tweens (a partial change takes proportionally less of the full-range time). Frame dt capped at 1/15 s while repainting, 1/60 s after idle. `REVEAL = 5/3 × motion` (≈0.233 s at 0.14) is CPUI's standard open/close/slide factor used by collapsibles, tab indicators, combobox height, toasts, dialogs, drawers, sheets. Popup fades use 1× motion (0.14 s). Tooltip delay 100 ms (warm reuse 500 ms); hover card open 500 ms/close 300 ms; menu submenu switch delay 300 ms/travel 600 ms; toast 4 s (8 s with action), max 3 visible; scrollbar hide 600 ms; caret blink 530 ms; button repeat 400 ms then 80 ms; spinner 8 spokes/s; skeleton pulse 2 s; indeterminate progress sweep 1.5 s; copy-button "Copied" 2 s; drag slop 4 px; double-click 500 ms.
- Public animators: `ui.animate(key, target)` (theme motion, feedback), `ui.animate_with(key, target, Motion)`, `ui.spring(key, target)`, `ui.spring_with`, `ui.snap_spring`. Transitions never leave stored state at rest except scroll offsets.

### Text rendering, fonts, metrics (cpui-render 0.5)

- **Fonts**: UI font `Sarasa UI SC`, mono `Sarasa Mono SC`, resolved by name through fontconfig with system fallback. CPUI's `FontSystem` handles family stacks, weights 100–900 (numeric; 300 as bold, 1/24 em synthesized stroke when no bold face), synthetic 10° italic; Latin/CJK fallback per glyph; shaping by HarfRust/Skrifa.
- **Metrics**: body line box = ceil(ascent + descent) from font vertical metrics; wrapped line advance = round(max(font_size × 1.5, line_height)) (CPUI default line height ≈ 1.5×; explicit `.line_height(px)` overrides for rich text bubbles: 19.5px on 13.2px message text). Glyphs vertically centred in the line; baselines snap to physical pixels; cap-height centring is used for single-line controls. Font sizes snapped to 1/4 px; glyph subpixel positioning in 1/4 px steps.
- **Antialiasing**: grayscale, subpixel (LCD RGB/BGR), or system default; hinting only at whole-ppem sizes and only when the font's `gasp` asks (off on macOS); 5-tap LCD filter [8,77,86,77,8]/256; text gamma maps coverage via `1−c^exponent` with exponent 1.1 for dark ink on light and 1.25 for light ink on dark (Windows ClearType contrast scales 1000–2200, clamped 0.85–2.2). Rounded rectangles use 2×2 SDF coverage; vector strokes via zeno (miter limit 4.0, dot threshold 0.05px); shadows via smoothstep blur; gradients interpolate in linear light.
- **Default ink/text colours**: `Ui::text` inherits container `text_color` (default `foreground`) and `text_size`; `text_sm()` = `font_size_sm`; `muted()` = `muted_foreground`; weights thin…black = 100–900; `.mono()`, `.tabular_nums(true)`, `.italic()`, `.underline()`, `.line_through()`, `.truncate()`/truncate_middle()/line_clamp(n)/selectable(), `.w()`/`.w_fill()`; `ui.heading()` = `font_size_heading` bold; `ui.title()` = `font_size_title` bold. Text selection bands at most 16 runs/line, colour `selection`; caret 1.5 logical px accent bar; text input placeholder `muted_foreground`.
- **Icons**: vector stroke icons on a 24×24 grid, stroke width 2, round caps/joins, 313 icons across 17 categories in `cpui-icons` (re-exported as `IconName`). Default icon size = font size + 2; `.size(px)`, `.text_color(color)`. Placement shifts lines up to half a physical pixel and scales ≤2% to snap to pixel grid. Built-in icon families used by CPUI widgets: Close, Check, ChevronLeft/Right, Plus/Minus, ArrowUp/Down, Calendar, Eye/EyeOff, WindowMaximize/Restore, Info/Success/Warning/Error.
- **Images**: `ui.image(&Bitmap)` with `.alt(text)` (accessible name; otherwise decorative), `.size(w,h)`, `.w()`, `.h()`; bitmaps are RGBA8 non-premultiplied, scaled-down copies averaged and cached per size; PNG/JPEG/WebP decoders; max decoded image 256 MB; `cpui-render` provides `Offscreen` targets and PNG snapshots for deterministic tests.
- **Accessibility**: widgets describe themselves through AccessKit (roles, labels, descriptions, values, toggled/expanded/selected/disabled states, ranges); focus is keyboard-driven within a focus scope, Tab/Shift-Tab traverse, popups trap focus and restore on close, Escape closes topmost overlay; `tab_stop(false)` removes from Tab order while keeping click focus; labels are connected to inputs via `ui.field`. Resonitex uses `cpui-test` harnesses to assert roles/names.

### CPUI popup/toast/file-dialog/desktop capabilities

- **Panel style** (shared by popovers and hover cards): `bg(surface)`, 1px `border`, radius 10, shadow 16/4 (dialogs 40/16 with shadow alpha ×2.5), padding 14–20. Menus use radius 6, padding 4, min-width 192, shadow 16/4. Tooltip: radius 4, padding xy(8,4), bg `tooltip`, no shadow/border, max width 320. Toast: width 360, padding 12, radius 10, shadow 16/4, bottom-right inset 12/12/12/32.
- **Dialogs/modal machinery**: CPUI handles scrim, focus trap, Escape, scrim click (optional), rise-in 8px over REVEAL≈0.233s, width 512 (dialog) / 420 (alert dialog), scroll if tall, restore focus, accessibility roles. `ui.open_dialog(key)`/`close_dialog`/`is_dialog_open`/`dialog_dismissed`.
- **File dialogs**: `ui.show_file_dialog(KEY, FileDialog::open_file().filter(label, exts) / save_file().file_name / open_folder().title / .directory)`; non-blocking; outcome read via `ui.file_dialog_outcome(KEY)` → `Chosen(paths)`, `Cancelled`, `Unavailable` (app shows toast "The system could not open a file dialog."), etc. Key `"resonitex-file-dialog"`.
- **Clipboard**: `ui.copy_text(text)` copies on the next frame; `ui.copy_button`/text selection/context menu use it.
- **Desktop (cpui-desktop)**: single-instance lock+socket (Unix socket under runtime dir, 2s connect attempts, forwards activation), system tray (left click shows window; menu "Show Resonitex"/"Quit Resonitex", 32×32 supersampled icon), global shortcuts (not used by Resonitex), window decorations live in CPUI (`Options::decorations`); window buttons 36px (46px on Windows) × 32px with 16px icons; drag regions via `drag_window()`.
- **Notifications**: CPUI has `cpui-notify` (freedesktop/Windows/Apple), but Resonitex uses `notify-rust` on a dedicated worker thread over an mpsc channel (non-blocking): freedesktop notifications with app name "Resonitex", per-contact grouping/IDs, avatar image when available, urgency Low 4.5s / Normal 6.5s, click opens/focuses the conversation, all copy localized and filtered by the notification settings.
- **Testing (cpui-test)**: `Harness` with deterministic time, offscreen rendering, `Setup::new().size(w,h).motion(bool)`, role/label queries (`get(Role::Button, label)`), snapshot/diff utilities (default 800×600, Inter font, grayscale). Resonitex's tests cover theme tokens, RTF parser/cache, widgets, splitter, dialogs, accessibility names and rendering.
- **CPUI locale**: `ui.set_locale(Locale::for_language(lang).unwrap_or(Locale::en))` with built-in `en/zh_cn/zh_tw/ja/ko`; framework strings ("OK", "Cancel", "Copy"/"Copied", "Cut/Paste/Select All", "Clear", "Close", "Show/Hide password", "No results", calendar months/weekdays/heading, "Previous/Next month", "Open File/Open Folder/Save File", "Previous/Next page", "Breadcrumb", "Decrease/Increase", etc.) follow the app locale; Resonitex passes its own Fluent strings for all app copy.

## CPUI 0.5 Widget Reference

This reference lists every CPUI 0.5 widget an agent may use to replicate Resonitex, with its rendered anatomy, defaults after Resonitex's theme overrides (border 1px, radii 4/6/10, controls 28/32/36, row 32, spacing 7, motion 0.14, body 13) and the main builder methods. Widgets are called through `Ui::…` and return builder elements; terminal methods like `.clicked()`, `.changed()`, `.response()`, `.show()`, `.children()` place them. Shared rules: text colour `foreground` unless noted; hover/feedback transitions 0.14s ease-out; focus ring 3px `ring`; disabled opacity 0.5; hover/active states from `Style::hover/active`; row-selection highlight uses the sliding `muted` indicator (0.233s) unless noted.

### Layout & containers

| Widget / builder | Description |
|---|---|
| `ui.row() / column() / stack()` | Flex row / column / stack (children overlap, later on top). Row defaults cross-axis center; column start/start. Full `Style` chain. |
| `ui.container(style).children(…)` | Styled box with `.children_with_response(…)` returning `(R, Response)`; supports `.hover(f)`, `.active(f)`, `.focus_within(f)` which animate style diffs over 0.14s. |
| `ui.grid_cols(n) / ui.grid(min_px)` | Wrapping row with fixed column count or min column width. |
| `ui.spacer()` | Flexible empty leaf that pushes siblings; also fixed spacer via `.size(w,h)`/`.w/h`. |
| `ui.separator()` | Full-width 1px line in `border`. `labeled_separator(text)`: row gap 12 with two 1px fill lines (min width 10) and centred 11px muted label. `vertical_separator()`: 1px × fill. |
| `ui.scroll()` | Scroll area; `.fill()`, auto scrollbars, child content. |
| `ui.list(count)` | Virtualized list; `.estimated_row_height(px)` or `.row_height(px)`, `.row_key(|i| key)`, `.show(|ui, i| …)`, `.stick_to_end()`, `.scrollbar(Scrollbar::Auto)`, `.scrollbar_gutter()` (14px gutter), `.w/.h/.fill()`. Builds only visible rows (± one viewport margin); supports `ui.scroll_to_row(&resp, row)`, `ui.top_row`, `ui.set_top_row`, smooth scroll with motion. Rows have no container styling. |
| `ui.custom_area(tag, w, h)` / `ui.canvas(w, h)` | App-painted areas (custom drawing via `App::paint` or `Painter`). Canvas supports `.focusable()`, `.keys(&[Key])`, `.ime()`, `.aria_role/label/description/value/range`, `.rounded(r)` (focus ring follows), `.pointer_events_none()`, `.paint(|p| …)`. CustomArea supports `.animated()`, `.revision(n)`, `.damage(&[Rect])`, `.opaque()`, focus/aria options. |
| `ui.card()` | Surface card: column, padding 14 (spacing×2), gap 10.5 (spacing×1.5), bg `surface`, 1px `border`, radius 10, shadow 12/2. (Resonitex usually composes its own cards with `surface_card_style`.) |
| `ui.resizable` | Split handles: 5px bar, hover accent glow, arrow keys step 16px. (Resonitex uses a custom splitter canvas instead.) |
| `ui.floating_panel(&mut (x,y))` | Draggable/resizable floating panel: width 280 default, radius 10, surface, border, shadow 16/4, title bar 32px with title + optional close, body padding 14, 4px edge handles, keyboard arrows move 16px. Not used by Resonitex but available. |

### Text & display

| Widget | Look & metrics |
|---|---|
| `ui.text(s)` | Body 13px, `foreground`, wraps; all `Text` builders (`.text_sm()` 11, `.text_size(px)`, `.muted()`, `.text_color()`, `.font_weight()` + named weights, `.italic()`, `.mono()`, `.tabular_nums(true)`, `.line_height(px)`, `.text_align()`, `.truncate()`, `.truncate_middle()`, `.line_clamp(n)`, `.selectable()`, `.w_fill()`). `ui.heading(s)` 17px bold; `ui.title(s)` 22px bold. |
| `ui.icon(name)` | Vector stroke icon 24-grid, default size = font+2 (15px), colour inherited/`foreground`; `.size(px)`, `.text_color()`; non-interactive. |
| `ui.image(&bitmap)` | Scaled bitmap with optional `.alt(text)` (accessible name), `.size(w,h)`, `.w()`, `.h()`; cached downscales. |
| `ui.avatar(name)` | Circular initials avatar: default 32px (CPUI small 24, large 36 after override; Resonitex passes explicit 28/36/44/62), bg `muted` or custom, initials 0.4×size medium; `.image(&bitmap)` cover-cropped circle with 1px AA edge; `.bg()`, `.bg_gradient()`, `.text_color()`, `.size(px)`. `ui.avatar_group()` overlaps 25%, ring 2px background, overflow `+N` bubble. Role Image label name. |
| `ui.badge(text)` | Pill: px 8 py 2 gap 4 radius full, 11px text; tones Neutral (`muted`/`foreground`), Accent, Success, Warning (16% tint), Danger (14% tint) with readable tone text; optional 12px icon; `.closable()` adds round × button (bg fg 12% hover / 20% press). |
| `ui.alert(text)` | Inline banner: row items-start px 12 py 10 gap 10 radius 6, tone-tinted bg, readable tone text + 16px tone icon; `.title(text)` bold line; `.closable()`; tones neutral/primary/success/warning/danger. Role Alert. |
| `ui.kbd(key)` | Key cap: height 19px (small font 11 + 8), min-width 19px, px 5, bg `muted`, radius 4, 11px medium `muted_foreground`. Role Label. |
| `ui.statistic(label, value)` | Column gap 4: label 11px muted; value 25.5px bold (heading×1.5), optional `.unit(text)` 11px muted and `.change(text, Tone)` 11px tone fg. Role Group label. |
| `ui.empty(title)` | Fills parent, centered, padding 21px; optional 40×40 rounded-10 icon tile (22px icon, tone tint), 16px gap, title 17px medium centered, 6px gap, description 11px muted centered, optional 24px gap + action row. `.icon()`, `.description()`, `.tone()`, `.children(|ui| actions)`. |
| `ui.skeleton()` | Line-height block, radius 6, bg secondary alpha pulsing 75%±25% over 2s (static when motion off). |
| `ui.spinner()` | 8 spokes, 1 turn/s, default 16px, `muted_foreground`; `.size(px)`. Role ProgressIndicator. |
| `ui.progress(f64 or None)` | Bar 6px high, pill, track `muted`, fill accent (or `.tone(Tone)`), determinate eased, None = 40% segment sweeping 1.5s; `.w()`, `.w_fill()`; non-interactive (clicks pass through). |
| `ui.progress_ring(f64 or None)` | Circular ring 16px default, stroke max(size/8, 2px), track `muted`, arc tone colour; `.size()`, `.tone()`. Not used by Resonitex. |
| `ui.description_list()` | Column gap 12, two-column term/definition pairs when space allows (else stacked); label medium 13 `muted_foreground`, value 13 `foreground`; `.vertical()` forces stacked; item `.text()` or `.children()`. Roles DescriptionList/Term/Definition. |
| `ui.breadcrumb()` | Wrapping row gap 4: items height 24, px 2, gap 6, radius 4, 11px text, 12px ChevronRight separators; links muted→foreground on hover; current foreground non-clickable (aria-current page). Role Navigation label "Breadcrumb". |
| `ui.calendar(&mut Option<Date>)` | 6-week month grid: day cell 32×32 radius 4; today accent bold + 3px dot; selected accent fill; range band 14% accent; weekday headers 24px 11px muted; month heading 13px bold with ghost small prev/next buttons; optional Today button; keyboard grid navigation. DatePicker/DateRangePicker = popup field (32px, px 12, radius 6, calendar icon 16) + calendar panel (radius 6, padding 6, gap 4). Not used by Resonitex. |
| `ui.rating(&mut u8)` / `steps` / `timeline` | Star rating; Steps: 24px circle markers (done/current accent, failed danger, upcoming outlined), 14px check/close/number, 1px connectors, title medium when current; Timeline: 18px marker column, 9px dots rounded 4.5 (tone colour, neutral = border_strong), optional 16px icon, 1px vertical border line, title 13px + optional 11px muted description, last line removed. |

### Inputs & controls

| Widget | Look & metrics |
|---|---|
| `ui.button(label)` | Height by size (28/32/36), horizontal padding 10/14/18 (Link: 2), radius 6, font 11/13/14, icon = font+2, gap 6; variants Primary (accent / hover accent_hover / active accent_active, accent_foreground text), Secondary (secondary bg, 5%/10% fg mixes), Outline (surface bg, 1px border_strong, hover muted), Ghost (transparent, hover muted, active muted+6% fg), Danger (danger states, danger_foreground), Link (transparent, accent→accent_hover text, px 2). `.icon()`, `.icon_end()`, `.icon_size()`, `.icon_gap()`, `.icon_only()` (square, requires tooltip), `.loading(bool)` (spinner replaces icon, disabled without dim), `.focusable_when_disabled(true)`, `.repeat_on_hold()`, `.action(Action)` (shows bound key tooltip, disabled when action disabled), `.w()`, `.w_fill()`. Keyboard Space/Enter; Role Button. `ui.copy_button(text)`: ghost icon-only Copy→Check for 2s, tooltip Copy/Copied. `ui.clear_button`: small ×, muted fg → fg on hover, pointer cursor. |
| `ui.text_input(&mut String)` / `ui.textarea(&mut String)` | Framed field: height 32 (small 28, large 36), px 10 (7.14/12.86), radius 6, `surface` bg, 1px border; hover border_strong, focus accent + 3px ring, invalid danger + danger ring; text 13px fg; placeholder muted_fg; caret 1.5px accent; selection accent 24%/22%; disabled 0.5. Builders: `.placeholder()`, `.multiline(rows)`, `.max_rows(n)`, `.max_length(n)`, `.counter()` (11px muted, danger over limit), `.password()`, `.revealable()` (eye toggle), `.read_only()`, `.mono()`, `.no_wrap()`, `.break_anywhere()`, `.autofocus()`, `.unframed()`, `.bare()`, `.reject_multiline_paste()`, `.prefix()`, `.suffix()`, `.icon()`, `.icon_end()`, `.clearable()`, `.highlight(range, color)`, `.small()`, `.large()`, `.w()`, `.w_fill()`. When any adornment is present the frame moves to a grouped row (gap 6) and the inner input is bare. Full editing: caret/selection by mouse, double-click word, undo/redo, clipboard, IME preedit, RTL, context menu (Cut/Copy/Paste/Select All) unless overridden. Roles: TextInput / MultilineTextInput / PasswordInput; placeholder exposed while empty. |
| `ui.field(label)` | Wraps a control: label 13px medium foreground, optional description 11px muted, error 11px danger; `.required()` asterisk; `.error(msg)` sets invalid frame on the control (via `ui.invalid`); clicking label focuses control; label attached to control for AT. In `ui.form()` fields align labels in a right-aligned column. |
| `ui.checkbox(&mut bool, label)` | Row gap 8; box 15×15 radius 4; off = surface fill with border_strong rim (hover rim muted_fg mix), on = accent fill with accent_foreground 1.8px check; indeterminate = dash; label 13px fg; `.label_left()`, `.w_fill()`, `.indeterminate(bool)`; 0.14s animations; Space/Enter; Role CheckBox. |
| `ui.radio(&mut V, value, label)` / `radio_group` | Same geometry/rims as checkbox but circular; inner dot 38% of box in accent_foreground; groups gap 16 horizontal / 8 vertical; arrow keys move selection within group. |
| `ui.switch(&mut bool, label)` | Track 36×20 (small 28×16), radius full; off track border_strong mixed 30% muted_fg on hover, on track accent (hover accent_hover); thumb 16px circle (inset 10%), white when off blending to accent_foreground when on; stretches up to 4px while pressed; knob shadow blur 2, y1, black 18%; label gap 8, 13px fg; ring around track; `.label_left()`, `.w_fill()`, `.track_size(w,h)`, `.min_w()`, `.min_h()`; Role Switch. |
| `ui.slider(&mut V, range)` / `range_slider` | Track 6px pill muted, filled accent; thumb 16px circle accent with 6px surface core, 22px focus halo; value tooltip bubble above thumb; marks 2px ticks; `.step()`; keyboard arrows/Home/End/PageUp/PageDown; RangeSlider has two labelled thumbs (Minimum/Maximum), square fill between. |
| `ui.select(&mut V, &[(V,label)])` | Button-like field: height 32, px 12, radius 6, surface, border (hover strong, open accent + ring), value 13px fg, 10×6 chevron 1.5px muted_fg; optional clear ×; popup panel below (4px gap), radius 6, padding 4, options min-height 32, px 8, radius 4, sliding muted indicator, 10×8 accent check on selected, "No results" row (py 12 centered 11px muted), max list height 240; `.placeholder()`, `.clearable()`, `.groups()`, `.disabled_options()`, `.w()`, `.small()`, `.large()`. Role ComboBox. |
| `ui.combobox(&mut V, options)` / `multi_combobox` | Editable filter field + same popup list; multi shows chips height field−6, bg muted, radius 4, 12px text, × clear; field height eases when chips wrap; `.creatable(&mut Option<String>)` ("Create “x”" row), `.free_text()`, `.clearable()`, `.placeholder()`, `.groups()`. |
| `ui.segmented(&mut V, options)` | Height 28 (Medium 32), bg muted, radius 6, padding 3, gap 2; selected `surface` card radius 4 with shadow 4/1 sliding between items over 0.233s; item text 11/13px, px 10, muted→fg; disabled tabs dim; items are buttons with selected state. |
| `ui.tabs(&mut V, options)` | Height 32; card variant muted track radius 6 padding 3, selected surface card radius 4 shadow 4/1 sliding; `.line()` variant 2px foreground underline; `.icons()`, `.closable()` (18×18 × hover bg fg 8%), `.disabled_tabs()`, `.tab_min_w()`; Left/Right/Home/End, Delete closes; Roles TabList/Tab. |
| `ui.toggle(&mut bool, label)` / `toggle_group` | Standalone or grouped toggle button: height 24/32/40, px 7.14/10/12.86, radius 6 (4 inside group), optional 1px border_strong outline; hover bg muted, pressed bg secondary + fg text; icon = font+2, `.icon_only()` square, `.small()`, `.large()`. ToggleGroup single (Option) or multi (Vec), `.outline()` adds group border radius 6 with 3px padding/2px gap; roving focus, arrows move focus, Space/Enter press; Roles Group/Button toggled. |
| `ui.sidebar_item(&mut V, value, label)` | Navigation row: Style::item → min-height 32, gap 8, px 8, radius 4; selected/hover bg `muted` (lit animates), icon 15px `muted_foreground.mix(foreground,on)`, label 13px fg truncate, optional badge text; focus ring; Role Link (selected current). |

### Data widgets

| Widget | Look & metrics |
|---|---|
| `ui.table(&[TableColumn], rows)` | Frame padding 1, 1px border, radius 6; cells px 12 gap 12; row height 28 default (configurable); header text 11px bold muted, sortable arrows 12px (ArrowUp active fg / ArrowDown desc / muted 60% unsorted; arrow after title, before title when align End); resizable 7px handle bar with accent glow, step 16px, min column 40; rows striped variant (50% muted zebra) or hover muted; selected rows accent 14% tint; multi-select with Cmd/Ctrl/Shift, Cmd/Ctrl+A, Shift+arrows; keyboard Up/Down/PageUp/Down/Home/End/Enter; horizontal scroll when columns overflow; empty text centered muted using 3-row height; scrollbar Hover with 14px gutter. Roles Table/ColumnHeader/Splitter/Row. |
| `ui.tree(&mut Option<T>)` / `.selection(BTreeSet<T>)` | Rows height 28 stacked; selected row fill accent 8% (16% when tree has keyboard focus), hover muted, pill h26 offset 1 radius 4; 14px rotating chevron (1.25px, muted 70%) + 16px indent guides (1px border); optional 16px icon; label 13px truncate; expansion animated 0.233s clipped; keyboard Left/Right/Up/Down/Home/End/Enter/Space; multi-select; Roles TreeItem with level/selected/expanded. |
| `ui.list` | See Layout. |
| `ui.pagination(&mut usize, pages)` | Row gap 4 of small/medium buttons, previous/next chevrons, max 5 siblings, ellipsis; locale "Page N"/"Pagination". Not used by Resonitex. |
| `ui.number_input(&mut N, range)` | Text field + two icon-only stepper buttons (Minus/Plus, Secondary style, repeat 400/80ms) placed after field by default (`.steppers_start()`, `.steppers_around()`, `.no_steppers()`); field height 24/32/40; `.step()`, `.decimals()`, `.prefix()`, `.suffix()`; Up/Down step; Role SpinButton. |
| `ui.color_picker(&mut Color)` | Trigger field (32px, px 8, gap 8, 16×16 rounded-4 swatch + mono hex 11px); popup panel padding 10.5 gap 10.5: 224×140 saturation/value canvas (rounded 6, knob 8px white + inner colour), hue bar 10px, optional alpha bar, preview 24×24 + hex input 24px, optional presets 20×20 rounded-4 swatches with focus ring; keyboard arrows, Home/End. Not used by Resonitex. |
| `ui.time_input(&mut Option<Time>)` | Segmented HH : MM [AM/PM] field height 24/32/40, px 11, radius 6, surface, focus accent+ring; segment cells h−8 px 1 radius 4, focused bg accent 18%, text 13px (empty segments show two hyphens muted); optional Minus/Plus steppers right; type digits, arrows step, Backspace clear, Tab between segments; Roles SpinButton. Not used by Resonitex. |
| `ui.date_picker` / `date_range_picker` | Field + calendar popup described above. Not used by Resonitex. |
| `ui.reorderable` | List with drag reordering; lifted row shadow + muted bg, drop indicator 2px accent line; animations over REVEAL. Not used by Resonitex. |

### Popups, menus, overlays

| Widget | Look & metrics |
|---|---|
| `tooltip(text)` / `ui.tooltip_with(&resp, text)` | 100ms delay (warm 500ms), immediate on keyboard focus; max-width 320, padding x8 y4, bg `tooltip`, fg `tooltip_foreground`, radius 4, 11px; optional 60% alpha shortcut at end; custom children use tooltip theme, forced 11px; Role Tooltip; fade 0.14s. |
| `ui.popover(&trigger)` | Floating panel: padding 14, gap 10.5, radius 10, surface, border, shadow 16/4, 4px gap below trigger; click toggles; Escape/outside click closes; returns Option<R> (None closed); fade 0.14s; Role Group. |
| `ui.hover_card(&trigger)` | Opens after 500ms hover / on keyboard focus; closes after 300ms leave; same panel style (padding 14, gap 8); Role Group; fade 0.14s. |
| `ui.popconfirm(&trigger, title)` | Popover width 260: title 13px medium, optional 11px muted description, buttons right gap 8 (Cancel outline Small 28px, Confirm primary/danger Small 28px); danger focuses Cancel; Escape/outside cancels; returns `.confirmed()`; fade 0.14s; Role AlertDialog. |
| `ui.dropdown_menu(&trigger)` / `ui.context_menu(&target)` | Panel min-width 192, padding 4, radius 6, surface, border, shadow 16/4, fade 0.14s; menu rows min-height 32, px 8, gap 8, radius 4, 13px text, optional 15px icon, optional 11px muted description below (py 6), optional shortcut 11px muted after 16px spacer, submenu chevron 10px, check mark 10×8 accent; active row sliding muted indicator 0.233s; separator py 4; label row 11px medium muted px 8 pt 6 pb 4; danger text/icon danger; Up/Down/Left/Right/Enter/Escape; submenu open delay 300ms/travel 600ms. `ui.menu_bar()` adds a bar (bg background, gap 2, px 4, py 2, 1px bottom border) with menu titles 24px high, px 8, radius 4, hover/open muted. |
| `ui.dialog(key)` | Modal: scrim (theme scrim) full window; panel centered, width 512 (max window−32), padding 20, gap 16, radius 10, surface, border, shadow 40/16 doubled alpha, rises 8px while fading in over 0.233s; title ~15px semibold + optional muted description; scroll if tall; Escape/scrim closes (scrim optional); focus trap + restore; Role Dialog modal. `.title()`, `.w()`, `.panel()`, `.children()`. |
| `ui.alert_dialog(key, title)` | Same modal style width 420; title + description; Cancel outline Medium (32) + Confirm primary/danger Medium; initial focus Confirm (Cancel if danger); scrim click ignored; Escape cancels; `.confirmed()`; Role AlertDialog. |
| `ui.sheet(key)` | Edge modal panel: default right, width 384 (or 320 for top/bottom), padding 20, gap 16, radius 10, shadow 40/8, floats 8px from window edge, slides in over 0.233s; scrim; title+description header; Escape/scrim closes; Role Dialog. |
| `ui.drawer(key)` | Bottom sheet: default width 480 (capped window−40), padding 20, radius 15 (top corners), surface, border, shadow 24/−4, grip strip 20px with 36×4 handle radius 2 border_strong; drag down >min(120px, height/3) dismisses; scrim follows drag; slide 0.233s; Role Dialog. |
| `ui.toast(text)` | See Components; width 360, padding 12, gap 12, radius 10, surface, border, shadow 16/4; stack bottom-right with insets (12/12/12/32 in app), 3 visible, peek 10 & inset 12 per older; 4s auto-dismiss (8s with action); close button 18px circle; tone icons 16px; Roles Status live. |
| `ui.reveal(key, open)` | Fade content in/out over 0.14s; children receive shown 0–1; content inert while closing; restores focus to trigger. |
| `ui.floating_panel` | See Layout. |

## Page Specifications

Every screen of Resonitex is specified below. Shared atoms (buttons, inputs, cards, bubbles, dialogs) follow the `Components` chapter; these sections define layout, exact sizes, page-specific components, states, interactions, keyboard shortcuts, and copy. Measurements are logical px at text scale 1 with the default Flexoki palette (dark values first; light values mirror via the palette — see Colors). For every page assume: pane background = `background` (`panel_bg`), pane border = 1px `border`, radius 10, 6px gaps; page text uses `foreground` unless noted; all copy is localized and quoted in English from `en/main.ftl`.

### Shell & Navigation Chrome (applies to every signed-in page)

#### Layout tree and exact geometry

- **Window**: 1160×680 centered, min 860×540, custom app frame by default; transparent window only under the conditions described in CPUI Foundation. Outer container: column fill, background `frame` (`#121211` dark / `#ece9de` light) at `window_opacity`, plus 1px `border` outline when app-drawn frame.
- **Main row**: fills height above status bar; padding left/right **6px**, top **6px**, no bottom padding; gap **6px** between rail and main column (custom frame).
  - **Rail card**: full height, width **52px collapsed ↔ 184px expanded** animated over **0.18s EaseOut**; radius **10px**; background `panel_bg(theme)`; 1px `border`; overflow hidden. Inside: column, padding **8px** (top **6px**), gap **2px**:
    1. **Account block** at the top (trigger opens account dropdown menu). Expanded: row h **44px**, px 8, gap 8, items center, radius 6, hover bg `muted`. Content: 28px avatar with presence dot (8.4px, ring 2px `background`); text column gap 0: display name 11px medium truncate (`foreground`), second row gap 5: 5×5 status dot + 10px status label muted truncate (status = presence label when connected/demo, else connection label). Collapsed: row h **40px**, centered; 36×36 circle wrapping 28px avatar (no avatar dot) + manual 8×8 status dot ringed 2px `background` at bottom-right (offset 3px). Hover bg `muted`. **Not keyboard-focusable** (pointer only; no focus ring).
    2. **Nav list**: 8 pages + Settings bottom in this order: Chats, Contacts, Worlds, Discover, Inventory, Mods, Activity, Status; then spacer, 1px separator inset 8px, **Settings**.
  - **Rail item (expanded)**: row w_fill h **34px**, px 8, gap 8, radius **6px**. Active: bg `muted`, 3×15px accent indicator pill (radius 2) at far left, 16px icon accent (`foreground` for text), label **11px** (0.5px? FS_SMALL) medium only when active, truncate, `foreground`; inactive: transparent bg, 16px icon `muted_foreground`, label 11px regular `muted_foreground`. Hover (inactive): bg `muted` (0.14s); pressed: bg `secondary` (= muted in Flexoki). **Unread badge**: only on Chats (total unread across conversations, values shown `min(99)`) and Mods (prerequisite issue count 0–2, RML/Harmony missing/unknown/outdated) — CPUI Warning badge at the row end after spacer (tint orange 16% opaque eq. #3a291d, text #d8834a dark / #9a4514 light, 11px, px 8 py 2, radius full): shows "1"…"99". No badge on other pages. Clicking active page does nothing; clicking another navigates and persists `prefs.last_page`. Nav items are **pointer-only containers** (no focus ring/Tab stop).
  - **Rail item (collapsed)**: row w_fill h **36px**, centered, radius **8px**; 18px icon; if badge > 0 show a **6×6px accent dot** with 2px `background` ring absolutely positioned top 5px right 5px instead of a numeric badge. Active/hover/pressed backgrounds as expanded.
  - **Text fade during expansion**: labels/badges render only once expansion > **0.55**; wrapper opacity = clamp((expansion − 0.45)/0.45, 0, 1); rows swap templates at the threshold (no morphing).
  - **System-decoration mode** (instead of title bar): a 4px wide full-height column with 1px horizontal margins between rail and main (rounded 2px): completely transparent at rest, hover `accent` at 50% alpha, pressed at 75% alpha, pointer cursor; click toggles sidebar. Total gap remains 6px.
  - **Main column** (no enclosing card; title bar and panes sit on the frame):
    - **Custom title bar** (custom frame only): row h **40px**, w_fill, px 8, gap 4, items center, `drag_window()`, opacity **0.72** when window unfocused else 1.0. Left: 32px ghost icon-only `Sidebar` button tooltip/accessible "Collapse sidebar" (toggles sidebar) → page title **12.5px medium `muted_foreground`** truncate → spacer → window controls. No logo, no menu.
    - **Window controls** (right): 3 ghost icon-only buttons **32×32px**, radius 6, 15px icon, gap 4, tooltips/labels "Minimize" (`Minus`), "Maximize" (`WindowMaximize`) / "Restore" (`WindowRestore`), "Close" (`Close`); `tab_stop(false)`; maximize button uses `.maximize_button()`; close requests close. States: transparent → hover `muted` → pressed `muted` mixed 6% foreground; icons `foreground`; no special red close hover.
    - **Content area**: fills remainder, min-height 0. Pages render either a single full pane or a pane row (`pane_frame_style`: gap 6).
- **Status bar**: full-width row h **26px**, directly on frame, px **14**, gap **7**, items center; all text **11px** `muted_foreground`, tabular numerals; left-to-right (signed in): 6×6 dot → connection label → "·" → presence label → "·" → `@username` (in `foreground`) → "·" → 12px users icon + "Online friends: N" → spacer → "{used} of {total}" storage text + 72×6px storage progress (accent fill; Danger tone when ≥90% full) → "Resonitex {version}". Dot colour: when Connected/Demo, presence colour of the selected online status (online green, away yellow, busy red, sociable (blue), invisible/offline faint #71706b-ish); otherwise connection colour (Connected green, Connecting/Reconnecting yellow, Demo blue, Offline red). Connection labels: "Offline", "Connecting", "Connected", "Reconnecting in {seconds}s", "Demo data". Social-presence labels: "Looking to socialize", "Online", "Away", "Busy", "Invisible". Signed-out (Login screen): "Not signed in · api.resonite.com" left, version right.
- **Account dropdown menu** (anchored to account block; panel min-width 192, padding 4, radius 6, shadow 16/4, rows 32px): if >1 saved accounts: label "Accounts", one item per account `@username` (or `@user_id`) with check on active (clicking switches account), separator; presence statuses in order Sociable, Online, Away, Busy, Invisible with check on current; separator; "Add account…" (disabled in demo); "Copy user ID"; "Sign out". No language item here.
- **Split-list pages** (Chats, Contacts): list pane width = `split_list_width` default **304px** clamped **220–460px**, persisted (`prefs.split_list_width`); 6px resize divider column (canvas 6px × 100%); invisible at rest, 4px accent bar radius 2 centered at 50% alpha hover/focus, 75% pressed; cursor ResizeHorizontal; drag updates width live (grab offset 0–6px, measured from fixed list left edge), clamped 220–460; keys Left/Right ±12px, Home 220, End 460; role Splitter, label "Resize conversation list", aria value width, range (220,460); persisted on release / on key change.
- **Page reveal**: every page change wraps content in `ui.reveal(("page-body", page), true)`; content opacity animates **0.55 → 1.0** over CPUI reveal ≈0.233s EaseOut (REVEAL 5/3 × 0.14); first frame drawn at 0.55; backgrounded frames render statically at 1.0. No slide/translate.
- **Overlay order** (render_overlays): dialogs (CPUI modal) → image preview overlay (chats) → command palette overlay. Toasts are framework-drawn above everything after page content. Drop overlay renders above messages within the chat page.

#### Shared interactions & navigation rules

- **Global keys**: F5 / Mod+R → Refresh current page; Alt+Left → Back (Chats/Contacts clears selection; Inventory goes up a folder; others no-op); Mod+K → toggle command palette; Mod+F → open in-chat find (Chats with a selected conversation). All page-level shortcuts are suppressed while the image preview or command palette is open. `mod` = Cmd on macOS, Ctrl elsewhere.
- **Keyboard focus**: title-bar icon buttons are removed from Tab order, but all page controls, inputs, lists' interactive children, sidebar items (Settings) and dialogs are focusable; keyboard focus shows the 3px accent ring. Rail nav items are pointer-only. The splitter, image preview, palette and dialogs are keyboard operable.
- **Dashboard panels keep their own scroll**: find the primary scroll area per page (lists virtualize; detail panels use `ui.scroll()` with auto scrollbars; 14px gutter where used).
- **Loading/empty/error conventions**: big page loading = animated 6-petal logomark (56px) + heading + muted sentence (Status, etc.) or `ui.spinner` in headers while refreshing; empty = `ui.empty` title/description (often icon tile); errors = danger toast + inline `ui.empty` with Retry where applicable.

#### Dialogs, overlays, file dialogs (global)

All dialogs use CPUI `ui.dialog` (512px wide) or `ui.alert_dialog` (420px wide): scrim (black 68% dark/32% light), centered panel, padding 20, gap 16, radius 10, `surface`, 1px border, shadow 40/16 (alpha ×2.5), rise 8px + fade over **0.233s** (REVEAL 5/3 × 0.14); focus trap; Escape/scrim dismiss (alert dialogs ignore scrim click; Escape cancels); focus restored; content scrolls if taller than window; buttons right-aligned gap 8px. Specific dialogs:

1. **Add contact** (dialog, title "Add contact"): muted 11px hint "Requests are sent through Resonite. They can accept or ignore it in game."; autofocus search input placeholder+aria "Search by username or paste a U- id" (rejects multiline paste; changes trigger debounced user search); while busy an 18px spinner row; result rows = full-width Secondary buttons 32px labeled "Display Name (username)", clicking sends a contact request; footer "Cancel" (Secondary). Escape/scrim closes.
2. **Remove contact** (alert dialog, title "Remove contact", description "Remove {name} from your Resonite contacts?", confirm button "Remove", danger, Cancel outline): initial focus Cancel; Escape cancels; scrim ignored. Confirming sends ContactAction::Remove and closes.
3. **Clear message history** (alert dialog, title "Clear message history", description "Remove every cached message and activity entry for this account? Contacts, tags and notes stay. This cannot be undone.", confirm "Clear history", danger): same button/focus rules.
4. **New folder** (dialog, title "New folder"): muted 11px body "Create a folder in the current inventory location."; autofocus text input placeholder+aria "Folder name" (reject multiline; Enter submits); footer Cancel + primary "Create folder".
5. **Delete item** (dialog, title "Delete item"): if target is a folder: muted 11px body "This folder and everything inside it will be deleted. Type DELETE to confirm." + autofocus input placeholder/aria "DELETE"; if a record: muted 11px body "Permanently delete “{name}” from your inventory?". Footer Cancel + danger "Delete"; when folder confirmation doesn't match (trimmed, case-insensitive "DELETE"), Delete is disabled and `focusable_when_disabled(true)` with tooltip/aria-description "Type the confirmation phrase to delete."; clicking deletes.
6. **Confirm migration** (dialog, title "Confirm migration"): body 11px default color "Copy the current data and cache to these paths: {data} and {cache}. The original folders are kept."; muted hint "Type “{phrase}” exactly to confirm."; autofocus input placeholder+aria "I understand the risks"; while running: 11px progress label ("Copying…" or "{done} / {total}") + full-width 6px progress bar (indeterminate when total 0); error line 11px danger; footer Cancel + primary "Copy data and cache", both disabled while running and kept focusable with tooltip/aria "Wait for the running copy to finish."; Escape/scrim while running reopens the dialog next frame (progress must remain visible).
7. **File dialogs** (native, non-blocking, key `"resonitex-file-dialog"`): Upload = open_file any; Download = save_file default filename; Media = open_file with filters "Images" (png,jpg,jpeg,webp,gif,bmp) and "Audio" (wav,ogg,mp3,flac); GamePath = open_folder; ImageSavePath = open_folder (starting at current saved dir if it exists); ModsPath = open_folder titled "Select Resonite folder". Unavailable → danger toast "The system could not open a file dialog."; Cancelled only matters for ModsPath (clears pending); Chosen routes the path to the requesting flow.
8. **Toasts**: bottom-right stack, max 3 visible, 360px wide, insets 12/12/12/32, padding 12, radius 10, shadow 16/4, auto-dismiss 4s (8s with action), hover/focus pauses, close button 18px circle at top-right corner; info toasts default, error banners use `.danger()` (assertive). The app's banner state (info/error notices from events) is bridged to `ui.toast`: `BannerTone::Error` → `.danger()`, else default; shown once per banner sequence.
9. **Background frame**: when backgrounded/minimized/tray-hidden, only a flat rectangle filled with `frame_color` at `window_opacity` is rendered — no panes, no loading logo, no spinners, no animations.

### Login (signed-out screen)

**Purpose**: sign in to a Resonite account (including optional 2FA), resume a saved account, or add another account without losing the current session. No network data except the sign-in call.

**Chrome**: shares the shell frame: outer column fill, `frame` background at `window_opacity`, 1px `border` when app-drawn frame; custom title bar 40px with title "Sign in" (12.5px medium muted truncate, no sidebar toggle) + window controls, drag region, opacity 0.72 unfocused; content row px 6 pt 6; status bar 26px showing left "Not signed in · api.resonite.com" and right "Resonitex 1.0.0-beta.3" (11px muted). Login content area: `row fill gap 6`.

**Layout**:
- `compact = available_width < 860` → feature pane hidden.
- Vertical centering: `top_pad = clamp((window_h − chrome_height − 420)/2, 16, 160)`, where chrome_height is estimated 78px (custom frame: 40 title bar + 26 status bar + margins) or 36px (system decorations). Applied as top padding inside both panes.
- **Left feature pane** (when not compact): pane width **360px**, radius 10, background `panel_bg`, 1px border, overflow hidden; scrollable column px **28**, pt `top_pad`, pb 16, gap 16:
  - Brand block gap 4: "Resonitex" **21px semibold foreground**; tagline "A desktop companion for Resonite" **12.5px** in `readable_secondary` (`foreground` mixed 28% into `background`, contrast-checked; dark ≈ #9c9b94, light ≈ #53514e).
  - 1px separator.
  - Intro 12.5px secondary: "Chat with friends, keep notes, browse your inventory and manage Resonite mods from one desktop app."
  - Feature list column gap 9, four rows gap 8: 14px icon in accent + label 12.2px foreground: `chat` "Private messages and voice clips"; `users` "Contacts, notes and presence"; `inbox` "Personal inventory browser"; `package` "Mod management and discovery".
- **Right sign-in pane**: pane fills remaining width, scroll fill, centered; inner column **max-width 460px**, px **30**, pt `top_pad`, pb 28, gap **18px**:
  - Header column gap 4: title **24px semibold** — "Sign in to Resonitex" (or "Add another account" in add-account mode); subtitle **12.5px secondary** — "Continue with your Resonite account." (or "Sign in to another Resonite account. The current account stays saved.").
  - **Saved accounts block** (only when not adding account and saved accounts with tokens exist): uppercase `section_label` "SAVED ACCOUNTS" (11.5px semibold muted); full-width **Outline** buttons height 32, radius 6, leading `user` icon 15px, label "Continue as @{name}" (username, or raw user ID if username blank); disabled while busy (opacity 0.5). No avatars, no remove buttons. Clicking resumes that account (toast "That account is not available right now." on failure).
  - **Add-account mode**: a left-aligned ghost Small button "Back" with leading `chevron-left` icon (disabled while busy); saved-accounts list hidden; title/subtitle change; form reset.
  - **Form** column gap 14:
    - `ui.field("Username or email")` with error support; input height 32, `.reject_multiline_paste()`, disabled while busy, autofocus if username empty; Enter moves focus to password when password empty, otherwise submits; error message 11px danger under the field (danger border + ring on the input); label 13px medium.
    - `ui.field("Password")` with a custom framed row replacing the default field frame to host the eye toggle: row **h 32**, px **8**, gap 4, radius 6, `surface` bg, 1px border (normal `border`, hover `border_strong`, focus-within `accent` + 3px accent ring; when invalid all borders/ring `danger`). Inside: unframed password input (placeholder "Enter your password", masked unless revealed, disabled while busy) + ghost small icon-only eye button (28px, icon 13px `Eye`/`EyeOff`, tooltip "Show password"/"Hide password", disabled while busy). Clicking anywhere else in the frame focuses the input; hovering frame (not the eye) shows text cursor. Enter: if username empty → field error "Enter your username first."; else submits.
    - **TOTP area** (one of two): when shown, `ui.field("Two-factor code")` with description "The current code from your authenticator app." and error support; input `.max_length(6)`, autofocus, reject multiline paste, disabled while busy; Enter submits; below it a **link** small button (11px accent text, px 2, height 28) "Use password only". When hidden: link small button "Use a two-factor code" which reveals the TOTP field and focuses it. TOTP auto-reveals when the server rejects with a 2FA/totp error.
  - **General error**: when an error is not tied to a field, render `ui.alert(error).danger()` — inline row px 12 py 10 gap 10 radius 6, danger 14% tint bg (opaque eq. dark #372725 / light #f4dfd4), readable danger text/icon (16px Error icon), 13px message.
  - **Submit**: primary button `.w_fill()` `.loading(busy)`, height 32, radius 6, accent bg + `accent_foreground` text; label "Sign in" or "Signing in…" (spinner in place of icon while loading, disabled).
  - **Disclaimer** (11.5px secondary): "Unofficial client. Your session token is stored locally in your config directory."
  - **Focus management**: autofocus Username if empty else Password on first launch/reset; field errors refocus their field; after revealing TOTP focus TOTP; after "Use password only" focus Password; after submitting from username with empty password focus Password. Any edit clears the login error.
- **Validation & error strings**: empty username → "Enter your username." (Username field); empty password → "Enter your password." (Password); TOTP mode with empty code → "This account uses two-factor authentication. Enter the current code." (TOTP). Server errors mapped: invalid credentials → "Incorrect username or password."; totp required → "This account uses two-factor authentication. Enter your code."; bad code → "That two-factor code was not accepted. Try the current code."; rejected 401/403 → "Resonite rejected the sign-in request."; network → "Could not reach Resonite. Check your connection and try again."; session expiry → "Your session expired. Sign in to Resonite again." (general alert). Success clears form and shows toast "Signed in." (and store warnings if any).
- **States**: all inputs/links/eye/saved buttons disabled at opacity 0.5 while busy; submit shows spinner + "Signing in…". Adding-account mode never forgets/revokes the current token. No remember-me, language selector, logo image, or sign-up link.

---

### Messages / Chats

**Purpose**: the default page. A resizable conversation list (left, 304px default) and the selected conversation (right) with optional 300px contact profile pane. Real-time one-to-one chat, rich text, attachments, voice clips, session invites, item messages, in-chat search, drafts, replies, delivery states.

#### Layout

- Split page: list pane (split width, default 304, clamped 220–460, pane card) + 6px divider column (invisible accent strip on hover/focus) + main area. Main area when a peer is selected: chat pane (fills) + if `detail_open` and available width ≥ **720px**, a **300px** profile pane; gap 6 between chat and profile.
- Chat pane column: chat header (min-height 64, px 16, gap 10) → optional find bar (separated by 1px rules top/bottom) → 1px separator → message list (fills, centered column max-width **820px**, px 16) → composer.
- No peer selected: full main pane with `ui.empty`: title "No conversation selected", icon `MessageSquare` (40px tile, 22px icon), description "Pick a conversation on the left, or open a contact and send the first message."
- If `ui.files_hovering()`: drag-and-drop overlay over the chat page content (accent 6% tint, centered dashed card, 16px paperclip accent, "Drop files here to attach" 12.2px medium).

#### Conversation list pane

- Header row px 16 pt 12 pb 8 gap 8, items center: column gap 1 with title **"Messages" 18px semibold** + subtitle **"Conversations" 11px muted**; spacer.
- Search container px 16 pb 10: framed text input placeholder + aria-label **"Search conversations and messages"**, reject multiline paste, w_fill (height 32, surface, radius 6, hover border_strong, focus accent + ring). Matches: peer name, preview text, or any cached message body across conversations (max 400 hits); message-body match replaces the preview with a 160-char snippet centred on the first match with ellipses. Toggling search clears? no explicit clear button.
- Empty: if query empty → 11px muted "No conversations yet. Open a contact and send a message." (p 16); if query non-empty → "No conversations match that search."
- List: `ui.list` gap px 8 pb 8, estimated row height 64, virtualized, keyed by peer id, scrollbar Auto with 14px gutter, rows sorted **pinned first**, then newest activity descending, then name ascending.
- **Conversation row**: min-height **62px**, px 8, gap 10, items center, **radius 10**, states:
  - selected: bg accent **13% alpha**; hover selected: accent 20%; pressed selected: accent 26%;
  - unselected hover: `muted`; pressed: `secondary`; normal transparent; transition 0.14s.
  - Children: **36px avatar** with presence dot (10.8px, ring 2px background) wrapped in avatar hover card (open 500ms/focus; max-width 240; semibold 13px name, 11px muted @username, optional 6px dot + 11px status; hidden if all empty); text column gap 2:
    - top row gap 4: rich-text name in Plain mode 13.4px/18 medium (500) foreground truncate + spacer + time **10.5px muted tabular** (`format::list_time_at`: today `HH:MM`, yesterday "Yesterday", within 7 days localized short weekday, same year "`D Mon`" / zh/ja "M月D日", older "`D Month YYYY`" / "YYYY年M月D日").
    - bottom row gap 6: preview Plain-mode 11.8px/16 truncate, colour `foreground` at 82% alpha if unread > 0 else `muted_foreground` (previews: "Session invite · name", "Session invite", "Voice message", "Item · name", "Sent an item", "Asked to join", "Credit transfer", "Message", prefixed "You: " for own messages); if unread > 0: Warning badge `min(99)` (pill 11px, tinted orange bg, readable orange text).
  - Pinned state has no visual marker beyond sort order. No row dividers.

#### Chat header

- Row min-height 64, px 16, gap 10, items center:
  - 36px avatar with presence dot + hover card.
  - Column w_fill min-w 0 gap 1: line 1 gap 6 items center: display name plain text **15px semibold truncate** + "DEMO" neutral badge (11px) in demo mode; line 2 gap 5 items center: **6×6 presence dot** + status line 11px muted truncate (e.g. "Online", "In {session}", "Away · {session}", "Last seen …", "Offline").
  - Two ghost icon-only 32px buttons: Pin (`Pin` icon; tooltip/label "Pin" or "Unpin"; toggles pinned + re-sorts list; persistence error toast) and Details (`Sidebar` icon; label "Details"; toggles the 300px profile pane). No active-state highlight on either; no menu.

#### In-chat find bar (`Mod+F`)

- Opens below the header with 1px separators; focus moves to input.
- Row 1 px 16 py 8 gap 6: 14px search icon muted + framed input placeholder/aria "Search in this conversation", reject multiline paste, w_fill.
- Row 2 px 16 pb 8 gap 6: counter 11px muted tabular ("N / total", or "No matches" when query non-empty and zero matches; hidden when query empty) + spacer + three ghost small icon-only 28px buttons: Previous match (`chevron-up`), Next match (`chevron-down`), Close search (`x`), labels/tooltips as named; prev/next disabled when zero matches.
- Matching: substring, case-insensitive over copy text of messages; input change jumps to the **last** match and scrolls; Enter = +1, Shift+Enter = −1, wrap-around; Prev/Next step; Escape closes and clears query/matches. Only the active match bubble gets a **1px accent border** (meta bubbles ignore). Counter starts "1 / N" indexing.
- Command ignored while preview/palette open or no conversation selected.

#### Message list

- Container row fill centered px 16; inner column w_fill **max-width 820**, height fill; `ui.list` virtualized, estimated row height 72, keyed by message id, stick-to-end, scrollbar Auto + 14px gutter; `scroll_to_row` for find searches. Bubble column max width: outgoing = clamp(pane_width − 8 − 65, 160, 560); incoming = clamp(pane_width − 41 − 65, 160, 560) (65 = 56 action rail + 9 gap).
- Empty thread: `ui.empty` title "No messages with {name}", icon `MessageSquare`, description "Send the first message below."
- **Day divider** before first message of a local day (different from previous): row py 9 gap 10 — two 1px `border` lines (left/right fill, min-width 16) around label 10.5px muted tabular ("Today", "Yesterday", or full date "5 May 2025" / "2025年5月5日").
- **Grouping**: messages from the same sender within **< 300 seconds** on the same local day are grouped: grouped rows omit header/avatar and use 4px top margin (12px for new group).
- **Row anatomy**:
  - Leading gutter: outgoing → flexible spacer (bubble right-aligned); incoming first of group → 28px avatar (no presence dot, no hover card); incoming grouped → 28px invisible spacer.
  - Header row (first of group; margin-right = 65px for outgoing): sender display name in Plain mode 10.5px muted (incoming only) + clock "HH:MM" 24h 10.5px muted tabular; outgoing shows only clock. Right-aligned for outgoing.
  - Bubble row gap 9 items-end: bubble (column max width, right-aligned if outgoing) + hover action rail 56×28px.
  - **Hover action rail**: visible when pointer lies within bubble rect expanded by 65px to the right and bubble's y range (or when over the rail itself); two slots of 28px ghost small icon-only buttons: (a) for object messages a Download button (`download` icon, label "Download"); otherwise a Copy button (Copy→Check for 2s, aria-label "Copy message") when copy text non-empty; (b) Reply button (`quote` icon, label "Reply"). No background on rail.
  - **Context menu** (right-click on bubble/text): items "Copy message" (if copy text non-empty; copies to clipboard) and "Reply".
- **Text bubble**: radius **12** (shared `MESSAGE_CARD_RADIUS = 12.0` with the invite, voice, object and meta cards), padding **9px (vertical) / 12px (horizontal)**, 1px border `border` (active find match `accent`), bg **`muted` outgoing / `surface` incoming**, body rich text Message mode 13.2px/19.5px `foreground` selectable.
- **Session invite bubble** (message kind Invite; payload with name): card max-width min(bubble max, **326px**), padding 12, gap 8, radius **12**, bg `surface`, 1px border (accent on active match):
  - Header row gap 6: 12px `Globe` icon accent + "SESSION INVITE" (all caps literal) 10.5px accent.
  - Name: Plain mode 13.5px/19 semibold foreground (fallback "Session invite").
  - Description (if any): Emphasis mode 12.2px/18 at 82% foreground.
  - Meta (if any) 10.5px muted: "@host · active/max · access".
  - URL (if any): Link small button "Copy session link" (28px, 11px accent); copies URL; no toast.
  - Missing payload → falls back to a normal text bubble with padding 10, rounded 12, bg `surface`.
- **Voice bubble**: row max-width bubble max, padding **8**, gap **10**, items center, radius **12**, bg `surface`, 1px border:
  - Play button ghost small icon-only 28px: icon `refresh` while loading (disabled), `pause` while playing, `play` otherwise; click toggles play/pause/resume/load (no tooltip beyond icon name string).
  - Waveform: 8 bars width **2px**, radius 1, heights [6,10,15,9,13,7,11,5], gap 2; accent when playing or paused, else `muted_foreground` 55% alpha. Static (no progress animation).
  - Text column gap 1: title 12.2px medium foreground (payload name, or "Voice message"); detail 10.5px muted tabular: duration "MM:SS" when known, else "Loading audio…" while loading, else "Voice message". Error line (if any) 10.5px danger.
- **Object / item card** (message kind Object with readable record): column, width computed from image aspect: `scale=min(300/w,300/h)`, display_w clamp 160–300, display_h clamp 80–300, then capped to bubble max (scale down, min height 48); max height 1024, radius **12**, bg `surface`, 1px border, overflow hidden.
  - Thumbnail block (if loaded): background `muted`; hover opacity **0.92**, pressed **0.82**, cursor ZoomIn; click opens image preview. Loading shows skeleton; no image → placeholder row height **76px** centered with 36px `package` icon `muted_foreground`.
  - Footer padding 10 gap 2: title in Message-mode rich text 12.2px/18 (fallback "Sent an item"); meta row gap 6: 10.5px muted tabular "`Type · Size`" (Type localized record type; Size binary "1.50 MiB"; type only when size 0) + spacer + small copy button for resrec URL (aria "Copy ID").
  - Unreadable/missing record → **meta bubble** with `package` icon, title "Sent an item", padding 10, gap 8, radius 12, `surface`, border.
- **Meta bubbles** (kind InviteRequest / Credit / Other): row gap 8, padding **10**, items center, radius **12**, bg `surface`, 1px fixed `border`; 14px muted icon + title 12.2px medium: `user-plus` "Asked to join"; `check` "Credit transfer"; `alert` "Unsupported message".
- **Delivery status row** under the **last outgoing** message (Sent shows "Read"/"Sent" only there; non-Sent always shows): row gap 4, aligned to bubble right edge: labels **10.5px**: "Sending…" muted; "Not delivered" **danger** + inline Link small button "Retry" (28px, 11px accent, hover accent_hover); "Read" **accent**; "Sent" muted. Failed sends reuse the message id on Retry; text sends time out after 8s, media after 120s.
- **Copy text** per kind: text plain; invite = non-empty lines of name/description/meta/url or plain body; sound = name or "Voice message"; object = name + newline + resrec URL; others localized labels. **Reply** stores a 90-char whitespace-collapsed snippet (ellipsis if longer; fallback "Unsupported message"); sent message is prefixed with Resonite rich-text quote: `<color=mid.cyan>▎</color> <i><color=neutrals.midlight>{snippet}</color></i>\n{text}` (bar #458fab + italic #86888b snippet, no sender name) escaped with `<noparse>` for `<`.

#### Composer

- Outer row w_fill centered px 16 pt 4 pb 16. Card: column w_fill max-width **820**, padding **10**, gap **6**, radius **12**, bg `surface`, 1px `border`; hover border `border_strong`; focus-within adds 3px accent ring around the card; input itself unframed.
- Content order:
  1. **Pending reply bar** (if replying): row w_fill gap 8 items center px 8 py 6 radius 8, bg `background`, 1px border; 12px `quote` icon accent; snippet 11.5px muted truncate; ghost small icon-only 28px × "Cancel reply" tooltip. Cleared on send or conversation switch.
  2. **Upload progress line** (if uploading): row w_fill px 4 gap 6; text "`Stage · N%`" **10.5px accent** tabular; stages "Reading…", "Preparing…", "Uploading…", "Saving…"; no bar/cancel.
  3. **Input**: unframed text input placeholder/aria "Write a message", w_fill, single-line, 13px fg, placeholder muted; typing persists draft per contact in SQLite (survives restart/account switch); paste of an image clipboard attaches "Clipboard image.png" PNG; Enter submits when allowed (trimmed non-empty, peer selected, not recording).
  4. **Controls row** gap 2, px 2:
     - Attach: ghost small icon-only 28px `paperclip`, label "Sent an item" (from `message-item`), opens native picker filtered Images/Audio.
     - Record: ghost small icon-only 28px `mic`, label "Voice message"; starts microphone recording (toast "Recording. Press the microphone again to send."), or stops/sends if recording; unavailable mic → toast "The microphone is unavailable."; clip cap 10 MiB.
     - spacer.
     - Send: **primary** icon-only **32×32**, radius 6, `send` icon in `accent_foreground`, label/tooltip "Send"; disabled (opacity 0.5) when cannot send.
  5. **Recording state** replaces attach+record with: 7×7 danger dot; elapsed "MM:SS" 11px medium danger tabular; ghost small "Cancel" (28px, 11px); danger small "Stop" (28px, 11px danger_foreground); spacer; disabled Send. Timer repaints every 250ms.
- Drag & drop files over the chat page: overlay; first supported file (png/jpg/jpeg/webp/gif/bmp/wav/ogg/mp3/flac) is attached. Attachment size cap 25 MiB (voice 10 MiB); oversize error toast "The attachment is too large."; failures toast "Could not send the attachment." and mark the outgoing message Not delivered with Retry. Sending in demo marks Sent immediately.
- Draft persistence: `composer_drafts` per peer + SQLite `drafts`; restored on select/restart; spilled to session cache when backgrounded (≤1 MiB); cleared on successful send/logout.

#### Contact profile pane (300px, when open and width ≥720)

Reuses the Contacts detail panel (`render_person_panel` with message button hidden): 62px avatar with presence dot, name **22px/28 semibold**, @username + contact relation 11px muted, presence row 6px dot + status 11px muted; incoming request banner (surface card padding 10 radius 8 with Ignore/Accept small buttons); About (bio in Emphasis mode 12.5/19 at 82% foreground, selectable; "No profile description." when empty); Public worlds list; Private note editor (Edit/Save); Tags editor (chips with ×, input + Add); Details rows (Username, User ID, Registered full date, Last message time/date). Scrollable with auto scrollbar. (For exact section order/styles see Contacts.)

#### Image preview overlay

- Opens by clicking an object card thumbnail; blocks page shortcuts; ignores file drops while open.
- Full-window overlay scrim = `t.scrim` at **0.86×** alpha; focusable custom area covering the stage (role Group, label = image title or "Image preview", description "+ and − zoom · 0 resets · Esc closes").
- Fit: base size = image scaled by `min((window_w−48)/w, (window_h−80)/h, 1.0)` (never upscale); center x window center, y 56 + area_h/2 (area height = window_h−80).
- Zoom **0.25×–16×** relative to fit: wheel factor `exp(-scroll/200)`; pinch; keys `+`/`=` ×1.25, `-`/`_` ÷1.25, `0` reset zoom+pan; zoom anchors at pointer/pinch center keeping that point fixed; pan clamped so image edges stay inside the stage (max pan = (scaled−area)/2 ≥ 0). Left-drag pans when press starts below y=56 (cursor Grab over image, Grabbing while dragging). Clicking the background outside the image closes; Escape closes.
- Rendering: image centered at zoom/pan; while decoding show 24px spinner centered; failure text "Image unavailable" 11px foreground; preview bitmap stays while original decodes.
- Top-left status pill (offset 12/12; only for original-image states): row padding 6 / px 10, radius 10, bg `surface`, border; 12.5px medium: "Loading original image…", "This item is not an image", "Could not load the original image".
- Top-right toolbar pill (offset 12/12; max-width min(window_w−24, 420); padding 6 / px 10; gap 8; radius 10; bg `surface`; border; items center): title 12.5px medium truncate (fallback "Sent an item"); zoom percentage 11px muted tabular; ghost small icon-only 28px buttons: Zoom out (`minus`, "Zoom out", repeat-on-hold 400/80ms), Zoom in (`plus`, "Zoom in", repeat), Preview original image (`image`, disabled while loading/ready), Copy image (`copy`, disabled without bitmap; copies as image), Save image (`download`, disabled without source; saves original if possible else preview PNG into image save dir with sanitized filename, dedupe " 2", " 3"; toast "Image saved to {path}" or "Could not save image: …"), Close (`x`, label "Close"). Save filename rules: sanitize title, trim dots/spaces, default "Resonitex image", max 80 chars.

#### Keyboard & accessibility summary (Chats)

`Mod+F` find; `Enter`/`Shift+Enter` in find; `Esc` closes find/preview; `Enter` sends; `Alt+Left` clears selection; splitter keys Left/Right/Home/End; image preview `+`/`−`/`0`/`Esc`; right-click menu Copy message/Reply; all icon buttons carry translated labels/tooltips; avatars expose plain names; splitter has Splitter role with value/range; messages' rich text selectable; empty states via `ui.empty`.

### Contacts

**Purpose**: split-list contacts page — address book list (left, resizable 304px) and a 720px-max centered detail panel for the selected person. Private notes/tags/pinning stay local; presence, requests and blocking sync with Resonite.

#### List pane

- Header row px 16 pt 12 pb 8 gap 8 items center: column gap 1: **"Address book" 18px semibold** + **"Friends, requests and blocking" 11px muted**; spacer; ghost icon-only 32px button `user-plus` tooltip/label **"Add contact"** (opens Add contact dialog). No tabs, no filter chips, no summary line.
- Search column px 16 pb 10: framed text input placeholder/aria **"Search contacts"**, reject multiline paste, w_fill; live filtering on every keystroke (name plain text or username, case-insensitive).
- Rows list: column px 8 pb 8; `ui.list` estimated row height 64, virtualized, keyed (`p:{id}`/`h:{key}`/`empty`), scrollbar Auto + gutter.
- **Row model**: only people with a contact record (friend, incoming request, outgoing request, blocked). Groups in order: **Requests** (incoming then outgoing, alphabetical), **Online**, **Offline**, **Blocked**; each non-empty group rendered with an uppercase `section_label` 11.5px semibold muted, px 8 pt 8 pb 4. Within group pinned first then name alphabetical. No rows matching → left-aligned 11px muted text in p 8: **"No contacts match this view."**
- **Person row**: wrapper pb 4; inner row w_fill min-height **60**, px 8, gap 10, items center, radius **10**:
  - selected: bg accent **13% alpha**; hover selected 19%; pressed selected 25%; hover unselected `muted`; pressed `secondary`; default transparent; 0.14s.
  - 36px avatar + 10.8px presence dot (2px background ring) + hover card max-width 240 (name 13.4px medium, @username 11px muted, 6px dot + 11px status).
  - text column gap 1:
    - line 1 gap 4: display name rich text Plain 13.4px/18 medium foreground truncate; if pinned an 11px accent Pin icon; spacer; Warning badge `min(99)` if unread thread count > 0.
    - line 2: status line Plain 12.2px/16 muted truncate: "In {session}", "In a session", "Online", "Away", "Busy · {session}"?, "Looking to socialize", "Last seen {ago}", "Offline" (exact table in Contacts notes).
  - No explicit Accept/Ignore buttons in rows; clicking row selects contact (clears note/tag editors, profile-worlds cache if peer changed, loads profile).
- No keyboard focus state (container-row, pointer-only); Back (Alt+Left) clears selection.

#### Detail pane

- No selection: `pane_style` fill + `ui.empty("Select a contact")` icon `Users`, description "Notes, tags and presence live here. Pick someone from the list, or add someone new."
- Selected: `pane_style` fill → scroll fill → centered row → column max-width **720** → person panel with padding **16**, gap **12**:
  - **Header row** items-start gap 14: 62px avatar with 16px presence dot (2.5px ring) + hover card max 260; identity column gap 3: display name Plain rich text **22px/28 semibold**; sub-row gap 6: "@username" 11px muted + relation 11px muted ("Contact" / "Wants to be contacts" / "Request sent" / "Not a contact"); presence row gap 5: 6×6 dot + status line 12.2px/16 muted truncate.
  - **Incoming request banner** (if incoming): surface card row w_fill p 10 gap 8 items center radius 8 border 1; text 11px "**{name} sent you a contact request.**" (w_fill); Small buttons: "Ignore" (Secondary) and "Accept" (Primary). Actions send Ignore/Accept and toast "Request ignored." / "Accepted {username}.".
  - **Action buttons row** (wrap, gap 8, Small buttons 28px): order & conditions:
    1. "Message" (Primary) when on Contacts page (opens conversation).
    2. "Pin"/"Unpin" (Secondary).
    3. "Copy ID" (Secondary; copies user id silently).
    4. "Unblock" (Outline) if blocked; else "Block" (Outline) if friend or outgoing.
    5. "Add contact" (Outline) if blocked or non-contact (not friend/incoming/outgoing).
    6. "Cancel request" (Outline) if outgoing.
    Toasts: add/unblock → "Contact request sent to {username}."; block → "Blocked {username}."; cancel → "Request ignored.".
  - **About**: separator; uppercase section label "ABOUT"; bio in Emphasis mode 12.5px/19 at 82% foreground selectable, or 11px muted "No profile description."
  - **Public worlds** (always for selected peer): uppercase label "PUBLIC WORLDS"; loading row 14px spinner + 11px muted "Loading public worlds…"; error 11px danger "Could not load public worlds."; empty 11px muted "No public worlds."; list of full-width Small ghost buttons (left-aligned, 11px foreground, hover muted), each plain-text world name, click opens `https://go.resonite.com/world/{owner}/{id}` externally.
  - **Presence** section (only if presence exists): separator? (notes: column gap 6 with label "PRESENCE") + `ui.description_list()`: items — Session ("Unnamed session" fallback), Population ("{active} / {max}", tabular), Client (raw version string), Mode (In game / Chat client / Headless / Bot / Unknown; only when online and session type ≠ GraphicalClient), Last seen ("{ago} ({date})"; only when offline and last seen known).
  - **Tags**: separator; label "TAGS"; chips row flex-wrap gap 5: each tag Neutral badge + ghost Small 28px × button tooltip/label "Remove" (removes tag; store error toast). Add row gap 6: text input placeholder/aria "Add a tag" + Secondary "Add" button (32px); Enter or Add appends trimmed tag (case-insensitive duplicate silently clears; empty no-op; store error toast).
  - **Private note**: separator; header row label "PRIVATE NOTE" + spacer + Link small button "Add" (empty) or "Edit" (non-empty). Editing: text input placeholder/aria "A private note about this person" (single-line, reject multiline) + right-aligned row gap 8: "Cancel" Small Secondary + "Save note" Small Primary; saves trimmed text (empty clears), closes editor, toast "Note saved."; store failure toast + editor stays. View: empty → 11px muted "Nothing yet. Notes stay on this device."; else 11px foreground selectable text.
  - **Details**: separator; label "DETAILS"; `ui.description_list()`: Username, User ID, Registered (full date "14 August 2021" / "2021年8月14日", tabular), Last message (local list time) only if a local thread exists.
  - **Remove contact**: only when friend or outgoing: separator + Small Outline button "Remove contact" → opens Remove contact alert dialog.
- **Dialogs**: Add contact (see global dialogs; 320ms debounce search; "U-" queries by id, else name search; spinner 18px while busy; full-width Secondary result buttons "Display Name (username)"; clicking sends request and closes dialog + toast; no empty-result text) and Remove contact alert dialog (danger "Remove", description "Remove {name} from your Resonite contacts?", initial focus Cancel; confirm sends remove + toast "Removed {username}."; Escape cancels; scrim ignored).
- **Presence colours**: online = palette green; away = yellow; busy = red; sociable = blue; offline/invisible/none = faint (`TEXT_FAINT` muted foreground mixed 35% into background; dark ≈ #62605c, light #a1a098). Connection/status dots as in shell.
- **Accessibility**: avatar labels plain name; icon buttons tooltips; hover cards on avatar; dialog focus trap; row containers pointer-only.

---

### Discover

**Purpose**: search public Resonite items across two community indexes (UniPocket and ResDex) in one quiet card grid with categories, a 360px detail pane, copyable record links and external item pages.

#### Layout

- Non-split page: `pane_frame_style` row fill gap 6 with three panes:
  1. **Filter pane** width **168px** (pane card, scroll fill auto scrollbar; inner column p 8 gap 2).
  2. **Results pane** fills (header + body).
  3. **Detail pane** width **360px**, only when an item is selected.
- Compact rule: available width < **1080px** → if an item is selected, render **only the detail pane full width** (no filter/header/results; the detail × still closes); if nothing selected, normal filter+results layout.
- **Filter pane**: sidebar label "Sources" (11px muted medium? CPUI sidebar section label 11px muted bold, px 8 pt 8 pb 4); three `ui.sidebar_item` rows: All sources (`compass`), UniPocket (`package`), ResDex (`server`). Then label "Categories"; seven `ui.sidebar_item`: Everything (`grid`→Containers), Avatars (`user`), Models (`package`), Worlds (`world`), Audio (`music`), Visuals (`image`), Other (`file`). Selected item: `muted` fill + foreground text/icon (icon 15px, label 13px); hover muted alpha 0.5; pressed; focus ring 3px accent; no badges/disabled. Changing selection reloads (clears selection, items, error; query runs).
- **Header** (inside results pane): column p **12** gap 8:
  - Row 1 gap 8 items center: column w_fill gap 1: title **"Discover" 20px semibold**; subtitle **11px muted tabular**: loading → "Querying community indexes…"; error && 0 items → "Community indexes are unavailable"; query empty → "Public items from UniPocket and ResDex"; else "{count} results from UniPocket and ResDex". If loading: 18px spinner; then ghost icon-only 32px refresh button (tooltip "Refresh").
  - Row 2 gap 8: text input placeholder/aria **"Search UniPocket and ResDex"** (reject multiline paste, fills) + Secondary Small **28×28** icon-only search button (`search` icon, tooltip "Search"); search runs on Enter or button click (no clear button, no debounce).
- **Body states** (results pane):
  1. Loading with no items: centered column fill gap 8: `loading_logo(56)` (animated logomark) + 17px bold "Searching community indexes" + 13px muted "Querying UniPocket and ResDex for public items."
  2. Error with no items (only when all requested sources fail and nothing returned): `ui.empty("Could not reach the community indexes.")` with action button "Retry" (Secondary Medium 32px) reloading. When one source fails and the other returns items → items shown, **no warning**.
  3. Empty: `ui.empty("Nothing found")` icon `Compass`, description "Try a different term, source, or category."
  4. Grid: scroll container column fill px **18** py **14**; `inner = available_width − 36`; columns = floor((inner+12)/(220+12)).max(1) — min card width **220px**, column gap **12px**; card width evenly divided; estimated row height = card_width × 16/9 + 104; `ui.list(rows)` virtualized; each row container pb 12 with `ui.grid_cols(columns)` gap 12; card per item.
- **Card** (`card_shell` + `card_media_state`): column w_fill radius **12**, padding **4**, bg `surface`, 1px `border`; hover `muted`; pressed `secondary`; **selected** bg = surface mixed 7% accent + **accent** border; not keyboard-focusable (click selects, no toggle-off).
  - Media box: 16:9, radius **8**, bg `background`, 1px border, overflow hidden. Image: cover? contain-fitted with 16:9 contain (84% padding, max 512px, CatmullRom), fades in 0.14s. Loading: full-frame skeleton (pulsing). No thumbnail: centered 22px `image` icon `muted_foreground` on plain background (no colored plate). Failed after retries: centered 22px `alert` (`Warning`) icon in palette red (#d14d41 dark / #af3029 light).
  - Text block padding px 6 pt 7 pb 5 gap 3:
    - Row 1 gap 4 items center: Neutral source badge 11px ("Mixed" if both, else "UniPocket"/"ResDex"/"Unknown"); spacer; category text 10.5px muted right-aligned (Avatars/Models/Worlds/Audio/Visuals/Other).
    - Row 2: fixed-height 34px title box with title Plain 13px semibold foreground max 2 lines (`.line_clamp(2)`).
    - Row 3: creator (plain owner name) 10.5px muted truncate; no "@".
- **Detail pane**: header row p 8 items center: "Details" 13px medium + spacer + ghost icon-only 32px × button tooltip/label **"Cancel"** (closes selection). Scroll body column p **14** gap 10:
  1. Preview image if loaded: same 16:9 rounded-8 bordered background box, fade-in; nothing shown while loading/absent.
  2. Title plain rich text **20px/26 semibold**.
  3. Creator "@owner_name" 11px muted (raw, not stripped).
  4. Badge row flex-wrap gap 4: source badge + category badge (Neutral 11px pills).
  5. Description (if non-empty): uppercase label "DESCRIPTION"; Emphasis-mode rich text 12.2px/18 at 82% foreground selectable.
  6. Path (if any): label "PATH"; 11px foreground text (wraps).
  7. Record URI (if `resrec:///{owner_id}/{record_id}`): label "RECORD"; 11px foreground URI.
  8. Updated (if any; UniPocket only raw string): label "UPDATED"; 11px foreground.
  9. Tags (if any): label "TAGS"; flex-wrap gap 4 of Neutral badges, first **12** only.
  10. Actions: label "RECORD" (yes, repeated) then row flex-wrap gap 6:
      - **"Copy record link"** Small Primary (28px, accent bg, accent_foreground text): enabled only with record URI; copies URI + info toast **"Record link copied."**; disabled state is focusable with tooltip/aria-description **"This item has no record URI to copy."**.
      - **"Open item page"** Small Secondary: enabled only with UniPocket item id; opens `https://uni-pocket.com/{ja|en}/items/{id}` externally (ja for Japanese, else en); disabled focusable tooltip/aria **"This item has no page to open."**.
- **Strings**: discover-title "Discover", placeholders/search strings above, loading "Searching community indexes" / "Querying UniPocket and ResDex for public items.", empty "Nothing found" / "Try a different term, source, or category.", error "Could not reach the community indexes.", refresh retry "Retry", detail labels "Details", "Description", "Path", "Record", "Updated", "Tags", "Category", "Copy record link", "Open item page", "Record link copied.", source labels All sources/UniPocket/ResDex/Mixed/Unknown, category labels Everything/Avatars/Models/Worlds/Audio/Visuals/Other.
- **Interactions**: click source/category → reload; Enter/search button → search; refresh icon/F5/Mod+R → reload; click card → select; × → deselect; no keyboard card navigation, no Escape close, no context menus.

### Worlds

**Purpose**: discovery browser for Resonite worlds and live sessions, with 18 categories in a 168px sidebar, a paginated/ filtered card grid, and a 380px detail pane with a draggable 360° panorama and actions.

#### Layout & responsive rules

- Root `pane_frame_style` row fill gap 6. Three panes: category sidebar (**168px**), list pane (fills), detail pane (**380px**) when a world/session is selected (also auto-selected on load). Compact mode: `available_width < 1080` → when a detail is selected and opened (`world_preview_open`), **replace sidebar+list with the detail pane full width** (no back button; close × returns); auto-selection opens the 380px pane only in wide mode.
- All panes: pane style (radius 10, panel_bg, 1px border, overflow hidden).

#### Category sidebar

- Scrollable column p 8 gap 2. CPUI `sidebar_label` sections (11px bold muted, px 8 pt 8 pb 4; truncated) and `ui.sidebar_item` rows (min-height 32, px 8, gap 8, radius 4; selected = full `muted` fill + foreground icon/text, hover unselected = 50% muted; icon 15px; label 13px; focus ring 3px accent; Space/Enter/click; role Link with current). 4 sections / 18 categories:
  - **Worlds**: All (`world` Globe), Featured (Globe), MMC26 (Globe), Published (Globe).
  - **Sessions**: Active sessions (`activity` History), Friends' sessions (History), Headless sessions (History).
  - **Tags**: Social (`users`), Avatars (`user`), Games (`play`), Art (`image`), Tutorials (`note` FileText), Education (`note`).
  - **More**: Random (`shuffle` Shuffle), My worlds (`folder`), Group worlds (`folder`), Favorites (`star`), Recently viewed (`clock`).
- Selecting a category persists `prefs.world_category`, clears selection/preview, resets panorama, reloads list (offset 0).

#### Header (list pane)

Column p 12 gap 8; two rows.

- **Row 1** gap 10 items center:
  - Title block column gap 1: category label **20px semibold**; subtitle **11px muted tabular**: session categories → "{count} sessions"; world categories → "0 – 0" when empty else "{offset+1} – {offset+len}" (en dash spaces, e.g. "61 – 120", page size **60**); on error replaced by **"Could not load worlds"**.
  - Right: 32px ghost icon-only buttons: Refresh ("Refresh"); for world categories also Previous page (`chevron-left`) and Next page (`chevron-right`), **never disabled** (clicking when unavailable no-ops; handlers guard loading/offset/mode). Refresh reloads (offset 0, clear selection/preview, clear image failure/retry sets). Paging keeps previous list until response, then replays new page, keeps selection by id if present, scrolls list to top.
- **Row 2** wrap gap 8 items center:
  - Search input placeholder/aria **"Search worlds and tags"** (reject multiline paste), fills; Enter submits (typing alone does not search; no icon/clear). Search semantics: sessions client-filter by name/host/tag; local Favorites/Recent by name/tag; My worlds by name/tag sorted last-modified desc then name; server categories via query terms (`+term` required, `-term` excluded, bare term optional; category tag appended; sort LastUpdateDate or Random; count 60).
  - Ghost Small text button **"Refresh"** (28px, 11px).
  - **Session filter pill buttons** (only in session categories; inline in this row — there is no separate filter panel): three Small buttons toggled by variant: **"Ended"** (Primary when include_ended, Ghost otherwise; default Ghost/off), **"Empty"** (Primary when include_empty_headless; default Primary/on), **"Users N+"** (label "Users {min}+", Primary when min_active_users>0 else Ghost; clicking cycles **0 → 1 → 2 → 4 → 8 → 0**; default 0). Toggling any reloads sessions; setting users > 0 forces `include_empty_headless=false` (returning to 0 does not re-enable Empty). Client-side `visible_sessions` re-applies live/ended, friends (host or participant is friend), headless, min users, search, sort by user count desc then name.

#### List states

1. Loading with empty list: centered column fill gap 8: loading_logo(56), heading **"Loading worlds"** (17px bold), muted 13px **"Fetching public worlds and live sessions from Resonite."**
2. Error with empty list: centered column gap 8: 13px muted error text + Secondary Medium **"Retry"** button.
3. Sessions empty: `ui.empty` "No sessions found" / "There are no live sessions in this category right now." (icon Globe).
4. Worlds empty: Favorites → "No favorite worlds yet" / "Open a world and use the star button to keep it here."; Recent → "No recently viewed worlds" / "Worlds you open will appear here."; others → "No worlds found" / "Try another category, clear the search, or refresh the list." (all with Globe icon).
5. Grid: container column fill px **18** py **14**; inner = max(available_width−36, 212); columns = max(floor((inner+12)/(212+12)), 1) — min card **212px**, gap **12**; estimated row height = card_width × (640/345) + 104; virtualized `ui.list` of rows with §12 pb 12 and `ui.grid_cols(columns)` gap 12; row keys by first id. While refreshing/paging with existing data, an inline loading pill floats at top center (inset_x 0, top 8, h 36): row px 12 py 6 gap 8 radius full, bg `surface`, border; 22px loading_logo + 11.5px muted "Loading worlds".

#### World card

`card_shell` + `card_media_state`: radius 12, padding 4, bg surface/border; hover muted; pressed secondary; selected = surface mixed 7% accent + 1px accent border. Not keyboard-focusable.
- Media: 16:9 inner frame radius 8 bg background 1px border; image cover fade-in; skeleton while loading; fallback 22px icon centered: if thumbnail_url exists and failed after retries → `alert` icon in palette red (#d14d41 dark/#af3029 light); otherwise neutral `world`/Globe in `muted_foreground`.
- Body px 6 pt 7 pb 6 gap 3: name Plain 13px semibold foreground truncate; owner (owner_name else owner_id else empty) 10.5px muted truncate; bottom row gap 8: active session count (plain integer) + visit count `compact_number` (≥1M "{:.1}M", ≥10k "{:.1}k", else integer) both 10.5px muted tabular.
- Click: records world in recently viewed (front, dedup, max 30, persisted), clears selected session, resets panorama, selects world, opens detail (wide: 380px pane; compact: full-width detail), fetches `LoadWorldDetail` when non-demo (errors → toast only; no inline loading state).

#### Session card

Same shell/body geometry.
- Media fallback (no image/loading): 22px `activity`/History icon muted foreground (no red-failed state; skeleton while loading; cover fade-in).
- Body: name (fallback "Session") 13px semibold truncate; host (host_username else host_user_id else "Unknown host") 10.5px muted truncate; bottom row gap 4: users "{user_count} / {max_users}" 10.5px muted tabular + spacer + Neutral **"Headless"** badge if headless_host + Success **"Public"** badge if access_level is anyone (14% tint green bg, readable green text). No live dot, no other access badge on cards.
- Click selects session (clears world, resets panorama, opens preview, fetches LoadSession if id).

#### Detail pane shared chrome (world & session)

- Top toolbar row h **42**, px 10, gap 8 items center: left literal **"360°"** 10.5px muted; spacer; (world only) favorite star ghost Small 28×28 icon-only: Ghost + Star when not favorite → tooltip "Add to favorites"; **Primary** (accent fill) when favorite → tooltip "Remove from favorites"; click toggles favorite, toast "Added to favorites." / "Removed from favorites."; refresh icon button 32px (tooltip "Refresh") **resets the panorama view** (yaw 0, pitch 0, fov 82, stop inertia; does not refetch data); close icon button 32px (`x`, tooltip **"Cancel"**) closes detail (clears selection, resets panorama).
- Middle: `ui.scroll()` fill, auto scrollbar → column w_fill → panorama + hint + content.
- Footer: row w_fill p 10 gap 6 wrap of Small buttons (28px): **"Open in Resonite"** Primary; **"Copy link"** Secondary; **"Web page"** Secondary.

#### Panorama viewer

- Frame container column w_fill aspect **640/345** (1.855), bg `muted`, overflow hidden; below it hint row px 12 py 6: **"Drag to look around"** 10.5px muted (always visible).
- Content: rendered bitmap stretched 100%×100% (640×345 resting, 256×138 while dragging); else centered: if loading → loading_logo(36); else 28px Globe icon muted foreground (no URL/source failed/fetch failed/before first frame).
- Interaction: hover cursor `Grab`; dragging cursor `Grabbing` with pointer grab; pinch zooms FOV 35°–110° (default **82°**), clamped, triggers full-res re-render; left-drag pans: yaw -= dx × **0.34°/px** (wrap 0–360), pitch += dy × **0.24°/px** clamped **±55°**; velocity smoothed (0.45 old + 0.55 instantaneous for dt ≥ 4ms); on release, speed > **25°/s** starts inertia with exponential decay `exp(-5 dt)` per tick (16ms repaint cadence), ending below 4°/s with a full-res frame; otherwise immediate full-res frame. Half-resolution drag frames are throttled to ~60fps (16ms), one in-flight render max, intermediate frames shown as they arrive. No keyboard pan, no wheel zoom.
- Source: selected item thumbnail URL fetched as Original asset (max side 512, 3 retries at 400/800/1600 ms); equirectangular conversion on blocking worker (shared bitmap), then async projection. Projection: output clamp 2..4096; yaw/pitch/fov sanity clamps (pitch ±89, fov 1..179, non-finite → 0/82); per-row/per-column ray math with fast atan2 (error ≈1e-5 rad); equirect UV mapping; fixed-point bilinear RGBA sampling with horizontal wrap and vertical clamp. Placeholder states: loading logo while fetching/converting/first frame; static Globe icon for failures/no image.

#### World detail content (after panorama)

Body column w_fill p **14** gap 10:
- Title: Message-mode rich text **20px/26 semibold** foreground.
- Owner: 11px muted (owner_name else owner_id else empty).
- Badges row wrap gap 4: Neutral **"Public"**/**"Private"**; Neutral **"Listed"**/**"Unlisted"**; Neutral **"Visits N"** (compact_number).
- Description (only if non-empty): uppercase label "DESCRIPTION"; Message-mode rich text 12.2px/18 at 82% foreground selectable.
- Tags (filtered: drop tags containing ':' and literal "world"; first **10**): label "TAGS"; Neutral badges wrap gap 4.
- Details: label "DETAILS"; `ui.description_list()` items Created (full date), Last modified (full date), Record ID.
- Active sessions: label "ACTIVE SESSIONS"; empty → 11px muted "No active sessions for this world."; else rows min-height 32 gap 6 items center, hover `muted`, pressed `secondary` (no radius/padding): 12px `activity` icon in palette green, session name 11px foreground truncate, users "{n} / {max}" 10.5px muted tabular; click opens that session panel.
- Footer actions: **"Open in Resonite"** Primary Small; disabled when no resrec URL (focusable-when-disabled + tooltip/aria "This world has no resrec link to open."); enabled opens `resrec:///{owner_id}/{id}` externally. **"Copy link"** Secondary Small: copies resrec URL + toast "Link copied." (no-op if no URL, button not disabled). **"Web page"** Secondary Small: opens `https://go.resonite.com/world/{owner_id}/{id}` if owner exists.

#### Session detail content

Body p 14 gap 10:
- Title Message-mode rich text 20px/26 semibold.
- Host 11px muted.
- Badges: Neutral access label (hard-coded English mapping: Public / Registered users / Contacts+ / Contacts only / LAN / Private / Unknown), Neutral "Headless" if headless_host, Neutral "Users {users} / {max_users}".
- **USERS** label always (even empty); rows gap 6 min-height 24 items center: 12px `users` icon in palette green if present else faint; username/user id 11px muted. Not clickable.
- Details: label "DETAILS"; description list Started (full date), Last update (full date), Session ID.
- Tags (first 10 raw): label "TAGS"; Neutral badges.
- Footer: **"Open in Resonite"** Primary Small (never disabled; opens `ressession:///{id}` if present); **"Copy link"** Secondary Small (copies ressessions link + toast "Link copied."); **"Web page"** Secondary Small (opens `https://go.resonite.com/session/{id}`).

#### Live data & states

- Session updates from the hub merge into session rows/ counts live (revision-cached); session categories may reload the authoritative list on session removed; detail responses silently replace the selected summary; errors toast.
- Leaving the page clears Worlds caches/panorama; entering reloads if empty.
- No per-card disabled/focus states; cards are pointer-only.

---

### Activity

**Purpose**: local activity log (presence + contact events) and the public Resonite community events calendar, in one pane with a segmented tab switch.

#### Structure

- Single pane (`pane_style` fill), radius 10, border, panel_bg. Header always shows title and segmented tabs.
- Root column fill. Header for **Feed** is centered in a max-width **860px** column px 18 pt 14 pb 10 gap 8; for **Events** the header row is full width px 18 pt 14 pb 10 gap 10.
- Title block: **"Activity" 20px semibold**; subtitle 12.2px muted (Feed: "Presence and contact changes, kept on this device."; Events: "Loading events" while loading with no cards else "{count} upcoming events").
- Right side: CPUI small segmented tabs aria-label "Activity": **Feed** / **Events** (selected card slides 0.233s; 28px height). Changing tab persists `prefs.activity_tab`; entering Events triggers load; Feed refreshes local events.
- Feed header second row: small segmented filter aria-label "All": **All** / **Presence** / **Contacts** (client-side filter; no reload).
- Events header also has a 32px ghost refresh icon button (tooltip "Refresh") that reloads community events.

#### Feed tab

- Data: local SQLite events, latest **200**, ordered newest first; entries store Fluent key + args so they re-localize on language change; day grouping by local date.
- States: empty (after filtering): `ui.empty` title **"Nothing here yet"**, icon `History`, description **"When contacts come online, change worlds, or you accept a request, it appears here."**; header stays above; a 1px separator below header. No loading/error states (synchronous local read).
- List: centered row containing column max-width **860**, px 18 py 10; `ui.list` estimated row height **48**, scrollbar Auto + gutter, virtualized. Rows:
  - **Day header**: container w_fill pt 8 pb 4; `section_label` uppercase 11.5px semibold muted: "Today", "Yesterday", or full date ("5 May 2025" / "2025年5月5日").
  - **Event row**: row w_fill min-height **42**, px **10**, gap **10**, items center, radius **8**; default text 12.5px muted foreground; hover bg `muted`; pressed bg `secondary` (instant, no animation); no selected/focus states.
    - Time: 24h "HH:MM" **11px muted tabular**, fixed width **44**.
    - Avatar 22px (no presence dot) if the event's user exists in people (initials fallback tinted; role Image name = display name); otherwise 15px fallback icon: contact events `users` icon in accent; presence events `world`/Globe in palette blue (#4385be dark/#205ea6 light).
    - Detail text: Plain rich text **12.5px/17** at 82% foreground, single-line truncate; localized event sentences: "{name} came online", "{name} went offline", "{name} is in {session}", "{name} opened {session}", "{name} left {session}", "{name} sent a contact request", "Accepted {name}'s contact request", "{name} accepted your contact request", "You are now contacts with {name}", "No longer contacts with {name}".
    - Click (when the event user exists in people) opens Contacts with that person selected; otherwise row still hovers but does nothing.
- Keyboard: filters via segmented (arrows/Home/End, Space/Enter); rows pointer-only. F5/Mod+R refreshes local events (+ community events when on Events tab).

#### Events tab

- Data: public calendar `GET https://events.resonite.com/v2/events?format_type=JSON` (20s timeout, 2 MiB cap; events without name or with invalid start dropped; sorted by start ascending). Demo provides fictional events.
- Card model: title max **160** chars; description plain-stripped RTF, max **240** chars, truncated with "…"; tags split on commas, trimmed, drop empty and literal "resonite", first **2**; when = local date + " · " + HH:MM start, plus "–HH:MM" end when same local day (e.g. "2 January 2026 · 15:30–17:00"); date badge = "2 JAN" (en) / "2 1月" (zh/ja); meta = community name + " · {location}" when location present; image = session_image; web_url = location_web_session_url else community_url.
- States:
  1. Loading with no cards: centered column fill gap 6: loading_logo(56) + heading "Loading events" 17px bold + muted 13px "Fetching the public Resonite community calendar."
  2. Error with no cards: `ui.empty("Could not load events.")` (no icon/description) with action **"Retry"** (Secondary Medium 32px) reloading.
  3. Empty: `ui.empty("No events found")` icon `History`, description "There are no public events right now."
  4. Grid: container px 18 py 14; inner = max(available_width−36, 280); columns = max(floor((inner+12)/(300+12)), 1) — min card **300px**, gap 12; estimated row height = card_width × 16/9 + 160; virtualized rows with pb 12 grids.
- Event card (never selected): card shell radius 12 padding 4 bg surface border; hover muted; pressed secondary.
  - Media 16:9 frame radius 8 bg background border: cover fade-in/skeleton; fallback 28px `world`/Globe icon in **accent** (failed images also fall back to this icon, no red alert).
  - Body px 6 pt 8 pb 6 gap 4:
    - Top row: **when** 10.5px accent tabular + spacer + **date** 10.5px muted tabular (if Some) + pin button ghost Small 28px icon-only (`pin`, tooltip/label "Pin" or "Unpin"; remains ghost in both states; toggles `prefs.event_favorites` silently).
    - Title semibold 13px foreground, line-clamp 2.
    - Meta 10.5px muted truncate.
    - Description (if any) 11px muted line-clamp 2.
    - Tags row gap 4 of Neutral badges (max 2).
  - Click on card opens web_url externally (if any; else no-op). Pin button handled separately (does not open).
- Language/timezone change while on Events clears cache and reloads.

### Inventory

**Purpose**: a small file manager for the signed-in account's Resonite inventory records (folders, objects, worlds, audio, textures, links, shared folders), with icon and details views, a 300px record detail panel, upload/delete/create-folder flows, and clipboard shortcuts.

#### Layout & breakpoints

- `compact = available_width < 1000`. `detail_open = prefs/in-memory detail flag && !compact`. When compact and a record is selected: render **only** the record panel in a single full-width pane (scroll fill; no header/storage/upload strip; close × returns to list).
- Normal: `pane_frame_style` row gap 6 with left pane (fills) + optional right pane **300px** (scroll fill) when detail panel open. Right pane shows either the selected record panel or a "Select an item" placeholder.
- Left pane stack: header → storage/read-only bar → upload strip (if uploading in current folder) → list content.

#### Header

Column px **18**, pt 14, pb 10, gap 6:
- **Title row** (wrap, gap 8, items center): title **20px semibold** = last breadcrumb label when inside a path, else **"All items"**; spacer; when not read-only: ghost icon-only 32px `folder-plus` tooltip **"Create folder"** (New folder dialog) and `upload` tooltip **"Upload"** (native open-file dialog; demo → info toast "Uploads are disabled in demo mode."); always: `home` tooltip **"All items"** (return to own inventory root); Up button ghost icon-only `chevron-left` tooltip **"Open folder"**, disabled when at root (opacity 0.5); `refresh` tooltip **"Refresh"**.
- **Breadcrumb row** (only when trail length > 1; else a blank 28px row keeps height stable): CPUI breadcrumb: parts are 28px high, px 2, 11px text, ChevronRight 11px muted dividers, gap 3.5; previous parts are links (muted → foreground on hover, click navigates), current part plain foreground; labels truncated to 20 chars (19 + "…").
- **Search + view controls row** gap 6: inner row w_fill min-width 240 max-width 396 gap 6: search input placeholder/aria **"Search inventory"** (reject multiline paste, matches record name or any tag, live filtering without debounce). Then three small icon-only 28px buttons (gap 6): **Grid view** (`grid`→Containers; Outline when active), **Details view** (`list`→List; Outline when active), **Details panel** (`panel`→Sidebar; Outline when detail open) — tooltips equal labels. Choosing a view persists `prefs.inventory_view`; details panel toggles the right pane.

#### Read-only banner vs storage bar

Row w_fill px **14**, py 6, gap 8/10, items center:
- **Shared read-only** (viewing another user's/group inventory or a link-opened folder): 12px `users` icon in palette blue; 10.5px muted **"Shared by {owner}"** (owner name or owner id); spacer; 10.5px muted **"read only"**. Upload/Create folder/Delete are hidden; Ctrl+V ignored; no storage bar.
- **Storage bar** (own inventory, when storage quota known): 11px muted tabular **"{used} of {total}"** (binary bytes) + **200px-wide** 6px progress bar in accent (always accent on this page even above 90%; the status-bar bar switches to danger ≥90%).

#### Upload progress strip

Row w_fill px 14 py 6 gap 10 items center (only while uploading into the current folder):
- Stage label **10.5px accent** tabular: "Reading file…" (progress 0.05) / "Preparing record…" (0.2) / "Uploading asset {done} / {total}" (0.25 + done/total×0.65, or 0.5 when total 0) / "Saving record…" (0.95).
- Progress bar fills remaining width (6px accent). On success: strip disappears, new record selected, list reloaded, info toast ("Folder created." / "Link saved to this folder." / "File uploaded to inventory.") and desktop notification "Upload complete" with record name (non-directories). On failure: strip disappears, error stored/toast + desktop notification "Upload failed". Files >25 MiB rejected with error "Files larger than 25 MiB are not supported."

#### Content states (left pane)

- Loading with no records: centered column fill gap 8: loading_logo(56) + heading **"Loading inventory"** (17px bold) + 13px muted **"Fetching records from Resonite."**
- Error (shown even if records exist): `ui.empty(error_text)` with action **"Retry"** (Secondary Medium 32px).
- Empty (no order rows, including zero search matches): `ui.empty("This folder is empty")` icon `Folder`, description **"Upload a file, create a folder, or select something else."**
- Icons view: scroll list p 14; inner = max(width−28, 180); columns = max(floor((inner+12)/(180+12)), 1) — min card **180px**, gap 12; virtualized rows estimated **132px**. Rows: optional FolderHeader (section_label "FOLDERS", pt 2 pb 8) + folder rows; always ItemsHeader (section_label "ITEMS", pt 8 pb 8); then file rows or an EmptyItems row (11px muted **"No items in this folder."**). Each grid row is a container pb 12 with `ui.grid_cols(columns)` gap 12.
  - **Folder/link cards** (folders = directories + links; links share the folder strip): row **h 48**, w_fill, px 10, gap 8, items center, radius **10**, folder palette bg with 1px border (accent if selected):
    - own + dark: bg #352e19, border #604e18, hover #403619, icon #d0a215; own + light: #f0e6c5 / #dac684 / #e8daad / #ad8301.
    - other/link + dark: bg #212a31, border #2b4358, hover #24303b, icon #4385be; light: #d7e0e3 / #9bb5cf / #c1d0db / #205ea6.
    - Selected: border accent; hover selected bg = bg mixed 60% toward hover colour; pressed selected bg = bg mixed 22% accent; unselected pressed = border colour.
    - Icon 16px: `link` for Link records, `folder` otherwise, in the folder icon colour.
    - Label: plain name (newlines→spaces), **11.8px medium**, line-clamp 2; colour foreground on dark, light own #47380a / light other #162b44.
    - **Shared corner mark**: if record is public and not a link: a **10×10** circle radius full, bg shared mark (cyan #3aa99f dark / #24837b light) with **2px border of the card bg** (ring), absolute top 5 right 5.
    - Interactions: click selects; double-click activates (directory → navigate into; link → resolve/open or toast; other → select).
  - **File/item cards**: same outer shell as media cards: radius 12, padding 4, bg surface, 1px border (accent when selected), selected bg = surface mixed 7% accent; hover bg = bg mixed 55% muted (selected) or muted; pressed bg = bg mixed 16% accent (selected) or secondary. Media frame 16:9 radius 8 bg background 1px border: contained thumbnail fade-in 0.14s; skeleton while loading; fallback **30px type icon** colored by type map (below) — **no icon plate**, card is the surface. Name block column h 40 px 4 pt 6: name **11px medium** foreground, line-clamp 2.
  - **Type → icon/colour/label**: Folder (folder, accent, "Folder"); Link (link, accent, "Link"); Audio (music, palette blue, "Audio"); World (world/Globe, palette green, "World"); Texture (image, muted_foreground, "Texture"); Object (package, muted_foreground, "Object"); unknown (file, muted_foreground, "File").
  - Card selection: click selects; double-click activates.
- **Details view** (table): wrapped in scroll p 14; CPUI `ui.table` 4 sortable columns: **Name**, **Type**, **Modified**, **Size** (right-aligned, sort arrow before title); `.h_fill().striped().empty("No items in this folder.").selected(&mut selected_index).sort(&mut sort)`; row height **32**, striped (50% muted zebra), hover muted, selected accent 14% tint; header 11px bold muted. Cells: name plain (newlines→spaces); type localized label; modified full date (day-month-year localized, tabular, empty when none); size bytes or "—" for folders/0 (tabular). Sort cycle asc → desc → none; sorting always keeps folders before files, then by column with name/id tie-break; default name order. Click selects; double-click activates; keyboard Up/Down/Home/End move selection, Enter activates.

#### Record detail panel (right 300px; scroll)

- No selection placeholder: column p 16 gap 6: 13px medium **"Select an item"** + 11px muted **"Its details will appear here."**
- Selected record: column w_fill p **16**, gap 12:
  1. Close row right-aligned: ghost icon-only 32px `x` tooltip **"Cancel"** → deselect.
  2. **Preview**: if image (image_uri or thumbnail_uri) loaded: centered box scaled to fit within **252×260** (preserve aspect, no crop), radius 10, bg muted, overflow hidden, no border; image fills box. Else centered 44×44 rounded-10 muted tile with 22px type icon in its colour.
  3. **Name**: Message-mode rich text **20px/26 semibold** selectable.
  4. **Type line**: localized type label 12.2px muted.
  5. **Path line**: 11.5px muted, middle-truncated, selectable; record path or "Inventory".
  6. **Buttons row** wrap gap 6: **Download** Primary Small (only if not demo, not directory, download URI exists; opens save dialog; toast "Saved {name} to {path}"); **Copy link** Secondary Small (always; copies resrec URL silently; no-op if none); **Open folder** Secondary Small (only directories; navigates in).
  7. Separator.
  8. **Metadata `ui.description_list()`**: Type, Size (tabular), Modified (full date or "—", tabular), Created (full date or "—", tabular), Owner (owner_name or owner_id or empty), Record ID, Asset (raw asset URI when non-directory and present), Thumbnail (raw thumbnail URI when non-empty).
  9. **Description** (if non-empty): section_label "DESCRIPTION"; 11px muted selectable plain text.
  10. **Tags** (if non-empty): section_label "TAGS"; wrap gap 4 of Neutral badges, first **24** only.
  11. **Delete**: only when not read-only: separator + **Outline** Small button **"Delete"** (not danger-colored here) → Delete item dialog.

#### Shortcuts, dialogs, state rules

- Ctrl/Cmd+C: if a record is selected and has resrec URL → copy `resrec:///{owner}/{id}` + info toast **"Record link copied."**.
- Ctrl/Cmd+V: paste text starting with `resrec:///` when not read-only/demo → creates a Link record in the current folder ("Link saved to this folder."); ignored otherwise.
- Mouse Back / Alt+Left → go up one folder. F5/Mod+R → refresh inventory.
- **New folder dialog**: title "New folder"; 11px muted body "Create a folder in the current inventory location."; autofocus input placeholder/aria "Folder name" (Enter submits); footer Cancel + Primary "Create folder". Empty/whitespace ignored; demo creates locally + toast "Folder created.".
- **Delete item dialog**: title "Delete item"; folder: body "This folder and everything inside it will be deleted. Type DELETE to confirm." + autofocus input placeholder/aria "DELETE"; record: body "Permanently delete “{name}” from your inventory?"; footer Cancel + Danger "Delete"; for folders the Delete button is disabled until the trimmed, case-insensitive input equals DELETE, and when disabled stays focusable with tooltip/aria-description **"Type the confirmation phrase to delete."**; confirm deletes (demo toast "Item deleted.").
- Read-only shared folders: hide upload/create/delete; header still shows Home/Up/Refresh/Search/view toggles; download still available; navigation into nested links allowed; personal home button returns to own inventory.
- Demo mode: Download button hidden; upload/new folder/link actions blocked with info toasts ("Uploads are disabled in demo mode.", etc.).

---

### Mods

**Purpose**: browse/install/update/uninstall Resonite mods from the official Mod Manifest, with prerequisites (RML, Harmony), path warnings, discovery, install progress, a 390px detail pane with version selection and artifacts, and popconfirm uninstalls.

#### Layout & breakpoints

- `compact = available_width < 1000`. Compact with a selected mod → render only the detail pane full width (close returns to list; no header).
- Normal: `pane_frame_style` gap 6 → left pane fills (content centered row → column **max-width 1000**, full height) + right detail pane **390px** when a mod is selected. Left column order: header → path warning → prerequisites strip(s) → install progress strip → list/states.

#### Header

Column w_fill px 18 pt 14 pb 10 gap 8:
- **Title row** gap 10: left column w_fill gap 1: **"Mods" 20px semibold**; subtitle 12.2px muted tabular: demo → "Demo data"; loading → "Loading mod index…"; error && empty → "Could not load mod index"; else "{total} mods · {installed} installed · {updates} updates" (counts computed after deprecated filter but before other filters/search). Right: four 32px ghost icon-only buttons in order: **Refresh** (tooltip "Refresh"; fresh manifest download), **Discover installed** (`search` icon! label "Discover installed"), **Update all** (`download` icon, label "Update all"), **Open mods** (`folder` icon, label "Open mods"; opens/creates `rml_mods` in file manager; errors toast).
- **Search row** gap 8: text input placeholder/aria **"Search mods"** (reject multiline paste, fills; live substring filter over id, name, description, category, authors, tags).
- **Filter bar** wrap gap 8 items center:
  1. Small segmented aria-label "Mods": **All mods** / **Installed** / **Updates** (28px height; selected card slides).
  2. Category select small, width **180**, aria-label "Categories": **"All categories"** + sorted unique categories (including "Unrecognized").
  3. Checkbox **"Show deprecated"** (15px box, 13px label): when off, deprecated mods that are not installed are hidden; toggling persists in prefs.

#### Path warning

Rendered when not demo and the Resonite path is missing/invalid: container mx 18 my 4 gap 6:
- CPUI Warning Alert: 16% warning tint bg, radius 6, px 12 py 10, gap 10, warning icon 15px, bold title + body:
  - missing: title **"Resonite path not configured"**, body **"Set the Resonite install folder to install, update, or remove mods."**
  - invalid: title **"Resonite path not found"**, body **"The configured folder does not exist: {path}"**
- Button row wrap gap 6 of Small Secondary buttons: **"Auto-detect"** (toast "Detected Resonite at {path}" / error "Resonite folder not found automatically"), **"Choose folder"** (native folder picker), **"Use detected"** (only when an override path is set; clears it).

#### Prerequisites strip

For each of **RML** and **Harmony** that has an issue, one strip: row w_fill mx 18 my 4 p 10 gap 8 items center radius **8**, bg yellow at 12% alpha, 1px yellow at 30% alpha border (yellow = palette yellow #d0a215 dark / #ad8301 light); text 11px foreground tabular w_fill + Small Primary action button (28px):
- missing: "{name} is not installed. Latest is v{latest}." + **Install**
- unknown: "{name} is installed, but its version cannot be identified. Latest is v{latest}." + **Install**
- outdated: "{name} {installed} is older than the latest version {latest}." + **Update**
- Issue count also feeds the rail Mods badge (0–2).

#### Install progress strip (when an operation runs)

Row w_fill px 18 py 8 gap 10 items center: label **"{name} {version} — {filename}"** 10.5px accent truncate w_fill (em dash); progress bar **160px** wide (6px accent; indeterminate sweep when content-length unknown); Small Secondary **"Cancel"** button (28px, disabled while cancelling).

#### Content states

1. Loading with empty map: centered column fill gap 8: loading_logo(56) + heading **"Loading mods…"** (17px bold) + muted 13px **"Fetching the Resonite Mod Manifest."**
2. Error with empty map: `ui.empty("Check your network or custom manifest URL and try again.")` + **"Retry"** Secondary Medium (32px).
3. Empty filtered result: `ui.empty("No mods found")` icon `Package`, description **"Try another filter or refresh the mod index."**
4. List: container column fill px **18** pb 14; `ui.list(filtered.len())` estimated row height **76**, keyed by mod id, scrollbar Auto + gutter.
- Ordering: update-available first, then installed, then available; name ascending within group; categories/filters/search applied.

#### Mod row

Wrapper pb 6; inner interactive row w_fill min-height **68**, px 10, gap 10, items center, radius **8**:
- selected bg accent **10%**; hover selected 16%; pressed selected 22%; hover unselected `muted`; pressed `secondary`; normal transparent.
- Left column w_fill gap 2:
  - Title row gap 6 items center: name **13px medium** foreground truncate + status pill (11px badge): unrecognized → Danger **"Unrecognized"**; has_update → Warning **"Update available"**; installed → Success **"Installed"**; else Neutral **"Not installed"**.
  - Description first line: **12px muted** truncate.
  - Meta row gap 4: "@author" (first author or "?") 11.5px muted + up to **2** Neutral tag badges.
- Right action area (not demo):
  - While an operation for this mod is running: one Small Primary `.loading(true)` button with the action label ("Install"/"Update"/"Uninstall"), spinner replaces icon, disabled, not dimmed.
  - Not installed: Small Primary **"Install"**.
  - Installed with update: Small Primary **"Update"** (installs latest).
  - Installed (any): Small **Ghost** **"Uninstall"** triggering a **Popconfirm** (anchor trigger): width 260, title **"Uninstall mod"** (13px medium), description **"Remove {name} v{version} from the Resonite folder?"** (11px muted), buttons right: Cancel outline Small, **Uninstall** Danger Small; initial focus Cancel; Escape/outside cancels; confirm uninstalls.
  - Demo: no action buttons in rows; mutating actions toast **"Demo mods are read-only"**.
- Row click selects mod (opens 390px detail pane; switching mod resets selected version). No tooltips needed on text buttons.

#### Detail pane (390px; or full width compact)

Column w_fill h_fill:
- Header row p 8 gap 6 items center: **"Mod details" 13px medium** + spacer + ghost icon-only 32px Close (tooltip **"Close"**) clears selection.
- Scroll body column p **14**, gap **10**:
  1. Mod name: Plain rich text **19px/25 semibold**.
  2. Version **Select** (Medium 32px) with options from versions in descending semver, labels "v{version}" or "Unknown" for unknown version; default selected = current selection or latest.
  3. Version row: 11px muted tabular "Version {version}" left; right "Installed {version}" or "Not installed".
  4. Action row wrap gap 6 (only when not demo):
     - If not unrecognized and a version selected: one Small Primary button labeled by relation to installed version: not installed → **"Install"**; selected < installed → **"Downgrade to {version}"**; equal → **"Reinstall"**; greater → **"Update to {version}"**.
     - If installed: Small **Danger** **"Uninstall"** with the same Popconfirm as the row (disabled while busy). Unrecognized mods show no install action.
     - While busy: Small Primary loading button with action label.
  5. Description (if non-blank): section_label "DESCRIPTION"; Message-mode rich text 12.2px/18 at 82% foreground selectable.
  6. Authors (if any): section_label "AUTHORS"; one 11px muted line "Name <url>, Name" (comma-separated).
  7. Website link (if present): Link small button **"Website"** (opens externally).
  8. Source link (if present): Link small button **"Source"**.
  9. Tags & platforms (if any): section_label "TAGS"; wrap gap 4 Neutral badges (tags then platforms, no dedupe).
  10. For the selected version (if version data exists):
      - Artifacts (if non-empty): section_label "ARTIFACTS"; each artifact in a card: column w_fill p **8** gap **2** radius **6** bg `background`:
        - Row 1: artifact display name 11px foreground truncate-middle + spacer + copy button small 28px copying SHA-256 (Copy→Check 2s).
        - Row 2 (if install location): 10.5px muted location (e.g. /rml_mods, /Libraries, /rml_libs).
        - Row 3: full SHA-256 **mono 9.5px muted**.
      - Dependencies: section_label "DEPENDENCIES"; lines "{dep} {req}" 11px muted.
      - Conflicts: section_label "CONFLICTS"; lines "{dep} {req}".
      - Changelog (if non-blank): section_label "CHANGELOG"; plain 11px muted text.
      - Release page (if URL): Link small button **"Release page"**.
- No per-mod progress bar inside details (global strip only); no copyable mod id in details.

#### Operations, toasts, and behavior

- Row/detail Install/Update/Downgrade/Reinstall/Uninstall guarded: demo → "Demo mods are read-only"; missing mod → "Mod not found"; unrecognized → "Unrecognized file"; invalid path → error toast; busy → "Another operation is already running for this mod"; no version → "No versions available".
- Success toasts: install → "Installed {name} v{version}"; update → "Updated {name} to v{version}"; uninstall → "Removed {name}"; cancelled → "Operation cancelled"; failure → "{action} failed for {name}: {error}".
- Update all: sequential queue over installed mods with updates; each row shows loading Update while running.
- Discover installed: scans Resonite folder (hash/filename matching); produces "Discovered {count} installed mods" toast and reloads; unrecognized files are kept as "Unrecognized" rows; auto-discovery runs once after the first successful load when a valid path exists.
- Folder watch reconciles external changes silently; selection dropped if its mod disappears.
- Filesystem layout: mods install under Resonite `rml_mods`, `rml_libs`, `Libraries`; manifest cached with 6h TTL/stale fallback; machine-level `mods.db`.

## Rich Text Rendering Policy

Resonite user content (display names, messages, session/world titles, invite descriptions, profile bios, inventory names, mod descriptions, event descriptions, tags) may contain Resonite's inline markup (see the Resonite wiki "Text formatting"). Resonitex parses that markup in `crates/resonitex/src/ui/rtf.rs` and applies a **deliberate visual policy** so user content can never repaint the app chrome. The renderer is customized to CPUI's `RichText`; unknown tags are dropped but their text kept; malformed tags stay literal.

### Modes

`RtfOptions { size, line_height, color, weight, truncate, selectable, mode }` with `RtfMode::{Plain, Emphasis, Message}`:

| Mode | Kept from markup | Sanitized away | Used for |
|---|---|---|---|
| **Plain** | nothing — document is flattened to a single plain string (tags dropped, `<br>` → newline; flattened to a space when truncated); base color/size/weight/truncate/selectable come from options | all styling | display names in lists/headers/hover cards/avatars, conversation previews, account names, contact list names/status lines, activity details, card titles, inventory list names, details pane labels, mod names/panel titles, palette entries |
| **Emphasis** | bold (`<b>`), italic (`<i>`), underline (`<u>`), strike (`<s>`), and case transforms (`<allcaps>`, `<smallcaps>`, `<uppercase>`, `<lowercase>`) | color, alpha, mark/background, font, size, line-height, align; all spans render with base color, base weight (overridden to bold by `<b>`) and base size | contact bio, invite description, discover item description (user prose where emphasis is safe) |
| **Message** | bold/italic/underline/strike, case, colour (`<color>`), alpha (`<alpha>`), mark/background (`<mark>`/`<bgcolor>`), uniform size (`<size>`) | font family, per-span line height, alignment | chat message bodies (and invite fallback), object titles, invite/sound/chat cards, world descriptions, mod descriptions, inventory record name, world/session detail titles (and world/session panels) |

Cache: six slots (mode × truncate), keyed by source string, limits 192 KiB per entry, 256 entries and 192 KiB per slot, current/previous maps rotated (cleared on language/theme transitions and account switches); truncated variants flatten newlines to spaces.

### Parser behaviour

- Tag names are lowercased; parameters may be bare or quoted with single/double quotes; trailing `/` allowed (`<br/>`); malformed or unknown `<...>` is output literally and never eats text.
- Supported tags: `b`, `i`, `u`, `s`, `color`, `alpha`, `mark` (alias `bgcolor`), `size`, `font`, `line-height`, `align`, `allcaps`, `smallcaps`, `uppercase`, `lowercase`, `br`, `noparse`, `closeall`, `closeallblock`.
- `<noparse>...</noparse>` (case-insensitive) keeps contents literal; `<noparse=N>` takes the next N Unicode characters literally; `</noparse>` alone is literal.
- `<closeall>` pops all tags above the last `<closeallblock>` marker; `</closeallblock>` pops the marker and everything opened after it.
- Closing tags match the nearest open tag of the same kind (improper nesting still resolves by name); nesting depth capped at **64** active tags.
- Characters can be transformed by case tags at parse time (applied to span text, Unicode-aware).
- `<br>` inserts a newline in multi-line contexts; in any `truncate: true` context newlines are flattened to spaces.
- Explicitly ignored tags (markup dropped, inner text kept): `sub`, `sup`, `nobr`, `gradient`, `sprite`, `glyph`, any unknown tag. Font family, line-height and align are parsed but never rendered; smallcaps is approximated as uppercase.

### Size clamps (Message mode only; uniform document size only)

- Percentage `<size=N%>`: scale = clamp(N/100, **0.8, 1.4**) applied to the base font size **and** line height.
- Pixel `<size=N>`: target = clamp(N, **10 px, 22 px**); scale = target / base_size; line height multiplied by the same scale; rendered size = target.
- **Uniformity requirement**: `<size>` only takes effect when every non-empty span shares the same size (or the same applies at document level); a size wrapping part of a message has **no visual effect**.
- Base size clamp for all non-empty renders: 4–96 px; line height clamp: 6–240 px.
- In Emphasis mode size is stripped, so no scaling there.

### Colours, alpha and mark

- `<color=...>` default alpha 255; `<mark=...>` default alpha **0x40 (≈25%)**; bare `<mark>` = yellow `#ffff00` at 0x40. `<alpha=...>` multiplies run alpha **and** mark alpha (e.g., mark 0xAA with alpha 0x80 → 0.667 × 0.502 ≈ 0.335 effective background alpha). `<alpha>` accepts a colour-like value (its low byte), or 1–2 hex digits after optional `#`.
- Hex colors: `#RGB`, `#RGBA`, `#RRGGBB`, `#RRGGBBAA`, `0x…`; 3/4-digit nibbles expand ×17; non-hex rejected without panic.
- Named colour table (RGB; alpha = default alpha unless noted):

| Name | Hex | Name | Hex |
|---|---|---|---|
| `clear` | #000000, alpha forced 0 | `white` | #FFFFFF |
| `gray` | #808080 | `black` | #000000 |
| `red` | #FF0000 | `green` | #00FF00 |
| `blue` | #0000FF | `yellow` | #FFFF00 |
| `cyan` | #00FFFF | `magenta` | #FF00FF |
| `orange` | #FF8000 | `purple` | #8000FF |
| `lime` | #BFFF00 | `pink` | #FF0080 |
| `brown` | #400000 | | |
| `neutrals.dark` | #11151D | `neutrals.mid` | #2B2F35 |
| `neutrals.midlight` | #86888B | `neutrals.light` | #E1E1E0 |
| `hero.yellow` | #F8F770 | `hero.green` | #59EB5C |
| `hero.red` | #FF7676 | `hero.purple` | #BA64F2 |
| `hero.cyan` | #61D1FA | `hero.orange` | #E69E50 |
| `mid.yellow` | #A0A14E | `mid.green` | #3F9E44 |
| `mid.red` | #AE5458 | `mid.purple` | #824AAB |
| `mid.cyan` | #458FAB | `mid.orange` | #976C3D |
| `sub.yellow` | #484A2C | `sub.green` | #24512C |
| `sub.red` | #5D323A | `sub.purple` | #492F64 |
| `sub.cyan` | #284C5D | `sub.orange` | #48392A |
| `dark.yellow` | #2B2E26 | `dark.green` | #192D24 |
| `dark.red` | #1A1318 | `dark.purple` | #241E35 |
| `dark.cyan` | #1A2A36 | `dark.orange` | #292423 |

- **Base colour resolution** (`rtf_color`): options color equal to the legacy sentinel `TEXT` → `theme.foreground`; `TEXT_DIM` → `foreground` at 82% alpha; `TEXT_MUTED` → `theme.muted_foreground`; `TEXT_FAINT` → `muted_foreground` at 68% alpha; accent sentinel → `theme.accent`; anything else → `Color::hex(raw)`. Markup colours stay literal (never re-themed); alpha is applied to every span.
- **Reply quote wire format**: a reply prefixes the message body with `<color=mid.cyan>▎</color> <i><color=neutrals.midlight>{snippet}</color></i>\n{text}` (snippet is the first 90 chars, whitespace-collapsed, ellipsis; `<` escaped as `<noparse><</noparse>`). On screen this renders as a blue accent bar (#458fab) and italic muted snippet; no sender name (one-to-one chats).
- **Highlight policy**: message bodies honour inline markup; names/chrome strip it; bios/descriptions allow emphasis only; all clamps above apply. Message mode does not check user colours for contrast (users may use low-contrast/transparent colours inside their own messages); the app's own text never uses user-controlled styling.
- Selectable text (`.selectable()`) appears on message bodies, bios/descriptions, inventory record names, etc. Single-line contexts use `.truncate()`.

## Theme Catalogue & Custom Themes

Resonitex ships **27 built-in palettes** (Flexoki by default) plus user JSON themes. Each palette provides a dark and a light `Palette` (14 semantic roles: `background`, `surface`, `muted`, `border`, `border_strong`, `foreground`, `muted_foreground`, `red`, `orange`, `yellow`, `green`, `cyan`, `blue`, `purple`). Some themes use the same palette for dark and light (e.g., Rosé Pine Moon, Tokyo Night Storm, Catppuccin Macchiato/Frappé/Mocha, Vague, many One Dark/Monokai variants) so they are effectively fixed-appearance. Picking a theme in Settings → Appearance → Color theme applies immediately (no restart); if a stored theme id is invalid/missing, Resonitex falls back to Flexoki and shows the danger toast "The selected theme is missing or invalid; switched back to Flexoki.".

### Accents and derivation (normative)

- **Accent hues**: six — Yellow, Green, Red, Purple, Cyan, Orange (codes `yellow, green, red, purple, cyan, orange`; legacy aliases `rose→red`, `blue→cyan`, `amber→orange`; unknown → Purple). Default Purple. In Settings → Appearance → Interface, six Small buttons show a 16×16 bitmap dot (radius 5px, 0.5px AA) in the accent hue for the current palette + appearance: Yellow, Green, Red, Purple, Cyan, Orange; selected is Primary, others Outline.
- **Accent colour for dark/light**: takes the palette hue and pushes it toward white (dark) or black (light) in 1/32 steps until contrast ≥ **4.5:1** against all of background, frame and surface. Effective default Flexoki Purple = `#9286cb` dark / `#5e409d` light. Hover/active derived by CPUI `with_accent` (dark +16% white / −16% black; light −14% / −28% black); `accent_foreground` = white or black, whichever contrasts better with the accent (Flexoki dark accents use black, light accents use white).
- **Frame**: dark = mix(bg, black, 0.35); light = mix(bg, foreground, 0.08). Flexoki dark #121211, light #ece9de.
- **Muted foreground floor**: palette `muted_foreground` pushed toward white/black until ≥4.5:1 against background, frame and surface (Flexoki dark #878580→#92908c; light #6f6e69→#686762).
- **Danger**: palette red pushed to 4.5:1 against background/frame/surface (Flexoki dark #d14d41→#da6e65; light #af3029). Hover mixes 16% toward white in dark / 14% toward black in light; active mixes 16% toward black. Danger foreground = black if luminance(danger) > 0.45 else white (Flexoki: white).
- **Success** = palette green; **Warning** = palette orange; their foregrounds = black/white by luminance > 0.45. **Focus ring** = accent (full alpha). **Selection** = accent at 24% alpha dark / 22% light. **Shadow** = black at 65% dark / 12% light. **Scrim** = black at 68% dark / 32% light. **Tooltip**: dark surface mixed 12% toward foreground, foreground text; light foreground bg, background text.
- **Folder colours**: computed by mixing palette background toward yellow/blue at (dark: bg 0.14 / border 0.38 / hover 0.20; light: 0.18 / 0.45 / 0.28); foreground = palette yellow/blue; labels: foreground on dark, mix(foreground, hue, 0.35) on light. Shared mark = palette cyan.
- **Avatar fallback tint**: pick hue from [blue, orange, yellow, green, cyan, purple, red, red] by hash (bytes folded `sum*31+byte` mod 8), then mix palette background toward it by 0.35 (dark) / 0.22 (light).
- **Presence**: online = palette green, away = yellow, busy = red, sociable = blue, offline/invisible = muted foreground mixed 35% into background.

### Custom JSON themes

- **Locations**: `$XDG_CONFIG_HOME/resonitex/themes/<name>.json` (preferred) or `$XDG_CONFIG_HOME/resonitex/<name>.theme.json` (fallback); config dir is the parent of `prefs.json` (Windows: `%APPDATA%\resonitex` when HOME-based path not used; the `resonitex/themes` subfolder is opened by the "Open theme folder" button, which creates it). Bad characters in file stems (`/`, `\`, `:`, NUL) and `.`/`..` are rejected.
- **Size limit**: files > **256 KiB** rejected (logged warning). UTF-8 JSON only. Re-read from disk on every lookup (no cache); "Reload themes" rescans.
- **Schema**:
  ```json
  {
    "name": "My Theme",
    "dark": {
      "background": "#101010",
      "foreground": "#f0f0f0",
      "surface": "#181818",
      "muted": "#202020",
      "border": "#2a2a2a",
      "border_strong": "#3a3a3a",
      "muted_foreground": "#a0a0a0",
      "red": "#ff5555", "orange": "#ffb86c", "yellow": "#f1fa8c",
      "green": "#50fa7b", "cyan": "#8be9fd", "blue": "#bd93f9", "purple": "#ff79c6"
    },
    "light": { "background": "#fffcf0", "foreground": "#100f0f" }
  }
  ```
  `background` and `foreground` are **required** for a palette (hex `#rrggbb`, case-insensitive; invalid hex rejects the palette). All other fields are optional and inherit computed defaults: `surface` = mix(bg, fg, 0.05), `muted` = mix(bg, fg, 0.10), `border` = mix(bg, fg, 0.14), `border_strong` = mix(bg, fg, 0.25), `muted_foreground` = mix(fg, bg, 0.35); hue roles (`red`…`purple`) default to the corresponding Flexoki fallback hue (FLEXOKI_DARK for dark, FLEXOKI_LIGHT for light). If only `dark` is given it is used for both appearances; if only `light`, likewise; if neither parses, the file is skipped with a warning. `name` defaults to the file stem. Theme id = `custom:<stem>`. Custom themes are listed after built-ins, sorted by lowercase name. Invalid/truncated JSON, bad colors, missing palettes, or unreadable/oversized files are ignored with a warning log; a broken file simply doesn't appear in the picker.
- **Appearance mode**: "System" follows the desktop appearance (CPUI `Appearance::System`), "Light"/"Dark" force the corresponding CPUI theme. Theme transition cross-fades colors over 2× motion (0.28s).

### Built-in themes and palettes (generated from `theme.rs`)

#### Built-in theme list (27 themes)

| # | id | Display name | Dark palette | Light palette |
|---|---|---|---|---|
| 1 | `flexoki` | Flexoki | FLEXOKI_DARK | FLEXOKI_LIGHT |
| 2 | `rose-pine` | Rosé Pine | ROSE_PINE_DARK | ROSE_PINE_LIGHT |
| 3 | `rose-pine-moon` | Rosé Pine Moon | ROSE_PINE_MOON_DARK | ROSE_PINE_MOON_DARK |
| 4 | `rose-pine-dawn` | Rosé Pine Dawn | ROSE_PINE_LIGHT | ROSE_PINE_LIGHT |
| 5 | `tokyo-night` | Tokyo Night | TOKYO_NIGHT_DARK | TOKYO_NIGHT_LIGHT |
| 6 | `tokyo-night-storm` | Tokyo Night Storm | TOKYO_NIGHT_STORM_DARK | TOKYO_NIGHT_STORM_DARK |
| 7 | `tokyo-night-day` | Tokyo Night Day | TOKYO_NIGHT_LIGHT | TOKYO_NIGHT_LIGHT |
| 8 | `catppuccin` | Catppuccin | CATPPUCCIN_DARK | CATPPUCCIN_LIGHT |
| 9 | `catppuccin-mocha` | Catppuccin Mocha | CATPPUCCIN_DARK | CATPPUCCIN_DARK |
| 10 | `catppuccin-macchiato` | Catppuccin Macchiato | CATPPUCCIN_MACCHIATO_DARK | CATPPUCCIN_MACCHIATO_DARK |
| 11 | `catppuccin-frappe` | Catppuccin Frappé | CATPPUCCIN_FRAPPE_DARK | CATPPUCCIN_FRAPPE_DARK |
| 12 | `catppuccin-latte` | Catppuccin Latte | CATPPUCCIN_LIGHT | CATPPUCCIN_LIGHT |
| 13 | `nord` | Nord | NORD_DARK | NORD_LIGHT |
| 14 | `iceberg` | Iceberg | ICEBERG_DARK | ICEBERG_LIGHT |
| 15 | `vague` | Vague | VAGUE_DARK | VAGUE_DARK |
| 16 | `one-dark-pro` | One Dark Pro | ONE_DARK_PRO_DARK | ONE_DARK_PRO_LIGHT |
| 17 | `one-dark-pro-darker` | One Dark Pro Darker | ONE_DARK_PRO_DARKER | ONE_DARK_PRO_DARKER |
| 18 | `one-dark-pro-vivid` | One Dark Pro Vivid | ONE_DARK_PRO_VIVID | ONE_DARK_PRO_VIVID |
| 19 | `one-dark-pro-vaporwave` | One Dark Pro Vaporwave | ONE_DARK_PRO_VAPORWAVE | ONE_DARK_PRO_VAPORWAVE |
| 20 | `one-dark-pro-light` | One Dark Pro Light | ONE_DARK_PRO_LIGHT | ONE_DARK_PRO_LIGHT |
| 21 | `monokai-pro` | Monokai Pro | MONOKAI_PRO_PRO_DARK | MONOKAI_PRO_LIGHT |
| 22 | `monokai-pro-classic` | Monokai Pro Classic | MONOKAI_PRO_CLASSIC_DARK | MONOKAI_PRO_CLASSIC_DARK |
| 23 | `monokai-pro-light` | Monokai Pro Light | MONOKAI_PRO_LIGHT | MONOKAI_PRO_LIGHT |
| 24 | `monokai-pro-octagon` | Monokai Pro Octagon | MONOKAI_PRO_OCTAGON_DARK | MONOKAI_PRO_OCTAGON_DARK |
| 25 | `monokai-pro-machine` | Monokai Pro Machine | MONOKAI_PRO_MACHINE_DARK | MONOKAI_PRO_MACHINE_DARK |
| 26 | `monokai-pro-ristretto` | Monokai Pro Ristretto | MONOKAI_PRO_RISTRETTO_DARK | MONOKAI_PRO_RISTRETTO_DARK |
| 27 | `monokai-pro-spectrum` | Monokai Pro Spectrum | MONOKAI_PRO_SPECTRUM_DARK | MONOKAI_PRO_SPECTRUM_DARK |

#### Palette definitions

Each line lists the 14 semantic roles in order: background, surface, muted, border, border_strong, foreground, muted_foreground, red, orange, yellow, green, cyan, blue, purple.

```text
CATPPUCCIN_DARK: #1e1e2e #313244 #45475a #45475a #585b70 #cdd6f4 #a6adc8 #f38ba8 #fab387 #f9e2af #a6e3a1 #94e2d5 #89b4fa #cba6f7
CATPPUCCIN_FRAPPE_DARK: #303446 #414559 #51576d #51576d #626880 #c6d0f5 #a5adce #e78284 #ef9f76 #e5c890 #a6d189 #81c8be #8caaee #ca9ee6
CATPPUCCIN_LIGHT: #eff1f5 #ccd0da #bcc0cc #bcc0cc #acb0be #4c4f69 #6c6f85 #d20f39 #fe640b #df8e1d #40a02b #179299 #1e66f5 #8839ef
CATPPUCCIN_MACCHIATO_DARK: #24273a #363a4f #494d64 #494d64 #5b6078 #cad3f5 #a5adcb #ed8796 #f5a97f #eed49f #a6da95 #8bd5ca #8aadf4 #c6a0f6
FLEXOKI_DARK: BASE_950 BASE_900 BASE_850 BASE_850 BASE_800 BASE_200 BASE_500 RED_400 ORANGE_400 YELLOW_400 GREEN_400 CYAN_400 BLUE_400 PURPLE_400
FLEXOKI_LIGHT: PAPER BASE_50 BASE_100 BASE_150 BASE_300 BLACK BASE_600 RED_600 ORANGE_600 YELLOW_600 GREEN_600 CYAN_600 BLUE_600 PURPLE_600
ICEBERG_DARK: #161821 #1e2132 #272c42 #242940 #3e445e #c6c8d1 #6b7089 #e27878 #e2a478 #e2a478 #b4be82 #89b8c2 #84a0c6 #a093c7
ICEBERG_LIGHT: #e8e9ec #dcdfe7 #c9cdd7 #cad0de #a7b2cd #33374c #8389a3 #cc517a #c57339 #c57339 #668e3d #3f83a6 #2d539e #7759b4
MONOKAI_PRO_CLASSIC_DARK: #272822 #1d1e19 #3b3c35 #3b3c35 #919288 #fdfff1 #919288 #f92672 #fd971f #e6db74 #a6e22e #66d9ef #66d9ef #ae81ff
MONOKAI_PRO_LIGHT: #faf4f2 #ede7e5 #d3cdcc #bfb9ba #918c8e #29242a #918c8e #e14775 #e16032 #cc7a0a #269d69 #1c8ca8 #1c8ca8 #7058be
MONOKAI_PRO_MACHINE_DARK: #273136 #1d2528 #3a4449 #3a4449 #8b9798 #f2fffc #8b9798 #ff6d7e #ffb270 #ffed72 #a2e57b #7cd5f1 #7cd5f1 #baa0f8
MONOKAI_PRO_OCTAGON_DARK: #282a3a #1e1f2b #3a3d4b #3a3d4b #888d94 #eaf2f1 #888d94 #ff657a #ff9b5e #ffd76d #bad761 #9cd1bb #9cd1bb #c39ac9
MONOKAI_PRO_PRO_DARK: #2d2a2e #221f22 #403e41 #403e41 #939293 #fcfcfa #939293 #ff6188 #fc9867 #ffd866 #a9dc76 #78dce8 #78dce8 #ab9df2
MONOKAI_PRO_RISTRETTO_DARK: #2c2525 #211c1c #403838 #403838 #948a8b #fff1f3 #948a8b #fd6883 #f38d70 #f9cc6c #adda78 #85dacc #85dacc #a8a9eb
MONOKAI_PRO_SPECTRUM_DARK: #222222 #191919 #363537 #363537 #8b888f #f7f1ff #8b888f #fc618d #fd9353 #fce566 #7bd88f #5ad4e6 #5ad4e6 #948ae3
NORD_DARK: #2e3440 #3b4252 #434c5e #434c5e #4c566a #d8dee9 #8a94a7 #bf616a #d08770 #ebcb8b #a3be8c #88c0d0 #81a1c1 #b48ead
NORD_LIGHT: #eceff4 #e5e9f0 #d8dee9 #d8dee9 #4c566a #2e3440 #4c566a #bf616a #d08770 #ebcb8b #a3be8c #88c0d0 #81a1c1 #b48ead
ONE_DARK_PRO_DARK: #282c34 #21252b #2d313b #3b4048 #5c6370 #abb2bf #7f848e #e06c75 #d19a66 #e5c07b #98c379 #56b6c2 #61afef #c678dd
ONE_DARK_PRO_DARKER: #000000 #0e0e0e #171717 #1f1f1f #434852 #abb2bf #7f848e #ef596f #d19a66 #e5c07b #89ca78 #2bbac5 #61afef #d55fde
ONE_DARK_PRO_LIGHT: #fafafa #efefef #f4f4f4 #e7e7e7 #bebebe #6a6a6a #9b9fa6 #e05661 #ee9025 #eea825 #1da912 #56b6c2 #118dc3 #9a77cf
ONE_DARK_PRO_VAPORWAVE: #222435 #1d1f2d #2a2c41 #30334b #585b89 #b4b7cf #7679a7 #e16765 #eaa041 #eae852 #75be78 #46a3af #25abe4 #c678dd
ONE_DARK_PRO_VIVID: #282c34 #22252c #2e333c #3b4048 #5c6370 #abb2bf #7f848e #ef596f #d19a66 #e5c07b #89ca78 #2bbac5 #61afef #d55fde
ROSE_PINE_DARK: #191724 #1f1d2e #21202e #403d52 #524f67 #e0def4 #908caa #eb6f92 #ebbcba #f6c177 #31748f #9ccfd8 #31748f #c4a7e7
ROSE_PINE_LIGHT: #faf4ed #fffaf3 #f4ede8 #dfdad9 #cecacd #575279 #797593 #b4637a #d7827e #ea9d34 #286983 #56949f #286983 #907aa9
ROSE_PINE_MOON_DARK: #232136 #2a273f #2a283e #44415a #56526e #e0def4 #908caa #eb6f92 #ea9a97 #f6c177 #3e8fb0 #9ccfd8 #3e8fb0 #c4a7e7
TOKYO_NIGHT_DARK: #1a1b26 #16161e #1e202e #292e42 #414868 #c0caf5 #565f89 #f7768e #ff9e64 #e0af68 #9ece6a #7dcfff #7aa2f7 #bb9af7
TOKYO_NIGHT_LIGHT: #e6e7ed #d6d8df #e1e2e8 #c1c2c7 #9da0ab #343b58 #6c6e75 #8c4351 #965027 #8f5e15 #385f0d #006c86 #2959aa #5a3e8e
TOKYO_NIGHT_STORM_DARK: #24283b #1f2335 #292e42 #1b1e2e #414868 #c0caf5 #565f89 #f7768e #ff9e64 #e0af68 #9ece6a #7dcfff #7aa2f7 #bb9af7
VAGUE_DARK: #141415 #1c1c24 #252530 #333738 #878787 #cdcdcd #606079 #d8647e #e0a363 #f3be7c #7fa563 #b4d4cf #6e94b2 #bb9dbd
```

Flexoki default values (already listed in Colors): dark background #1c1b1a / surface #282726 / muted #343331 / border #343331 / border_strong #403e3c / foreground #cecdc3 / muted_foreground #878580 / red #d14d41 / orange #da702c / yellow #d0a215 / green #879a39 / cyan #3aa99f / blue #4385be / purple #8b7ec8; light background #fffcf0 / surface #f2f0e5 / muted #e6e4d9 / border #dad8ce / border_strong #b7b5ac / foreground #100f0f / muted_foreground #6f6e69 / red #af3029 / orange #bc5215 / yellow #ad8301 / green #66800b / cyan #24837b / blue #205ea6 / purple #5e409d. The effective rendered theme then applies the readability adjustments described above (muted_foreground, danger, accent, hover/active, frame, folder colors).



## Iconography, Imagery & Assets

### Icon system

Resonitex uses **CPUI's built-in vector icon set** (`cpui-icons 0.5`, 313 icons, 24×24 grid, 2px stroke, round caps/joins, monochrome) through `ui.icon(IconName)` and the app's name-mapping helper `map_icon(&str) -> IconName` in `ui/widgets.rs`. Icons inherit semantic colours; no coloured/duotone/emoji icons exist. Sizes in use: 11px (pin marker in contact row), 12px (find-bar search, status-bar users icon, session-list activity glyph, session users glyph, invite header globe), 13px (small buttons/icons: 11px font + 2), 14px (login feature icons, palette entry icons, meta bubble icons, activity fallback icons), 15px (medium icon-only buttons, title-bar toggle, window controls, chat header Pin/Details, close ×), 16px (rail nav items, folder card icons, drop hint paperclip, palette search), 18px (collapsed rail items), 22px (empty-state icon in 40px tile, world/discover card fallback, inventory detail fallback), 28px (event card fallback, panorama fallback), 30px (inventory file card fallback), 36px (object card thumb placeholder). `icon(ui, name, size, color)` is the app helper.

**Name map** (app name → CPUI `IconName`):

| App name | CPUI | App name | CPUI | App name | CPUI |
|---|---|---|---|---|---|
| activity | History | alert | Warning | arrow-up | ArrowUp |
| arrow-down | ArrowDown | bookmark | Bookmark | chat | MessageSquare |
| check | Check | chevron-down | ChevronDown | chevron-left | ChevronLeft |
| chevron-right | ChevronRight | chevron-up | ChevronUp | clock | Clock |
| compass | Compass | copy | Copy | download | Download |
| edit | Edit | external | ExternalLink | eye | Eye |
| eye-off | EyeOff | file | File | folder | Folder |
| folder-plus | FolderPlus | grid | Containers | home | Home |
| image | Image | inbox | Inbox | link | Link |
| list | List | logout | LogOut | more | More |
| music | Music | note | FileText | package | Package |
| paperclip | Paperclip | mic | Mic | panel | Sidebar |
| pause | Pause | play | Play | pin | Pin |
| plus | Plus | quote | Quote | refresh | Refresh |
| search | Search | send | Send | server | Server |
| stop | Stop | settings | Settings | tag | Tag |
| trash | Trash | upload | Upload | user-plus | UserPlus |
| users | Users | world | Globe | x | Close |
| minus | Minus | window-maximize | WindowMaximize | window-restore | WindowRestore |
| shuffle | Shuffle | star | Star | user | User |
| (unknown fallback) | Circle | | | | |

- **Pages**: Messages `chat→MessageSquare`; Contacts `users→Users`; Worlds `world→Globe`; Discover `compass→Compass`; Inventory `inbox→Inbox`; Mods `package→Package`; Activity `activity→History`; Server status `server→Server`; Settings `settings→Settings`.
- **Settings tabs**: Account `users`, Appearance `panel→Sidebar`, Notifications `alert→Warning`, Game `play`, Data `file→File`, About `settings`.
- **Semantic icon colours**: active nav/tab icon = accent; inactive = muted_foreground; destructive/error = danger; success/warning alert icons use tone foreground; activity presence fallback uses palette blue, contact fallback accent; session activity rows use palette green; folder icons use folder foreground colours; inventory type icons: Folder/Link accent, Audio palette blue, World palette green, Texture/Object/File muted_foreground. Icons never use gradients or multiple colours.
- **Avatars**: initials/fallback images as specified in Components; user presence dot overlays.
- **Placeholders**: neutral (muted foreground icon on plain background) = "no thumbnail published"; **red alert** (palette red, `Warning` icon) = thumbnail URL existed but failed after 3 retries (Worlds world cards, Discover cards, inventory cards use type icons instead of alert). Event cards fall back to an accent Globe icon. Session cards fall back to muted History icon. Nothing uses skeleton plates with coloured backgrounds.
- **Media**: images are scaled with CatmullRom contain-fit (0.84 padding, 512px cap) for cards, cover-crop center for avatars, contain-fit within 252×260 for inventory previews, 640×345/256×138 projection frames for panoramas; fade-in 0.14s; rounded frames as per Shapes.

### Brand assets

- `crates/resonitex/assets/icons/RSN_Logomark_White.svg`: 1080×1080 view box, single fill `#E1E1E0`, 12 path elements = **six comma/teardrop petals duplicated** forming a six-armed pinwheel around (540,540); rendered at runtime as six vector paths scaled to 96% of the canvas (4% margin), coloured with the active theme foreground, animated with a 1.25s alpha wave (alpha = 0.18 + 0.82 × wave^1.35 clockwise around petals) when used as the loading logomark (sizes 22/36/56/64; custom area paints only the logo square; static when motion off or window unfocused).
- `crates/resonitex/assets/resonite/file-object.json` and `image-object.json`: BRSON object wrapper templates for inventory uploads.
- **App/tray/window icon**: procedurally generated 32×32 RGBA bitmap (4×4 supersampling): rounded-square tile centered (16,16), half-extents 13.5×13.5, radius 7, coloured with the active accent hue; dark speech-bubble glyph (rounded rect center (16,14.5) half 8×6 radius 3 plus tail (10,20)-(9,26.5)-(17.5,20)) coloured with the theme's dark-frame colour (Flexoki #121211). The same bitmap is the window icon and tray icon. Accent/theme changes regenerate it.
- **Reference screenshot** `docs/chat.png`: 1890×1140 PNG at **1.5×** scale (≈1260×760 logical), showing Flexoki dark + purple accent with panes at 6px gaps, 184px rail, 304px list, 300px profile pane. It was captured from an **earlier build (footer reads "Resonitex 0.2.0-rc.2")**; current version footer is "Resonitex 1.0.0-beta.3", and current message bubbles/cards share 12px radius (the older screenshot shows the former 14px text bubble). Palette, layout, copy otherwise match.

---

## Desktop Integration

### Window lifecycle, frame & transparency

- **Window**: 1160×680 (min 860×540), centered; app id `com.resonitex.Resonitex`; single instance enforced via `cpui_desktop::SingleInstance` (a second launch forwards activation to the existing window and exits).
- **Window frame** (Settings → Appearance → Window): `Follow desktop` (auto: uses system decorations only on Linux when the desktop hides decorations), `App frame` (custom 40px title bar, panel toggle + page title + minimize/maximize/restore/close), `System decorations` (desktop draws title bar; app uses the 4px accent sidebar handle). In system-decorations mode window content has no outer border; a 26px status bar always remains.
- **Close behavior** (Settings → Appearance → Window): `Quit` (default) or `Close to tray`. Close-to-tray closes/hides the window but keeps the CPUI app, network session, SQLite store, media session cache and tray alive; incoming events still trigger desktop notifications; tray Show (or reopened/notification click) opens a window with the same state — no reconnect. If the tray is unavailable, selecting Close to tray is rejected with the danger toast "The system tray is unavailable. Closing the window will quit Resonitex." Quit cleans up immediately.
- **Backgrounded state** (minimized, tray-hidden, closed-to-tray, unfocused with pause_loading_when_unfocused): rendering paints only the flat frame-coloured backdrop (no panes, no animations, no background ensure/load); loads and animations pause; session cache spills drafts; animations resume on show. Custom-minimize is tracked app-side (Wayland-safe).
- **Transparency sliders** (0–100% in 1% steps, stored as opacity = 1 − value; saved when pointer released): **Window transparency** applies only to the outermost frame backdrop; **Background card transparency** applies to the rail and panes (`panel_bg`); text, controls, foreground cards, dialogs/menus/popups/toasts stay opaque. 0% = fully opaque. Windows transparency is enabled at window creation only if a slider was below 100% on startup.
- **Status bar** as described in Shell: connection dot/label, presence label, @username, online friends count (threshold configurable: Looking to socialize counts Sociable+Online+Away+Busy? CPUI list: Sociable, Online, Away, Busy; Choosing a more available status counts fewer friends — see prefs), storage usage + 72px bar (Danger ≥90%), version.
- **Tray**: icon above; tooltip "Resonitex"; menu items (localized) **Show Resonitex** (id `resonitex-show`, separator) and **Quit Resonitex** (id `resonitex-quit`); left click = Show; Show focuses/opens the main window (clears minimize/hidden flags, focuses with activation token or opens a new window); Quit cleans up and exits. Tray creation failure is logged; the app continues without a tray.

### Desktop notifications

- **Transport**: `notify-rust` freedesktop D-Bus notifications on a dedicated thread pool (max 4 in-flight, queue 64 dropping oldest, 90s idle timeout, worker threads "resonitex-notifications-N"). Every notification: app name "Resonitex", summary, body, urgency, timeout **4500 ms for Low / 6500 ms otherwise**. Message notifications set per-contact stable ID (hash of peer id) with action "Open" so the daemon groups/replaces per contact; others do not set an ID/action. Message notifications also attach the contact's cached avatar (downloaded from assets/thumbnails.resonite.com, hashed PNG cache under temp/resonitex-notifications, 4 MiB max, 5s timeout); clicking a message notification waits on a waiter thread and opens/focuses the Chats page with that conversation selected (restoring drafts). The worker pool is never blocked waiting for clicks.
- **Filter rules**: never in demo; only when master switch enabled and the category's own switch is on; "Only when in background" (default **on**) suppresses while the window is focused/visible; direct messages for the currently open conversation are never duplicated; presence categories default **off**; update notifications ignore the background-only rule (they may appear while focused), but respect the master switch.
- **Settings → Notifications** (groups of switches in cards, 28px switch rows, each label 12.2px + description 10.5px muted; changes save immediately):
  - **General**: Desktop notifications (master, on), Only when in background (on).
  - **Messages**: Direct messages (on), Session invites (on), Join requests (on).
  - **Social**: Friend requests (on), Friend request accepted (on), Friends online (off), Friends offline (off), Friend sessions (off).
  - **Transfers**: Uploads (on), Downloads (on), Connection status (on), Message delivery failures (on), Service incidents (off).
  - Below the groups: Small button **Send test notification** (shows "Resonitex notifications are working" / "This is what a desktop notification looks like."). Note: the System group label key exists but Connection/Message delivery/Incidents live under Transfers; the test-note text is not rendered.
- **Notification catalogue** (summary / body, localized):
  - Direct message / session invite / join request: summary = contact display name (plain text, fallback user id); body = message preview (160 chars, plain, "Session invite · {name}" / "Session invite", "asked to join your session.", "Voice message", "Item · {name}" / "Sent an item", "Credit transfer", "Message"; empty → "New message").
  - Friend request: "{name}" / "wants to add you as a friend."; accepted: "{name}" / "is now your friend."; online: "{name}" / "is online."; offline: "{name}" / "went offline."; friend session: "{name}" / "is now in {session}".
  - Upload complete: "Upload complete" / record name (120); Upload failed: "Upload failed" / error (180); Download complete: "Download complete" / file name (120); Download failed: "Download failed" / file name (120).
  - Connection lost: "Connection lost" / "Resonitex will reconnect automatically. Messages will sync when the connection returns."; Reconnected: "Reconnected" / "Resonitex is connected to Resonite again."
  - Message failed: "Message not delivered" / "Open Resonitex to retry the message."
  - Incident: "Resonite service incident" / "{title} — {body}" (body 180 chars, first snapshot never notifies).
  - **Update**: "Update available" / "Resonitex {version} is available. Open Settings → About → Updates to download it." — triggered immediately when a newer GitHub release is found (startup or manual check), including while the window is focused.
- Urgency Low for FriendOnline/FriendOffline/FriendSession/InventoryUpload/InventoryDownload; Normal for everything else.

### Updates (Settings → About → Updates)

- Checks GitHub Releases (no token). "Check on startup" default on. Fields: "GitHub Releases" label, "Check now" (spins with "Checking…"), status "You are up to date." / "{version} is available." / "Could not check for updates." / "Not checked yet.", "Open release" button when available, auto-check switch "Check on startup" with description "Check GitHub Releases when Resonitex starts."
- Finding a newer release shows a desktop notification immediately (even focused) and updates the Settings status; no in-app banner required.

### Demo dataset (`--demo` or `RESONITEX_DEMO`)

- Fully offline in-memory session (never writes prefs, never touches keyring, network, mod store or disk). Prefs are defaults; window title shows version as usual; header badge "DEMO"/"Demo data" appears where designed (chat header, account/settings rows, subtitles, etc.); status bar shows "Demo data".
- Fictional account "You" (@you, id U-DemoYou), contacts Mori (@mori, "In Neon Conservatory", session 8/32, client "2026.10.29.1239", registered 14 August 2021, bio none), Aster, Kite, Vale (and extra demo people in activity/mod lists). Demo messages include text with rich-text markup (bold/italic/underline/strike/colors/sizes/mark), session invite, voice message, object card, and multi-line CJK; conversations show unread counts, pinned order, today/yesterday/weekday/date timestamps. Demo worlds/sessions/events/inventory/mod items/status page/discover items are fictional sample data (see `src/demo.rs`, `discover.rs`, `mods.rs`). Mutating actions are blocked with demo toasts ("Uploads are disabled in demo mode.", "Demo mods are read-only", "Shared inventories require a signed-in account.", "Add account…" disabled).
- The reference screenshot `docs/chat.png` was taken from demo mode (older build as noted).

## Accessibility & Interaction Reference

### Keyboard shortcuts (authoritative)

| Scope | Keys | Action |
|---|---|---|
| Global (main shell) | `F5`, `Mod+R` | Refresh current page (reload list/data; Home/Mod+K palette unaffected) |
| Global | `Alt+Left` | Back: Chats/Contacts clears selection & editors; Inventory goes up a folder (mouse Back button also works in Inventory); otherwise no-op |
| Global | `Mod+K` | Toggle command palette (blocked while image preview open) |
| Global | `Mod+F` | Open in-chat find (Chats with selected conversation; blocked while palette/preview open) |
| App-wide convention | `Mod` | `Ctrl` on Linux/Windows, `Cmd` on macOS |
| Command palette | `Up`/`Down` | Move selection (wraps around) |
| Command palette | `Enter` | Open selected entry (page, settings tab, contact, favorite/recent/world) |
| Command palette | `Esc` | Close palette |
| Command palette | type | Filter entries; query empty shows pages, settings tabs, favorites (max 24), recents (max 8); with query also contacts (max 20) and worlds (max 20) |
| In-chat find bar | type | Recompute matches; jumps to last match and scrolls to it |
| In-chat find | `Enter` / `Shift+Enter` | Next / previous match (wrap-around) |
| In-chat find | `Esc` | Close find and clear state |
| Chat composer | `Enter` | Send when allowed (trimmed non-empty, conversation selected, not recording); `Shift+Enter` not special (single-line input) |
| Chat message | right-click | Context menu: Copy message, Reply |
| Chat message hover | pointer within bubble row + 65px right reserve | Hover rail appears: Download (objects) or Copy + Reply |
| Chat split divider | Left/Right / Home/End | Resize ±12px / 220 / 460 (when focused) |
| Chat image preview | wheel / pinch | Zoom 0.25×–16× around pointer/pinch; wheel factor exp(−scroll/200) |
| Image preview | `+`/`=`, `-`/`_`, `0` | Zoom in ×1.25 / out ÷1.25 / reset zoom & pan |
| Image preview | left-drag (below toolbar) | Pan (clamped to stage) |
| Image preview | `Esc` or click background | Close |
| Image preview toolbar | hold zoom in/out | Repeat after 400ms then every 80ms |
| Inventory | `Mod+C` | Copy `resrec:///` link of selected record + toast "Record link copied." |
| Inventory | `Mod+V` | Paste a `resrec:///` link as a new Link record in the current folder (not read-only/demo) |
| Inventory table | Up/Down/PageUp/PageDown/Home/End/Enter | Move selection / activate (CPUI Table keyboard) |
| Inventory table header | Space/Enter on focused header | Cycle sort asc → desc → none |
| Inventory table resize | Left/Right/Home? (step 16px, Enter reset on the focused handle) | Resize column |
| Worlds detail panorama | left-drag | Pan yaw/pitch; pinch zoom FOV 35–110° (no keyboard pan) |
| Worlds | `Esc`? | None; close via × button |
| Settings | Tab / arrows on segmented controls | Move focus/selection; Space/Enter activates; `ui.sidebar_item` activates with Space/Enter |
| Dialogs | `Esc` | Cancel/close (alert dialogs: cancels; dialogs: dismiss; migration running reopens) |
| AlertDialog / Popconfirm | `Esc`, Tab between buttons, Enter/Space | Cancel (danger focuses Cancel first; non-danger alerts focus Confirm) |
| Menus / dropdown / context | Up/Down/Left/Right/Home/End, Enter/Space, Esc | Navigate, activate, open submenu, close; Esc returns focus to trigger |
| Segmented / tabs | arrows, Home/End, Space/Enter | Move selection/activation |
| Number/date/time inputs (CPUI, not used) | standard arrows/typing | As CPUI widgets |
| Sliders | arrows, Home/End, PageUp/PageDown (Shift × step) | Change by step (0.01 for opacity) |
| Text inputs | arrows, Home/End, Backspace/Delete, Mod+A/C/X/V/Z, Shift+Cmd/Ctrl+Z, Shift+arrows, double-click word, triple-click line, right-click edit menu | Standard editing; `Enter` submits in single-line inputs (form-specific) |
| Command buttons | `Tab` to focus, `Space`/`Enter` | Activate (icon-only buttons in title bar are `tab_stop(false)`) |
| Focused splitter/toggle handle | Enter/Space | (splitter handles keys itself; sidebar toggle is a click container, not focusable) |

### Focus order, tab stops and pointer-only controls

- **Tab stops**: title-bar window controls are `tab_stop(false)` (pointer-only, still labelled); rail nav items and the account footer are pointer-only containers; conversation/person rows, world/discover/inventory/mod/event cards and activity rows are pointer-only (lists are scroll/wheel driven). All buttons, icon buttons outside the title bar, inputs, switches, segmented controls, checkboxes, tabs, sidebar items in Settings, selects, sliders, scrollable panels' controls, dialog buttons, palette rows (via palette keys), splitter, image preview stage and inventory table/header handles are keyboard reachable.
- **Focus rings**: keyboard-origin focus only (pointer focus does not draw a ring), 3px `ring` accent following the corner radius, insets at clipped edges; fades over motion. Disabled controls skip Tab unless `focusable_when_disabled` (used for disabled Delete / Confirm migration / Open in Resonite / Copy record link / Open item page to expose a reason tooltip + aria-description).
- **Modal focus**: dialogs/alert dialogs trap focus, focus initial control (danger→Cancel, Confirm otherwise; inputs autofocus), restore focus to the prior widget on close, ignore Escape/scrim where specified. Image preview/palette overlays are custom pages that take focus to their stage/input; Escape closes. Hover cards open on keyboard focus of the trigger; tooltips on focus.
- **Selection and clipboard**: selectable rich text (message bodies, bios/descriptions, record names) supports drag selection, double-click word, triple-click line, copy; copy buttons show "Copied"/check for 2s; `ui.copy_text` writes clipboard on the next frame; inventory supports Ctrl+C/V link handling.
- **Hover-only affordances have equivalents**: chat hover actions also exist in the right-click context menu; splitter reveals on keyboard focus; hover cards appear on focus; tooltips appear on focus.

### ARIA roles, names, descriptions (patterns)

- **Every button** has a visible label or (icon-only) a translated tooltip equal to its accessible name; CPUI debug-asserts tooltips on icon-only buttons. Labels come from Fluent keys (see copy inventory).
- **Inputs**: every text input carries an `aria_label` (often same as placeholder) or is wrapped in `ui.field(label)` which links the label and error/description; placeholders are also exposed while empty; invalid state sets aria-invalid via field error; required asterisk when relevant.
- **Switches**: `Role::Switch` with label `toggled`; Settings notifications use label-less switches with aria-label (the setting label) + aria-description (the description). `switch_row` uses label-left.
- **Checkboxes**: `Role::CheckBox` with label, toggled, mixed; radio `Role::RadioButton`; segmented/tabs use RadioGroup/TabList/Tab roles with selected/expanded state.
- **Splitter**: `Role::Splitter`, label "Resize conversation list", value = rounded width, range (220, 460); keyboard resize.
- **Avatar**: `Role::Image` with full plain display name (or username/"?") as label; presence dot is visual only (status text duplicates it).
- **Empty state**: title + description exposed as text; icon tile decorative.
- **Dialogs**: Dialog/AlertDialog roles with modal=true, label = title, description = body; Popconfirm `Role::AlertDialog`; Buttons inside.
- **Menus**: Menu / MenuItem / MenuItemCheckBox / ListBoxOption roles with selected/toggled/expanded; shortcuts exposed on items; separators/labels are plain.
- **Toast**: `Role::Status` live Polite (Danger = Assertive), label=title, description=body; close button labelled "Close".
- **Tooltip**: `Role::Tooltip`; tooltip text attached as the control's accessible description.
- **Image preview stage**: `Role::Group`, label = image title or "Image preview", description = "+ and − zoom · 0 resets · Esc closes"; displayed image alt = title. 
- **Inventory table**: Table role; sortable headers expose ColumnHeader + sort; resize handles Splitter with value/min/max/step 16 and label column title; rows selected state.
- **Palette**: search input aria-label = "Command palette"; result rows are buttons/list items with title + subtitle text; footer key chips are labels; visually hidden summary text describes the shortcut keys.
- **File dialog filters**: localized labels "Images"/"Audio"; folder dialog title "Select Resonite folder".

### Colour, contrast, non-colour cues

- Text contrast floors enforced in the theme builder: `muted_foreground` and `danger` ≥4.5:1 on background/frame/surface; accent ≥4.5:1; accent foreground chosen black/white by contrast; tone text readable on tone tint (≥4.5). CPUI `Tone::colors` computes readable tone text automatically.
- Statuses are never colour-only: presence dots are paired with text labels ("Online", "In a session", "Last seen …"); connection dot paired with label; unread badges show numeric counts (or a dot + label context when collapsed rail); mod status pill shows text; delivery states show text; folder colour differences are backed by icons and labels; validation errors show text under fields and in alerts; selected rows are visually identifiable by fill + border/check.
- Disabled state = 50% opacity + no interaction (plus focusable-with-reason where blocking); loading state includes spinner/logo + text label.
- Target sizes: controls 28/32/36px high; icon-only buttons 28/32px squares; list rows 32–68px; switches 36×20 (28×16 small) with labels in the row; min window 860×540 ensures usable layout.

### Motion accessibility

Setting CPUI `theme.motion = 0` (and tests' reduced-motion setups) disables all transitions, page reveal fade, skeleton pulse, spinner rotation (static frame), progress sweep (stays centred) and the loading logo wave (static logo remains drawn); layout and state logic are unchanged. Backgrounding/unfocused pauses loading animations and avoids scheduling repaints. No essential information depends on animation.

## Copy Inventory (English source, verbatim)

The canonical English strings live in `crates/resonitex/locales/en/main.ftl` (987 lines, 889 Fluent messages). 简体中文 (`zh-CN/main.ftl`) and 日本語 (`ja/main.ftl`) mirror every key (parity enforced by tests); English is the fallback. Messages use Fluent syntax: variables `{ $name }`, plural selects with `[one]`/`*[other]` categories, and multi-line indentation for plural forms. Below is the complete English inventory grouped by the file's own section comments, verbatim.

Key conventions: lowercase `kebab-case` ASCII; prefix by area (`app-`, `common-`, `conn-`, `login-`, `chats-`, `message-`, `contacts-`, `inventory-`, `activity-`, `discover-`, `worlds-`, `status-`, `mods-`, `settings-`, `notifications-`, `appearance-`, `game-`, `profile-`, `palette-`, `chat-search-`, `account-`, `tray-`, `window-`, `file-dialog-`, `placeholder-`); suffix by role (`-title`, `-subtitle`, `-description`, `-body`, `-hint`, `-label`, `-placeholder`, `-empty` + `-empty-body`, `-loading` + `-loading-body`, `-error`, `-reason`, `-done`, `-copied`, `-failed`, `-confirm`). Empty/loading states are paired title + sentence; errors start "Could not …"; no exclamation marks or emoji; sentence case (except explicit uppercase tokens DEMO/REQUEST/PENDING/SESSION INVITE/DELETE); middle dot ` · ` separates metadata; curly quotes only around user-supplied values; ASCII apostrophes; ellipsis glyph `…` for progress; `‎` no bidi marks.

### Application shell

~~~text
app-name = Resonitex
app-tagline = A desktop companion for Resonite
app-disclaimer = Unofficial client. Your session token is stored locally in your config directory.
~~~

### Shared actions

~~~text
common-cancel = Cancel
common-add = Add
common-remove = Remove
common-retry = Retry
common-refresh = Refresh
common-pin = Pin
common-unpin = Unpin
common-ignore = Ignore
common-accept = Accept
common-message = Message
common-copy-id = Copy ID
common-add-contact = Add contact
common-cancel-request = Cancel request
common-remove-contact = Remove contact
common-clear-history = Clear message history
common-sign-out = Sign out
common-signed-in = Signed in
~~~

### Connection state

~~~text
conn-offline = Offline
conn-connecting = Connecting
conn-connected = Connected
conn-reconnecting = Reconnecting in { $seconds }s
conn-demo = Demo data
status-demo = DEMO
status-request = REQUEST
status-pending = PENDING
~~~

### Presence and sessions

~~~text
presence-online = Online
presence-offline = Offline
presence-away = Away
presence-busy = Busy
presence-sociable = Looking to socialize
presence-in-session = In { $name }
presence-in-a-session = In a session
presence-last-seen = Last seen { $time }
session-type-in-game = In game
session-type-chat = Chat client
session-type-headless = Headless
session-type-bot = Bot
session-type-unknown = Unknown
contact-status-friend = Contact
contact-status-incoming = Wants to be contacts
contact-status-outgoing = Request sent
contact-status-none = Not a contact
~~~

### Login

~~~text
login-username = Username or email
login-password = Password
login-totp = Two-factor code
login-totp-hint = The current code from your authenticator app.
login-use-totp = Use a two-factor code
login-submit = Sign in
login-submitting = Signing in…
login-error-username-first = Enter your username first.
login-error-username = Enter your username.
login-error-password = Enter your password.
login-error-invalid = Incorrect username or password.
login-error-totp-required = This account uses two-factor authentication. Enter your code.
login-error-totp-invalid = That two-factor code was not accepted. Try the current code.
login-error-totp = This account uses two-factor authentication. Enter the current code.
login-error-rejected = Resonite rejected the sign-in request.
login-error-network = Could not reach Resonite. Check your connection and try again.
login-error-session-expired = Your session expired. Sign in to Resonite again.
~~~

### Chats

~~~text
chats-title = Messages
chats-unread = { $count } unread
chats-conversations = { $count ->
    [one] { $count } conversation
   *[other] { $count } conversations
}
chats-empty = No conversations yet. Open a contact and send a message.
chats-no-match = No conversations match that search.
chats-none-selected = No conversation selected
chats-none-selected-body = Pick a conversation on the left, or open a contact and send the first message.
chats-no-messages = No messages with { $name }
chats-send-first = Send the first message below.
chats-you-preview = You: { $preview }
placeholder-chat-search = Search conversations and messages
placeholder-contact-search = Search contacts
placeholder-composer = Write a message
placeholder-username = Username
placeholder-password = Password
placeholder-totp = 6-digit code
placeholder-add-search = Search by username or paste a U- id
placeholder-note = A private note about this person
placeholder-tag = Add a tag
~~~

### Messages

~~~text
message-sending = Sending…
message-failed = Not delivered
message-sent = Sent
message-read = Read
message-voice = Voice message
message-voice-detail = Play it in Resonite.
message-item = Sent an item
message-item-detail = Open it in Resonite.
message-join = Asked to join
message-credit = Credit transfer
message-unsupported = Unsupported message
message-session-invite = Session invite
message-session-invite-label = SESSION INVITE
message-copy-session-link = Copy session link
message-copy = Copy message
image-copy = Copy image
image-save = Save image
image-saved = Image saved to { $path }
image-save-failed = Could not save image: { $error }
image-save-failed-invalid = Could not save image: invalid image data
image-original = Preview original image
image-original-loading = Loading original image…
image-original-failed = Could not load the original image
image-not-image = This item is not an image
preview-session-invite = Session invite · { $name }
preview-session-invite-noname = Session invite
preview-voice = Voice message
preview-item = Sent an item
preview-item-named = Item · { $name }
inventory-stage-reading = Reading file…
inventory-stage-preprocessing = Preparing record…
inventory-stage-uploading = Uploading asset { $done } / { $total }
inventory-stage-saving = Saving record…
preview-join = Asked to join
preview-credit = Credit transfer
preview-unsupported = Message
~~~

### Contacts

~~~text
contacts-title = Contacts
contacts-summary = { $online } online · { $contacts } contacts · { $requests } requests
contacts-filter-all = All
contacts-filter-online = Online { $count }
contacts-filter-requests = Requests { $count }
contacts-group-requests = Requests
contacts-group-online = Online
contacts-group-offline = Offline
contacts-empty = No contacts match this view.
contacts-none-selected = Select a contact
contacts-none-selected-body = Notes, tags and presence live here. Pick someone from the list, or add someone new.
contacts-request-banner = { $name } sent you a contact request.
contacts-about = About
contacts-no-description = No profile description.
contacts-presence = Presence
contacts-session = Session
contacts-unnamed-session = Unnamed session
contacts-population = Population
contacts-client = Client
contacts-mode = Mode
contacts-last-seen = Last seen
contacts-last-seen-value = { $ago } ({ $date })
contacts-tags = Tags
contacts-private-note = Private note
contacts-add-note = Add
contacts-edit-note = Edit
contacts-save-note = Save note
contacts-note-empty = Nothing yet. Notes stay on this device.
contacts-details = Details
contacts-username = Username
contacts-user-id = User ID
contacts-registered = Registered
contacts-last-message = Last message
contacts-add-dialog = Add contact
contacts-add-hint = Requests are sent through Resonite. They can accept or ignore it in game.
contacts-search-prompt = Search for a Resonite username, or paste a user ID.
contacts-searching = Searching…
contacts-no-users = No users found.
contacts-relation-friend = Contact
contacts-relation-accept = Accept
contacts-relation-requested = Requested
contacts-relation-add = Add
~~~

### Inventory

~~~text
common-delete = Delete
placeholder-inventory-search = Search inventory
placeholder-delete-confirm = DELETE
placeholder-folder-name = Folder name
nav-inventory = Inventory
message-audio-loading = Loading audio…
message-audio-unavailable = Audio is unavailable.
inventory-loading = Loading inventory
inventory-loading-body = Fetching records from Resonite.
inventory-empty = This folder is empty
inventory-items = Items
inventory-empty-items = No items in this folder.
inventory-empty-body = Upload a file, create a folder, or select something else.
inventory-select = Select an item
inventory-select-body = Its details will appear here.
inventory-shared = Shared by { $owner }
inventory-read-only = read only
inventory-storage = { $used } of { $total }
inventory-folders = Folders
inventory-new-folder = New folder
inventory-new-folder-body = Create a folder in the current inventory location.
inventory-create-folder = Create folder
inventory-folder-created = Folder created.
inventory-uploaded = File uploaded to inventory.
inventory-deleted = Item deleted.
inventory-delete-title = Delete item
inventory-delete-folder-body = This folder and everything inside it will be deleted. Type DELETE to confirm.
inventory-delete-body = Permanently delete “{ $name }” from your inventory?
inventory-delete-note = This removes the record from Resonite. It cannot be undone.
inventory-download = Download
inventory-downloaded = Saved { $name } to { $path }
inventory-no-download = This record has no downloadable asset.
inventory-copy-url = Copy link
inventory-url-copied = Record link copied.
inventory-open-folder = Open folder
inventory-demo-link = Shared inventories require a signed-in account.
inventory-link-saved = Link saved to this folder.
inventory-link-hint = This inventory link cannot be opened here.
inventory-upload-demo = Uploads are disabled in demo mode.
inventory-name = Name
inventory-type = Type
inventory-modified = Modified
inventory-created = Created
inventory-size = Size
inventory-owner = Owner
inventory-record-id = Record ID
inventory-asset = Asset
inventory-thumbnail = Thumbnail
inventory-description = Description
inventory-tags = Tags
inventory-type-folder = Folder
inventory-type-object = Object
inventory-type-world = World
inventory-type-link = Link
inventory-type-audio = Audio
inventory-type-texture = Texture
inventory-type-file = File
~~~

### Activity

~~~text
activity-title = Activity
activity-subtitle = Presence and contact changes, kept on this device.
activity-filter-all = All
activity-filter-presence = Presence
activity-filter-contacts = Contacts
activity-empty-title = Nothing here yet
activity-empty-body = When contacts come online, change worlds, or you accept a request, it appears here.
event-contact-request = { $name } sent a contact request
event-contact-accepted-incoming = Accepted { $name }'s contact request
event-contact-accepted-outgoing = { $name } accepted your contact request
event-contact-added = You are now contacts with { $name }
event-contact-removed = No longer contacts with { $name }
event-online = { $name } came online
event-offline = { $name } went offline
event-session = { $name } is in { $session }
~~~

### Settings

~~~text
settings-title = Settings
settings-account = Account
settings-connection = Connection
settings-language = Language
settings-language-description = Interface language
settings-language-system = System
settings-language-note = Changes apply immediately.
settings-local-data = Local data
settings-about = About
settings-updates = Updates
settings-update-label = GitHub Releases
settings-update-check = Check now
settings-update-checking = Checking…
settings-update-current = You are up to date.
settings-update-available = { $version } is available.
settings-update-open = Open release
settings-update-error = Could not check for updates.
settings-update-not-checked = Not checked yet.
settings-update-auto = Check on startup
settings-update-auto-description = Check GitHub Releases when Resonitex starts.
settings-credits = Credits
settings-credit-resonite = Resonite and its API are by Yellow Dog Man Studios. Resonitex is unofficial and not affiliated with them.
settings-credit-protocol = Protocol details were cross-checked against
settings-credit-cyberia = Inventory wrappers and BRSON encoding are adapted from
settings-credit-oss = Icons, UI toolkit and font:
settings-third-party = Third-party notices
settings-players = { $users } players online · { $sessions } sessions
settings-api-description = Messages, contacts and presence use Resonite's public API and SignalR hub.
settings-cached = { $count ->
    [one] { $count } cached message
   *[other] { $count } cached messages
}
settings-unofficial = unofficial
settings-disclaimer = Not affiliated with Yellow Dog Man Studios. Resonite is a trademark of its respective owners.
settings-api-docs = API documentation
settings-demo-path = in-memory demo
~~~

### Menus and dialogs

~~~text
menu-copy-id = Copy user ID
dialog-clear-history-title = Clear message history
dialog-clear-history-body = Remove every cached message and activity entry for this account? Contacts, tags and notes stay. This cannot be undone.
dialog-clear-history-confirm = Clear history
dialog-remove-title = Remove contact
dialog-remove-body = Remove { $name } from your Resonite contacts?
dialog-remove-note = Your local messages and notes are kept on this device.
~~~

### Notices

~~~text
notice-signed-in = Signed in.
notice-connected = Connected to Resonite.
notice-connection-lost = Connection lost. Reconnecting…
notice-message-failed = Message not delivered. Use Retry on the message.
notice-note-saved = Note saved.
notice-contact-request = Contact request sent to { $name }.
notice-accepted = Accepted { $name }.
notice-request-ignored = Request ignored.
notice-removed = Removed { $name }.
notice-refreshing = Refreshing contacts…
notice-history-cleared = Local message history cleared.
notice-debug-build = Debug build
notice-store-unavailable = Local database could not be opened. Messages and notes won't be saved this session.
notice-store-quarantined = The local database was damaged and moved aside. A fresh database was created.
~~~

### Errors

~~~text
error-network = Could not reach Resonite. Check your connection and try again.
error-decode = Resonite returned a response this build could not read. Try again.
error-http = Resonite returned HTTP { $status }.
error-http-body = Resonite returned HTTP { $status }: { $body }
error-hub = Resonite rejected the request. Try again.
error-not-signed-in = You are not signed in.
error-store-save = Could not save to the local database.
error-store-clear = Could not clear the local database.
~~~

### Date and time

~~~text
time-yesterday = Yesterday
time-just-now = just now
time-minutes = { $count ->
    [one] { $count } minute ago
   *[other] { $count } minutes ago
}
time-hours = { $count ->
    [one] { $count } hour ago
   *[other] { $count } hours ago
}
time-days = { $count ->
    [one] { $count } day ago
   *[other] { $count } days ago
}
time-weeks = { $count ->
    [one] { $count } week ago
   *[other] { $count } weeks ago
}
time-months = { $count ->
    [one] { $count } month ago
   *[other] { $count } months ago
}
time-years = { $count ->
    [one] { $count } year ago
   *[other] { $count } years ago
}
day-today = Today
weekday-mon = Mon
weekday-tue = Tue
weekday-wed = Wed
weekday-thu = Thu
weekday-fri = Fri
weekday-sat = Sat
weekday-sun = Sun
media-stage-reading = Reading…
media-stage-preprocessing = Preparing…
media-stage-uploading = Uploading…
media-stage-saving = Saving…
media-failed = Could not send the attachment.
media-mic-unavailable = The microphone is unavailable.
media-too-large = The attachment is too large.
media-recording = Recording. Press the microphone again to send.
common-block = Block
notice-blocked = Blocked { $name }.
contacts-filter-blocked = Blocked
profile-tagline-placeholder = Tagline
profile-bio-placeholder = Bio
profile-saved = Profile saved.
profile-save-failed = Could not save your profile.
profile-worlds = Public worlds
profile-worlds-empty = No public worlds.
profile-worlds-error = Could not load public worlds.
settings-profile = Profile
profile-tagline = Tagline
profile-bio = Bio
profile-save = Save profile
profile-saving = Saving…
profile-worlds-loading = Loading public worlds…
activity-tab-feed = Feed
activity-tab-events = Events
events-subtitle = { $count } upcoming events
events-loading = Loading events
events-loading-body = Fetching the public Resonite community calendar.
events-empty = No events found
events-empty-body = There are no public events right now.
events-error = Could not load events.
event-session-opened = { $name } opened { $session }
event-session-ended = { $name } left { $session }
contacts-group-blocked = Blocked
common-unblock = Unblock
~~~

### Discover

~~~text
discover-title = Discover
discover-search-placeholder = Search UniPocket and ResDex
discover-sources = Sources
discover-source-all = All sources
discover-source-unipocket = UniPocket
discover-source-resdex = ResDex
discover-source-both = Mixed
discover-source-unknown = Unknown
discover-categories = Categories
discover-cat-all = Everything
discover-cat-avatars = Avatars
discover-cat-models = Models
discover-cat-worlds = Worlds
discover-cat-audio = Audio
discover-cat-visuals = Visuals
discover-cat-other = Other
discover-subtitle-browse = Public items from UniPocket and ResDex
discover-subtitle-results = { $count } results from UniPocket and ResDex
discover-subtitle-loading = Querying community indexes…
discover-subtitle-error = Community indexes are unavailable
discover-loading = Searching community indexes
discover-loading-body = Querying UniPocket and ResDex for public items.
discover-empty = Nothing found
discover-empty-body = Try a different term, source, or category.
discover-error = Could not reach the community indexes.
discover-open-page = Open item page
discover-copy-record = Copy record link
discover-copied-record = Record link copied.
discover-details = Details
discover-category = Category
discover-path = Path
discover-record = Record
discover-updated = Updated
discover-tags = Tags
discover-description = Description
discover-no-description = No description provided.
~~~

### Worlds and sessions

~~~text
nav-worlds = Worlds
placeholder-world-search = Search worlds and tags
worlds-section-worlds = Worlds
worlds-section-sessions = Sessions
worlds-section-tags = Tags
worlds-section-more = More
worlds-page-prev = Previous page
worlds-page-next = Next page
worlds-cat-all = All
worlds-cat-featured = Featured
worlds-cat-mmc26 = MMC26
worlds-cat-published = Published
worlds-cat-active-sessions = Active sessions
worlds-cat-friend-sessions = Friends' sessions
worlds-cat-headless = Headless sessions
worlds-cat-social = Social
worlds-cat-avatars = Avatars
worlds-cat-games = Games
worlds-cat-art = Art
worlds-cat-tutorial = Tutorials
worlds-cat-education = Education
worlds-cat-random = Random
worlds-cat-mine = My worlds
worlds-cat-groups = Group worlds
worlds-loading = Loading worlds
worlds-loading-body = Fetching public worlds and live sessions from Resonite.
worlds-empty = No worlds found
worlds-empty-body = Try another category, clear the search, or refresh the list.
worlds-no-sessions = No sessions found
worlds-no-sessions-body = There are no live sessions in this category right now.
worlds-error = Could not load worlds
worlds-range-sessions = { $count } sessions
worlds-filter-ended = Ended
worlds-filter-empty = Empty
worlds-headless = Headless
worlds-public = Public
worlds-private = Private
worlds-listed = Listed
worlds-unlisted = Unlisted
worlds-visits = Visits
worlds-description = Description
worlds-tags = Tags
worlds-details = Details
worlds-created = Created
worlds-modified = Last modified
worlds-record-id = Record ID
worlds-sessions = Active sessions
worlds-no-active-sessions = No active sessions for this world.
worlds-join = Open in Resonite
worlds-copy-link = Copy link
worlds-open-web = Web page
worlds-users = Users
worlds-begin = Started
worlds-updated = Last update
worlds-session-id = Session ID
worlds-panorama-hint = Drag to look around
worlds-link-copied = Link copied.
worlds-filter-users = Users { $count }+
~~~

### Server status

~~~text
nav-status = Server status
status-subtitle = Platform, sessions, services and updates
status-updated = Updated { $time }
status-loading = Loading server status
status-loading-body = Asking the Resonite API, status page and Steam for the latest state.
status-empty = Nothing to show yet
status-empty-body = Refresh to collect the current server status.
status-description = Resonite platform health, live population and service uptime.
status-operational = All systems operational
status-degraded = Degraded
status-outage = Outage
status-maintenance = Maintenance
status-unknown = Status unavailable
status-users = Online users
status-sessions = Sessions
status-active = Active sessions
status-instances = Instances
status-vr = Users in VR
status-services = Services
status-unavailable = Status page unavailable
status-unavailable-body = The API and Steam data are still shown when they can be reached.
status-incidents = Incident history
status-no-incidents = No incidents recorded.
status-steam = Steam updates
status-no-steam = No recent announcements.
status-ms = { $ms } ms
status-incident-created = Created { $time }
status-incident-updated = Updated { $time }
~~~

### Notifications

~~~text
settings-notifications = Notifications
notifications-enabled-label = Desktop notifications
notifications-enabled-description = Master switch for everything below.
notifications-only-unfocused-label = Only when in background
notifications-only-unfocused-description = Skip notifications while the Resonitex window is focused.
notifications-group-messages = Messages
notifications-direct-label = Direct messages
notifications-direct-description = Text, voice messages, objects and credit transfers.
notifications-session-invites-label = Session invites
notifications-session-invites-description = When someone invites you to a Resonite session.
notifications-join-requests-label = Join requests
notifications-join-requests-description = When someone asks to join your session.
notifications-group-social = Social
notifications-contact-requests-label = Friend requests
notifications-contact-requests-description = Incoming requests from new contacts.
notifications-contact-accepted-label = Friend request accepted
notifications-contact-accepted-description = When a request becomes a friendship.
notifications-friend-online-label = Friends online
notifications-friend-online-description = When a friend comes online.
notifications-friend-offline-label = Friends offline
notifications-friend-offline-description = When a friend goes offline.
notifications-friend-sessions-label = Friend sessions
notifications-friend-sessions-description = When a friend joins a different session.
notifications-group-transfers = Transfers
notifications-uploads-label = Uploads
notifications-uploads-description = Inventory uploads that finish or fail.
notifications-downloads-label = Downloads
notifications-downloads-description = Asset downloads that finish or fail.
notifications-group-system = System
notifications-connection-label = Connection status
notifications-connection-description = Hub disconnects and reconnections.
notifications-incidents-label = Service incidents
notifications-incidents-description = New active incidents on the Resonite status page.
notifications-test = Send test notification
notifications-test-note = Uses the notification daemon provided by your desktop. Your compositor must be running one.
notifications-test-summary = Resonitex notifications are working
notifications-test-body = This is what a desktop notification looks like.
notifications-update-title = Update available
notifications-update-body = Resonitex { $version } is available. Open Settings → About → Updates to download it.
notifications-empty-message = New message
notifications-contact-request-body = wants to add you as a friend.
notifications-contact-accepted-body = is now your friend.
notifications-online-body = is online.
notifications-offline-body = went offline.
notifications-session-body = is now in { $session }.
notifications-session-invite-body = Session invite · { $name }
notifications-session-invite-noname = Session invite
notifications-join-request-body = asked to join your session.
notifications-download-title = Download complete
notifications-download-failed-title = Download failed
notifications-upload-title = Upload complete
notifications-upload-failed-title = Upload failed
notifications-disconnected-title = Connection lost
notifications-disconnected-body = Resonitex will reconnect automatically. Messages will sync when the connection returns.
notifications-reconnected-title = Reconnected
notifications-reconnected-body = Resonitex is connected to Resonite again.
notifications-incident-title = Resonite service incident
notifications-message-failed-label = Message delivery failures
notifications-message-failed-description = When an outgoing message cannot be delivered.
notifications-message-failed-title = Message not delivered
notifications-message-failed-body = Open Resonitex to retry the message.
~~~

### Settings pages

~~~text
settings-subtitle = Appearance, notifications, account and game
settings-tab-account = Account
settings-tab-appearance = Appearance
settings-tab-notifications = Notifications
settings-tab-game = Game
settings-tab-data = Data
settings-tab-about = About
settings-page-account = Account
settings-page-account-description = The signed-in Resonite account, connection and local session.
settings-page-appearance = Appearance
settings-page-appearance-description = Choose the accent, interface language and window behavior. These changes apply immediately.
settings-page-notifications = Notifications
settings-page-notifications-description = Choose which events should reach the desktop notification service.
settings-page-game = Game
settings-page-game-description = Locate the Resonite installation, inspect its newest log, and assemble launch arguments.
settings-page-data = Data
settings-page-data-description = Local message cache and the per-account SQLite database.
settings-page-about = About
settings-page-about-description = Version, updates, credits and the usual disclaimer.
rail-collapse = Collapse sidebar
appearance-accent = Accent
appearance-accent-description = One colour for selection, badges and primary actions.
appearance-accent-group = Interface
appearance-accent-yellow = Yellow
appearance-accent-green = Green
appearance-accent-red = Red
appearance-accent-purple = Purple
appearance-accent-cyan = Cyan
appearance-accent-orange = Orange
appearance-sidebar = Expanded sidebar
appearance-sidebar-description = Show navigation labels. Collapsed by default; this can also be changed from the sidebar footer.
notifications-group-general = General
game-paths = Game folders
game-install-dir = Installation
game-data-dir = Data
game-cache-dir = Cache
game-logs-dir = Logs
game-not-detected = Not detected
game-paths-note = Detected from Steam libraries and the paths written at the top of the latest Resonite log.
game-latest-log = Latest log
game-log-empty = The log is empty.
game-log-missing = No Resonite log was found. Start the game once, then refresh.
game-launch-title = Launch command
game-extra-args = Additional arguments
game-copy-command = Copy launch options
game-command-note = Steam → Library → right-click Resonite → Properties → Launch Options. Paste the whole line; keep %command% at the start.
game-arg-screen = Screen mode
game-arg-invisible = Invisible
game-arg-verbose = Verbose
game-arg-skip-intro = Skip intro
game-arg-no-ui = No UI
game-arg-kiosk = Kiosk
game-arg-no-voice = No voice
settings-database = Database
settings-database-description = Local SQLite file for this account.
settings-image-save-path = Image save folder
settings-image-save-path-description = Where saved chat images are stored. Leave empty to use the default: { $path }
settings-image-open-folder = Open folder
settings-cached-label = Cached messages
settings-cached-description = Messages already stored on this machine.
settings-clear-label = Clear history
settings-clear-description = Remove cached messages and the local activity log.
placeholder-game-args = e.g. -Join Auto or -Open resrec:///...
game-open = Launch game
menu-status = Online status
presence-invisible = Invisible
chats-list-title = Conversations
contacts-list-title = Address book
inventory-all-items = All items
game-arg-force-lan = LAN only
game-arg-disable-platform = Disable platform interfaces
game-arg-no-auto-home = Don't auto-load home
game-section-paths = Custom paths
game-section-flags = Flags
game-section-values = Values
game-data-path = Data path (-DataPath)
game-data-path-desc = Leave empty to keep the current data path.
game-cache-path = Cache path (-CachePath)
game-cache-path-desc = Leave empty to keep the current cache path.
game-logs-path = Logs path (-LogsPath)
game-logs-path-desc = Leave empty to keep the current logs path.
game-path-placeholder = Resonite default
game-device = Device (-Device)
game-device-desc = Auto / SteamVR / OculusQuest / Screen360 / StaticCamera…
game-device-placeholder = Auto / SteamVR / OculusQuest
game-join = Join session (-Join)
game-join-desc = Auto, or a session URL / lnl address.
game-join-placeholder = Auto or lnl-nat://…
game-open-arg = Open world (-Open)
game-open-desc = Open a world from a resrec URL on start.
game-open-placeholder = resrec:///…
game-cloud-profile = Cloud profile (-CloudProfile)
game-cloud-desc = Production, Staging, StagingCloudflare or Local.
game-cloud-placeholder = Production
game-load-assembly = Load assembly (-LoadAssembly)
game-load-desc = Path to an extra CLR assembly for mods.
game-load-placeholder = /path/to/assembly.dll
game-rml-launch = Load ResoniteModLoader
game-rml-launch-desc = Adds -LoadAssembly Libraries/ResoniteModLoader.dll to the launch command.
game-rml-launch-missing = ResoniteModLoader was not found in Libraries/; enable this after installing RML.
game-migration-title = Migrate data & cache
game-migration-description = Copy the current data and cache folders to the paths above. Set both paths first; the generated launch options will then point Resonite at the copies.
game-migration-warning = Resonite must be closed. The original folders are kept, and the data and cache folders are linked — verify the copy before deleting anything.
game-migration-wiki = Relocation guide
game-migration-confirm = Resonite is closed; I understand the risk
game-migration-start = Copy data and cache
game-migration-source-ready = Current data and cache folders were detected.
game-migration-needs-source = Current data or cache folder was not detected.
game-migration-needs-paths = Set both data and cache paths first.
game-migration-not-confirmed = Confirm that Resonite is closed before migrating.
game-migration-running = Copying…
game-migration-progress = { $done } / { $total }
game-migration-done = Copied { $files } files ({ $bytes }). Paste the new launch options into Steam.
game-migration-failed = Migration failed: { $error }
game-arguments-wiki = Command line arguments guide
game-migration-dialog-title = Confirm migration
game-migration-dialog-body = Copy the current data and cache to these paths: { $data } and { $cache }. The original folders are kept.
game-migration-dialog-hint = Type “{ $phrase }” exactly to confirm.
game-migration-confirm-phrase = I understand the risks
game-migration-phrase-mismatch = The confirmation text does not match.
game-url-handler-title = URL handler
game-url-handler-desc = Let resrec:// and ressession:// links open Resonite through the system. Linux does not register the handler automatically, and links only work while Resonite is already running.
game-url-handler-status-registered = Registered: { $handler }
game-url-handler-status-missing = Not registered
game-url-handler-register = Register URL handler
game-url-handler-registering = Registering…
game-url-handler-done = Registered the Resonite URL handler.
game-url-handler-failed = Could not register the URL handler: { $error }
game-url-handler-no-game = Resonite folder was not detected; set it or refresh above first.
appearance-window-group = Window
appearance-close-action = When closing the window
appearance-close-action-description = Keep Resonitex running in the system tray, or quit when the window closes.
appearance-window-frame-description = Draw the app's own title bar, or let the desktop decorate the window. System decorations follow desktop rules and can be hidden by the window manager.
appearance-window-frame-auto = Follow desktop
appearance-window-frame-custom = App frame
appearance-window-frame-system = System decorations
appearance-close-quit = Quit
appearance-close-tray = Close to tray
tray-show = Show Resonitex
tray-quit = Quit Resonitex
tray-unavailable = The system tray is unavailable. Closing the window will quit Resonitex.
~~~

### Mod management

~~~text
mods-action-install = Install
mods-action-primary = Install
mods-action-reinstall = Reinstall
mods-action-uninstall = Uninstall
mods-action-update = Update
mods-all-platforms = All platforms
mods-artifacts = Artifacts
mods-authors = Authors
mods-busy = Another operation is already running for this mod
mods-cancel = Cancel
mods-cancelled = Operation cancelled
mods-cancelling = Cancelling…
mods-categories = Categories
mods-category-all = All categories
mods-changelog = Changelog
mods-conflicts = Conflicts
mods-copy-id = Copy ID
mods-demo-readonly = Demo mods are read-only
mods-dependencies = Dependencies
mods-deprecated = Deprecated
mods-description = Description
mods-detail-close = Close
mods-detail-scroll = Mod details
mods-details = Mod details
mods-discover = Discover installed
mods-discover-failed = Discover failed: { $error }
mods-discovered = Discovered { $count } installed mods
mods-downgrade-to = Downgrade to { $version }
mods-empty = No mods found
mods-empty-body = Try another filter or refresh the mod index.
mods-error-body = Check your network or custom manifest URL and try again.
mods-filter-all = All mods
mods-filter-installed = Installed
mods-filter-updates = Updates
mods-filters = Mods
mods-filters-scroll = Filters
mods-harmony = Harmony
mods-install = Install
mods-install-harmony = Install Harmony
mods-install-rlm = Install RML
mods-installed = Installed
mods-installed-done = Installed { $name } v{ $version }
mods-installed-version = Installed { $version }
mods-links = Links
mods-list-scroll = Mods
mods-loading = Loading mods…
mods-loading-body = Fetching the Resonite Mod Manifest.
mods-manifest-desc = Leave empty to use the default Resonite Mod Manifest.
mods-manifest-invalid = Manifest URL must use http or https
mods-manifest-label = Manifest URL
mods-manifest-placeholder = https://raw.githubusercontent.com/resonite-modding-group/resonite-mod-manifest/main/manifest.json
mods-manifest-reset-done = Using the default mod manifest
mods-manifest-save = Save
mods-manifest-saved = Mod manifest URL saved
mods-no-artifacts = No artifacts listed for this version.
mods-no-description = No description provided.
mods-no-version = No versions available
mods-not-found = Mod not found
mods-not-installed = Not installed
mods-op-failed = { $action } failed for { $name }: { $error }
mods-open-folder = Open mods
mods-open-libraries = Open Libraries
mods-path-choose = Choose folder
mods-path-detect = Auto-detect
mods-path-detected = Detected Resonite at { $path }
mods-path-invalid = Resonite path not found
mods-path-invalid-body = The configured folder does not exist: { $path }
mods-path-label = Resonite folder
mods-path-missing = Resonite path not configured
mods-path-missing-body = Set the Resonite install folder to install, update, or remove mods.
mods-path-not-detected = Resonite folder not found automatically
mods-path-use-detected = Use detected
mods-prereq-harmony = Harmony
mods-prereq-rlm = RML
mods-prerequisites = Prerequisites
mods-progress = Downloading { $filename } · { $downloaded } / { $total }
mods-progress-unknown = Downloading { $filename } · { $downloaded }
mods-refresh = Refresh
mods-reinstall = Reinstall
mods-release = Release page
mods-retry = Retry
mods-rlm = RML
mods-search-placeholder = Search mods
mods-show-deprecated = Show deprecated
mods-source = Source
mods-subtitle-count = { $total } mods · { $installed } installed · { $updates } updates
mods-subtitle-demo = Demo data
mods-subtitle-error = Could not load mod index
mods-subtitle-loading = Loading mod index…
mods-title = Mods
mods-uninstall = Uninstall
mods-uninstall-confirm-body = Remove { $name } v{ $version } from the Resonite folder?
mods-uninstall-confirm-title = Uninstall mod
mods-uninstalled-done = Removed { $name }
mods-unknown-version = Unknown
mods-unrecognized = Unrecognized file
mods-unrecognized-body = This file was found in the mod folder but does not match the manifest.
mods-unrecognized-status = Unrecognized
mods-update = Update
mods-update-all = Update all
mods-update-available = Update available
mods-update-to = Update to { $version }
mods-updated-done = Updated { $name } to v{ $version }
mods-version = Version
mods-website = Website
mods-working = Working…
nav-mods = Mods
settings-mods-title = Mods
mods-prereq-missing = { $name } is not installed. Latest is v{ $latest }.
mods-prereq-unknown = { $name } is installed, but its version cannot be identified. Latest is v{ $latest }.
mods-prereq-outdated = { $name } { $installed } is older than the latest version { $latest }.
mods-path-settings-desc = Mods install into rml_mods, Libraries, or rml_libs under the Resonite folder.
mods-legend-title = Action icons
inventory-view-icons = Grid view
inventory-view-details = Details view
inventory-details-toggle = Details panel
common-stop = Stop
common-search = Search
message-send = Send
inventory-upload = Upload
game-path-choose = Choose folder
mods-tags = Tags
appearance-theme = Appearance
appearance-theme-description = Follow the desktop or force the light or dark CPUI theme.
appearance-theme-system = System
appearance-theme-light = Light
appearance-theme-dark = Dark
window-minimize = Minimize
window-maximize = Maximize
window-restore = Restore
window-close = Close
image-unavailable = Image unavailable
status-service = Service
status-uptime = Uptime
status-latency = Latency
login-show-password = Show password
login-hide-password = Hide password
common-copy-path = Copy path
contacts-subtitle = Friends, requests and blocking
file-dialog-unavailable = The system could not open a file dialog.
~~~

### Status bar online friends

~~~text
status-online-friends = Online friends: { $count }
~~~

### Appearance status bar settings

~~~text
appearance-statusbar-group = Status bar
appearance-friend-online-threshold = Online friends count
appearance-friend-online-threshold-description = Choose which presence statuses count as online in the status bar. Choosing a more available status counts fewer friends.
~~~

### Theme palette and window opacity

~~~text
appearance-palette-group = Color theme
appearance-palette-description = Choose a built-in palette or add your own JSON theme files to the folder below.
appearance-palette-custom-hint = Custom themes: { $path }
appearance-palette-open-folder = Open theme folder
appearance-palette-reload = Reload themes
appearance-window-opacity = Window transparency
appearance-window-opacity-description = Make only the outermost window backdrop translucent. Panels and text stay opaque; 0% is fully opaque.
~~~

### Background card opacity

~~~text
appearance-panel-opacity = Background card transparency
appearance-panel-opacity-description = Make the sidebar and main content background cards translucent. 0% is fully opaque.
~~~

### Sign-in page

~~~text
login-title = Sign in
login-subtitle = Continue with your Resonite account.
login-intro = Chat with friends, keep notes, browse your inventory and manage Resonite mods from one desktop app.
login-feature-messages = Private messages and voice clips
login-feature-contacts = Contacts, notes and presence
login-feature-inventory = Personal inventory browser
login-feature-mods = Mod management and discovery
login-status = Not signed in
login-password-placeholder = Enter your password
login-use-password = Use password only
login-heading = Sign in to Resonitex
~~~

### Settings persistence and appearance fallbacks

~~~text
game-save-failed = Could not save game settings: { $error }
appearance-palette-fallback = The selected theme is missing or invalid; switched back to Flexoki.
appearance-palette-open-folder-failed = Could not create the theme folder: { $error }
~~~

### Chat history search, replies, favorites, accounts and the command palette

~~~text
chat-search-placeholder = Search in this conversation
chat-search-no-results = No matches
chat-search-prev = Previous match
chat-search-next = Next match
chat-search-close = Close search
message-reply = Reply
composer-reply-cancel = Cancel reply
worlds-cat-favorites = Favorites
worlds-cat-recent = Recently viewed
worlds-empty-favorites = No favorite worlds yet
worlds-empty-favorites-body = Open a world and use the star button to keep it here.
worlds-empty-recent = No recently viewed worlds
worlds-empty-recent-body = Worlds you open will appear here.
worlds-favorite-add = Add to favorites
worlds-favorite-remove = Remove from favorites
worlds-favorite-added = Added to favorites.
worlds-favorite-removed = Removed from favorites.
account-switch-title = Accounts
account-add = Add account…
account-switched = Switched to @{ $name }
account-switch-unavailable = That account is not available right now.
login-add-account-title = Add another account
login-add-account-subtitle = Sign in to another Resonite account. The current account stays saved.
login-add-account-cancel = Back
palette-title = Command palette
palette-placeholder = Jump to a page, contact, world or setting…
palette-hint = ↑↓ choose · Enter open · Esc close
palette-empty = No matching results
palette-group-pages = Pages
palette-group-contacts = Contacts
palette-group-worlds = Worlds
palette-group-favorites = Favorites
palette-group-settings = Settings
login-saved-title = Saved accounts
login-continue-as = Continue as @{ $name }
~~~

### Localized system-facing text

~~~text
file-dialog-images = Images
file-dialog-audio = Audio
file-dialog-select-resonite = Select Resonite folder
notifications-open-action = Open
~~~

### Chat native CPUI 0.5 image preview and attachment drops

~~~text
image-zoom-in = Zoom in
image-zoom-out = Zoom out
image-preview-stage = Image preview
image-preview-keys = + and − zoom · 0 resets · Esc closes
chats-drop-hint = Drop files here to attach
~~~

### Native CPUI 0.5 polish: palette key chips and disabled action reasons

~~~text
palette-key-choose = choose
palette-key-open = open
palette-key-close = close
worlds-join-unavailable = This world has no resrec link to open.
discover-copy-unavailable = This item has no record URI to copy.
discover-open-unavailable = This item has no page to open.
inventory-delete-confirm-reason = Type the confirmation phrase to delete.
game-migration-running-reason = Wait for the running copy to finish.
split-list-resize = Resize conversation list
~~~

### Additional copy outside FTL

- Status bar separators are literal `"·"` texts and the username is rendered as `@{username}`; the signed-out status bar reads `Not signed in · api.resonite.com`; version string is `Resonitex {CARGO_PKG_VERSION}` (currently `Resonitex 1.0.0-beta.3`).
- Hard-coded English strings exist for Resonite session access labels in the Worlds session detail (`Public`, `Registered users`, `Contacts+`, `Contacts only`, `LAN`, `Private`, `Unknown`) and the session fallback name `Session`, host fallback `Unknown host`, and chat bubble media detail labels "Loading audio…"/"Voice message".
- CPUI built-in locale strings (localized via `ui.set_locale`, English values): OK, Cancel, Cut, Copy, Paste, Select All, Decrease, Increase, Clear, Close, Minimize, Maximize, Restore, Show password, Hide password, Search…, No results, Create “{text}”, month names, weekday names, month heading, Today, Copied, Week {week}, Previous month, Next month, AM/PM, Hour/Minute, Pagination, Previous page, Next page, Page {page}, Breadcrumb, Steps, Pick a date/range, Minimum, Maximum, Saturation and brightness, Hue, Opacity, Open File, Open Folder, Save File.

## Appendix A — Source Map

Every visual rule above is traceable to these files (all paths relative to the repo root):

| Area | Files / key symbols |
|---|---|
| Tokens & palettes | `crates/resonitex/src/theme.rs` — Flexoki scale constants, 29 palette consts, 27 `BUILTINS`, `Accent`, `Palette`/`ThemeDef`, `build_theme`, `cpui_themes`, `appearance_from_code`, `frame_color`, `rail`, `folder_colors`, `resolved_color`, `c`, `online_status_color`, `presence_color`, `avatar_tint`, `readable_secondary`, `rtf_color`, custom theme loaders (`themes/<stem>.json`, `<stem>.theme.json`, 256 KiB cap) |
| Appearance prefs | `crates/resonitex/src/prefs.rs` — `theme`, `accent`, `appearance`, `window_opacity`, `panel_opacity`, `close_action`, `window_frame`, `sidebar_expanded`, `split_list_width`, `language`, `friend_online_threshold`, `NotificationPrefs`; defaults; atomic save; config path resolution |
| App bootstrap & window | `crates/resonitex/src/main.rs` — `main_window_options`, `AppCommand`/`Keymap`, Tokio runtime, event batching, single-instance, demo flag |
| Shell & dialogs | `crates/resonitex/src/views/mod.rs` — `PAGE_KEYS`, `PageLabels`, `BadgeCache`, `App` impl (`paint`, `ui`, `update`, `close_requested`), `render_window_controls`, `render_status_bar`, `render_background_frame`, `render_root`, `render_shell`, `render_page_reveal`, `render_rail`, `nav_item`, `render_account_footer`, split-list divider, `render_dialogs`, `process_file_dialog`, toast bridge |
| Shared widgets | `crates/resonitex/src/ui/widgets.rs` — `pane_frame_style`, `surface_card_style`, `pane_style`, `cover_bitmap`, `contain_bitmap`, `card_shell`, `card_media`/`card_media_state`, `map_icon`, `icon`, `icon_button`/`icon_button_small`, `dot_bitmap`, `avatar_cache`, `section_label`, `switch_row`, constants (`CARD_MEDIA_ASPECT 16/9`, `CARD_RADIUS 12`, inner radius 8, padding 0.84, cap 512, pane gap 6, pane radius 10) |
| Loading logo | `crates/resonitex/src/ui/loading.rs` — `loading_logo`, `paint_logo`, `paint_logo_at`, `LOGOMARK` six petals, `WAVE_PERIOD 1.25`, alpha formula, path cache |
| Rich text | `crates/resonitex/src/ui/rtf.rs` — `RtfMode`, `RtfOptions`, `parse_rtf_for`, `sanitize_emphasis`, `sanitize_message`, caches, named color table, size/alpha rules, `plain_text`, `rtf_label` |
| Panorama | `crates/resonitex/src/ui/panorama.rs` — `Equirect`, `render`, fast atan2, fixed-point bilinear sampling; frame orchestration in `state.rs` (`prepare_panorama`, `request_panorama_frame`, drag/inertia/FOV) and `views/worlds.rs` (`render_panorama`) |
| Pages | `views/chats.rs` (incl. `MESSAGE_CARD_RADIUS = 12.0`), `views/contacts.rs`, `views/worlds.rs`, `views/discover.rs`, `views/inventory.rs`, `views/mods.rs`, `views/activity.rs`, `views/status.rs`, `views/settings.rs`, `views/login.rs`, `views/palette.rs` |
| Formatting | `crates/resonitex/src/format.rs` — `clock`, `list_time_at`, `day_label`, `ago`, `full_date`, `number`, `bytes` |
| Localization | `crates/resonitex/src/i18n.rs`, `locales/en/main.ftl`, `locales/zh-CN/main.ftl`, `locales/ja/main.ftl` |
| State & caches | `crates/resonitex/src/state.rs` (Root, events, settings handlers, notifications filtering, cleanup, palette actions), `state/background.rs` (minimize/background lifecycle, draft spill, cache suspension), `store.rs` (per-account SQLite), `session_cache.rs`, `media.rs` (thumbnail/avatar caches, budgets), `discover.rs`, `events.rs`, `mods.rs`, `net.rs`, `voice.rs`, `spool.rs` |
| Desktop integration | `crates/resonitex/src/notify.rs` (notify-rust queue/workers, avatars, click waiter), `tray.rs` (generated icon + menu), `update.rs` (GitHub Releases), `lifecycle.rs`, `game.rs` |
| Demo | `crates/resonitex/src/demo.rs`, demo data also in `discover.rs`, `mods.rs`, `events.rs` |
| Assets & docs | `crates/resonitex/assets/icons/RSN_Logomark_White.svg`, `assets/resonite/{file-object,image-object}.json`, `docs/chat.png`, `docs/features.md`, `docs/architecture.md`, `CHANGELOG.md` |
| CPUI 0.5 platform | Registry sources `cpui-0.5.0` (theme.rs, style.rs, paint.rs, ui/* widget modules, popup.rs, motion.rs, locale.rs), `cpui-render-0.5.0`, `cpui-icons-0.5.0`, `cpui-desktop-0.5.0`, `cpui-notify-0.5.0`, `cpui-test-0.5.0` |

## Appendix B — Replication Checklist

An agent can rebuild Resonitex from this document in this order. Each item includes the acceptance check.

1. **Platform**: Rust 2024 workspace with CPUI 0.5 (`cpui` features jpeg/webp/i18n; `cpui-desktop`); multi-threaded Tokio runtime + async event channel + Waker; `Options::new("Resonitex").size(1160,680).min_size(860,540).centered().app_id("com.resonitex.Resonitex")`, fonts `Sarasa UI SC` / `Sarasa Mono SC`, themes + appearance, `pause_loading_when_unfocused(true)`, keymap (F5, Mod+R, Alt+Left, Mod+K, Mod+F). *Check*: window opens centered at 1160×680, minimum enforced, shortcuts work.
2. **Theme system**: implement 14-role Palette, Flexoki default, all 27 built-ins (palette table above), 6 accents with 4.5:1 `readable_on` adjustment, CPUI `build_theme` overrides (`font_size 13`, radii 4/6/10, controls 28/32/36, `row_height 32`, `spacing 7`, `motion 0.14`), frame/folder/presence/avatar derivations, custom JSON loader & fallback toast. *Check*: switching any theme/accent/appearance updates all surfaces immediately; dark+light both pass contrast; broken theme falls back with toast.
3. **Shell**: frame backdrop, 6px margins/gaps, rail card 52↔184 (0.18s) with account menu at top, 8 nav items + Settings bottom with unread/mods warning badges (cap 99) and collapsed accent dot, custom 40px title bar (panel toggle, 12.5px page title, window controls), system-decoration handle, 26px status bar, page reveal 0.55→1.0 over 0.233s, split-list 304px (220–460) with invisible-at-rest 4px accent divider and keyboard controls, modal dialogs (512/420px, 0.233s rise), file dialog plumbing, toast bridge (insets 12/12/12/32, 360px, 4s). *Check*: every shell control behaves per §Shell and is labelled.
4. **Component library**: implement the shared atoms with exact metrics from §Components (buttons/variants/sizes, fields/inputs, select/combobox, segmented, check/radio/switch/slider/progress, badges, avatar+presence dot+hover card, tooltip, menus, dialog/alert/popconfirm, toast/alert/empty, skeleton/spinner/loading logo, separator/breadcrumb/description list, scrollbar, media card/placeholders, message bubbles all 12px, folder tile, splitter, image preview, drop overlay, kbd). *Check*: keyboard focus rings, disabled opacity 0.5, focusable-when-disabled reasons, hover/press states.
5. **Pages** in order: Login; Chats; Contacts; Worlds (+panorama); Discover; Inventory; Mods; Activity; Server status; Settings (6 tabs); Command palette; all global dialogs. Follow the per-page spec for layout widths, breakpoints (Login <860, Worlds/Discover <1080, Inventory/Mods <1000, Status compact <900, Chat details width ≥720), empty/loading/error states, copy and interactions. *Check*: every page matches its layout tree, widths, state branches and strings.
6. **Data & behaviour**: per-account SQLite store (messages, contacts meta, drafts, favorites, recents, activity), session cache spill, media caches (96 MiB assets/8 MiB avatars + session disk spill), inventory upload pipeline (25 MiB cap; 4 stages), mod manager (manifest cache 6h, transactional install/rollback, discovery, folder watch), notifications filters, tray, updates check, demo dataset. *Check*: demo mode works fully offline; background/tray retains state; reconnect logic not required for UI replica but states/labels must exist.
7. **Rich text & copy**: implement RTF parser + three modes + cached parsing; copy all FTL keys in en/zh-CN/ja with parity; use Fluent for dates/plurals; implement formatting helpers. *Check*: all strings match the Copy Inventory; language switch updates everything including dates and stored activity.
8. **Accessibility & motion**: labels/tooltips on all icon-only controls, aria-labels/fields, splitter role/value/range, dialog focus traps/restores, live-region toasts, keyboard maps, reduced-motion (`motion = 0`), no colour-only status. *Check*: tab through every page, every action reachable (or documented pointer-only), screen-reader names present.
9. **Validation**: run a DESIGN.md linter (`npx @google/design.md lint docs/DESIGN.md`) — expect 0 errors; run visual checks against `docs/chat.png` (noting its version differences: footer 0.2.0-rc.2, old 14px text bubble); snapshot key pages in Flexoki dark/light and one alternate theme; verify token export (`export --format css-vars` etc.) if needed.

## Appendix C — Conformance, Lint Notes & Known Discrepancies

### DESIGN.md conformance

- Format: YAML front matter + interleaved `yaml` token blocks (each top-level key defined exactly once: `colors`, `typography`, `spacing`, `rounded`, `motion`, `components`), all ten standard sections in spec order (Overview, Colors, Typography, Layout, Elevation & Depth, Shapes, Motion & Micro-interaction, Voice & Content Strategy, Components, Do's and Don'ts) followed by additional project sections (CPUI Foundation, CPUI Widget Reference, Page Specifications, Rich Text Policy, Theme Catalogue, Iconography/Assets, Desktop Integration, Accessibility, Copy Inventory, Appendices). Unknown sections are preserved per spec.
- Validation run: **`npx @google/design.md lint docs/DESIGN.md` → 0 errors**. 38 warnings remain by design:
  - **12 contrast-ratio warnings** where the component token uses a translucent or tinted token that the linter evaluates against the raw colour rather than the composited surface (e.g., `text-selection` uses an accent at 24% alpha; `segmented`/`sidebar-item`/`kbd` use muted backgrounds with muted-foreground text, which are only used as hover/selected fills behind foreground text; warning/danger badges use 16%/14% tint backgrounds whose readable tone text is computed by CPUI's `Tone::colors`). The actual rendered pairs use the readability-adjusted tokens documented in Colors.
  - **26 orphaned-token warnings** for palette/functional tokens defined for completeness but not referenced by a component token (e.g., `colors.light.border`, `colors.dark.success-foreground`, folder border/hover/label tokens, `focus-ring`). They are normative tokens for rendering states not expressible in the component token subset (`backgroundColor`/`textColor`/`rounded`/`padding`/`size`/`width`/`height`/`typography`).
- Token summary reported by the linter: 117 colours, 18 typography scales, 8 rounding levels, 41 spacing tokens, 8 motion tokens, 114 component tokens.

### Source-vs-docs discrepancies found (preserve code behaviour; flagged here)

- `README.md` / `docs/features.md` sometimes describe features not present in the code: no contact filter tabs/summary line; no per-row Accept/Ignore in contact requests (only in the detail panel); no U-id validation message; no activity log inside contact details; no per-source "one source down" banner in Discover; no date-grouped incident history (flat list, capped at 12) on Status; no per-section loading UI on Status (single global fetch); no enable/disable toggles/DnD/dependency resolution in Mods; status page incidents are capped at 12 and Steam news at 8; the Status page title stays "Activity" on the Events tab; Notifications "System" group label exists in FTL but items live under Transfers; `notifications-test-note` is not rendered; the Settings → Appearance → Window sidebar description claims "Collapsed by default" while the actual first-run default is expanded (`sidebar_expanded.unwrap_or(true)`); `inventory-delete-note`, `contacts-summary`, `contacts-filter-*`, `worlds-page-*`? (some FTL keys are unused — all keys remain in the Copy Inventory).
- Legacy/constant leftovers: `theme.rs` keeps dead Fixed constants (`HEADER_HEIGHT 88`, `CHAT_HEADER_HEIGHT 72`, `COMPACT_HEADER_HEIGHT 56`, `CONTROL_HEIGHT 40`, `TITLEBAR_HEIGHT 40`, `FS_PAGE_TITLE 21`, `PAGE_TITLE_LINE 26`, `FS_PAGE_SUBTITLE 11.2`, `FS_MICRO 10.5`, `RADIUS_ISLAND/CARD 12`, `RADIUS_CONTROL 8`, raw surface/hero aliases) marked `#[allow(dead_code)]`; `folder_*` sentinel constants resolve through `theme::c()` to computed folder colours; `format::number` is unused by views (worlds uses `compact_number`).
- Inventory storage bar always uses accent (computed danger colour discarded); the status-bar bar switches to Danger at ≥90%. `worlds.rs` grid row estimate uses 640/345 while cards render 16:9. Session card shows only Headless + Public badges (no live dot, no other access badge). Chat hover action report says copy/download order depends on message kind; object messages show Download, other messages Copy, then Reply.
- **Update 2027-01-01 (commit 0e4910f)**: all chat message bubbles and rich message cards now share a single **12px** corner radius (`MESSAGE_CARD_RADIUS` in `views/chats.rs`); the former 14px text-bubble radius and the 14px rounded token are removed from this spec (Shapes and Components/Messages/Chats were corrected). `docs/chat.png` predates this and shows 14px text bubbles plus version "Resonitex 0.2.0-rc.2".
- **Update 300c574**: newer GitHub releases trigger an immediate desktop notification (including while focused) in addition to the Settings → About → Updates status.
- Copy naming: `discover-details`/"Details" close button uses `common-cancel` ("Cancel"); inventory Up button tooltip uses "Open folder"; attach button tooltip uses `message-item` ("Sent an item"); attachments limit errors use "The attachment is too large."; "colour"/"cancelled" British spellings appear in a few strings.
- `themes` are loaded lazily on each lookup (no in-memory cache); settings → "Reload themes" rescans disk; custom theme mismatch falls back to Flexoki + danger toast.
- `doc/features.md` mentions 1.0.0-beta.3; workspace version is `1.0.0-beta.3`.

## Appendix D — Fast Reference Card

- **Window**: 1160×680 (min 860×540), 6px outer margins/top, 6px pane gaps, 40px title bar, 26px status bar; frame `#121211`/`#ece9de`; pane `#1c1b1a`/`#fffcf0` radius 10 border 1px `#343331`/`#dad8ce`; surface `#282726`/`#f2f0e5`; muted `#343331`/`#e6e4d9`; foreground `#cecdc3`/`#100f0f`; muted text `#92908c`/`#686762`; accent default `#9286cb`/`#5e409d`; danger `#da6e65`/`#af3029`; warning `#da702c`/`#bc5215`; success `#879a39`/`#66800b`; info/palette blue `#4385be`/`#205ea6`; cyan `#3aa99f`/`#24837b`.
- **Type**: UI Sarasa UI SC; mono Sarasa Mono SC; 24/21/20/18 page titles semibold; 15 section; 13.4 body; 12.2 small; 11 caption; 10.5 micro; 11.5 semibold uppercase labels; tabular numerals; truncate single-line.
- **Controls**: radii 4/6/8/10/12/full; heights 28/32/36; buttons 10/14/18 px padding; inputs px 10 h 32; select px 12; menu rows h 32; list rows 62–76; focus ring 3px accent; disabled 0.5; hover/press 140ms ease-out.
- **Motion**: theme motion 140ms ease-out (feedback/popup), REVEAL 233ms, sidebar 180ms, media fade 140ms, loading logo 1.25s 6-petal wave, skeleton 2s, spinner 1 turn/s, toast 4s/8s × 3, tooltip 100ms, hover card 500/300ms.
- **Layouts**: rail 52↔184 (default expanded); list pane 304 (220–460); chat column max 820; detail panes 300 (chats/inventory), 260? (contact hover; panel max 720), 380 (worlds), 390 (mods), settings nav 188 / content max 880, status max 1140, activity max 860, login 360 feature + max 460 form; palettes grid min 180 (inventory), 212 (worlds), 220 (discover), 300 (events); breakpoints compact 860 (login), 1000 (inventory/mods), 1080 (worlds/discover), 900 (status columns), 720 (chat details).

<!-- END -->




