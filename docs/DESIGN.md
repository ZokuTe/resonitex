---
version: alpha
name: Quiet Desktop Design System
description: A portable, dark-first desktop design language derived from Resonitex — Flexoki-style tonal neutrals, hairline-bordered panes on a frame, one readability-adjusted accent, calm typography and motion, complete component recipes, page archetypes and CPUI 0.5 implementation guidance for building your own app.
---

# Quiet Desktop Design System

*A portable design language and CPUI 0.5 implementation contract, extracted from and proven by the Resonitex desktop app.*

This document has **two layers**, and both are part of the deliverable:

1. **The design language (portable, normative unless marked as a default).** Brand personality, colour and typography systems, layout and page archetypes, elevation, shapes, motion, voice, components, accessibility, and the rules for extending all of it. Anything in the top-level standard sections (Overview through Do's and Don'ts), the *Using This System in a New Project* guide, and *Page Archetypes & Recipes* applies to **any new application** adopting this look and feel.
2. **The reference implementation (Resonitex).** A complete Rust + CPUI 0.5 desktop application that embodies the language: chats, contacts, worlds, discovery, inventory, mods, activity, status, settings. Chapters clearly marked **Reference Implementation** / **Reference Pattern** / **Appendix — Reference** contain its exact measurements, live copy, icon map and page specs. Use them as a worked example and a source of precise defaults — not as a page list your app has to copy.

### How to use this file

| If you are… | Read first | Then |
|---|---|---|
| **Starting a new app with this design** | *Using This System in a New Project* | *Page Archetypes & Recipes* → *Layout* → *Components* → *Voice & Content Strategy* |
| Choosing palette, accents, light/dark, fonts | *Colors*, *Typography*, *Theme Catalogue* | *Using This System* §Bootstrap / §Theme |
| Designing a page or feature | *Page Archetypes & Recipes*, *Layout* | *Components*, *Voice & Content Strategy*, *Do's and Don'ts* |
| Building in **CPUI 0.5** (Rust) | *CPUI 0.5 Foundation* → *CPUI 0.5 Widget Reference* | *Components* (exact anatomy/state specs) |
| Building with **HTML/CSS, Web, or another toolkit** | *Using This System* → *Platform Mapping* | token export via `npx @google/design.md export --format css-vars DESIGN.md` |
| Writing copy or localizing | *Voice & Content Strategy* | *Appendix — Reference Copy Inventory* for live examples |
| Reviewing / QA-ing a screen | *Do's and Don'ts* + *Design Review Checklist* | *Accessibility & Interaction Contract*, *Appendix C* lint notes |
| Porting or auditing Resonitex itself | *Reference Implementation — Resonitex Pages* | *CPUI* chapters, *Theme Catalogue*, *Iconography*, *Desktop Integration* |

- **Token references** in prose look like `{colors.dark.surface}`, `{typography.body}`, `{rounded.xl}`, `{spacing.md}`, `{components.button-primary}`; they refer to the YAML token blocks in the standard sections. Where a value is stated in px it is a **logical pixel** at text scale 1 (CPUI scales fonts and control heights with the system text size; spacing and radii do not scale).
- **Reference screenshot** of the Resonitex implementation (Flexoki dark, purple accent, demo data): `@chat.png` (`docs/chat.png`, captured on an earlier build — see the note in the iconography chapter). Your app should share the *system*, not necessarily the content.
- **Reference source**: the Resonitex repository (theme, components, copy and pages are listed in *Appendix A — Source Map*). You do not need the repository to use this document; all normative tokens and every component/page recipe needed to build a new app are written out here.
- **Status of rules**: this document distinguishes **invariants** (accessibility, contrast floors, token discipline, complete states) from **strong defaults** (Flexoki palette, flat panes, one accent, 6px gaps, 10/12px radii) and **adaptable choices** (which pages you need, density, accent hue, font substitution, extra domain components). See the end of `## Overview` and `## Do's and Don'ts`.

---

## Overview

**Quiet Desktop** is a design language for focused desktop software: the feeling of a well-made tool you keep open all day. It is **calm, legible, dense-without-crowding, keyboard-complete, and deliberately plain**. The interface gives maximum space and attention to the user's content and work; chrome recedes into soft neutral surfaces, hairline borders, one meaningful accent, and honest states. It looks native and durable rather than trendy: no decorative gradients, no glass blur, no illustration noise, no emoji in the working UI, and no loud marketing typography.

The reference implementation, **Resonitex**, is a companion app for the social VR platform Resonite. Its pages (messages, contacts, worlds, discovery, inventory, mods, activity, server status, settings) are one domain expression of the language; the visual system, components and layout recipes are intentionally domain-neutral so you can build a reading app, a note-taking tool, a local music library, a developer utility, an admin console, a mail client, a game launcher, or any other utility that wants the same temperament.

### Brand & personality

- **Quiet and understated.** Soft charcoal surfaces over a darker frame (dark mode) or warm paper-and-ink neutrals (light mode), low-chroma greys based on Flexoki, and **one accent hue at a time** used sparingly for selection, focus, links and the primary action. Hierarchy comes from tonal steps and 1px hairlines, not shadows, gradients or colour noise.
- **Personal and local-first in tone.** Copy is direct and reassuring; local data and privacy are stated plainly when relevant ("kept on this device", "stored locally"). Surfaces are matte and opaque; if translucency is offered (optional window/panel sliders in the reference app), only window chrome and background cards may become translucent — never text, controls or foreground cards.
- **Native desktop tool.** Applications are windows first: title bar, optional navigation rail, one or more panes, a slim optional status bar, native file dialogs, system tray/notifications where the platform has them, and keyboard-first access to everything important. Multi-pane layouts (rail + list + content + optional inspector) replace web-style pages and hamburger menus.
- **Bilingual/CJK-aware typography.** The reference uses **Sarasa UI SC** (Source Han Sans + Iosevka-derived Latin) so Latin usernames and CJK names share one baseline; mono is Sarasa Mono SC. The type system is built around compact, legible 11–24px sizes with generous line height, three weights, tabular numerals and strict truncation rules. Other apps may substitute any screen-optimised family that satisfies *Typography*'s selection rules.
- **Content is user content.** When an app displays user-generated text that can carry formatting (rich text, markup, names with tags), render it under a deliberate policy instead of letting user content repaint the chrome: names and chrome strip formatting; user prose allows emphasis; message bodies allow colour/size within hard clamps (see *Reference Pattern — Rich Text Rendering Policy* for a reusable implementation).
- **One accent at a time, auto-legible.** The default palette is Flexoki (ink/paper neutrals + eight chromatic families). Six accent hues are available (Yellow, Green, Red, Purple, Cyan, Orange); the chosen hue is adjusted to at least 4.5:1 contrast against the window, frame and card backgrounds. The reference ships 27 palettes (Flexoki, Rosé Pine, Tokyo Night, Catppuccin, Nord, Iceberg, Vague, One Dark Pro, Monokai Pro families) plus custom JSON themes; your app may start with one palette and add more.

### Visual signature (what makes it recognisable)

These are the defaults you should see in any app using the system:

1. **Pane-on-frame spatial model.** A flat frame-coloured backdrop (`{colors.dark.frame}` #121211 dark / `{colors.light.frame}` #ece9de light) with **6px outer margins and 6px gaps**; content lives in rounded **10px "panes"** with a 1px border; the title bar (40px) and status bar (26px) sit directly on the frame, not inside cards. Secondary cards inside panes use the raised `surface` level.
2. **Tonal ladder + hairlines.** Depth is a ladder (frame → background/pane → surface card → muted hover → secondary pressed → selected) separated by 1px borders; shadows appear only on floating layers (menus, popovers, dialogs, toasts, hover cards, tooltips) and remain soft.
3. **One accent, neutral-first chrome.** Neutral text/icons everywhere; the accent marks only active navigation, focus rings, links, selection, primary buttons and key highlights. Destructive = danger red; warning = orange; success/presence = green.
4. **Compact, calm typography.** Page titles 21–24px semibold, pane titles 18px semibold, body 13.4px, metadata 11–12.2px muted, micro 10.5px, 11.5px uppercase section labels; regular/medium/semibold only; tabular numerals for times/counts; single-line ellipsis truncation.
5. **Dense controls with air.** Controls 28/32/36px tall; 34px navigation rows (36px when collapsed to icons); list rows 60–76px; cards padded 12–14px; outer page padding 14–30px; a 2/4/6/8/10/12/14/16/20/24/30/40 spacing rhythm.
6. **Soft-rectilinear shapes.** Radii 4px (small controls/tags), 6px (buttons/inputs/menus), 8px (inner media tiles/small cards), 10px (panes, dialogs, popovers, toasts), 12px (media cards, message bubbles and rich cards — the maximum); full pill only for badges, tags, avatars and dots.
7. **State completeness.** Every control has hover/pressed/focus/disabled/selected/loading semantics; every screen has empty, loading and error states with a short title and a human sentence; disabled actions explain why when the user can try them.
8. **Quiet motion.** 140ms ease-out for interaction feedback and popup fades; 233ms for reveals (dialogs, slides, page fade); 180ms sidebar width; nothing loops except loading indicators; reduced motion snaps everything; unfocused/minimized windows pause animations.
9. **Keyboard-complete, accessible by construction.** Visible 3px accent focus rings, labelled icon-only buttons, tooltip = accessible name, modal focus traps, Splitter/Table/Dialog roles, live-region toasts, contrast floors enforced in the theme builder.
10. **A dense, useful status bar.** A 26px strip at the bottom carries connection/identity/status/storage/version — always one glance away, never in a floating badge or modal.

### Design principles

Each principle states the **default**, its **rationale**, and **how to adapt** it. They are guidelines that define the look; invariants are called out explicitly.

1. **Content first, chrome quiet.** *Default:* neutral surfaces, muted metadata, one accent, no visual decoration competing with content. *Why:* long-session tools should not fatigue the eyes or hijack attention. *Adapt:* consumer or marketing surfaces may add imagery or a larger hero title, but keep the neutral core and one-accent rule inside the workspace; reserve colour for meaning, not decoration.
2. **Panes on a frame.** *Default:* page content lives in 10px-radius panes with 1px borders on a 6px-margin frame; multi-pane pages are side-by-side panes with 6px gaps; no enclosing card around the title bar/page area. *Why:* the calm frame gives the eye clear edges and makes resizable/layered panes feel physical. *Adapt:* apps with a single content area may use one full pane; apps with only a sidebar and content can use the navigation-rail archetype or a 188px sidebar pane; keep the frame/pane border language.
3. **Tonal layering, hairline edges, restrained depth.** *Default:* no gradients and no shadows on content; hierarchy from background → surface → muted → secondary; 1px `border` (stronger on hover); floating layers may use the theme shadow token. *Why:* keeps dense surfaces legible and lets the palette change (including light themes) without redesigning elevation. *Adapt:* a specific product may use slight shadows for its own branded cards, but keep the tonal ladder and hairline borders as the primary depth cues.
4. **One accent, neutral-first.** *Default:* chrome is neutral; one accent hue owned by the palette marks the active nav icon + 3px indicator, focus ring, primary button, selected tint, links and active match; warning/success/danger carry their own semantic meaning. *Why:* a single accent makes "where can I act / what is selected" instant and lets the accent be re-themed per user. *Adapt:* data visualisations and user-chosen labels may need a broader categorical palette; derive those from the active palette's hues so the theme still harmonises. Never introduce a second *brand* accent competing with the first.
5. **Readable by construction.** *Default:* body/label text uses `foreground` and `muted_foreground`, with `muted_foreground`, `danger` and the accent blended toward white/black until ≥4.5:1 against background, frame and surface; accent-filled controls choose black or white text by contrast. *Why:* themes are user-switchable and must stay legible without hand-checking every screen. *Adapt:* if you add semantic colours (info, purple, pink), apply the same contrast floor; check with the DESIGN.md linter or a WCAG tool.
6. **Compact hierarchy, three weights.** *Default:* 24px max title in-app, semibold 600 for titles, medium 500 for names/emphasis, regular 400 for body; 11.5px uppercase section labels; tabular numerals; truncation with ellipsis. *Why:* dense tools need a small, predictable type ladder; CJK names and Latin usernames must align. *Adapt:* marketing/onboarding pages in the same product may use a hero size above 24px, but the working UI keeps this ladder; choose a font that satisfies the selection rules (screen-optimised, CJK+Latin compatible, weights 400/500/600/700).
7. **Density with air.** *Default:* 32px controls, 34–36px nav rows, 62–76px list rows, 12–14px card padding, 6px pane gaps, page padding 16–30px; optional compact density (rows ~12.5% shorter, spacing ×0.75) for data-heavy utilities. *Why:* lets a user see meaningful amounts of content without crowding targets; desktop users expect information density but not cramped text. *Adapt:* touch-first or low-density apps can grow controls to 40px and rows to 48–56px while preserving the spacing scale and hairlines.
8. **Native controls, visible state, complete feedback.** *Default:* use platform/native widget primitives styled by tokens (CPUI in Rust); every control has normal/hover/pressed/focus/disabled/selected/loading; feedback is immediate (hover 140ms, toast 4s, button loading spinner); actions that fail say so and how to retry. *Why:* predictability and accessibility come free from consistent primitives; silent failures destroy trust. *Adapt:* custom domains (timeline, waveform, canvas, table) are fine, but recreate the state contract and keyboard/ARIA roles.
9. **Quiet motion, never decoration.** *Default:* 140ms feedback/popup fades, 233ms reveals, 180ms sidebar width, loading logo 1.25s wave only while loading; ease-out; no scroll-jacking, parallax or looping decoration; `motion = 0` disables everything and pauses when unfocused. *Why:* motion should explain change, not perform. *Adapt:* expressive marketing/onboarding illustrations can animate; the working UI stays restrained.
10. **Complete states and plain-language copy.** *Default:* every page has loading (spinner/logo + title + sentence), empty (`ui.empty` title + one-sentence body, often a hint), error ("Could not …" + what to try), disabled-with-reason and success confirmation; copy is sentence case, verb-led on buttons, calm, specific, no exclamation marks or emoji; dates/times use 24h clock and localized patterns; numbers use locale separators and binary units. *Why:* complete states and clear words reduce support load and anxiety and keep the UI feeling finished. *Adapt:* your domain's tone can be warmer or terser, but keep the sentence-level patterns in *Voice & Content Strategy*.

### Fixed, strong-default and free: the flexibility model

| Layer | Examples | Guidance |
|---|---|---|
| **Invariants (do not break)** | Text contrast ≥4.5:1 on its surface; visible focus ring on keyboard focus; every icon-only control has an accessible label + tooltip; no colour-only status; every data surface has loading/empty/error; dialogs trap/restore focus; no raw hard-coded colours bypassing theme tokens; respect reduced motion (`motion=0`); destructive actions confirm; line-art icons from one consistent set; sentence case (localized in your own languages) | These make the system accessible, themeable and coherent; changing them makes it a different system, not this one. |
| **Strong defaults (keep unless you have a reason)** | Flexoki palette + Purple default accent; dark-first with light theme; rail + list + detail pane layouts; 6px frame/pane gaps; 10px pane radius / 12px card radius; 1px hairlines; 140/233/180ms motion; 32px controls; Sarasa UI SC / Sarasa Mono SC; the 26px status bar; single primary button per screen | They are what makes the app instantly recognisable; deviate deliberately and document it. |
| **Adaptable (make it yours)** | Which pages exist and how many; window default/min sizes; accent hue choice; palette (Flexoki, Rosé Pine, Tokyo Night, Catppuccin, Nord, custom); font family within the selection rules; extra domain components (waveform, timeline, code editor, calendar, map…); optional persistence of layout/theme; icon set (as long as grid/stroke/monochrome rules hold); whether to include status bar/tray/notifications; density mode; optional illustrations in empty states (keep them quiet) | The system is designed to bend here. Use the extension guide and component template so additions look native. |

### What kind of apps fit this system?

A natural fit: developer tools and utilities; local-first note/knowledge/mail/chat apps; media and file managers; game launchers and mod managers; monitoring/status dashboards; admin consoles; bookmark/reading/RSS clients; launchers; settings-heavy desktop companions. It can be adapted (with deliberate changes) to consumer/social apps (warmer accent, illustration, optional softer radius), content/reading apps (larger reading column/line-height while keeping chrome tokens), creative tools (canvas/darkroom surfaces and richer data colours), or cross-platform web apps (map tokens to CSS variables; see Platform Mapping). It is *less* suited to playful, brightly illustrated, gamified or heavy-marketing apps without adjusting the personality levers in *Using This System* §Tuning the personality.

### Document conventions

- Token references use curly-brace paths into the YAML blocks (`{colors.dark.accent}`, `{typography.body-sm}`, `{rounded.md}`, `{spacing.xs}`, `{motion.state-change}`, `{components.button-primary}`).
- Hex values in prose assume the default **Flexoki** palette and the active accent; other palettes override them. Section-level px values are logical px at text scale 1.
- **Reference** chapters (Resonitex) quote real code paths, measurements and live strings. Universal chapters describe defaults and recipes; when they conflict with a reference measurement, treat the universal rule as the contract and the measurement as one valid implementation.

---


## Colors

This design system uses a **semantic palette system**: every colour in the UI is a *role*, not a raw value. A palette defines 14 roles for a dark appearance and 14 for a light appearance: `background`, `surface`, `muted`, `border`, `border_strong`, `foreground`, `muted_foreground`, and seven chromatic families (for the default **Flexoki** palette: `red`, `orange`, `yellow`, `green`, `cyan`, `blue`, `purple`). The default palette is **Flexoki** (by Steph Ango, MIT) — a warm, low-chroma ink-and-paper set: paper `#fffcf0`, ink `#100f0f`, and eight chromatic families. The theme builder derives every other colour from those roles, guaranteeing legibility when palettes change. New projects may keep Flexoki or supply their own palette using the recipe in *Deriving a palette for your own brand* below.

- **Frame**: dark = `mix(background, black, 0.35)`; light = `mix(background, foreground, 0.08)`.
- **Accent**: the chosen accent hue (one of six) pushed toward white/black in 1/32 steps until it reaches ≥4.5:1 contrast against all of `[background, frame, surface]`. In dark themes it lightens, in light themes it darkens. The default accent is **Purple**.
- **Accent states** (CPUI `Theme::with_accent`): dark hover = accent mixed 16% toward white, active = 16% toward black; light hover = 14% toward black, active = 28% toward black; text on accent = white or black, whichever has higher contrast (black on Flexoki dark accents; white on Flexoki light accents).
- **Readability floors**: `muted_foreground` and `danger` are pushed toward white (dark themes) or black (light themes) until they reach 4.5:1 against background, frame and surface. E.g. Flexoki dark muted foreground `#878580` becomes `#92908c`; purple `#8b7ec8` becomes the effective accent `#9286cb`; dark danger red `#d14d41` becomes `#da6e65`.
- **Danger**: `red` hue (readability-adjusted); hover mixes 16% toward white (dark) / 14% toward black (light); active mixes 16% toward black; foreground is black if danger luminance >0.45 else white (Flexoki: white).
- **Success** = palette green, **Warning** = palette orange, with foreground black/white by luminance. **Focus ring** = accent (full alpha). **Selection** = accent at 24% alpha (dark) / 22% (light). **Shadow** = black at 65% (dark) / 12% (light). **Scrim** = black at 68% (dark) / 32% (light) behind modal dialogs/palettes.
- **Tooltip**: dark = `mix(surface, foreground, 0.12)` with `foreground` text; light = `foreground` with `background` text.
- **Functional colours** (not from CPUI fields): presence (offline = faint foreground; online = green; away = yellow; busy = red; looking to socialize = blue); folders (own = yellow-tinted; other/shared links = blue-tinted; public shared corner mark = cyan); rich text named colours (see RTF policy).

### How colour is used (role map)

Use a role for its job; never pick a hex by eye from a neighbouring role's place. The table below is the contract between tokens and components.

| Role (CPUI field / token path) | Visual job | Typical places | Notes |
|---|---|---|---|
| `frame` (`colors.dark.frame` / `light.frame`) | Outermost window backdrop | behind panes, title bar, status bar | Computed: dark = bg mixed 35% black; light = bg mixed 8% foreground |
| `background` | Page/pane fill ("background cards") | panes, rail card, scroll areas | The base surface for content |
| `surface` | Raised card / control fill | inputs, select fields, dialogs, menus, toasts, cards, settings cards, popovers | One step above background |
| `muted` | Subtle fill / hover / neutral selection / segment track | hovered rows/cards, active nav row, selected segment track, kbd caps, skeleton base | Also used at alpha < 1 for quiet tints |
| `secondary` | Pressed fill for neutral elements; neutral button fill | pressed rows/buttons, secondary buttons | Often equal to `muted` in Flexoki |
| `border` | Default 1px hairline | panes, cards, inputs, separators, table frame, dividers | Use `border_strong` on hover for bordered inputs and outline buttons |
| `border_strong` | Stronger border / outline edge | outline buttons, off switch tracks, input hover, splitter focus glyphs | Still a hairline |
| `foreground` | Primary text and icons | titles, body, labels, primary icons | Contrast checked by palette text floor |
| `muted_foreground` | Secondary text, metadata, inactive icons, placeholders | subtitles, captions, timestamps, section labels, helper text | Adjusted at theme build to ≥4.5:1 on background/frame/surface |
| `accent` (+ `accent_hover`, `accent_active`, `accent_foreground`) | The single interactive brand hue | primary buttons, active nav icon/indicator, focus ring, links, selected conversation tint, active find-match outline | Auto-adjusted to 4.5:1; hover/active derived; text on accent is black or white by contrast |
| `danger` (+ hover/active/foreground) | Destructive actions and errors | danger buttons, error text, failed delivery, invalid fields, danger alerts/toasts | Readability-adjusted red |
| `success` / `warning` (+ foregrounds) | Success and warning semantics | presence-online dot, success badges, warning/unread badges, warning alerts, prerequisite strips | Hues come from palette green/orange; foreground black/white by luminance |
| `ring` | Focus ring | all keyboard focus rings (3px) | Set equal to accent (full alpha) in this system |
| `shadow` / `scrim` | Floating lift / modal dim | popups, menus, dialogs, toasts / modal backdrops | Shadow black 65% dark / 12% light; scrim black 68% / 32% |
| `tooltip` / `tooltip_foreground` | Tooltip surface/text | tooltips, slider value bubbles | Dark: surface mixed 12% toward foreground; light: foreground/background flipped |
| `selection` | Text selection background | selected text in inputs/selectable text | Accent at 24% dark / 22% light |

**Tone tints** are derived, not stored: any tone's background is its solid colour at 14% alpha (Warning 16%) over the surface behind it, and its text is the solid colour mixed toward `foreground` until it reaches ≥4.5:1 against that tint. The opaque-equivalent values in the token block (`colors.tone.*`) are provided for designers and non-CPUI implementations that cannot composite alpha.

**Semantic vs decorative.** Semantics come first: red means danger/failure, orange warning, green success/online, blue informational/presence-sociable, accent means interactive/selected. Do not use a semantic hue purely because it looks nice in a neighbouring component. The system's **chromatic restraint** (one accent) matters more than colour variety; the other palette hues exist for avatars, tags, data visualisation, rich text and domain signals derived from the same palette.

### Deriving a palette for your own brand

The theme builder works with any 14-role palette; you do **not** need Flexoki. Use this recipe (it is exactly what the reference theme code implements, `theme::build_theme`):

1. **Pick two anchors per appearance**: `background` (workspace) and `foreground` (primary text). For a calm dark tool, background is a soft near-black (never pure `#000`, e.g. Flexoki `#1c1b1a`) and foreground an off-white (e.g. `#cecdc3`); for light, a paper/off-white background (e.g. `#fffcf0`) and an ink foreground (e.g. `#100f0f`). Ensure their contrast is high (≥12:1 for body comfort).
2. **Derive the neutral ladder by mixing the anchors** (use sRGB mixing to stay in the palette's mood): `surface = mix(bg, fg, 0.05)`, `muted = mix(bg, fg, 0.10)`, `border = mix(bg, fg, 0.14)`, `border_strong = mix(bg, fg, 0.25)`, `muted_foreground = mix(fg, bg, 0.35)`. The reference palettes hand-tune these per theme instead of using the formula, but the ratios are a good starting point. In a dark theme `muted` should be lighter than `surface`; in light mode it should be darker.
3. **Choose 5–7 chromatic hues** (at least `red`, `orange`, `yellow`, `green`, `cyan`, `blue`, `purple` if you want the full accent/presence/avatar system). Pick a mid-saturation "400-ish" tone on dark backgrounds and a darker "600-ish" tone on light backgrounds; avoid neon saturation on large surfaces. Flexoki lists exact values you can reuse or remap.
4. **Let the theme builder adjust readability.** Do not pre-lighten everything yourself: the builder takes `foreground`, `muted_foreground`, `danger`, accent hue and applies `readable_on` (mix toward white in dark mode / black in light mode in 1/32 steps until contrast ≥4.5:1 against background, frame and surface). If you implement outside CPUI, replicate that loop or use an equivalent WCAG check; thresholds are: body text ≥4.5:1, large text ≥3:1, focus ring ≥3:1 against adjacent colours.
5. **Compute the derived tokens**: frame, accent hover/active, accent foreground, danger hover/active/foreground, success/warning foregrounds, ring, selection, shadow, scrim, tooltip. Formulas are listed above and in the theme catalogue chapter. Verify a few representative pairs (body text on background, muted text on surface/background, accent on background, text on accent/danger, black/white on primary hover) with a contrast checker.
6. **Decide light and dark variants**. Light mode is **not** an inverted dark theme: surfaces lighten by small tonal steps (paper background → off-white surface → slightly darker muted), borders get a subtle warm grey, shadows become very soft (12% black), scrim drops to 32%, and tooltip flips to dark-on-light. You may use one palette for both modes (Rosé Pine Moon, Tokyo Night Storm, Catppuccin Mocha, etc. do) if the brand wants a fixed appearance.
7. **Register the palette** (CPUI): either add a `Palette` const and `BuiltinTheme` in `theme.rs` (if you own the code) or drop a JSON file in the config themes folder (see *Theme Catalogue & Custom Themes* for schema, locations, size limit and error behaviour). If you are not using CPUI, store the 28 role values in your theme file or CSS custom properties.

**Palette design guardrails**: keep backgrounds low-chroma and quiet (a tool should be comfortable for hours); reserve saturation for accents and small semantic marks; avoid pure black (`#000`) for dark backgrounds and pure white for light backgrounds unless the brand explicitly demands it; keep the neutral ladder steps distinguishable at 1px borders (border should not disappear against muted/surface; the reference uses 8–15% mixes); ensure accent and danger differ in hue and luminance enough to read even for colour-blind users (their labels/icons carry the meaning too).

### Extending colours for your domain

The core roles cover chrome, surfaces and semantics. New apps often need a few domain colours. Add them *as derived tokens*, never as ad-hoc hex values inside views:

- **Domain status sets** (e.g., build passed/failed/running/queued, sync state, order status): start from the five tone roles (neutral, accent, success, warning, danger) and, if you need more categories, derive a tinted background with 14% alpha + readable text from one of the palette hues, using the same `Tone::colors` rule as CPUI badges/alerts. Store your domain mapping in one theme/status module so it works in every palette and appearance.
- **Categorical/data-visualisation palette**: use the seven palette hues (`red`, `orange`, `yellow`, `green`, `cyan`, `blue`, `purple`) directly or mixed slightly toward background for fills; always pair colour with a label, pattern or shape. For charts on surfaces, take `foreground`/`muted_foreground` for axes/grid lines and avoid using accent for more than one "current/selected" series.
- **Soft tinted containers** (like folder cards, selected cards, inbox categories): mix `background` or `surface` toward a hue by 7–20% for fills, and use a stronger mix (30–45%) for borders; make foreground text either the hue itself (if contrast passes) or a mix of foreground toward the hue (light mode reference uses 35%). The reference folder cards are a template: yellow = "mine", blue = "shared/other", cyan corner mark = public.
- **Presence/identity colours**: presence uses green/yellow/red/blue/faint; avatar fallbacks hash an id into the palette hues mixed 35% (dark) / 22% (light) toward background, with foreground initials. Keep identity colours low-saturation so they never compete with semantic alerts.
- **Translucent overlays**: alerts/badges use alpha tints (14–16%) rather than opaque coloured fills; scrims use black alpha (68% dark / 32% light); selection text background uses accent alpha (24%/22%). If your target stack lacks alpha compositing, precompute the opaque equivalent against the common parent surface and document the assumption (the token block gives opaque equivalents for the dark/light default surfaces).

### Form, contrast and switching rules

- Use the tokens from the active theme at render time (`ui.theme()` in CPUI, CSS custom properties on the web). Never hard-code a hex in a view: it will break on theme/accent/appearance switches and usually misses the ≥4.5:1 adjustment.
- Switch `light` / `dark` groups together with the appearance; never mix tokens from both groups in the same rendered screen.
- Theme switching is immediate (no reload). If you animate it, cross-fade colours over ~2× motion (0.28s) rather than snapping; the reference does this via CPUI's theme blend.
- Text on accent/danger/success/warning must come from the corresponding `*-foreground` token; do not assume white works (the default dark Flexoki accent uses black text).
- Opacity is reserved for: the two optional background layers (window backdrop and background cards), disabled state (0.5), subtle dividers/tints, skeleton pulse, and the reference image-preview scrim multiplier. Don't use opacity to fake a new grey for text — use `muted_foreground`.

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

The type system is small, humanist-neutral and screen-first: one UI sans for everything (Latin + CJK in the same family so mixed names share one baseline), one mono companion, three working weights, and a compact ladder running from 10.5px micro to 24px page titles. Calm hierarchy — not scale contrast — does the work.

### Font families and selection rules for new projects

The reference loads two families through CPUI `FontSpec::Name` (fontconfig resolves them; fall back automatically if missing):

- **Sarasa UI SC** — all UI text. A Source Han Sans (CJK) + Iosevka-derived Latin superfamily, chosen so Latin usernames and CJK display names share the same baseline and x-height.
- **Sarasa Mono SC** — mono; used for identifiers, hashes, code-like values, SHA-256 strings, command previews (system font spec `mono_font`; sizes typically 9.5–12.2px).

When starting a new project you may substitute fonts, but keep these properties: (1) a **screen-optimised sans** with true 400/500/600 weights (and 700 only if you need bold body in rich content); (2) **Latin and CJK harmonised** — either one pan-CJK family like Sarasa, or a matched pair (e.g. Inter + Noto Sans CJK SC / Source Han Sans SC, IBM Plex Sans + IBM Plex Sans SC, Geist + Noto Sans SC); (3) similar x-height/cap-height in the mono pair (JetBrains Mono, Geist Mono, IBM Plex Mono, Iosevka, Sarasa Mono); (4) adequate hinting/contrast at 11–13px on both light and dark backgrounds; (5) open licensing compatible with your project. Avoid display/exotic/rounded faces for working UI, ultra-light weights, or mixing two different grotesques. If you ship to systems without your font installed, bundle it or declare a graceful fallback stack ending in the platform UI font.

### Weight, casing and numerals

Weight usage is restrained: **Regular (400)** for body, labels and controls; **Medium (500)** for selected names, row titles, active nav labels, emphasised small labels; **Semibold (600)** for page titles, card/stat numbers, section headers and window-level headings. Avoid bold 700 in working chrome (CPUI's statistic value and some rich-text bold spans are the only heavier uses; rich text `<b>` should map to semibold/bold of your family). **Numerals** in tables, timestamps, counts, storage and prices use tabular numerals (`.tabular_nums(true)` in CPUI; `font-variant-numeric: tabular-nums` on the web) so columns do not jitter. **Section labels** are UPPERCASE 11.5px semibold muted — implemented by uppercasing the localized string (`section_label`), not by CSS text-transform, so languages without case remain readable. **Truncation**: single-line rows truncate with an ellipsis (U+2026) and never wrap; multi-line cards clamp to 2–3 lines; paths use middle truncation. Body prose wraps normally, with long words allowed to break when narrow.

### Hierarchy recipes

- **Page header (large)**: 21px semibold title + 11–12.2px muted subtitle/describer, gap 1–4px, in the top padding of the page pane (usually px 16–18, pt 12–14). Optional right-side toolbar buttons aligned centre; on narrow widths allow wrap. Use 24px only for an auth/welcome heading or a modal-less hero; 23px for settings-style page titles.
- **Pane/list header**: 18px semibold title (e.g. "Messages", "Address book") + 11px muted one-line context; optional trailing icon button. Sits above search/filters in a list pane.
- **Section header**: 13–15px semibold for card or detail sections; section labels inside a card use the uppercase 11.5px pattern with 11px muted descriptive sentence below when the setting needs explanation.
- **List row (two-line)**: line 1 = name/content 13.4px medium (or 13px) foreground + right-aligned 10.5px muted tabular time; line 2 = preview 11.8px muted (slightly brighter if unread) + optional trailing badge. Row titles truncate; previews clamp or truncate at 1 line.
- **Detail inspector**: title 20–22px semibold (rich text allowed if domain supports it) + 11px muted subtitle/handle; sections labelled with `section_label` (11.5px uppercase semibold muted); metadata rows 11–13px label muted + 13px value foreground; actions as Small buttons in a wrap row.
- **Metadata / caption**: 10.5–11px muted, tabular for numbers/times, never below 10px, rarely more than one line.
- **Input labels**: 11px muted above a 32px input (or 13px medium in `ui.field`); placeholder same size as input text in `muted_foreground`; helper/error 11px below.
- **Buttons**: Small 11px, Medium 13px, Large 14px (regular weight; medium weight optional for a stronger CTA). Dialog titles ~15–16px semibold.
- **Reading content** (if your app has long-form reading): you may step body up to 14–16px with line-height 1.55–1.65 and a max measure ~60–72 characters, centred; keep chrome and metadata on the same muted tokens. This is an adaptation, not a reason to enlarge all UI text.
- **Line height** defaults: CPUI line-box ≈ max(size × 1.5, set line-height); explicit values in the ladder table/YAML; message bubbles use 19.5px at 13.2px; prose 1.5–1.6.

### Type in practice (CPUI and other stacks)

CPUI defaults set by the theme: `font_size = 13.0` (body), `font_size_sm ≈ 11.0`, `font_size_heading ≈ 17.0`, `font_size_title ≈ 22.0` (computed by `Theme::with_font_size(13.0)`; widget text sizes can be overridden by the explicit 10.5–24px values in the YAML). All text scales with the system text size through CPUI's `text_scale`; control/row heights grow with it while radii and spacing stay fixed. On the web/other stacks: use `rem`-based tokens or a text-scale multiplier on font-size and control heights only; test at 80%, 100%, 125% and 150%; never let text clip inside fixed-height rows — grow row heights with the text scale. Minimum body size on desktop is 11px (metadata), inputs/body ≥13px, touch layouts ≥14px. Keep line-height ≥1.3 for CJK, ≥1.35 for dense Latin UI.

The reference text roles (dark theme defaults) are tabulated below. They are defaults you can map onto your own token names, not ten unrelated sizes: notice the four-step title ladder (24/21/18/15), three body sizes (13.4/12.2/11), micro (10.5), and label (11.5).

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

Layout is the strongest carrier of this design language: **a frame, panes on it, and content arranged in one-to-four vertical columns** (navigation, list, main, inspector). The default is a desktop window with flexible panes, not a web page flow. Sizes in this chapter are logical px for desktop; the same tokens scale to larger monitors, touch, or web shells by following the rules in *Compact & responsive strategy*.

The reference implementation uses a **1160 × 680** default window (min **860 × 540**), centered, with a custom-drawn title bar and system decorations optional. Those are defaults, not a quota: choose your own window default and minimum from the sizing guidance below, but keep the frame math (6px outer margins, 6px pane gaps, 40px title bar, 26px status bar, 10px pane radius). The window is opaque by default; if you offer translucency (optional in the reference), only the outer frame backdrop and the background card layer may fade — text, controls and foreground cards always stay opaque. On Linux tiling compositors that hide decorations, automatic mode switches to system decorations.

### Layout archetypes at a glance

New apps generally need three to six of these page shells. Each is specified in detail in *Page Archetypes & Recipes*; the table below is your map from app need to layout.

| Archetype | Shell | Best for | Typical widths |
|---|---|---|---|
| **A. Single pane** | rail + one full pane | Dashboards, status pages, a focused tool with one job | Pane fills; inner content max 860–1140 centered |
| **B. List + detail (2-pane)** | rail + list pane + main/content pane | Mail/messages without inspector, notes list + editor, contacts, file browser | List 260–360 (default 304), resizable 220–460; detail fills (often inner max 720–820) |
| **C. List + content + inspector (3-pane)** | rail + list + main + optional 300–390px inspector | Chat, mail with reading pane + contact profile, file/detail views | List 304; main fills; inspector 300 (chat/inventory) 380 (worlds) 390 (mods) |
| **D. Navigation sidebar + content** | rail + 168–188px category/settings sidebar + content | Settings, category browsers, filter trees | Sidebar 168–188; content inner max 880, centered |
| **E. Grid + inspector** | rail + optional filter sidebar (168) + card grid pane + optional inspector (300–390) | Discovery, catalogs, media libraries, stores | Grid card min 180–220, gap 12; inspector fixed |
| **F. Feed / timeline** | rail + single centered column (max 860) with header/tabs | Activity logs, notifications, changelog, social feed | Content max 860, centered |
| **G. Auth / onboarding** | optional 360px brand feature pane + centered form pane (max 460) | Sign-in, setup wizard, account creation | Two panes, gap 6; single pane below 860 inner width |
| **H. Full-window overlay** | scrim over the app + floating panel/panel stack | Command palette, image/media viewer, quick pick | Palette 320–620 wide; viewer fills with 24px margin/56px toolbar |
| **I. Modal dialogs** | scrim + centered panel (512) or alert (420) | Forms, destructive confirms, short flows | See Dialogs in Components |

**Every shell** uses the same frame/pane construction: 6px margins/gaps; panes are 10px-radius cards with 1px borders; the 40px title bar and 26px status bar sit on the frame. The navigation rail is optional (desktop apps with one page don't need it); if present it is a 52px↔184px collapsible card with account block at top, nav items, Settings at the bottom.

### Choosing window sizes for your app

- **Default size**: pick a size where your primary view shows its first full screen of content without scrolling. The reference's 1160×680 fits a 304px list + main content comfortably; a three-pane app with 304+300 inspectors wants ~1200–1300px wide. Round to a screen-friendly size (1160×680, 1280×800, 1024×700) and center the window on first launch.
- **Minimum size**: compute it from your longest fixed-width panes + the 6px margins/gaps + a usable main pane (≥360px). The reference minimum 860×540 keeps the 184 rail + 304 list + usable content while collapsing the inspector; compact rules hide the inspector before squeezing it. Never allow shrinking into unusable overflow; below your compact breakpoints switch to alternate layouts.
- **Resizable panes**: list panes and some inspectors can be resizable (6px invisible handle that reveals a 4px accent strip on hover/focus/drag; keyboard Left/Right ±12px, Home/End to bounds; persistent width stored in prefs). Give bounds (e.g. 220–460) and remember the user's width.
- **High-DPI & zoom**: lay out in logical px; let the toolkit handle pixel scaling. Text scale (system font size) grows type and control/row heights, never radii/spacing; test 125% and 150% text scale.
- **Multiple windows?** Not required by the language. If you add them, reuse the same frame/pane styling and don't mix themes; a single-instance lock (bring existing window to front) is friendlier for desktop tools.

### Density modes and spacing rhythm

Two densities are supported by the token system: **Comfortable** (default, used throughout this document) and **Compact** (for data-dense tables/utilities; CPUI `Theme::compact()` = controls/rows about 12.5% shorter, spacing ×0.75; e.g. controls 28, rows 24, spacing 6). Pick one per app (or per persisted user setting), never mix densities in one screen. Touch-first adaptations may go the other way: controls 40px, rows 48–56px, icons +2px, generous 16–24px gaps, keeping the palette, hairlines, type ladder and shapes.

The spacing rhythm used by the reference (explicit layout values; CPUI's internal spacing token is 7px) is: **2, 4, 6, 8, 10, 12, 14, 16, 20, 24, 30, 40**. Rules of thumb: 6px between panes and between related controls; 8px between form controls/icon+label in toolbars; 10px inside list rows; 12px card padding and grid gaps; 14–16px pane header padding and section padding; 20–24px between major settings blocks; 30px settings content side padding; 40px bottom padding; 8px inner pane-padding for the rail.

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

### Reference page layout grid (Resonitex)

| Page | Left pane | Centre / main | Right pane | Notes |
|---|---|---|---|---|
| Shell / Rail | 52 ↔ 184px rail card | page content | — | rail items 34px (expanded) / 36px (collapsed), icons 16/18px |
| Login | optional feature pane 360px | form pane, inner column max 460px centered, px 30 | — | top padding clamps 16–160px by window height; feature pane hidden below 860px width |
| Messages (Chats) | conversation list pane, default **304px**, resizable **220–460px**; 6px divider | chat pane (header + optional find bar + messages + composer), messages column max 820px | profile pane **300px** when open and available width ≥720px | split page: 6px divider doubles as the gap |
| Contacts | contact list pane, same splitter (default 304px) | detail pane with inner panel max **720px** centered | — | contact panel also reused as the 300px chat inspector |
| Worlds | category sidebar pane **168px** | card grid (min card 212, gap 12) | detail pane **380px** | below 1080px with a detail open: detail pane takes the full width |
| Discover | filter/sources sidebar **168px** | header + card grid (min card 220, gap 12) | detail pane **360px** | below 1080px with a selection: detail only |
| Inventory | main pane: header + storage bar + grid/table | — | details pane **300px** | below 1000px with a selection: detail only |
| Mods | main pane: header + warnings + list (inner column max 1000 centered) | — | details pane **390px** | below 1000px with a selection: detail only |
| Activity | single centered column max **860px** | — | — | feed rows ~48px; event cards min 300 |
| Server status | single centered column max **1140px** | — | — | stat cards wrap; two-column services/news below 900px stacks |
| Settings | nav sidebar pane **188px** | content inner max **880px**, px 30, pt 24, pb 40, gap 16 | — | page title 23px + description 12.5px |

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

### Compact & responsive strategy for your app

The reference rules above are concrete applications of one strategy. Reuse the strategy for your own window sizes and breakpoints:

1. **Collapse in priority order: inspector → sidebar panes → detail becomes the page.** The optional right inspector hides first (Chats inspector needs ≥720px available; Inventory/Mods switch to a full-width detail below 1000; Worlds/Discover below 1080), then auxiliary sidebars, then the list/detail pair collapses into "list OR detail" navigation. The main content/work surface is the last thing squeezed.
2. **Use content-width breakpoints measured inside the page pane**, not hardcoded window widths, so title-bar/rail state doesn't change behavior unpredictably. Typical thresholds: 720px (show third column), 860px (auth feature pane / minimum layout), 900px (dashboard two-column → stacked), 1000px (inspector pages → single), 1080px (grid+filter pages → single), 1280px+ (wider cards/columns fill).
3. **Prefer wrapping toolbars over overflowing.** Title rows, filter rows and card action rows use `flex_wrap` and gap 6–8 so buttons wrap to a second line at narrow widths; secondary controls can become icon-only at narrow widths if they keep tooltips/labels.
4. **Grids auto-size from a minimum card width**: `inner = available − 2×padding`; `columns = floor((inner + gap) / (min_card + gap))` (at least 1); `card_width = (inner − gap×(columns−1)) / columns`; set the virtual-list row height estimate = `card_width × aspect + text_block_height` (reference: 16:9 + 104px for world/discover cards, + 160px for event cards). Reference minimum card widths: inventory 180, worlds 212, discover 220, events 300; gaps always 12; horizontal padding 14–18.
5. **Text/controls scale independently of layout**: system text scale grows fonts/heights but not gaps/radii; at large text scales, allow toolbars to wrap and lists to grow row heights (never clip text).
6. **Touch/web shells**: switch to 40px controls, 44px touch targets, larger hit areas on icon buttons, hover states reserved for hover-capable pointers, avoid hover-only content (or reveal on focus/tap), and consider a bottom sheet instead of a hover card on touch.
7. **Preserve scroll ownership**: each pane scrolls its own content (virtualized lists for rows/cards; scroll areas for detail/inspector/settings content); the page itself never scrolls horizontally; toolbars/headers stay pinned inside their pane. Long detail content scrolls under a fixed pane header and above a fixed action bar if you add one.
8. **Never let a compact view lose navigation**: when a page collapses to the selected detail, the detail must have a visible close/back action (× icon button or breadcrumb) returning to the list, and state (search, filters, scroll) should survive the round trip.

### Layout extension rules (adding your own structures)

- Keep the **3-level surface vocabulary**: frame (backdrop) → background/pane (content) → surface (raised cards/controls). If you add a layered element, place it on one of these levels (or a tinted variant of them) rather than inventing a new grey.
- **Gaps between top-level panes are always 6px**, with a 6px outer margin; inside panes use the spacing rhythm. Inner cards use 10px radius and 1px border; nested tiles inside cards (media frames) use 8px radius with 4px inset (see *Shapes*).
- **Toolbars live inside panes** at the top: a title row (title + subtitle + actions) and, if needed, a search/filter row beneath it. A 1px separator divides header from scrollable body where the header is pinned. Toolbars wrap; they never overlay content except floating pills explicitly designed as overlays.
- **A third column is optional and closes.** Inspectors are fixed-width panes (300px reference; 360–390 for richer forms). On narrow pages they disappear (or become full-page detail) rather than squishing the main content below its minimum.
- **Overlays are controlled centrally**: one overlay/dialog manager handles scrim, Escape, focus trap, focus restore and z-order (dialogs/popovers/menus/toasts below custom full-window overlays such as command palette/media preview; toasts render above page content). Never stack two modals; prefer replacing the dialog or using a sheet.
- **Status bar is optional but powerful**: keep it to one 26px line of 11px muted text with dot/en-dot separators, tabular numbers, and at most one tiny progress bar (72px). It must not become a second toolbar.
- **Don't add permanent side borders/shadows between panes**; the frame gap is the separator. Don't wrap the whole content area in another card.

---

## Elevation & Depth

This design system is **flat by construction**: no decorative gradients, no drop shadows on content, no blur/glass effects. Depth is communicated by three mechanisms — a tonal surface ladder, hairline borders, and overlays/scrims — which stay legible in every palette and both appearance modes. (The reference implementation, Resonitex, is the source of the concrete values below; reuse them or map your palette's equivalents.)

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

**Applying it in a new project.** Define the ladder once and stick to it: frame → background → surface → muted/secondary → accent-tinted selected card. If you add raised components, they live on `surface` (or a tint) with a hairline — not on a new shadow value. Hover states move a neutral fill to `muted`; pressed to `secondary`; selected cards shift `surface` 7% toward accent and take an accent border (or an accent tint at 10–13% for list rows). Only floating layers (menus, popovers, dialogs, toasts, tooltips, hover cards) get the theme shadow; the shadow is soft and low-contrast, never a glow. If you need depth on a dark theme without borders, a +5–10% tonal step is usually enough.

**Z-order contract** (keep this order; adapt names to your toolkit): window frame → panes and their interactive children → page scrollbars → splitter handles → hover cards/tooltips → dropdown/context menus and popovers → toasts (inset 12/12/12/32) → modal dialogs/alert dialogs/popconfirms → full-window overlays (command palette, media viewer) → drag-and-drop overlay. Only one modal layer at a time; a full-window overlay disables page-level shortcuts underneath it; toasts stay above page content without blocking clicks outside their cards.

**Translucency rules**: only two user-controlled layers may become translucent — the **outermost window backdrop** (`window_opacity`, 0–100% where 0% is opaque) and the **background card layer** (`panel_opacity`, applies to the rail and panes). Text, controls, foreground cards (`surface`), dialogs and popups always stay opaque so contrast never collapses. While backgrounded/minimized, render only a flat frame-coloured rectangle (no panes, spinners or animations). If your app has no translucency feature, simply treat both as 100%.

---
## Shapes

The shape language is **soft-rectilinear**: small radii on controls, medium on cards/panes, and full pills only for badges, tags, avatars and dots. Interactive controls avoid sharp corners; the largest standard corner is **12px**, shared by media/rich cards, overlays and every message bubble/card in the reference (no 14px bubble language). Fills, dividers and full-bleed media can run to the edges at 0px.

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

CPUI theme values set by the reference: `radius_sm = 4.0`, `radius = 6.0`, `radius_lg = 10.0` (the framework derives radius_sm/radius_lg from `with_radius(6.0)` then Resonitex overrides to the same 4/10). Hand-written view code calls `.rounded(10.0)` for panes/cards, `.rounded(12.0)` for media shells, overlays, composer and **every chat message surface** (shared `MESSAGE_CARD_RADIUS` const in `views/chats.rs`; text bubbles were unified from 14px to 12px with the rich cards), `.rounded(8.0)` for collapsed nav rows, media inner frames and small cards, `.rounded(6.0)` for expanded nav rows and rows, `.rounded(4.0)`/`.rounded(2.0)` for indicators, and `.rounded(999.0)` for circles/pills.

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

### Shape rules and concentric geometry

- **Concentric corners**: when a rounded container has padding, the child's radius should be the outer radius minus the padding (or smaller). Reference examples: 12px media shell with 4px padding → 8px inner media frame. A 10px pane containing an inset card at 4px would use 6–8px. This keeps the visual corner thickness constant. If you need a pill inside a rounded box, use `full` (9999px) for the pill rather than shrinking the parent.
- **Mapping to CSS/other stacks**: `xl` = 10px, `2xl` = 12px, `md` = 6px, `sm` = 4px, `lg` = 8px; buttons/inputs use 6px, cards/panes 10px, media cards 12px, chips/tags/avatars/badges full. CPUI's `rounded()` accepts exact numbers; CSS `border-radius` maps 1:1.
- **Scaling the shape language**: if your product's personality needs a softer tone, scale the whole radius family proportionally (CPUI's `Theme::with_radius(r)` derives `radius_sm = round(r×2/3)`, `radius_lg = round(r×5/3)`; e.g., radius 8 → 5/8/13) rather than mixing arbitrary per-component radii. Keep pills at 9999px and media/rich cards at the top of the scale.
- **Border thickness**: 1 logical px everywhere (CPUI snaps hairlines to at least one physical pixel); 2px only for the 2px progress fill minimum width, radio/toggle indicators, and the active nav indicator (3×15px bar). Dashed borders are reserved for drop targets (accent dashed card over a 6% accent wash); dotted/dashed borders are not used for ordinary cards.
- **Circle family**: avatars, presence dots (6–16px), folder shared marks (10px), switch knobs (16px), radio dots and badge pills use the radius that yields exact circles where appropriate (9999px or size/2). Icons/buttons are square with the control radius (6px), not circles, except status dots and small close affordances where circular is conventional (toast close 18px circle, badge close, avatar overflow bubble).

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

### Applying motion to new interactions (decision guide)

Use this table when you add a new interaction; match the job to a motion token, not to taste:

| If the interaction is… | Motion | Duration / curve | Notes |
|---|---|---|---|
| Hover, press, focus, selection, toggle, checkbox, switch, slider thumb | **state-change** / feedback | 140ms ease-out (`motion.state-change`) | Animate colour/alpha/small transforms, never layout size. Focus ring fades with the same timing. |
| Popup, menu, popover, tooltip, hover card, toast enter/exit | **popup** | 140ms ease-out for fade/slide; toast/dialog reveals use 233ms | Fade (+ ≤5% scale or 8px slide for dialogs/popovers). No bouncy overshoot. |
| Page switch, tab/section reveal, dialog/drawer/sheet/toast reveal, collapsible | **page-reveal** / reveal | 233ms ease-out (`REVEAL = 5/3 × 140ms`) | Page changes fade opacity 0.55→1.0 in place (no slide); dialogs rise 8px while fading; drawers/sheets slide from their edge. Content stays visible during the first frame (no white flash). |
| Sidebar/rail collapse or resize | **sidebar-expand** | 180ms ease-out | Animate width; fade labels in late (threshold ~55% expansion, opacity from 45%→90% of expansion). Keep content clipped. |
| Loading indicator | spinner (1 turn/s) / logo wave 1.25s / skeleton pulse 2s | theme-gated; pause when unfocused; static when motion = 0 | Never block interaction; never loop decorative motion on idle content. |
| Progress bar determinate / indeterminate | 140ms easing for value; 1.5s sweep for unknown length | | A known fraction eases; unknown uses the 40%-wide sweep. |
| Image/media appears after load | **card-media-fade** | 140ms ease-out opacity 0→1 | Keep the frame/skeleton until loaded; don't pop layout. |
| Drag/move/reorder | follow the pointer 1:1; release settles quickly (≤233ms) | | Provide keyboard alternatives; don't animate layout during drag. |
| Command palette open/close | popup fade 140ms + focus in input | | Scrim fades with it; list scrolls selection into view; Escape closes immediately. |

**Rules of thumb**: (1) Animate **opacity/colour/transform** where possible; width/height animation is reserved for the rail, collapsible sections, progress and window splitter (and must clip children). (2) Small/local changes are faster than structural ones; distance-proportional duration is fine for tweens but don't exceed ~250ms for UI. (3) No looping motion except loading; no scroll-linked animation; no entrance animation for every list row; no springs/bounces in the working UI. (4) Honour `motion = 0` / reduced-motion by snapping state with no fade/transition (functional state changes remain). (5) Pause loading/animations when the window is unfocused or minimized, and skip animations when rendering static background snapshots. (6) If you add a motion token, name it by purpose (state-change, surface-enter/exit, reveal) and document duration + easing + what it animates.

### Motion & reduced-motion baseline

Setting the theme motion to 0 (or respecting `prefers-reduced-motion` on the web) must disable every transition, page reveal fade, skeleton pulse, spinner rotation (keep a static spinner/placeholder), progress sweep (keep a mid-position bar) and logo wave (keep the static logo), while layout and state logic stay unchanged. Never rely on animation alone to convey state; always pair it with a text/icon/colour change. Avoid parallax, auto-playing video, flashing, and anything exceeding three flashes per second.

---
## Voice & Content Strategy

Interface copy is part of the design system: inconsistent tense, capitalization, or terminology degrades cohesion as visibly as inconsistent spacing. The Quiet Desktop voice is **calm, precise, low-key, second-person** — a considerate desktop tool, never a marketing page. Copy should make a dense tool feel predictable and kind: actions name outcomes, states always have a sentence, errors say what to do next, and local-first privacy is stated plainly when relevant.

The reference app keeps all strings in Fluent files (`crates/resonitex/locales/<locale>/main.ftl`) with English as source/fallback and complete 简体中文 (`zh-CN`) and 日本語 (`ja`) translations; switching language applies immediately to chrome, dates, relative times, plurals, validation/network errors, and re-localizes stored activity entries. The CPUI framework locale is set in step so framework-supplied strings (cut/copy/paste, dialog defaults, "Copied", calendar months, pagination) match. For your own project, any message-catalog system with named keys, interpolation variables, plural support and locale fallback works — see *Localization rules* below for the requirements the language imposes on your stack.

### Voice attributes and tuning for your product

- **Three core attributes:** **calm** (no urgency unless real, no exclamation marks, no emoji, no slang), **plain-spoken** (short sentences, concrete nouns/verbs, no marketing hype), **reassuring** (privacy/local-data facts stated calmly; errors and limits explained without blame). "Please" and "sorry" are unnecessary; clarity does the politeness.
- **Second person, direct address:** "your inventory", "you are up to date", "Check your connection and try again." **Actions are imperative verb phrases naming the outcome:** "Save profile", "Copy session link", "Create folder", "Send test notification", "Clear history".
- **Personality spectrum** (tune within the language rather than abandoning it): *warmer / friendlier* → allow contractions and a light human touch in empty states and success messages ("You're all caught up."), keep buttons and errors crisp; *more technical / developer-focused* → favour precise nouns, include identifiers/values in errors, keep helper text terse; *more formal / enterprise* → avoid contractions, use full sentences in descriptions, keep sentence case and the same state structure; *playful consumer* → add brand voice in headlines/illustrations, but keep controls, errors and destructive dialogs plain. In all cases: no ambiguity in buttons, no blame, no "oops"/"whoops", no fake urgency ("Hurry!"), no hidden consequences.
- **Honesty about limits and state:** errors name what failed and the next step ("Could not reach Resonite. Check your connection and try again."), disabled actions explain why when the user could otherwise try them ("Type the confirmation phrase to delete.", "Wait for the running copy to finish."), unsupported content says so plainly ("Unsupported message"), destructive actions state scope and irreversibility ("This folder and everything inside it will be deleted.", "This cannot be undone."), and privacy/local facts are stated in one calm sentence ("Notes stay on this device.").
- **No filler and no vagueness:** labels like "OK"/"Submit"/"Confirm" lose to verbs that name the outcome; a button and the dialog title it opens should not repeat the same phrase awkwardly (title states the subject, button states the action). One term per concept everywhere (see §Building your glossary).

### Microcopy formulas (reusable)

Use these templates as starting points for any app; fill slots with your domain nouns and keep the punctuation/casing conventions.

| UI slot | Formula | Examples (reference / generic) | Avoid |
|---|---|---|---|
| **Page / dialog title** | Noun phrase, sentence case (dialog = the action/subject) | "Messages", "New folder", "Remove contact" | "Welcome to the…", trailing punctuation, ALL CAPS |
| **Section label** | 1–3 word uppercase noun spoken through `section_label` (localized, then uppercased) | "COLOR THEME", "TAGS", "PRIVATE NOTE", "DETAILS" | Full sentences, decorative eyebrows, repeated hierarchy |
| **Button label** | Verb + object, sentence case, ≤3 words when possible; matches the resulting action | "Create folder", "Copy link", "Sign in", "Send test notification" | "OK", "Submit", "Yes/No", long explanations |
| **Destructive button** | Specific verb (not "Yes"): "Delete", "Remove contact", "Uninstall", "Clear history"; confirm equals the action; Cancel is an outline/quiet sibling | "Remove" / "Clear history" / "Uninstall" | "Delete it!", "Confirm", red primary for non-destructive |
| **Placeholder** | Short instruction or example, no trailing period, not a substitute for a label | "Search conversations and messages", "Auto or lnl-nat://…", "Add a tag" | "Enter text here", "Type something…" without meaning |
| **Helper text** | One sentence explaining the effect, scope or storage; muted 11px under label/control | "Changes apply immediately.", "Leave empty to keep the current data path." | Repeating the label; multi-paragraph essays |
| **Empty state** | Title = short state ("No X yet" / "No X found" / "Select an X"); body = one sentence saying what belongs here and/or how to start; optional primary/secondary action; optional 40px icon tile | "This folder is empty" / "Upload a file, create a folder, or select something else."; "No worlds found" / "Try another category, clear the search, or refresh the list." | Blank pane, lorem ipsum, giant illustration with no guidance, blaming user |
| **Loading state** | Title "Loading X" (or "Checking…"/"Signing in…") + short body "Fetching/Preparing/Querying …"; spinner/logomark/skeleton; keep old content visible while refreshing | "Loading inventory" / "Fetching records from Resonite."; "Signing in…" | Bare spinner with no context on full-page waits; indefinite progress without message |
| **Error message** | "Could not <action>." + cause (humanized, include status/help) + next step ("Try again." / "Check your connection."). Inline under fields for validation; toast/alert for transient/global. | "Could not reach Resonite. Check your connection and try again."; "Could not save your profile."; "Incorrect username or password." | Raw stack traces/HTTP codes as the only text, "Error!", blaming user, no recovery |
| **Success / toast** | Short past-tense sentence + period; object-specific detail. 4s toast, optional action | "Note saved.", "Item deleted.", "Record link copied.", "Switched to @mori" | "Success!", long paragraphs, modal for every success |
| **Permission / disabled reason** | One sentence describing what is needed; expose via tooltip + aria-description on focusable-disabled button | "Type the confirmation phrase to delete.", "Wait for the running copy to finish." | Silent disabled button with no explanation |
| **Confirmation** | Title states the object/action; body states scope + irreversibility; buttons = Cancel + specific verb; destructive focus starts on Cancel | "Remove contact" / "Remove {name} from your Resonite contacts?" / "Remove" | Vague "Are you sure?"; default focus on destructive action |
| **Tooltip / accessible label** | Action verb phrase or noun, no period; identical to the control's accessible name for icon-only buttons | "Pin", "Unpin", "Previous match", "Close search", "Show password" | "Click here"; hiding label only in tooltip without aria |
| **Tabs / segments / filters** | Short noun or noun phrase, sentence case, no punctuation; active state visible | "Feed"/"Events"; "All mods"/"Installed"/"Updates"; "System"/"Light"/"Dark" | Verb phrases for navigation views; underscores |
| **Status / badge** | Short noun/adjective, uppercase only for designated tokens; pair colour with text | "Installed", "Update available", "Unread", "DEMO", "SESSION INVITE" | Sentences, emoji, colour-only badges |
| **Relative time** | "just now", "N minutes ago" with locale plurals; absolute time in tooltip/detail | "3 minutes ago", "Yesterday", "22:34" | "3m ago" in prose (compact only in dense tables if locale allows); raw timestamps everywhere |
| **Notification** | Title = event/subject (short); body = one sentence with the actionable context; clicking opens the item | "New message" / "…"; "Update available" / "Resonitex {version} is available." | Notifications without identity/context; repeating every keystroke |
| **Onboarding / intro** | One short paragraph of value + 2–4 feature bullets with icons; no hype | "Chat with friends, keep notes, browse your inventory…" | Long tours, modal carousels, blocking first-run marketing |

### Building your glossary

Every app should have a short glossary of its own domain nouns, written down once and used by designers, engineers and translators: **term → definition → allowed variants → do-not-use synonyms**. The reference's table below shows the shape. Rules: pick one word per concept (e.g., "Messages" not "Chats" in the UI even if the code calls it chats); distinguish product nouns from generic platform nouns ("Resonitex" vs "Resonite"); decide capitalisation for product names; list old terms and forbidden synonyms so migration copy and translators stay consistent; review the glossary alongside the string catalog. Add a short context note for each string in your catalog when the meaning is not obvious to a translator (the Fluent files use section comments and self-explanatory keys).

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

### Reference terminology (Resonitex example)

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

Components are where the system becomes buildable. This chapter defines a **component contract** (what every interactive element must look like and how it must behave), the **selection rules** (which component to use for a job), the **composition recipes** (how atoms combine into page parts), and then the **detailed default anatomy/tokens** for every atom and domain component used by the reference app.

The reference implementation builds on **CPUI 0.5 native widgets** wherever possible (`ui.button`, `ui.text_input`, `ui.select`, `ui.segmented`, `ui.sidebar_item`, `ui.list`, `ui.breadcrumb`, `ui.description_list`, `ui.empty`, `ui.separator`, `ui.skeleton`, `ui.dialog`, `ui.alert_dialog`, `ui.popconfirm`, `ui.dropdown_menu`, `ui.context_menu`, `ui.toast`, `ui.tooltip`, `ui.hover_card`, `ui.progress`, `ui.slider`, `ui.switch`), styled by the tokens in `Colors`, `Typography`, `Shapes` and `Motion`. Its theme overrides CPUI's defaults: `font_size = 13.0` (so `font_size_sm = 11`, `font_size_heading = 17`, `font_size_title = 22`), `radius_sm = 4`, `radius = 6`, `radius_lg = 10`, `control_height_sm = 28`, `control_height = 32`, `control_height_lg = 36`, `row_height = 32`, `spacing = 7`, `motion = 0.14`, all `motion_effects` on, `disabled_opacity = 0.5`. The specs below describe rendered results with those overrides (a "CPUI default" note means already adjusted). **If you are on CPUI, reuse these overrides and the widget catalogue chapter; on another toolkit, use the anatomy/states here as the contract and map each atom to your closest native control** (keep native focus/keyboard behaviour, then layer the token styles).

### Component contract (applies to every atom, new or existing)

1. **Anatomy**: a component = surface/frame (background + 1px border or none) → content (text/icon/media) → affordance (hit target, focus ring, hover/pressed state) → feedback (tooltip, error, loading, selection). Border 1px, radius from Shapes, height from the size scale unless it is a data row/card.
2. **Token-only styling**: every colour/size/radius/gap comes from theme tokens (`{colors.*}`, `{typography.*}`, `{rounded.*}`, `{spacing.*}`, `{motion.*}`). A new component must still make sense in all 27 themes/any custom palette and in light/dark. No hex literals in component code; if you truly need a derived tint, compute it from palette roles with the documented mix/contrast helpers.
3. **State matrix**: every interactive component defines Normal, Hover, Pressed (active), Focus-visible, Disabled, and (where relevant) Selected/Checked/Indeterminate, Loading, Invalid/Error, Read-only, Empty, and **Disabled-with-reason**. States are never conveyed by colour alone; focus ring is always present for keyboard focus; disabled dims to 0.5 and removes pointer/keyboard activation.
4. **Size scale**: Small 28px / Medium 32px / Large 36px control height (Compact theme ×0.875); horizontal padding 10/14/18px for buttons (inputs 10px, selects 12px, menus 8px row inset); fonts 11/13/14px; icons size = font+2px (13/15/16px) unless explicitly sized (status dots 6px, avatar 28–62px, placeholder icons 22–30px). Touch variants use 40px controls and 44px targets.
5. **Labelling & accessibility**: visible text or accessible name (icon-only buttons carry a tooltip equal to their accessible name — never silently unlabeled); inputs have labels/aria-labels, placeholder is supplementary; invalid fields use Field error + danger border/ring; controls expose roles/states/values (button, checkbox, switch, radio/segmented, tab, slider, combobox/listbox/option, menu/menuitem, dialog, tooltip, progress, table/row/header/splitter, image alt, status live region).
6. **Keyboard**: Tab reaches every interactive control (except deliberately `tab_stop(false)` window controls and pointer-only list rows/cards); Space/Enter activate buttons/toggles/rows; arrows move within composites (menus, tabs, segmented, radio, sliders, tables, trees); Home/End jump; Escape closes/cancels the topmost overlay; Tab/Shift-Tab move out of composites; typing works in editable controls; shortcuts are shown/tooltipped where defined.
7. **Copy**: labels/placeholders/tooltips/states follow *Voice & Content Strategy* (sentence case, verb-led buttons, complete state sentences, no exclamation, "·" separators, ellipsis glyph for in-progress).
8. **Composition over fork**: build pages from the existing atoms and patterns; add a new component only when a genuinely new interaction/domain object appears, and follow the *Extending components* recipe at the end of this introduction. Never duplicate a base atom with different metrics "just for this page".

### Choosing the right component

| Need | Use | Not this | Why |
|---|---|---|---|
| Trigger an action | Button: **Primary** for the single main outcome; **Secondary** for neutral actions; **Outline** on surfaces / lower emphasis; **Ghost** for toolbars/icon-only/inline; **Danger** for destructive; **Link** for inline text actions | Styled text rows, fake buttons, two primaries fighting | Predictable affordance; one accent per screen |
| Navigate between pages | Rail nav item / sidebar item / breadcrumb link | Button (unless the action opens a dialog) | Navigation vs action semantics & roles |
| Choose one of 2–5 adjacent options (view/filter/mode) | Segmented control | Select dropdown, tabs | Visible options, one click, compact 28px |
| Switch between content panels | Tabs / sidebar list | Buttons toggling visibility without semantics | Standard TabList/Tab roles and arrow keys |
| Choose from many options | Select (short known list) / Combobox (filterable, multi-select with chips) | Radio group for >5; raw text input | Searchable, keyboard-friendly, consistent panel |
| Binary setting | Switch (rows in settings, on/off) or Checkbox (forms/lists/multi-select) | Segmented Yes/No | Switch = immediate effect; Checkbox = form submit or multi-choice |
| Choose one of 2–4 options in a form | Radio group | Select | Few options benefit from visibility |
| Pick from a continuous/numeric range | Slider (0–100% etc.) with value readout | Text input for percentages | Direct manipulation; keep text input for precise values if needed |
| Confirm a destructive or blocking action | AlertDialog (short, cannot dismiss by scrim) or Dialog (needs input/context) or Popconfirm (inline, lightweight near trigger) | Toast (non-blocking!) or browser confirm | Must block and be explicit; danger focus on Cancel |
| Show transient success/failure | Toast (success/info/danger, bottom-right, 4s, optional action) | Modal dialog, inline banner for every event | Non-blocking feedback |
| Show a persistent contextual message inside a form/page | Alert (inline tone-tinted banner with icon, optional title + close) | Toast | Belongs in layout flow; readable across time |
| No data / no selection / no results | Empty state (`ui.empty`: 40px tile icon optional, title 17px, one-sentence description, optional actions) | Blank panel, small hint text only | Guides next step and keeps layout intentional |
| Content loading (full pane) | Spinner/logo + title + description (large pane) or skeleton in place of media/cards; keep existing data visible while refreshing | Blank flicker, full-screen spinner over known layout | Preserves layout/context, reduces perceived wait |
| Small inline progress | Progress bar (6px, determinate or indeterminate sweep), spinner (16–18px) | Blocking modal | Inline, calm |
| List of text items | Virtual list rows (64px two-line rows for avatars+titles+previews; 32px rows for dense uniform lists) | Card grid for text-only data | Density and scanability |
| Comparable structured records | Table (sortable headers, aligned columns, row selection, striped/hover, resize) | Card grid when ≥3 comparable columns | Scanning/sorting across fields |
| Visual/browsable objects | Card grid (media 16:9 frame, title, meta, optional badges; min card 180–220px; gap 12) | Table for images/thumbnails | Visual-first browsing |
| Contextual secondary info / actions | Dropdown menu (button trigger), Context menu (right-click), Hover card (identity preview), Tooltip (short hint), Popover (rich content anchored) | Permanent sidebar for everything; modal | Lightweight progressive disclosure |
| Switch views of a large page | Settings-style sidebar list + content pane; or rail + list + main | Top tabs if >5 areas | Scales without crowding the header |
| Quick jump anywhere | Command palette overlay (Mod+K): search input + grouped results + key hints | Search bar per page only | Keyboard-first navigation |
| Edit free text | TextInput (single-line, unframed inside a composer card where appropriate), Textarea (multi-line, rows/max_rows), Field wrapper for label/help/error | Bare input with placeholder only | Accessible labelling & validation |

### Composition recipes

These are the reusable "how to arrange atoms" recipes behind every page. Use them for your own screens; reference screens show them in filled form.

- **Page header (large)**: pane top padding px 16–18, pt 12–14, pb 8–10; row/column: title 20–21px semibold (max 24 for auth) + optional subtitle 11–12.2px muted; right side: 32px ghost icon buttons (Refresh, Add, more) or Small text buttons, wrap with gap 8. Search/filter row below if needed. Related list-pane header uses 18px semibold title + 11px muted context, and its primary action is a 32px ghost icon button on the right.
- **Toolbar / filter bar**: row wrap gap 6–8, items centre, inside the header block or pinned under the title: search input (fills, min-width 180–240, max ~396 when beside other controls), Small segmented filter(s), Small select (often 180–240px wide), checkbox/switch toggles, ghost Small Refresh. Every control passes keyboard and has a label; filters apply immediately (or via explicit Search for server-side search) with counts/empty states reflecting the filter.
- **Two-line list row** (people/conversations/threads): min-height 60–64px, px 8–10, gap 10, radius 10; leading 36px avatar/icon with optional 10.8px presence dot (2px ring); middle column gap 2: line 1 title 13.4px medium truncate + optional pin icon / inline meta; line 2 preview 11.8px muted single-line truncate (slightly brighter when unread); trailing meta column/time 10.5px muted tabular + warning badge unread count/min(99) or status pill. Hover = muted fill; selected = accent 13% tint (hover 20%, pressed 26%); no dividers. Rows are focusable if the app is list-driven, otherwise pair with a hover card for identity.
- **Dense uniform row** (mods/activity/logs/settings rows): min-height 32–76px depending on content, px 8–10, gap 8–10, radius 8; leading 12–22px icon/avatar or 6px status dot; title 11–13px medium + optional inline badge; description/meta 10.5–12px muted (clamped/truncated); trailing actions are Small buttons (Install/Update/Uninstall, Open folder) or overflow menu; hover muted, selected accent 10% tint, pressed secondary.
- **Inspector/detail panel**: fixed width 300–390px pane, scroll inside; top row px 8–16 with label "Details" 13px medium + spacer + ghost icon close × (tooltip "Close"/"Cancel"); body column padding 14–16 gap 10–12; title 20–22px semibold; meta line 11–12px muted; Small action row (primary first, secondary/outline next, wrapping gap 6–8); sections separated by 1px rules with uppercase 11.5px labels; metadata via `ui.description_list()` (label muted medium 13px, value foreground 13px; or compact custom rows 11px muted label / 13px value when dense); long descriptions 11–12.2px muted (emphasis-only rich text if user prose), tags wrap of Neutral badges (first 10–24 shown), destructive action at the bottom separated.
- **Settings section**: `surface` card radius 10, padding 14, gap 10–12; each group headed by uppercase 11.5px semibold label + optional 11px muted description; rows are label 12.2px + description 10.5px muted on the left and the control at the right (switch, segmented, select 240px, small button); 1px separators between rows; full-width row hit target where the control is a switch; max content column 880px centered; settings navigation is a 188px pane of `sidebar_item`s with 15px icons and 13px labels, selected = muted fill + foreground.
- **Form / auth column**: pane or center column max 400–460px, px 30; heading (24px semibold) + subtitle 12.5px muted; fields stacked gap 14 (label 13px medium; input 32px; helper/error 11px); primary submit full-width or bottom-right; secondary/link actions below; optional saved-items block (uppercase label + full-width outline rows); errors inline under fields or as danger Alert above submit; busy state disables all controls with opacity 0.5 and spinner label.
- **Card grid**: container padding 14–18; virtualized rows; inner = available − 2×padding; columns = max(1, floor((inner+12)/(min_card+12))); gap 12; card = `surface` fill, 1px border, radius 12, padding 4, hover muted, pressed secondary, selected = surface mixed 7% accent + accent border; media 16:9 inner frame radius 8 border bg-background (image fade-in, skeleton while loading, 22–30px muted icon placeholder or red alert icon on failure); body px 6 pt 7 pb 6 gap 3: title 13px semibold truncate or clamp 2, owner/creator 10.5px muted, meta row 10.5px muted tabular + optional badges; no per-card shadows, no icon plate.
- **Data table**: frame padding 1, 1px border, radius 6; header 11px bold muted, row height 28–32 default, cells px 12 gap 12; sortable headers show 12px arrow (asc/desc/active vs hover), click cycles asc→desc→none; resizable handles 7px with accent glow, keyboard 16px steps; zebra rows via 50% muted or hover muted; selected row accent 14% tint; empty message centered muted using 3-row height; scrollbars auto with 14px gutter; folder groups may sort before files while keeping the chosen column order.
- **Tabs + content (feed/profile/etc.)**: segmented control Small (28px, 11px, muted track, sliding selected surface card 4px radius, 0.233s) for 2–5 peer views; filter segmented below/next to it; content scrolls independently; keep selected tab/filter persisted per page/account where useful; changing locale/time re-renders derived labels.
- **Status / dashboard grid**: max width 1140 centered px 18 py 14 gap 14; optional overall status card (p 16, radius 10, surface, border): 44px tinted circle icon + label 18px semibold in status colour + meta 11px muted tabular; row of stat cards (wrap gap 10; each Grow min 120, p 12, gap 8, radius 10, surface, border, label 11px muted, value 25.5px bold); sections in a two-column 3:2 grid gap 14 when ≥900px wide, stacking below; each section is a monotone column with uppercase label 11.5px + surface card (10px radius) containing rows (min-height 28–34, px 10, gap 8) with status dot 6px + name 12.2px + flexible bars (6–12px tall, radius 1–3, 1px gaps) or values 11px muted tabular; empty messages like "No incidents recorded."; long lists capped and sectioned.
- **Modal flows**: dialog/alert per *Dialogs*; body copy states scope; form fields autofocus first input; validation inline; footer right-aligned gap 8 with Cancel + one primary/danger; long-running jobs keep the dialog open with a progress bar + current stage label and disabled controls + tooltip reason; pressing Escape while running must not lose job visibility (reopen or keep progress visible).
- **Empty / loading / error panel**: centered in the available pane (fill); empty uses 40px muted icon tile (22px icon), 17px medium title, 11px muted description, optional action row; large loading uses 56px animated logo/mark + 17px bold title + 13px muted sentence; error uses `ui.empty(error)` + Retry Secondary button (32px); keep pane header/toolbar visible so the user can change filters or refresh.
- **Command palette / quick switcher**: full-window scrim (theme scrim) + panel width clamp(window−48, 320, 620), top clamp(12% height, 32px, 30% height), radius 12, surface, border, shadow; input row px 12 py 10 gap 8 with 15px search icon + input + key shortcut chip; separator; virtualized result list rows 42px, px 12, gap 8, icon 14px, title 13px truncate, subtitle 10.5px muted right-aligned, selected muted fill + accent icon; empty "No matching results"; footer key hints with kbd chips ↑ ↓ Enter Esc; groups order Pages, Settings, Favorites, Recent, Contacts (with query), Worlds; Enter runs, Esc closes, Up/Down wraps, click selects; result counts sensible caps.
- **Drop overlay**: full content-area overlay with accent 6% tint; centered card padding 14/20, gap 8, radius 12, surface fill, 1px dashed accent border, 16px paperclip accent icon + 12.2px medium "Drop files here to attach"; first supported file accepted; ignored when an overlay is already open.
- **Inline upload/progress strip**: row px 14 py 6 gap 10 inside the pane header area: stage label 10.5px accent tabular + linear progress bar (fill remaining; determinate or indeterminate) + optional Small Cancel; stages are named ("Reading file…", "Preparing record…", "Uploading asset N / M", "Saving record…"); failure toast + restore list; success toast + select new item.

### Extending components (and a spec template)

When a new domain object needs UI beyond the atoms, create a **domain component** instead of ad-hoc one-off layouts. Write it down with this template (you can add it to your own design doc and add a matching `components:` entry if it has canonical tokens):

```text
Component: <name> (plus state variants <name>-hover/-selected/-disabled if useful)
Purpose: <one sentence: what user job it serves>
When to use / not use: <conditions and nearest alternative>
Anatomy: <surface/frame, content slots, trailing/leading affordances, spacing/radius/size>
States: <normal, hover, pressed, focus, selected, disabled, loading, empty, error — describe changes>
Tokens: <which color/typography/rounded/spacing/motion tokens each slot uses; no raw hex>
Behaviour: <click/keyboard/drag/hover/double-click semantics, transitions, persistence>
Accessibility: <role, name source, description, state props, keyboard keys, focus behaviour>
Responsive: <compact width behaviour, truncation/wrap, minimum sizes>
Copy: <label/placeholder/tooltip/empty/error strings or keys>
Examples: <where it appears; reference to screenshot/code>
```

Rules for new components: (1) start from the closest atom/recipe and adjust through tokens, not by copying code with changed literals; (2) keep the 32px/28px/36px size family and 1px/4-6-8-10-12px radius family; (3) expose a single accessible role and keyboard model; (4) design its empty/loading/error/disabled states at the same time as the happy path; (5) add translations up front; (6) if it is a list-like or card-like object, reuse the row/card recipes and preserve the 6/12px rhythm; (7) add a snapshot or interaction test if your project has tests.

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
- **Progress** (`ui.progress(Option<f64>)`): bar height **6px**, rounded pill (`h/2`), track `muted`, fill `accent` (tone Danger → `danger`); `None` shows an indeterminate 40%-wide segment crossing in 1.5 s; known fractions ease over 0.14s. Used: status bar storage 72px wide (Danger tone when ≥90% full), settings migration progress, mods install progress, upload progress strip, and the collapsed task trigger (4px-high mini bar). **ProgressRing** (`ui.progress_ring`) is used at 20px on active task-drawer rows (a determinate arc with accent track, or a rotating 40% arc when `None`); recent history rows use 14px check/warning/Ban status icons. See Task drawer below.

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
- **Status bar**: 26px high, px 14, gap 7, text 11px muted tabular; dot 6px; separators "·"; username in foreground; 12px users icon; 72px storage bar (danger ≥90%); right-aligned task trigger (version with subtle chevron when idle; compact progress bar, percent and count while tasks are active).
- **Task drawer**: CPUI popover anchored above the status-bar trigger (`Side::Top`, `Align::End`, width 320, inner scroll max-height 272, panel surface/border/`radius_lg`/shadow 16·4, fade ~140ms); closes outside-click/Escape and restores focus. Sections: Active (46px min-height rows, 20px ProgressRing left, title/detail/percent, clickable destination, Cancel when supported; quiet empty state), Overview (main screen only; unread and online-friend links, storage row with 72px bar, update row only when a release is available, read-only connection warning only when abnormal), Recent (max 5, newest first, Clear; success check, failure warning with error detail, cancelled Ban, Retry for safe failures, Dismiss per row), and a 10.5px muted `Resonitex {version}` footer. Login screen shows Active/Recent/footer only and keeps rows non-navigating.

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

The previous chapters give defaults and recipes. This chapter sorts them into something you can hold in your head: **hard invariants**, **strong defaults**, and **common pitfalls**. When in doubt, favour legibility, calm and completeness over novelty; when your product genuinely needs something different, change it deliberately (document the deviation next to your tokens or in your fork of this file) rather than drifting one screen at a time.

### Invariants (treat as requirements)

- **Contrast and readability.** Body/label text must reach ≥4.5:1 against its actual background; large text ≥3:1; focus indicators ≥3:1 against adjacent colours. Use the theme's readability-adjusted tokens (`foreground`, `muted_foreground`, `accent`, `danger`, tone foregrounds) rather than raw palette guesses. Don't put white text on a light accent or rely on colour alone to convey state (always pair status colour with a label, icon, or count).
- **Keyboard and focus.** Every action must be reachable and operable from the keyboard (unless it is a deliberately pointer-only canvas/list interaction with a documented reason and alternative); keyboard focus must be visible as a 3px accent ring with the control's radius; dialogs/modals must trap focus and restore it on close; Escape closes/cancels the topmost overlay; icon-only controls must have an accessible name and matching tooltip.
- **State completeness.** Every list/grid/detail surface defines loading, empty and error states with human copy; every async action has a busy/loading state and a success/failure notification; disabled buttons that block a plausible action expose the reason on focus (tooltip + aria-description); destructive actions confirm (dialog, alert dialog, or popconfirm) and put initial focus on Cancel when the action is dangerous.
- **Token discipline.** Use theme/semantic tokens; never hard-code colours in views, never use raw palette greys for text, never mix light-group and dark-group tokens in one tree. If a value genuinely needs to be new, add it as a derived token (tint, tone, domain status) so it follows every theme/accent/appearance.
- **Theme and text-scale correctness.** Test every screen in dark + light (and at least one alternative palette if you ship themes) and at 125% text scale; content must not clip when text grows; radii/spacing stay fixed while type and control/row heights grow.
- **Reduced motion.** `motion = 0` / prefers-reduced-motion disables transitions, reveals, loading waves and sweeps; functional state changes still happen instantly. No essential information only in motion.
- **Layout skeleton.** Keep the 6px frame margins/pane gaps, 40px title bar / 26px status bar proportions (or the 26px status bar optional), 10px pane radius + 1px border, and the 12px maximum standard corner. Keep scroll ownership per pane; never allow horizontal page scroll; never nest a pane inside a pane with another pane border.
- **One primary action per context.** Use exactly one accent-filled primary button per screen/card/dialog region; everything else is Secondary/Outline/Ghost/Link. Destructive = Danger variant, never accent.
- **Copy integrity.** Localize everything in the catalog (same key set across locales; no concatenated translated fragments; plural/date/number formats through locale helpers); sentence case; complete sentences for state copy with terminal punctuation; no exclamation marks, emoji, placeholder lorem ipsum, or raw error dumps in UI.
- **Native behaviour preserved.** Do not re-implement text editing, selection, file pickers, window move/resize, or accessibility roles badly; style the native control with tokens instead. When you must build a custom control (splitter, palette, canvas), give it the role, keyboard keys, focus ring and labels specified in this document.

### Strong defaults (keep unless your product has a specific reason)

- **Flexoki neutral + single accent.** Start from the default palette and one accent hue; Neutral-first chrome; accent is scarce (active nav, focus, link, primary, selection). If you add a second brand colour, treat it as a domain/data colour, not a second interactive accent.
- **Flat panes, hairlines, no decorative shadow/gradient.** Depth = frame → background → surface → muted/secondary → accent-tinted selected; shadows only on floating layers; no glass blur, decorative gradients, big soft card shadows or drop-shadowed text in the workspace. (An illustrative onboarding/marketing surface may be richer, but the app's working screens stay quiet.)
- **Type ladder.** Titles 18–24px semibold, body 13.4px regular, small 12.2px, caption 11px, micro 10.5px, section labels 11.5px uppercase; three weights (400/500/600); no light/thin weights, no display serif/sci-fi faces; tabular numerals for data; ellipsis truncation for single-line rows.
- **Density.** 32px controls, 28px small, 36px large; 34/36px nav rows; 62–76px list rows; 12–14px card padding; 16–30px page padding; 6/8/10/12/14/16 rhythm; don't invent a new spacing value for every gap.
- **Shapes.** 4px small controls/tags, 6px buttons/inputs/menus, 8px inner media tiles, 10px panes/dialogs/popovers/toasts, 12px cards/message surfaces, full pills only; concentric inner radii (outer − padding); no mixed large-radius styles.
- **Motion.** 140ms ease-out feedback/popup, 233ms reveals, 180ms sidebar; functional only; no parallax/loops/entrance choreography in working screens; interface should feel instant.
- **Voice.** Calm, precise, second-person, sentence case, verb-led actions, "Could not …" errors with next step, paired title+body empty/loading states, "·" meta separators, 24h clock, binary units with a space.
- **Chrome.** Custom 40px title bar (panel toggle, page title 12.5px medium muted, window controls), 52↔184 rail with account block at top and Settings at the bottom, 26px status bar with dot/labels/username/friends/storage/version (optional if your app has no global status), 10px pane cards.
- **Component conventions.** Buttons never use 700 weight; inputs are 32px with an accent+ring focus; menus radius 6 padding 4 min 192; dialogs 512 / alert dialogs 420 / popconfirm 260; toasts 360px bottom-right 4s; empty states use the 40px tile + title + sentence pattern; icon buttons 28/32px squares with tooltips.

### Adaptable choices (make the system yours)

- **Palette and appearance**: keep Flexoki or ship your own 14-role palette (possibly one mode only); choose any of the accent hues (or add one following the 4.5:1 derivation); system/light/dark following the desktop is the default.
- **Typography**: substitute fonts that meet the selection rules (screen-optimised, Latin+CJK harmony, 400/500/600/700). For long-form reading surfaces, larger body sizes/line-height are fine.
- **Composition**: which archetypes you use, how many columns, whether the rail exists, window sizes/minimums, which panes are resizable, whether a status bar/command palette/tray/notifications exist, which shortcuts you define.
- **Density and touch**: Compact mode for data-dense tools; 40px/44px touch adaptations for tablet/touch; larger window paddings on big displays.
- **Domain components and colours**: add them with the recipe/template; derive hues/tones from the active palette; keep semantics and roles explicit.
- **Brand voice**: tune warmth/technicality/formality while keeping the microcopy formulas and state completeness.

### Do

- **Do start every screen from an archetype** (list-detail, three-pane, settings, grid+inspector, dashboard, feed, auth, overlay) and adapt its measurements, rather than inventing a new structure per page.
- **Do use native widgets styled with tokens** (buttons, fields, selects, comboboxes, segmented controls, switches, sliders, virtualized lists, breadcrumbs, description lists, dialogs, popconfirms, menus, toasts, tooltips, hover cards, progress, tables). Compose; don't fork.
- **Do make the main action obvious**: one primary button per region; the rest Secondary/Outline/Ghost/Link; destructive always Danger and always confirmed.
- **Do give every item a hover + selected + focus state** where interactive: muted hover, neutral muted or accent-tint (10–13%) selected, 3px accent focus ring; rows/cards are pointer-friendly with ≥28px targets and wrap gracefully.
- **Do show identity and state clearly**: avatars with presence dots + text labels, badges with counts (min 99) or status words, badges paired with tooltips, disabled-with-reason patterns.
- **Do keep status and feedback near the action**: inline field errors under fields, danger Alerts for form-level errors, toasts for transient results/errors, Retry in context, progress strips in the page header of the domain being processed.
- **Do design the state set up front** (loading, empty, filtered-empty, error, offline/demo, read-only, permission-denied, busy, success, destructive confirmation) and wire each to real copy before building the happy path.
- **Do prefer inline expansion/overlays to page jumps** for small tasks: dialogs for short forms, popovers/popconfirms for inline confirm/selection, hover cards for previews, command palette for navigation.
- **Do honour the local-first tone**: state plainly when data stays local; don't send analytics/telemetry silently; if the app is a client for a service, make offline/read-only/demo states visible and honest.
- **Do use the reference chapter as a lookup**: when unsure about a metric, state, or copy pattern, find the analogous Resonitex screen and copy the approach (not necessarily the content).

### Don't

- **Don't add a second primary/accent or use accent for decoration/backgrounds/headings.** Accent marks interactivity/selection; semantic colours mark semantics; everything else stays neutral.
- **Don't use raw colour literals in views, pure black/white for large surfaces, or saturated coloured cards as decoration.** Derive tints from palette roles; keep backgrounds quiet.
- **Don't add gradients, glass/blur, neon glows, large shadows, textured backgrounds, or drop-shadowed text in the working UI.** Floating layers get the theme shadow only.
- **Don't make every corner rounded-differently or pill-shaped.** Use the radius scale; 9999px is for badges/tags/avatars/dots, not buttons/cards; inner radius = outer − padding.
- **Don't cram type sizes or weights.** No 700+ body/buttons, no light/thin weights, no sizes below 10.5px, no arbitrary 15.7px; use the ladder; don't wrap single-line rows or truncate multi-line paragraphs without a reason.
- **Don't disable without a reason, fail silently, or show a bare spinner on a full page.** Every wait >~300ms needs a labelled loading state; empty panes need a title+sentence; failed actions need an error + next step.
- **Don't use modals for transient feedback, and don't use toasts for things that require action.** Use toast for "done/failed, FYI", Alert for persistent inline context, Dialog/AlertDialog/Popconfirm for decisions; never open two modals at once.
- **Don't hide core actions behind hover alone or remove keyboard focus rings.** Hover affordances need right-click/keyboard equivalents or a persistent button; never set `outline: none`/remove the focus ring without replacing it.
- **Don't animate for decoration, hijack scrolling, bounce, loop idle elements, or block on long animations.** Follow motion tokens; reduced motion must snap.
- **Don't rename domain terms casually or write marketing/hype copy in the app** ("Supercharge!", "Oops!", "Please wait…" vague states). Pick one term per concept; errors say what failed; empty states guide.
- **Don't let user-generated content restyle the app chrome.** Strip formatting in names/chrome; sanitize emphasis/colour/size in user prose and messages per the Rich Text policy; never inject raw markup/HTML.
- **Don't break the layout skeleton for a single page.** No enclosing cards around the title bar, no second pane border, no full-page horizontal scrolling, no mixed 6/12px gaps, no arbitrary visual density; if the page needs a different structure, define it as a new archetype variant and update this document.

### Common mistakes checklist

1. A second accent colour creeping in via links, focus, or badges (check all interactive states use the same `accent` token).
2. Muted text that fails contrast because it bypasses `muted_foreground`/uses palette grey directly; icon-only buttons without tooltips.
3. Pages with empty/error states missing, or spinners with no label, or Retry not wired.
4. Selected state indistinguishable from hover (use accent tint/border, not just darker grey).
5. Dialog buttons: two primaries, destructive action focused by default, Escape destroys data without confirmation, running progress closes on Escape.
6. Copy: mixed sentence/title case; "OK/Submit"; exclamation marks; "No data" with no guidance; unlocalized dates or concatenated translated strings.
7. Layout: rail/list/inspector not collapsing before the main content squishes; toolbar not wrapping at 125% text scale; content clipped at the bottom instead of scrolling inside panes; separate scrollbars on every nested container.
8. Forgetting the reference-specific bits when cloning Resonitex: the unified 12px chat bubble radius, the 27-theme catalogue if you keep theming, the file-dialog filter labels, tray labels and notification copy are all localized too.
9. Light mode checked only once: hover/secondary/selected tints, disabled opacity, focus ring and borders all need verification; contrast floors are computed against background/frame/surface.
10. Icon/asset drift: mixing icon sets/stroke weights, coloured icons where monochrome is required, missing empty-state icon tiles, wrong icon sizes (should be 12–18 inline, 22 tiles, 28–36 placeholders).

### How to record deviations

If your app must depart from a strong default, write it down in your project's own `DESIGN.md` (a short "Local deviations" section near the end works): what changed, why (brand/product constraint), scope (one screen vs global), and what stayed the same. Update the tokens/components entries if the change is global; if it is one screen, note the exception inline in code comments and mention it in the PR. The goal is that a new contributor or agent can still predict the system from the document.

---


## Using This System in a New Project

This is the practical adoption guide. It assumes you have this document and a new or existing app to build with it. Following steps 1–9 in order produces a project that looks native to the system and still feels like your product. None of it requires the Resonitex codebase; the CPUI snippets are shortcuts if you happen to use CPUI 0.5 (Rust), and the **Platform Mapping** section covers web/other toolkits.

### 1. Decide the fit and tune the personality

Before picking colours, write one sentence for your app in the same shape as the system's: *"A quiet desktop tool for <audience> to <job>, with <feeling>."* Then set the few levers that shift personality while keeping the system recognisable:

| Lever | Default ("quiet utility") | Warmer / consumer | Technical / developer | Reading / content |
|---|---|---|---|---|
| Palette | Flexoki dark/light | Flexoki or Rosé Pine / Nord | Tokyo Night / One Dark Pro / Catppuccin | Flexoki / Rosé Pine Dawn light |
| Accent | Purple | Cyan / Orange / Green | Green / Cyan / Red | Purple / Cyan |
| Radius scale | 4/6/10/12 | optionally softer (+2px across scale) | keep or slightly tighter | keep |
| Fonts | Sarasa UI SC (or Inter + Noto Sans CJK) | friendly humanist sans + mono | UI sans + prominent mono | readable sans (or serif for reading pane only) |
| Density | comfortable | comfortable / airy (40px controls on touch) | compact optional (Theme::compact) | comfortable; larger reading text |
| Status bar | yes (global status) | optional | yes (build/branch/status) | optional |
| Illustrations | none; icon-tile empty states | light spot illustrations allowed in empty/onboarding | none | book/cover art in content cards |
| Motion | default tokens | default + slightly longer page fades (≤300ms) | default, snappier | default |

Write your choices into your project's own "local deviations" note. Everything not listed here stays at the system defaults.

### 2. Bootstrap

**If you are using CPUI 0.5 (Rust, the reference stack):**

1. Add dependencies: `cpui = "0.5"` (features `jpeg`, `webp`, `i18n` as needed), `cpui-desktop = "0.5"` for single-instance/tray, `cpui-test = "0.5"` in dev. Set `[profile.dev.package."*"] opt-level = 2` so debug builds animate smoothly.
2. Construct the window with `Options::new("YourApp")`: `.size(w, h)`, `.min_size(min_w, min_h)`, `.centered()`, `.app_id("com.yourco.yourapp")`, `.font(FontSpec::Name(ui_font))`, `.mono_font(FontSpec::Name(mono_font))`, `.themes(light, dark)` (two `cpui::Theme` values built from your palette/accent like `theme::build_theme`), `.appearance(Appearance::System)`, `.decorations(!system_decorations)`, `.pause_loading_when_unfocused(true)`, and a `Keymap` for your app commands.
3. Port the `theme` module from the reference: 14-role `Palette` (dark/light), the palette you chose, an `Accent` enum for the six hues, `build_theme()` doing the readability adjustments and setting `font_size`, radii, control heights, `row_height`, `spacing`, `motion`; then set `ui.set_themes(light, dark)` and `ui.set_appearance(...)` whenever the user changes theme/accent/appearance. Copy the helpers from *Theme Catalogue & Custom Themes* (or keep the whole `theme.rs` and trim palettes).
4. Implement the shared helpers from *Components*: `pane_style`, `pane_frame_style`, `surface_card_style`, `section_label`, `icon_button`, `card_shell`, `card_media_state`, `avatar_cache`/presence dot, `splitter` canvas, dialog manager, toast bridge, loading logo (optional; any 56px loading mark works).
5. Build the shell (step 4 below) and your first page from an archetype (step 5). Add `cpui-test` harness tests as you go for keyboard/accessible names.


**Minimal CPUI theme + shell scaffold (self-contained).** The reference `theme.rs` is not required: this is the essence you can paste into your project and extend.

```rust
use cpui::{Appearance, BaseColor, Color, Theme};

#[derive(Clone, Copy)]
struct Palette {
    background: u32, surface: u32, muted: u32, border: u32, border_strong: u32,
    foreground: u32, muted_foreground: u32,
    red: u32, orange: u32, yellow: u32, green: u32, cyan: u32, blue: u32, purple: u32,
}
// Values from the Colors table (hex, no #). Only background + foreground are strictly needed.
const FLEXOKI_DARK: Palette = Palette {
    background: 0x1c1b1a, surface: 0x282726, muted: 0x343331, border: 0x343331,
    border_strong: 0x403e3c, foreground: 0xcecdc3, muted_foreground: 0x878580,
    red: 0xd14d41, orange: 0xda702c, yellow: 0xd0a215, green: 0x879a39,
    cyan: 0x3aa99f, blue: 0x4385be, purple: 0x8b7ec8,
};
const FLEXOKI_LIGHT: Palette = Palette {
    background: 0xfffcf0, surface: 0xf2f0e5, muted: 0xe6e4d9, border: 0xdad8ce,
    border_strong: 0xb7b5ac, foreground: 0x100f0f, muted_foreground: 0x6f6e69,
    red: 0xaf3029, orange: 0xbc5215, yellow: 0xad8301, green: 0x66800b,
    cyan: 0x24837b, blue: 0x205ea6, purple: 0x5e409d,
};

fn mix_hex(a: u32, b: u32, t: f32) -> u32 {
    let m = |s: u32| (((a >> s) & 255) as f32 + (((b >> s) & 255) as f32 - ((a >> s) & 255) as f32) * t).round() as u32;
    (m(16) << 16) | (m(8) << 8) | m(0)
}
fn luminance(h: u32) -> f32 {
    let ch = |s: u32| { let v = ((h >> s) & 255) as f32 / 255.0; if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) } };
    0.2126 * ch(16) + 0.7152 * ch(8) + 0.0722 * ch(0)
}
fn contrast(a: u32, b: u32) -> f32 { let (la, lb) = (luminance(a), luminance(b)); (la.max(lb) + 0.05) / (la.min(lb) + 0.05) }
// Push fg toward white (dark bg) / black (light bg) until >= 4.5:1 against every reference surface.
fn readable_on(fg: u32, bg: u32, refs: &[u32]) -> u32 {
    let worst = |c: u32| refs.iter().fold(f32::INFINITY, |w, r| w.min(contrast(c, *r)));
    if worst(fg) >= 4.5 { return fg; }
    let target = if luminance(bg) < 0.5 { 0xffffff } else { 0x000000 };
    for step in 1..=32 { let c = mix_hex(fg, target, step as f32 / 32.0); if worst(c) >= 4.5 { return c; } }
    fg
}
fn frame_hex(p: &Palette, dark: bool) -> u32 {
    if dark { mix_hex(p.background, 0, 0.35) } else { mix_hex(p.background, p.foreground, 0.08) }
}

// Build a CPUI Theme from a palette + one accent hue (values match the reference theme).
fn build_theme(p: &Palette, accent_hex: u32, dark: bool) -> Theme {
    let frame = frame_hex(p, dark);
    let refs = [p.background, frame, p.surface];
    let accent = Color::hex(readable_on(accent_hex, p.background, &refs));
    let base = if dark { Theme::dark() } else { Theme::light() };
    let mut t = base.with_base_color(BaseColor::Zinc).with_accent(accent)
        .with_font_size(13.0).with_radius(6.0);
    t.background = Color::hex(p.background);
    t.surface = Color::hex(p.surface);
    t.muted = Color::hex(p.muted);
    t.foreground = Color::hex(p.foreground);
    t.muted_foreground = Color::hex(readable_on(p.muted_foreground, p.background, &refs));
    t.border = Color::hex(p.border);
    t.border_strong = Color::hex(p.border_strong);
    t.accent = accent;
    t.secondary = Color::hex(p.muted);
    t.secondary_foreground = Color::hex(p.foreground);
    let danger = readable_on(p.red, p.background, &refs);
    t.danger = Color::hex(danger);
    t.danger_hover = Color::hex(mix_hex(danger, if dark { 0xffffff } else { 0 }, 0.16));
    t.danger_active = Color::hex(mix_hex(danger, 0, 0.16));
    t.danger_foreground = Color::hex(if luminance(danger) > 0.45 { 0 } else { 0xffffff });
    t.success = Color::hex(p.green);
    t.success_foreground = Color::hex(if luminance(p.green) > 0.45 { 0 } else { 0xffffff });
    t.warning = Color::hex(p.orange);
    t.warning_foreground = Color::hex(if luminance(p.orange) > 0.45 { 0 } else { 0xffffff });
    t.ring = accent;
    t.shadow = Color::hex(0).alpha(if dark { 0.65 } else { 0.12 });
    t.scrim = Color::hex(0).alpha(if dark { 0.68 } else { 0.32 });
    t.tooltip = Color::hex(if dark { mix_hex(p.surface, p.foreground, 0.12) } else { p.foreground });
    t.tooltip_foreground = Color::hex(if dark { p.foreground } else { p.background });
    t.selection = accent.alpha(if dark { 0.24 } else { 0.22 });
    t.radius_sm = 4.0; t.radius = 6.0; t.radius_lg = 10.0;
    t.control_height_sm = 28.0; t.control_height = 32.0; t.control_height_lg = 36.0;
    t.row_height = 32.0; t.spacing = 7.0; t.motion = 0.14;
    t
}
pub fn cpui_themes(accent: u32) -> (Theme, Theme) {
    (build_theme(&FLEXOKI_LIGHT, accent, false), build_theme(&FLEXOKI_DARK, accent, true))
}
```

**Shell skeleton** (verified CPUI 0.5 style chains; put in your `App::ui`):

```rust
let t = ui.theme();
ui.container(cpui::Style::column().fill().bg(t.background)).children(|ui| {
    // main row above an optional 26px status bar
    ui.row().w_fill().h(cpui::Sizing::Grow(1.0)).min_h(0).px(6).pt(6).gap(6).children(|ui| {
        // rail card (52..184px): rounded 10, bg t.background, 1px t.border
        ui.container(cpui::Style::column().w(184.0).h_fill().rounded(10.0).bg(t.background).border(1, t.border).overflow_hidden())
            .children(|ui| { /* account block, nav items, spacer, settings */ });
        // main column: 40px title bar + panes row
        ui.column().w_fill().h_fill().min_w(0).children(|ui| {
            ui.row().w_fill().h(40.0).px(8.0).gap(4.0).items_center().children(|ui| { /* toggle + title + spacer + window controls */ });
            ui.row().w_fill().h_fill().min_h(0).gap(6.0).children(|ui| {
                // pane: rounded 10, bg t.background, 1px border, h_fill, overflow_hidden, column
                ui.container(cpui::Style::column().w_fill().h_fill().rounded(10.0).bg(t.background).border(1, t.border).overflow_hidden())
                    .children(|ui| { /* page header + scrollable content */ });
            });
        });
    });
    // 26px status bar row: px 14, gap 7, 11px muted text
    ui.row().w_fill().h(26.0).px(14.0).gap(7.0).items_center().children(|ui| { /* dot + labels + @user + spacer + version */ });
});
```
Set the window options with `Options::new("YourApp")...themes(light, dark).appearance(Appearance::System)`, and call `ui.set_themes(light, dark)` / `ui.set_appearance(...)` when the user changes theme. For the full list of CPUI widgets and behaviours, see the *CPUI 0.5 Widget Reference*.

**If you are not using CPUI:**

1. Export the tokens: `npx @google/design.md export --format css-vars DESIGN.md > tokens.css` (or `css-tailwind`, `json-tailwind`, `dtcg`). Pick the dark/light groups as CSS custom properties or theme objects and wire system appearance (`prefers-color-scheme`) plus a manual switch.
2. Map the primitives in the Platform Mapping section below (pane = container with background/border/radius; button = native button with variant classes; etc.). Use a utility layer of your choice, but keep token names as aliases so themes/accent switching stays one class/data-attribute swap.
3. Keep native semantics: real `<button>`, `<input>`, `<select>`/`role="combobox"`, `<dialog>` or an accessible modal implementation, `:focus-visible` rings, `prefers-reduced-motion`. Do not replace with divs unless you replicate roles and keyboard handling.
4. Render at logical px for desktop; for web, make the shell responsive using the archetype compact rules and allow the app to fill the browser width instead of a fixed window.

### 3. Choose tokens and theme

- **Start with the defaults** in this document: Flexoki palette (dark + light), Purple accent, `font_size = 13`, radii 4/6/10/12, controls 28/32/36, row 32, spacing 7, motion 0.14. They are tuned to work together.
- **Pick an accent hue** for brand fit: Yellow/Orange/Green/Cyan/Purple/Red. Test it in both dark and light. Don't invent a seventh hue without checking contrast and adjusting the hover/active formulas; if you do, add it to your Accent enum/palette and document it.
- **Keep or swap the palette** per *Colors §Deriving a palette for your own brand*. If you keep only one for a while, make sure your components still reference the semantic roles so adding a second is a token drop, not a rewrite.
- **Fonts**: either bundle Sarasa UI SC/Mono SC (excellent bilingual coverage) or substitute per *Typography §Font families*. Put the family in the theme, not in individual views.
- **Density**: start comfortable; add a persisted Compact toggle only if your users are data-heavy (tables, logs). Map it to CPUI `Theme::compact()` or your own scale (controls ×0.875, spacing ×0.75, keep fonts).
- **Verify tokens**: every pair listed below should pass 4.5:1 (3:1 for large icons/focus): foreground/background, foreground/surface, muted_foreground/background, muted_foreground/surface, accent/background, accent_foreground/accent, danger_foreground/danger, tooltip_foreground/tooltip, tone text on tone tint. Use the linter or a small contrast script; fix in the palette/derivation, not per screen.

### 4. Build the shell

1. **Frame**: full-window background = `frame`; when drawing your own frame add a 1px `border` outline. Put content in a row with 6px left/right/top padding, gap 6px, and no bottom padding above the status bar.
2. **Title bar** (if custom/frameless, or keep the OS title bar): 40px high, px 8, gap 4, left: optional sidebar-toggle ghost icon button (32px) + page title 12.5px medium muted truncate + spacer + window controls (minimize/maximize/restore/close ghost icon buttons 32×32, 15px icons, tooltips, not in Tab order). Unfocused window dims the bar to 0.72. Make the empty area drag the window (and double-click maximize, right-click window menu if your toolkit supports it).
3. **Rail** (optional; use it if you have 3–9 top-level areas): a pane card 52px collapsed ↔ 184px expanded (180ms), radius 10, 1px border, inner padding 8/6, gap 2. Top: account/workspace block (avatar 28px + name/status, opens menu). Then nav items (34px expanded/36px collapsed, 16/18px icon + 11px label; active = muted fill + 3px×15px accent bar + accent icon + medium foreground label; optional warning badge at end). Bottom: spacer, 1px separator, Settings item. Keep 5–9 items; put secondary destinations in Settings or overflow. Expand by default if labels matter to first-time users (the reference defaults expanded; its settings copy says collapsed — choose intentionally).
4. **Panels**: every page renders one or more panes: `background` fill, 1px `border`, radius 10, overflow hidden, height fill. Multi-pane pages use a row with 6px gaps. Never wrap the title bar/page area in another card.
5. **Status bar** (optional but recommended if you have global status): 26px, px 14, gap 7, 11px muted text, 6px status dot, "·" separators, `@username`/identity foreground, tiny 72px progress if relevant, version on the right. No buttons unless they are quiet links.
6. **Global overlays & toasts**: set toast insets 12/12/12/32, width 360, 4s duration, bottom-right; dialog manager with scrim; command palette optional (Mod+K) if your app has ≥8 destinations or searchable content.
7. **Window behavior**: load saved prefs for theme/accent/appearance, rail expanded, split widths, selected tab; set single-instance if appropriate; handle close-to-tray/quit if you ship a tray.

### 5. Map your app to archetypes and pages

List your destinations as a small sitemap (pages and nested views). Keep navigation depth ≤2: rail page → optional list/secondary sidebar → detail/inspector. For each screen assign one archetype from *Page Archetypes & Recipes*:

| Your app has… | Archetype | Starting recipe |
|---|---|---|
| A single purpose screen, dashboard, or status page | A. Single pane | page header + scrollable card sections / stat row |
| A list of items that open into a larger view | B. List + detail (2-pane) | 304px list pane + 6px splitter + main pane (inner max 720–820) |
| A list + open item + contextual info/actions (profile, metadata, properties) | C. List + content + inspector | 304px list + main + optional 300–390px inspector that hides <720px |
| Many peers/filters/categories plus content | D. Navigation sidebar + content | 168–188px sidebar pane (sidebar items/labels) + content pane (max 880–1000) |
| Browsable visual objects with filters and a detail view | E. Grid + inspector | 168px filter pane + card grid + 360px detail pane (compact: detail only <1080) |
| Lots of structured records needing sorting/comparison | F. Data table | one pane with toolbar + header + striped/sortable table (see Table in Components) |
| Chronological updates, logs, notifications | G. Feed / timeline | max 860 column, tabs/filters, day headers, 42–48px rows |
| First-run sign-in / setup | H. Auth / onboarding form | optional 360px feature pane + max-460 form column |
| A viewer for an image/document/map/canvas | I. Media viewer | full-window overlay or single pane with toolbar (56px) + centered stage + close |
| Quick jump/search/command | J. Command palette | full-window overlay + 320–620px panel, 42px rows |
| Short decision or form flow | K. Dialog / sheet | modal 512 / alert 420 / popconfirm 260 |

For each page define: **route/state** (what is selected, what tabs/filters exist, what persists), **pane structure**, **header + toolbar contents**, **list/table/card item anatomy**, **detail/inspector sections**, **states** (loading/empty/filtered-empty/error/read-only/demo), **actions** (primary, secondary, destructive, overflow), **keyboard** (global shortcuts + page ones), and **dialogs**. A one-page feature spec per screen (half a page of markdown) is enough; the recipes below supply the pixel decisions.

### 6. Build each page from the recipes

1. **Start with the archetype skeleton** (panes, widths, splits, compact behavior) using the Layout tokens; give panes temporary headers/placeholders so the structure can be reviewed before content.
2. **Header first**: title + subtitle + actions; reuse the Plan: page header, toolbar/filter bar, and state patterns from Components/Composition recipes. Decide search/filter behavior (client vs server, debounce/submit, persisted filters).
3. **Main content**: choose the item recipe (two-line row, dense row, card grid, table, feed row, form). Use virtualized lists for >50 rows/cards (row height estimates from the recipe; keyed rows; stick-to-bottom for chat). Build the row/card once as a helper/component; don't inline style each screen differently.
4. **Inspector/detail**: use the inspector recipe; build sections with uppercase labels and description lists; put destructive actions at the bottom behind confirmation; add a ×/Close action and handle compact detail mode.
5. **States**: implement loading (skeleton in media, spinner/logo + title + body for whole panes, keep old data while refreshing with an inline pill/spinner), empty (title + sentence + optional action), error (message + Retry; toast for transient), disabled-with-reason, read-only/demo if relevant. Write the copy using the formulas before polishing.
6. **Interactions**: selection (click selects; double-click activates or Enter), context menu, hover card on avatars/identity, keyboard navigation for lists/tables/forms, drag/drop only if needed with a visible drop overlay.
7. **Dialogs**: one per flow; autofocus first input; Enter submits single-input dialogs; Escape cancels; destructive confirm with action-named button and danger styling; long-running work stays in the dialog with progress + disabled controls + reasons.
8. **Global feedback**: toast success/failure via one helper (4s, bottom-right; danger assertive); errors from background events also land as toasts; never duplicate the same failure as both toast and modal.
9. **Accessibility pass**: labels/tooltips/roles/focus order; test keyboard-only through the page; ensure focus restore after dialogs; names for icon-only buttons; empty/loading text exposed.

### 7. Write copy and localize

- Use the microcopy formulas (*Voice & Content Strategy*) for every new string; add strings to your catalog as you build, with keys following `<area>-<role>` (`chats-empty`, `mods-action-install` style) and section comments for translators.
- Build your glossary before writing UI strings; pick one term per concept and stick to it across buttons, titles, empty states, notifications and docs.
- Format dates/times/numbers through locale helpers, not string concatenation: 24h clock default, localized date patterns (e.g. "6 May" / "2026年5月6日"), relative time with plural categories, binary units with a space, "·" for metadata separators. Keep an explicit format guide for each locale you ship.
- Localization readiness: every string interpolates via named variables (`{name}`, `{count}`), never string concatenation; plural/gender selects via your Fluent (or ICU) features; user-supplied values wrapped in localized quotation marks where needed; no hardcoded widths that break with 30–40% longer translations (toolbars wrap, buttons grow, ellipsis only for single-line rows); no concatenated fragments ("Delete" + " " + name) — use whole-sentence messages; add pseudo-localization or at least test the longest locale on every screen.
- Error strings: map technical errors to human messages at the boundary (`invalidcredentials → "Incorrect username or password."`, network → "Could not reach …"), log the raw error, and keep user-facing messages in the catalog.

### 8. Accessibility and keyboard baseline

- **Names & roles**: every interactive control exposes a role, a name (visible label, or aria-label/tooltip for icon-only), and state (disabled/selected/checked/expanded). Inputs have programmatic labels; errors are linked/described; images have alt text or are marked decorative; decorative icons are ignored by AT. Use native elements/roles where possible.
- **Focus**: one visible focus style (3px accent ring, shape of the control); never remove without replacement; keyboard focus order follows visual order (rail → list → main → inspector → status; inside panes top-to-bottom); modals trap focus and restore it; roving tab index (arrows) inside composites (segmented, tabs, menus, radio, tables, sliders); Splitter is focusable with arrow/Home/End keys.
- **Keyboard map conventions**: define a small set of global shortcuts and document them in menus/tooltips: Refresh (F5/Mod+R), Back (Alt+Left / mouse Back), Command palette (Mod+K), Find (Mod+F, when a content area supports it), Escape closes/cancels topmost overlay; Enter submits single-line forms/activates selected item; Space toggles focused checkbox/switch/button; arrows move within lists/menus/tabs/segmented/radio/sliders; Home/End jump to first/last. Keep shortcuts discoverable (tooltips/palette footer/menu shortcut labels) and avoid conflicts with OS conventions.
- **Pointer & touch**: hit targets ≥28px (desktop small) / 32px default, ≥44px touch; hover affordances have focus/context-menu equivalents; double-click always has a single-click + Enter/button alternative; drag/drop has a button/dialog alternative; no drag-only resizing (keyboard splitter).
- **Colour & status**: pair colour with text/icon/shape; all state colours meet contrast; focus ring ≥3:1 against adjacent surfaces; test colour-blind simulation (protan/deutan) for status pills, charts, tags.
- **Motion**: honour reduced motion/theme motion = 0; no essential info only in animation; pause loading when unfocused/minimized; no auto-playing looping media.
- **Testing**: run a keyboard-only pass (unplug mouse): complete every core task; run a screen-reader sanity check (VoiceOver/NVDA/Orca) for names/roles/dialog announcements; run at 125–200% text scale and narrow window; check contrast with the linter/WCAG tool.

### 9. Test, review, ship

Run this matrix before calling the UI done:

| Area | Checks |
|---|---|
| Theming | Flexoki dark + light screenshots of every page; one alternate palette if shipped; all accents render legibly; theme switch updates live; invalid custom theme falls back with toast |
| Layout | min window size, default size, wide size; compact breakpoints at each archetype threshold; 125%/150% text scale; long strings/CJK; horizontal scrollbar never appears; panes scroll internally; toolbars wrap |
| States | every page: initial loading, loaded, empty (and filtered empty), error with Retry, refreshing with stale data, disabled-with-reason, read-only/demo if applicable; every async action: busy + success + failure |
| Interaction | keyboard-only path for every action; focus ring visible; dialogs trap/restore focus; Escape cancels; context menu/hover actions reachable; splitter/resizers keyboard-operable; copy/paste/drag-drop alternatives |
| Copy | every string in catalog; punctuation/casing rules; no truncation of buttons; no raw errors; plurals; dates/times/units localized; empty/error states actionable |
| Motion | reduced motion snaps; no idle loops except loading; loading pauses unfocused; no jank/layout thrash |
| Tokens | no raw hex in views; component tokens match; DESIGN.md lints with 0 errors (and inspect warnings); token export matches design |
| Assets | icon set consistent (24 grid, 2px stroke, monochrome); placeholders correct (neutral vs error); avatars fallback tint; logos crisp at all sizes |

### Worked example — applying the system to a different app: "Lumen"

*"Lumen — a quiet desktop reading & notes app."* A local-first app where people keep a library of articles/books (EPUB/PDF/markdown), read them, highlight passages, and keep linked notes. It is not Resonitex; it uses the same design language to show how to map the system.

**Personality choices**: Quiet utility default, slightly warmer: Flexoki palette (dark default), **Cyan accent** (calmer reading mood; purple is the reference default and also fine), Sarasa UI SC / Mono SC (bilingual library), comfortable density, optional status bar ("Library · 142 items · Sync local · v0.1"), rail with 5 pages. No new radius/type scale; reading view adapts body text (see below).

**Page map**:

| Page | Archetype | Layout | Key components & notes |
|---|---|---|---|
| **Library** | E. Grid + inspector | filter sidebar 168px (All / Reading / Unread / Finished / Collections; section labels + sidebar items) + grid pane + inspector 320px | Book/article cards: custom **LibraryCard** = media card shell (radius 12, p 4, hover/selected rules) with a **2:3 cover frame** (adaptation: same inner-frame recipe, aspect 2:3 instead of 16:9; radius 8, bg background, border; skeleton while cover loads; neutral book icon placeholder 22px; progress ribbon 2px accent at bottom of cover + "62%" caption 10.5px muted). Title 13px semibold clamp 2, author 10.5px muted, meta row 10.5px muted ("12 highlights · 3h read"). Grid min card 160–180, gap 12, estimate card_width×1.5+96. Inspector: cover, title 20px semibold, author, "Continue reading" primary Small button, progress bar, metadata description list, collection/status select, tags, "Remove from library" danger outline at bottom with AlertDialog. Empty library: `ui.empty("Your library is empty")` / "Add a book or drop a file here to start reading." + "Add book" primary; loading: logo/spinner + "Loading library" / "Reading your local library…"; error: "Could not open the library." + Retry. |
| **Reader** | C (single pane + notes inspector) or J overlay | toolbar 48–56px inside pane + reading stage centered max ~68ch + optional notes inspector 320px | Custom **ReadPane** uses the inspector/header/detail recipes: top toolbar row px 14, gap 8, items centre — back icon button, document title 15px semibold truncate, spacer, font-size A−/A+ ghost icon buttons (or segmented 90/100/115%), "Add note" primary Small, notes toggle, close. Reading body: **reading typography adaptation** — 16px/1.6 (light) or 15px/1.6 (dark) foreground, max measure 66–72ch, 32–40px side padding, paragraph gap 1em; highlights use accent at 18% alpha with rounded 2px underline/border; selection toolbar (Highlight, Add note, Copy) as a floating tooltip-style panel; no page gradients. Notes inspector: section labels "NOTES" + note cards (surface, radius 8, p 10, 12.5px text, quote line 11px muted with 2px accent bar); empty state "No notes yet" + "Select text and choose Add note."; loading chapter = skeleton lines + spinner in toolbar. Reading view keys: Left/Right page or chapter, Esc closes overlay, Cmd/Ctrl+B? leave to OS; use tooltips. |
| **Highlights** | B. List + detail OR F feed? | list pane 304px (search + filter segmented All/Books/Articles) + detail pane max 720 centered | Rows are two-line list rows: quote snippet 13px medium clamp 2, source 11px muted + location/page 10.5px muted tabular, accent dot 6px if linked to a note; selected accent 13%; detail shows full quote (selectable), note editor (TextInput/textarea + Save note Small primary), source link (Link small), date metadata, "Remove highlight" danger outline + AlertDialog. Empty: "No highlights yet" / "Select text while reading to save a highlight." |
| **Search** (optional overlay) | J. Command palette | scrim + panel as recipe | Find books/highlights/notes/pages; groups Books, Highlights, Notes, Pages; same keyboard model (Up/Down/Enter/Esc), 42px rows. |
| **Settings** | D. Sidebar nav + content | nav pane 188px (Account/Library/Appearance/Shortcuts/About) + content pane inner max 880 | Custom SettingRow = label 12.2px + description 10.5px muted + trailing switch/segmented/select/button dragged from Settings recipe; cards radius 10; e.g., Appearance: theme palette select, accent swatches (six buttons with 10px dots), font size segmented (Small/Medium/Large → base 13/14/15), line-height toggle; Shortcuts: two-column description list; no notifications/tray required. |

**Token reuse vs new tokens**: everything above reuses the base tokens (pane, surface, border, muted, accent, danger, radii, spacing, type ladder, motion). New domain tokens are derived: a cover progress accent (uses accent), highlight tint (accent at 18% alpha), note quote bar (accent), reading text colour (foreground). New components get entries in the project's own design notes: **LibraryCard** (anatomy: card shell + 2:3 cover frame + progress ribbon + title/author/meta; states normal/hover/selected/loading/no-cover/error-cover; tokens reused; a11y: button/listitem role with label "Title by Author, 62% read"), **ReadPane** (toolbar + reading column + notes inspector; reading typography tokens documented as reading-body 16px/1.6, measure 66–72ch; states loading/empty/error), **HighlightRow** (two-line list row + accent dot), **SettingRow**. Modals: Add book (file picker; no dialog needed if native), Remove with AlertDialog ("Remove from library" / "Remove {title} from your library? Your highlights and notes stay on this device." / "Remove"). Copy examples: empty library / empty notes / errors ("Could not open {filename}. The file may be missing or damaged." + "Try again" / "Choose another file"), toasts ("Added to library.", "Note saved.", "Highlight removed."), tooltips ("Decrease text size", "Increase text size", "Toggle notes"). Keyboard map: Mod+K palette, Mod+F find, Alt+Left back from reader/highlight detail, arrows in lists/palette, Escape closes reader/palette/dialogs. Window 1100×700 min 860×560; compact rules: Library inspector hides <760 available; highlight detail becomes full width <900; Settings is single column with back below 760.

This is what "using the system" means: no new visual language — reuse tokens, recipes, layouts, state patterns, copy formulas and component template; add only domain components and the few type/layout choices your content genuinely needs.

### Mapping to non-CPUI stacks (CSS / Web / other toolkits)

The design language does not require CPUI. Export tokens and map the primitives:

- **Token export**: `npx @google/design.md export --format css-vars DESIGN.md` (or `--format css-tailwind` / `json-tailwind` / `dtcg`) produces custom properties/theme config from the YAML blocks. The dark group is the default; switch to the light group via `prefers-color-scheme: light` or a `[data-theme="light"]` class. Add your accent overrides as `--color-accent`, `--color-accent-hover`, `--color-accent-active`, `--color-accent-foreground`, `--color-ring`, `--color-selection` computed by the same readable_on rules. Example shape (dark):

```css
:root, [data-theme="dark"] {
  --color-frame: #121211;
  --color-background: #1c1b1a;
  --color-surface: #282726;
  --color-muted: #343331;
  --color-border: #343331;
  --color-border-strong: #403e3c;
  --color-foreground: #cecdc3;
  --color-muted-foreground: #92908c;
  --color-accent: #9286cb;
  --color-accent-hover: #a399d3;
  --color-accent-active: #7b71ab;
  --color-accent-foreground: #000000;
  --color-danger: #da6e65;
  --color-danger-foreground: #ffffff;
  --color-success: #879a39;
  --color-warning: #da702c;
  --color-ring: #9286cb;
  --color-selection: rgba(146,134,203,.24);
  --radius-sm: 4px; --radius-md: 6px; --radius-lg: 8px; --radius-xl: 10px; --radius-2xl: 12px;
  --font-ui: "Sarasa UI SC", system-ui, sans-serif;
  --font-mono: "Sarasa Mono SC", ui-monospace, monospace;
  --text-body: 13.4px; --text-sm: 12.2px; --text-caption: 11px; --text-micro: 10.5px;
  --text-title: 18px; --text-page: 21px; --text-xl: 24px;
  --control-h: 32px; --control-sm: 28px; --control-lg: 36px; --row-h: 32px;
  --space-1: 2px; --space-2: 4px; --space-3: 6px; --space-4: 8px; --space-5: 10px; --space-6: 12px; --space-7: 14px; --space-8: 16px; --space-10: 20px; --space-12: 24px; --space-16: 30px; --space-20: 40px;
  --motion-fast: 140ms; --motion-reveal: 233ms; --ease: cubic-bezier(0.33, 1, 0.68, 1); /* ease-out */
}
```
  (Replace with the light group values for light mode; the emitted token names may differ — keep an alias layer so components refer to semantic names, not raw vars.)

- **Primitive mapping table**:

| CPUI/design concept | CSS / Web implementation | Notes |
|---|---|---|
| `container(Style).row()/column()` | `display:flex; flex-direction:row/column; gap: var(--space-3)` | Use `gap` not margins for rhythm; wrap toolbars with `flex-wrap:wrap` |
| `pane_style` | `.pane { background: var(--color-background); border:1px solid var(--color-border); border-radius: var(--radius-xl); overflow:hidden; min-height:0; }` | In a flex/grid shell with 6px gaps; `min-height:0` is required for inner scrolling |
| `surface_card_style` | `.card { background: var(--color-surface); border:1px solid var(--color-border); border-radius: var(--radius-xl); padding:14px; }` | Use 10px radius for cards; 12px for media cards |
| Button variants | Native `<button>` + classes `.btn` (Secondary default), `.btn-primary`, `.btn-outline`, `.btn-ghost`, `.btn-danger`, `.btn-link`, sizes `.btn-sm/.btn-lg/.btn-icon` | CSS: height 32 (28/36), padding 0 14 (10/18), radius 6, font 13, transitions on background/border 140ms; focus-visible outline/ring 3px accent; disabled opacity .5; icon-only square + aria-label/title. |
| TextInput/Textarea/Field | `<input>`/`<textarea>` + `.field` wrapper; label `<label for>`; error text `aria-describedby` + `aria-invalid` | 32px height, px 10, radius 6, surface bg, 1px border, hover border-strong, focus accent + 3px box-shadow ring 0 0 0 3px color-mix(accent 30%, transparent); placeholder muted. |
| Select/Combobox | Native `<select>` styled, or ARIA combobox (`role="combobox"`, `aria-expanded`, listbox/option roles) with the panel recipe | If native select, style trigger; popup list appearance depends on OS — acceptable, but keep labels/tooltips. Custom needs full keyboard: type, Up/Down, Enter, Escape, Home/End. |
| Segmented | `role="radiogroup"` buttons or radio inputs styled as 28px muted track with selected surface card; arrow keys move | Selected card shadow `0 1px 4px rgba(0,0,0,.12)`, radius 4; 6px radius container, padding 3. |
| Switch | `<button role="switch" aria-checked>` or checkbox styled: 36×20 track, 16px thumb, accent on | Keep label clickable; focus ring on track; disabled opacity .5. |
| Checkbox/Radio | Native inputs with accent-color / custom SVG check in 15px 4px-rounded box | Native semantics preferred; indeterminate via JS property. |
| Slider | `<input type="range">` styled (6px muted track, accent fill, 16px thumb, 20px hit area) or ARIA slider | Keyboard arrows/Home/End natively; show value readout/aria-valuetext. |
| Tabs/TabList | `role="tablist"` + buttons `role="tab" aria-selected`, panels `role="tabpanel"`; arrows/Home/End | Visual per Components; 2–5 peer views use segmented look instead. |
| List/Table | `<ul>`/`<table>` or ARIA grid/listbox for virtualized; virtualize with your framework when >50 rows | If virtualizing, keep `role="row"` etc. and keyboard focus; sortable header buttons with `aria-sort`. |
| Dialog/AlertDialog | `<dialog>` or `role="dialog"`/`"alertdialog"` `aria-modal="true"` labelled by title; focus trap + restore; Escape closes; scrim click per type | 512/420/dialog panel recipe (surface, radius 10, padding 20, shadow 0 16px 40px rgba(0,0,0,.28), animation 233ms). |
| Menu/ContextMenu/Dropdown | `role="menu"`/`menuitem` (or native popover API + roles), roving focus, arrows/Enter/Escape/type-ahead optional | Panel: surface, 1px border, radius 6, padding 4, min-width 192, shadow 16/4; rows 32px px 8 radius 4; hover/focus muted. |
| Tooltip | `aria-describedby`/custom tooltip on hover + focus, 100ms delay, Escape dismiss | Never the only label for icon buttons — pair with `aria-label`. |
| Toast | `role="status"` (or `alert` for danger) live region, fixed bottom-right 12/12/12/32, 360px panel | 4s auto-dismiss (pause on hover/focus), close button labelled, max 3 visible; queue/dedupe sensible. |
| HoverCard | Non-modal popover opened 500ms hover/focus, closes 300ms leave/Escape | Focusable trigger shows it on focus; ensure it doesn't trap focus. |
| Icons | Lucide/Feather/Tabler (24 grid, 2px stroke, round caps/joins) or CPUI icons exported as SVG | Keep one set; 12–18px inline, 22px tile, 28–36px placeholders; currentColor; never multicolor unless you add a brand-asset exception. |
| Focus ring | `outline: 3px solid var(--color-ring); outline-offset: 2px` or box-shadow ring; use `:focus-visible` | Inset ring when clipped by scroll containers; never remove without replacement. |
| Motion | CSS transitions 140ms ease-out for colors/transforms; 233ms reveal keyframes for opacity/page/dialog; `@media (prefers-reduced-motion: reduce)` → none | Animate opacity/transform; layout animation only for rail/collapsible with overflow hidden. |
| Scrollbars | Thin 6px thumb (10px hover), radius 3, foreground at 30–50%, overlay or stable gutter | `scrollbar-width/color` / `:-webkit-scrollbar` styling; always keep scrolling functional. |

- **Skeleton in CSS**: `background: var(--color-muted); border-radius: 6px; animation: pulse 2s ease-in-out infinite` with opacity 0.5–1.0 — disable under reduced motion.
- **Font loading**: ship WOFF2 subsets or rely on system fallback stack; `font-variant-numeric: tabular-nums`; `-webkit-font-smoothing` optional; keep sizes in rem derived from 16px root only if you need browser zoom to scale controls consistently (set control heights in em/rem if you want full zoom scaling; test).
- **Caveats**: web focus behaviour, text selection and form controls differ from native desktop; don't imitate desktop window chrome in a web page unless it's a PWA/kiosk; keep the archetype responsive rules instead of a fixed window. Browser scrollbars/inputs may not match the exact pixels — keep tokens, states, layout and copy exact; adjust micro-details to your renderer.

### Extending the design system

- **Add a colour role / domain palette**: follow *Colors §Extending colours* — derive from palette roles, define light/dark (or single mode), document contrast pairs, add as tokens; avoid one-off hex in components. Keep the one-accent rule.
- **Add a theme**: copy the JSON schema in *Theme Catalogue & Custom Themes* or add a `BuiltinTheme` entry if you own the code; verify both appearances (or intentionally single-mode); make sure folder/presence/tone derivation still works (they derive from palette roles).
- **Add an accent hue**: extend the Accent set (hue in palette + code/label); run readable_on against background/frame/surface; derive hover/active with the same mix ratios; add a localized label; test all themes.
- **Add typography roles**: extend the ladder sparingly (e.g., a display size or reading size), keep weights 400/500/600, line-height rules, and map to a token so components don't hardcode sizes. Don't create per-page sizes.
- **Add an icon**: keep 24×24 grid, 2px stroke, round caps/joins, monochrome, ≤40 shapes; add it to your icon map with a semantic name; size via the icon-size rule; record an accessible label at the call site if it is the only content of a button.
- **Add a component**: use the template in *Components §Extending components*; start from an existing atom/recipe; keep the size/radius/state/accessibility contracts; add tests/snapshots if available; document tokens.
- **Add a layout/archetype variant**: if it is reusable (e.g., a map+list archetype), document its widths, compact rules and states in your copy of this file; keep the pane-on-frame model and compact priority order unless there's a product reason.
- **Add motion**: name by purpose, give duration + easing + what animates + reduced-motion behaviour; prefer the established 140/233/180ms family; never add decorative loops to working UI.
- **Change bridge/design decisions**: if your toolkit needs a slightly different control (e.g., native select instead of custom combobox), record it in your local deviations with a note that states/roles/copy still follow the system. Accessibility semantics may differ; visual tokens remain.
- **Versioning**: keep this file in your repo (e.g., `docs/DESIGN.md`), add a short changelog section; update tokens and prose together; run `npx @google/design.md lint docs/DESIGN.md` (0 errors) and re-export tokens on every change. Treat the token blocks as the single source for values and component names.

### Design Review Checklist (use on every screen/PR)

**Layout & hierarchy**
- [ ] Page uses an archetype (or documented variant) with the right pane structure and widths; 6px frame margins/gaps; 10px pane radii + 1px borders; no extra enclosing cards; title/status bars on the frame.
- [ ] One visual focus per region; page title 21–24 / pane title 18 / section 13–15 / body 13.4 / meta 11–12; not too many sizes/weights.
- [ ] Density matches comfortable/compact mode; spacing from the scale; nothing cramped or floating unexpectedly.

**Colour & tokens**
- [ ] All colours from tokens (no raw hex); light and dark both verified; one accent; neutral chrome; danger/warning/success only semantic.
- [ ] Text contrast ≥4.5:1 (large ≥3:1); focus ring visible; status never colour-only.
- [ ] Hover/pressed/selected/disabled/focus states present and distinct; disabled opacity .5; disabled-with-reason where relevant.

**Components**
- [ ] Buttons follow hierarchy (one primary, rest quiet); destructive are Danger + confirmed; labels are verb-led and sentence case.
- [ ] Inputs/fields have labels, placeholders, helper/error; selects/comboboxes keyboard-operable; icon-only buttons have tooltip+aria-label equal to each other.
- [ ] Menus/dialogs/popovers/toasts match panel recipes; focus trapped/restored; Escape closes topmost; no stacked modals; toasts non-blocking, 4s, dismissible.
- [ ] Lists/cards use the right recipe (row heights, padding, avatar size, presence dot, badges, secondary line); cards use media frame aspect + placeholder/loading/error states.
- [ ] Empty/loading/error states implemented with icon tile/logo, title and sentence, recovery action where possible; no bare spinners/blank panes; loading keeps context and pauses when unfocused.

**Interaction & accessibility**
- [ ] Keyboard-only pass works for every flow; tab order logical; visible focus; shortcuts documented/hinted; split/resize keyboard-operable; context menu/hover actions have keyboard alternatives.
- [ ] Screen-reader names/roles/states correct; live regions for toasts; dialog titles/descriptions; images alt; decorative icons hidden.
- [ ] Copy follows Voice (tone, sentence case, punctuation, terminology, states, dates/numbers, localization), no truncation of buttons, no raw errors; plurals/dates localized.
- [ ] Motion uses tokens; reduced motion snaps; no loops/decoration; animations don't block.

**Robustness**
- [ ] Tested at min/default/large window widths, compact breakpoints, 125–150% text scale, long/CJK strings; no clipping or page-level horizontal scroll.
- [ ] All themes (or at least dark+light) and active accent checked; custom theme fallback toast works if supported.
- [ ] Demo/offline/read-only/empty-account states behave; errors are recoverable; destructive actions safe.



## Page Archetypes & Recipes

An **archetype** is a reusable page structure proven by the reference app and meant to be filled with your domain. Pick the archetype that matches the user's job, apply the layout formula with the tokens, drop in the components/recipes from *Components*, and write the states/copy. None of the archetypes require Resonitex's features; the "reference" lines point to a filled-in example in the reference chapter.

**Shared constants used below**: frame margins/gaps 6px; pane radius 10px + 1px border; title bar 40px (optional custom); status bar 26px (optional); title sizes 20–21px (up to 24 for auth); pane/list header 18px semibold; body 13.4px; metadata 11–12.2px; controls 28/32/36px; list rows 60–64px (two-line) / 32–76px (dense); grid gap 12px; cards radius 12px; detail/inspector inner max widths 720–820px; settings content max 880px; feed max 860px; dashboards max 1140px; compact rules per archetype.

### Cross-cutting page conventions

- **Header block** (inside the top of every page pane): padding px 14–18, pt 12–14, pb 8–10; title + optional subtitle; actions right-aligned and wrap below the title when narrow. Search/filter rows live under the title row in the same header block; a 1px separator divides header from content (or from tabs). List-pane headers are smaller: 18px semibold title, 11px muted context, trailing 32px ghost icon button, then search input row px 16 pb 10.
- **Selection & routing state**: selected item (by id), active tab/filter, search query, scroll position, and open inspector state are page-level state; persist what users expect to survive restart (last page, view mode, split widths, tab, filters; not transient search unless the app wants it). URL/hash-based routing is not required in desktop apps; if you add it, keep the same state model. Selecting an item in a list updates the detail/inspector; Back (Alt+Left/mouse Back) or a close × returns from detail/inspector where the archetype says so; Escape dismisses overlays, never navigates pages.
- **Scroll ownership**: list/grid panes virtualize and scroll their own rows; detail/inspector/settings panes scroll their body under pinned pane headers; header/toolbars stay pinned; the page never scrolls horizontally. Keep scrollbars overlay/auto (6px thumb, 10px hovered, 14px gutter where a virtualized list requests it) and hide them when idle.
- **Loading patterns**: initial full-pane loading uses a 56px animated logo/mark + 17px bold title + 13px muted sentence; refreshing with content keeps the content and shows a small spinner (18px) in the header or an inline loading pill at the top of the content; list/grid items show skeletons in media frames / text lines rather than blanking the pane; buttons show spinner + in-progress label; never show more than one spinner for the same wait.
- **Empty states**: `ui.empty` centered in the remaining pane height: optional 40px muted icon tile (22px icon), 17px medium title, 11px muted one-sentence description, optional action row (primary + secondary) 21px below. Distinguish "no data yet" (guide how to add), "filtered no results" (suggest changing filters/search, keep the toolbar visible), "nothing selected" (short instruction), "permission/read-only" (state why + what is allowed).
- **Error states**: inline recoverable errors use `ui.empty(error_text)` + a Secondary Retry button; field errors inline under fields + danger border; transient/global errors use danger toasts; persistent page-level problems (offline, read-only) can use an inline warning banner/Alert at the top of the pane. Always log the raw error and show a human sentence with a next step.
- **Keyboard conventions per archetype**: Tab walks header controls → list/grid/table → content/inspector; list rows/card grids are pointer-driven unless your app is keyboard-centric, in which case make rows focusable with arrow-key roving and Enter activation; tables get Up/Down/PageUp/PageDown/Home/End/Enter; split/resizable panes gain focus via Tab and respond to arrows/Home/End; Escape closes overlays; Enter submits single-line dialog forms; Space toggles focused checkboxes/switches; Mod+K palette optional; F5/Mod+R refresh; Alt+Left back.
- **Compact collapse priority**: hide inspector (below ~720–900 available) → hide auxiliary filter sidebar / collapse list-detail into either-or (~1000–1080) → minimum window must keep rail + one main pane usable (≥360px content). Every compact detail view provides a close/back control and preserves search/filter/scroll state on return.

---

### A. Single pane (dashboard, status, focused tool)

**When to use**: the app has one main job or a page whose content is a dashboard/status overview with no master-detail list; or a "home" page summarizing widgets. **Layout**: rail (optional) + one pane filling the content row; inside, a centered content column with max width chosen by density (860 for a focused form/feed-like page, 1000–1140 for multi-column dashboards; horizontal padding 14–18). **Anatomy**: (1) header block: title 20–21px semibold + subtitle 11–12.2px muted, right-side actions: refresh spinner/icon button or primary Small button; (2) scrollable body gap 14: optional overall status/summary card (surface, radius 10, padding 16, 44px tinted circle icon + 18px semibold status label in status colour + 11px muted meta); (3) row of stat cards (wrap, gap 10; each grow min 120, padding 12, gap 8, radius 10, surface, border; label 11px muted; value ~25.5px bold tabular; optional unit/trend 11px); (4) content sections: single column or two-column (3:2) split when width ≥900, stacking below; each section = uppercase 11.5px label + surface card (radius 10, padding 10, gap 8) with rows/list; (5) footer caption/timestamp 11px muted if useful. **States**: loading = 56px logo + title + sentence centered; refreshing = small spinner next to title, keep content; error with no data = `ui.empty(error)` + Retry; empty = `ui.empty` with title + sentence + optional primary action; section-level empty lines ("No incidents recorded.") at 11px muted. **Compact**: columns stack below 900; stat cards wrap; header actions may icon-only with tooltips. **Reference**: Server status page (overall card, 5 stat cards, 3:2 services/incidents/news grid), Activity feed (single 860 column with tabs). **Pitfalls**: filling a dashboard with cards that have no data purpose; more than 4–6 stats without hierarchy; nesting cards inside cards; hiding refresh in a menu.

### B. List + detail (two-pane)

**When to use**: a collection of items (messages, notes, contacts, files, search results) where selecting one shows its content/large view; no persistent right inspector, or the detail is itself the inspector. **Layout**: split page (the two panes sit in the content row with a 6px splitter column, no extra gap): list pane width default 304px (260–360 typical; resizable 220–460 via invisible 6px handle that reveals a 4px accent strip on hover/focus/drag, Left/Right ±12, Home/End bounds, persisted); detail pane fills remainder with inner content max 720–820px centered when it is prose/form/detail; or detail fills edge-to-edge when it is a list/table/media. **List pane anatomy**: header (title 18px semibold + 11px muted context + optional 32px ghost icon action right) → search input row (px 16 pb 10; placeholder like "Search X"; live filter or explicit submit; optional segmented filter row below) → virtualized list (px 8 pb 8; rows 60–64px two-line or 36–48px dense; sidebar items for category navigation if no separate filter sidebar) → empty state text in the list (px 8–16, 11px muted) or icon empty state; list loading shows skeletons/rows or spinner; error replaces list with compact error + Retry. **Detail pane anatomy**: pane header row min-height 56–64px (back/close × icon button only in compact mode; title 15px semibold + optional subtitle 11px muted with status dot; right-aligned ghost icon actions: pin, more, inspector toggle), then scrollable body: content title/rich heading 20–22px semibold if not in the header, meta/handle line, primary action row (Small/Medium buttons, wrap gap 6–8), sections separated by 1px rules with uppercase 11.5px labels (About/Description, metadata description list, tags as wrapping Neutral badges, related lists, notes), destructive action at the bottom with confirmation. **Selection behavior**: click selects (keyboard arrows if rows focusable); double-click/Enter activates an external action if the row has one; selection persists per page visit; switching items clears transient editors; Back (Alt+Left) clears selection; compact mode switches to detail-only full-width pane (hide list) with a visible back/close → list, preserving search/filter/scroll. **States**: no selection = `ui.empty("Select an item")` + "Its details will appear here."; empty list = "No X yet" + how to add; filtered-empty = "No X match" + adjust filters; loading; error with Retry; detail loading (spinner in header or skeleton blocks; keep the selected summary visible); detail error inline. **Reference**: Contacts (list + detail max 720), Messages (with optional inspector C), Inventory/Mods (compact switches to detail-only), Discover/Worlds (with filter sidebar variant E). **Pitfalls**: list pane fixed too wide/narrow; detail resets scroll/selection on every refresh; compact detail without back; long text unconstrained across the full detail width.

### C. List + content + inspector (three-pane)

**When to use**: item content needs a persistent companion panel (contact/profile, properties, metadata, linked notes, activity) while browsing a list. **Layout**: split page: list pane (default 304, resizable 220–460, 6px splitter) → main content pane (fills; inner content column max 820 centered like a document/thread/composer) → optional inspector pane 300–360px (fixed; chat/profile 300, library/details 320, mods/worlds 380–390) with 6px gap; inspector visible only when toggled/selected and available width ≥720px. **Main content anatomy**: pinned header (min-height 64, px 16, avatar 36px + name 15px semibold + status/meta row 11px muted with 6px dot; right ghost icon buttons: pin, details toggle, more) → optional secondary bar (find, tabs, banner) → scrollable content list/thread (centered max 820; items per domain recipe) → pinned composer/footer if the feature has input (card surface radius 12, padding 10, max-width 820, focus-within accent ring; unframed input + toolbar row of ghost icon buttons + primary icon send; reply/progress strips above input). **Inspector anatomy**: pane with top row (label "Details" 13px medium + close × ghost icon button), scrollable body padding 14–16 gap 10–12: avatar/cover, title 20–22px semibold, subtitle/handle 11–12px muted, small action row (primary Small, outline Secondary), sections with uppercase labels and `ui.description_list()`, tags wrap, notes editor, destructive outline button at bottom. **Behavior**: inspector toggles per page; selecting another list item updates main + inspector; inspector state/edits reset cleanly on peer change; no inspector toggle in compact mode (inspector hidden); double-pane collapse on narrow (see compact). **States**: main empty when no selection (full-pane `ui.empty` with title + guidance); inspector loading shows spinner row; inspector errors show inline danger text with Retry; inspector empty shows muted "No data" sentence. **Keyboard**: Mod+F find in main if content supports search; Escape closes find bar/overlays; list→main→inspector Tab order; splitter keys; Back clears selection. **Reference**: Messages/Chats (list 304 + chat main max 820 + profile inspector 300), Contacts detail reused as inspector. **Pitfalls**: inspector squeezing main below usable width; main column too wide for reading; hover-only actions; losing unsent input when switching items (persist drafts per item, like the reference composer drafts).

### D. Navigation sidebar + content (settings, categories)

**When to use**: a section with many peer categories or settings groups; or long form/settings pages; or an explorer tree where selection changes the content pane rather than opening a detail. **Layout**: page row has two panes: navigation sidebar 188px (settings; 168px for category/filter lists) + content pane fills; gap 6; content inner column max 880px centered, px 30, pt 24, pb 40, gap 16 (for settings); category lists use virtualized/list content with px 14–18 padding and their own header. **Sidebar anatomy**: pane, padding 14 gap 3: optional title 18px semibold px 8 pb 8; section labels (11px bold muted px 8 pt 8 pb 4) + `ui.sidebar_item` rows (min-height 32, gap 8, px 8, radius 4; 15px icon + 13px label truncate; selected = muted fill + foreground icon/text, hover 50% muted, focus 3px accent ring; Space/Enter select); optional footer/account area. For category lists in explorer pages, use the same sidebar items inside a 168px pane with scroll; selected category title appears as the content page title. **Content pane anatomy**: settings-style: header block with page title 23px semibold + 12.5px muted description; then groups: each group = uppercase 11.5px label + optional 11px muted description + surface card (radius 10, padding 14, gap 10–12) containing rows separated by 1px lines; a row = left column label 12.2px foreground + description 10.5px muted (gap 1) and right control (switch 36×20 or Small segmented or 240px select or Small button), row horizontal gap 10, clickable rows where the control is a switch via full-width hit; multiline input groups (label 11px muted + 32px input + placeholder) stack; destructive group at bottom with danger outline button; card sections separated by 12px gap. Scrolling: content pane scroll fill; rail/sidebar fixed; content stays centered max-width. **States**: settings values save immediately with a toast for notable changes or inline "Changes apply immediately."; loading (settings generally don't load; category pages do with page loading patterns); error inline alert; empty categories show empty state in content; read-only/disabled controls dim 0.5 with reason tooltip. **Compact**: below ~760–800 available width, the sidebar collapses to a top row of tabs/select or a back-navigable list; keep selected state and deep-link persistence; settings content side padding drops from 30 to 16–20. **Reference**: Settings (6 tabs, 188 nav, 880 content), Worlds category sidebar (168), Discover filter sidebar (168). **Pitfalls**: settings rows with the control far from its label; no grouping/labels (wall of switches); destructive buttons at the top; sidebar items without icons in Settings-like lists (icons aid scan).

### E. Grid + inspector (with optional filter sidebar)

**When to use**: browsing visual objects (covers, thumbnails, media, products, records) with search, categories/filters, and a detail view for the selected object. **Layout**: 3 panes at wide widths: optional filter sidebar 168px (pane, scroll; section labels + sidebar items; or a filter bar in the header for a small filter set) + grid pane fills + inspector 300–390px (only when an item is selected; or always with "Select an item" placeholder). At <1080 available (if filter sidebar) or when detail would leave <~520px for cards, switch to: with a selection show the **detail pane full-width**; with no selection show filters+grid; the detail has a close/back ×. If there is no filter sidebar, show grid + inspector down to ~820, then detail-only. **Grid pane**: header block: title 20px semibold + subtitle 11px muted (range/count/loading/error) + actions right (refresh, add, view toggle, prev/next if paginated); search/filter row (input fills; Small segmented source/filter; Small select; filter pills Small Primary/Ghost toggles; inline loading pill at top of grid while refreshing existing content); scroll container padding 14–18; virtualized rows of card grids: `inner = available − 2×padding`; `columns = max(1, floor((inner+12)/(min_card+12)))`; gap 12; row padding-bottom 12; min card widths 180 (compact items), 212–220 (media cards), 300 (rich event cards); row height estimate = card_width × aspect(16:9 or domain) + body height (104/160); keyed rows for scroll stability. **Card anatomy**: outer shell surface fill, 1px border, radius 12, padding 4; hover muted; pressed secondary; selected = surface mixed 7% accent + accent border (no hover change); inner media frame 16:9 (or domain aspect e.g. book 2:3) radius 8, border, background fill, overflow hidden; image fades in 140ms; skeleton while loading; placeholder: centered 22–30px muted semantic icon on plain background (no icon plate/colored plate), red warning icon only when a URL existed and failed after retries; optional corner marks/badges (e.g., 10px shared mark, status pill top-left/right with padding 4–6); body px 6 pt 7 pb 6 gap 3: title 13px semibold foreground (1 line truncate or 2-line clamp), secondary line 10.5px muted truncate (owner/creator), meta row 10.5px muted tabular (counts/date/badges). No per-card shadows. Cards are pointer-driven; click selects; double-click opens the primary action (if any). **Inspector**: same recipe as C; top close ×; preview image (16:9 contain/plain frame) if loaded; title 20px semibold, subtitle/owner 11–12px; badges row; description (emphasis rich text if user prose, 12.2px/18 muted-82%, selectable) under uppercase "DESCRIPTION"; fields under uppercase labels: Path, Record/ID, Updated, Tags wrap (first 10–12); action row: Copy link/Open page (primary/secondary Small; disabled-with-reason if unavailable), optional "Open in app" etc. **States**: full-pane loading (logo + "Loading X" + body) when no items; error + Retry when no items; empty (icon + title + hint) when no results; refreshing with items keeps grid + inline loading pill; thumbnails skeleton/placeholder; detail preview shows only when loaded (or spinner); no "one source down" clutter — show partial results silently unless total failure. **Keyboard**: search Enter; refresh F5/Mod+R; open item detail via click; compact detail close via its button/Escape? (use ×/Back; Escape reserved for overlays); if list is keyboard-driven, arrows move selection and Enter opens. **Reference**: Worlds (categories sidebar + cards + 380 detail + panorama), Discover (filters + cards + 360 detail + copy/open actions), Inventory icon view (folders + media cards + 300 detail), Events tab (event cards). **Pitfalls**: fixed card columns instead of formula; missing compact detail navigation; media frames without fixed aspect; text squeezed under thumbnails; inconsistent placeholder colours.

### F. Data table page

**When to use**: many structured records compared/sorted across several columns (files, transactions, logs, settings lists with columns). **Layout**: one pane filling the page; header block (title 20–21px + subtitle/count + actions right: refresh/export/add; search/filter row with input, segmented/all, category select, toggles); content scroll px 14–18 py 14 with a CPUI-style table inside: frame padding 1, 1px border, radius 6; header row 28–32px with 11px bold muted column labels, sortable columns interactive (arrow 12px after title or before for numeric right-aligned; asc/desc/none cycle; `aria-sort`); resizable columns (7px handle, accent glow on hover, 16px key steps, min 40px, persisted widths if useful); rows 28–36px, px 12, gap 12; use hover muted and optionally zebra rows (muted at 50% alpha in alternating rows) for long tables; selected row accent 14% tint; inline row actions ghost icon buttons 28px with tooltips; empty text centered muted (reserve 3-row height); scrollbar auto + 14px gutter; footer optional status/pagination row. Cell content: text 12–13px foreground, secondary/meta 11px muted, numeric/times tabular and right-aligned; status cells use small badges with text; row click selects, double-click/Enter opens detail or secondary pane. Keyboard: table is one Tab stop; Up/Down/PageUp/PageDown/Home/End move selection, Enter activates, Space toggles selection in multi-select with Ctrl/Cmd/Shift; Cmd/Ctrl+A select all; focused header Space/Enter cycles sort; focused resize handle Left/Right/Enter. **States**: loading (spinner/logo or skeleton rows — use 56px logo+text for initial full-pane, skeleton rows while refreshing with header visible); empty (empty message in table or full `ui.empty` with action); error + Retry; filtered-empty; selection preserved/cleared sensibly on filter. **Compact**: hide less important columns or convert rows to stacked cards below width; horizontal scroll inside table frame allowed, never at page level. **Reference**: Inventory details view (4 columns, folder-first sorting, striped, sortable, resizable, empty text), CPUI Table widget reference. **Pitfalls**: too-tall rows for dense data; unlabeled icon-only column actions; no empty state; horizontal page scroll; tiny sort targets.

### G. Feed / timeline with tabs & filters

**When to use**: chronological entries (activity log, notifications, changelog, updates, chat-less feed), possibly with a second tab of cards (e.g., events/calendar). **Layout**: one pane filling the page; header block centered max 860 (px 18 pt 14 pb 10 gap 8) for feed, or full-width header with tabs/actions. Title 20px semibold + subtitle 12.2px muted; right side: segmented tabs (Small, 28px; e.g., Feed/Events) + optional refresh icon button; second row (feed tab): Small segmented filter (All / category / category) + optional search/today button. Content: feed = centered column max 860 px 18 py 10; virtual list estimated row height 48 (day headers + events) or one list with sticky day grouping; day headers in `section_label` uppercase 11.5px muted (pt 8 pb 4); event row = row min-height 42, px 10, gap 10, radius 8, hover muted (instant), pressed secondary; time 11px muted tabular fixed-width 44; leading 22px avatar (if identity exists) or 15px semantic icon fallback in accent/palette hue; detail text 12.5px at 82% foreground single-line truncate (localized event sentence), click opens the related item if identity exists. Alternative "cards tab" (Events): header full width with tabs/refresh, subtitle "{count} upcoming events" / "Loading events"; grid of cards min 300px, gap 12, estimated row height = card_width × 16/9 + ~160; card = standard media card shell with 16:9 cover frame (fallback accent Globe icon 28px), body px 6 pt 8 pb 6 gap 4: top row when 10.5px accent tabular + spacer + date badge 10.5px muted (e.g., "2 JAN") + pin ghost Small icon button (28px, Pin/Unpin tooltip, state stays ghost) ; title 13px semibold line-clamp 2; meta 10.5px muted truncate; description 11px muted line-clamp 2; tags row gap 4 Neutral badges (max 2); card click opens external/primary URL. **States**: feed loading (spinner/logo if not local; local feeds load instantly); feed empty: `ui.empty("Nothing here yet")` + sentence describing what will appear; cards tab loading = centered 56 logo + "Loading events" + body; error no cards = `ui.empty(error + period?)` ("Could not load events.") + Retry; empty cards = empty icon History + "No events found" + sentence; refreshing keeps old content; time zone/language changes reload labels. **Keyboard**: segmented arrows/Home/End; rows pointer-only unless feed is primary (then make focusable); refreshing F5/Mod+R. **Reference**: Activity page (tabs Feed/Events, feed filters, 860 column, day headers, 42px rows; events grid). **Pitfalls**: giant day headers; grouping by raw UTC instead of local; no empty illustration/icon guidance; cards with too much text.

### H. Auth / onboarding form

**When to use**: sign-in, registration, account recovery, first-run setup wizard; also reuse the form column for a focused settings step. **Layout**: full-window page with optional 6px outer padding; two panes gap 6: optional brand/feature pane 360px (pane style; scroll; column px 28 pt clamp((height−chrome−420)/2,16,160) pb 16 gap 16: brand name 21px semibold + tagline 12.5px secondary, 1px separator, intro paragraph 12.5px secondary, feature list gap 9 with 14px accent icons + 12.2px labels — 3–4 features); form pane fills: scroll fill, centered row → column max 460px px 30 pt same top_pad pb 28 gap 18. Hide the feature pane below 860 available width. On narrow windows only the form pane remains. **Form column anatomy**: header gap 4: heading 24px semibold (or "Add another account" style variants) + subtitle 12.5px secondary; optional saved-accounts block: uppercase label 11.5px, full-width outline buttons 32px with leading 15px user icon "Continue as @name" (disabled while busy), no avatars/remove (keep simple; add a small overflow menu if removal is needed); optional mode-switch ghost small button with icon ("Back"); form fields column gap 14: field label 13px medium + input 32px + helper/error 11px; password field uses custom field frame row (h 32, px 8, gap 4, radius 6, surface, border; focus accent + ring; invalid danger border/ring) hosting unframed input + ghost small 28px eye toggle (tooltip Show/Hide password); optional secondary field (2FA code max_length 6, autofocus, description); optional link Small buttons to switch modes ("Use a two-factor code"/"Use password only"); general error as danger Alert (inline row px 12 py 10 gap 10 radius 6, 14% danger tint, readable danger text/icon 16px, 13px message); primary submit full-width 32px loading spinner + "Signing in…" label; disclaimer 11.5px secondary at bottom. Focus: autofocus first empty field (username if empty else password; 2FA when revealed); Enter moves username→password or submits; errors refocus their field; any edit clears errors; busy disables all controls at 0.5. **States**: normal, busy/loading, field error (danger border/ring + 11px message), general error (Alert), saved accounts present, alternate mode (2FA/back), compact (feature pane hidden). **Copy**: field labels "Username or email"/"Password"/"Two-factor code", placeholders as hints, errors specific ("Incorrect username or password.", "Enter your password.", "This account uses two-factor authentication. Enter your code.", "Could not reach …. Check your connection and try again.", "Your session expired. Sign in again."). **Reference**: Login page. **Pitfalls**: no error focus/refocus, buttons not disabled while busy, tiny link targets, unexplained 2FA state, losing current session when adding an account.

### I. Media / canvas viewer (full-window overlay or pane)

**When to use**: viewing an image, document, map, 360 panorama, video frame or other zoomable/pannable surface with a toolbar. **Layout**: full-window overlay above panes/dialogs: scrim = theme scrim (optionally ×0.86 for image previews); top toolbar pill(s) offset 12/12: left/top-left status pill (surface, border, radius 10, padding 6/10, 12.5px medium: title or context); right/top-right toolbar pill (max-width min(window_w−24, 420), row gap 8, padding 6/10, radius 10, surface, border): title 12.5px medium truncate, zoom % 11px muted tabular, ghost small 28px icon buttons for zoom out/in (hold-to-repeat 400/80ms), original/reload (disabled while loading/ready), copy, save, close (×). Stage: centered content area with 24px margin and 56px top reserved; fit = min((area_w)/w, (area_h)/h, 1.0) never upscaling; zoom 0.25×–16× around pointer/pinch center, wheel factor exp(−scroll/200), keys +/−/0; pan by left drag clamped so content edges stay inside stage; click background outside content or Esc closes; loading spinner 24px centered until decoded; failure text 11px "… unavailable"; status pill for extra states ("Loading original image…" etc.); focusable stage with role Group, label title or "Image preview", description of keys. In-pane variant: pane fills page; toolbar row 42px px 10 gap 8 (left literal context label 10.5px muted; spacer; favorite/refresh/close ghost Small/32px icon buttons); content area (e.g., panorama 640/345 aspect, drag to pan, pinch to zoom FOV 35–110°, reset view via refresh button, loading logo 36px or Globe fallback 28px) + hint row px 12 py 6 10.5px muted "Drag to look around"; footer action row p 10 gap 6 wrap of Small buttons (Open primary, Copy link, Web page secondary). **Interaction**: pointer capture + grab cursor, drag threshold, throttled drag frames (half-res, ~60fps) vs full-res on release, keyboard zoom/reset, no keyboard pan unless you add it; always offer copy/save/download where applicable with toasts. **Keyboard**: Esc close, +/−/0 zoom, arrows optional pan; Tab cycles toolbar buttons; stage label announces keys. **Reference**: Chats image preview overlay, Worlds panorama pane. **Pitfalls**: upscaling small images past 100% by default; no loading/error state; invisible toolbar controls; blocking download/save behind hover; forgetting Escape.

### J. Command palette / quick switcher (overlay)

**When to use**: keyboard-first navigation/search across pages, settings, recent/favorite items, contacts/documents; optional for apps with ≥8 destinations or searchable domain items. **Layout**: full-window overlay scrim; panel width clamp(window_w−48, 320, 620), top clamp(window_h×0.12, 32, window_h×0.3), max-height max(window_h−top−24, 160), radius 12, surface, border, shadow; column: input row px 12 py 10 gap 8 (15px search icon muted + unframed text input fills with placeholder "Jump to a page, contact, …" + optional shortcut chip at end); 1px separator; results list max-height max(window_h×0.5, 160): virtualized rows 42px, px 12, gap 8, radius 0 (row highlight full-width muted; selected row muted + 14px accent icon), leading 14px icon (accent when selected, muted otherwise), title 13px truncate, spacer, subtitle 10.5px muted right-aligned truncate (group name or secondary identity); empty "No matching results" row py 14 px 12 11px muted; 1px separator; footer px 12 py 7 gap 12 items center: kbd chips (↑, ↓, Enter, Esc) each followed by 10.5px muted words (choose/open/close), plus a visually hidden summary text for screen readers. Groups & ordering: Pages, Settings tabs, Favorites (max ~24 when empty query), Recent (max ~8–20), Contacts/domain entities (with query, max ~20), Worlds/etc; filter case-insensitively across title+subtitle+group; empty query shows navigation groups; scroll selected row into view. **Behavior**: Mod+K toggles (blocked while another overlay open); open focuses input; typing resets selection to first; Up/Down wrap; Enter runs selected (navigate to page, open settings tab, open item/detail); Esc or click outside closes; click selects/runs; no recent-history persistence. **States**: empty query results; query with no matches; loading optional for server search (spinner in footer); very many results capped. **Accessibility**: input aria-label = palette title; result rows are buttons/list items with title/subtitle names; key hints labels; focus trapped in input/panel until closed; returns focus to prior element. **Reference**: Command palette (pages, 6 settings tabs, favorites, recent, contacts/worlds with query). **Pitfalls**: focusing rows instead of keeping input focus; no filter over subtitles; missing empty state; too-wide panel covering content.

### K. Dialog & sheet flows

**When to use**: short blocking decisions or forms that should not navigate away; use AlertDialog for confirmation, Dialog for small forms, Sheet/Drawer for side/bottom panels, Popconfirm for lightweight inline confirmation. **Dialog anatomy**: scrim full window over app (not over other modals); centered panel width 512 default (min(window−32,max)), padding 20, gap 16, radius 10, surface, 1px border, shadow 40/16 doubled alpha; rise 8px + fade over 233ms; title ~15px semibold (CPUI averages body/heading; in web 16px semibold) + optional muted description; body: content column gap 12–14: helper text 11px muted, fields (labels 11–13px, inputs 32px, autofocus first, Enter submits single-input), optional progress block (11px stage label + 6px progress bar, indeterminate when total unknown), optional danger error line 11px; footer row justify-end gap 8: Cancel (Secondary/Outline Medium 32px or Small 28px), primary/danger action matching the flow. Escape/scrim click dismisses only via dialog manager (alert dialogs ignore scrim, Escape cancels); focus trapped (autofocus first field; initial focus Confirm for non-danger alerts, Cancel for danger alerts/popconfirms); focus restored on close. Long-running work: keep dialog open, disable Cancel/confirm with focusable-when-disabled tooltips + reasons, keep Escape from closing while running (reopen/keep visible), update progress label/bar. **AlertDialog**: width 420, same panel; title + description; Cancel + Confirm buttons (Medium 32), danger variant for destructive; scrim click ignored; Escape cancels. **Popconfirm**: panel width 260 anchored below trigger (gap 4), title 13px medium, optional description 11px muted, buttons right gap 8: Cancel outline Small 28px + Confirm primary/danger Small 28px; initial focus Cancel when danger; Escape/outside cancels; fade 140ms. **Sheet/Drawer**: edge panel 384 wide (right/left) or 320 tall (bottom) / bottom drawer width 480 content, padding 20, gap 16, radius 10 (or top radius 15 for bottom drawer), floats 8px from window edges, slides over 233ms, scrim, title+description; bottom drawer has 36×4 drag handle radius 2, dismiss by dragging >min(120px, 1/3 height); Escape/scrim closes. **Form dialog examples**: single text input + Cancel/Create primary; destructive folder delete requires typed confirm phrase (input matching DELETE, case-insensitive, disabled danger Delete focusable with tooltip/aria reason "Type the confirmation phrase to delete."); migration/progress dialog. **Copy formulas**: titles name the object/action; descriptions state scope/irreversibility; buttons name the action, never OK/Yes. **Reference**: Add contact, New folder, Delete item, Confirm migration, Remove contact, Clear message history, Uninstall popconfirm. **Pitfalls**: two modals, closing a progress dialog on Escape, no autofocus, default focus on destructive button, vague copy, unescaped async errors leaving the dialog stuck.

### L. Compact/mobile-like adaptation recipe (optional)

If the app also runs in a narrow window (<~720px) or on a tablet/touch device: collapse the rail to a bottom tab bar or a slide-over navigation drawer (52px icon column if vertical space allows); each archetype collapses per its rule to one pane at a time (list ↔ detail) with a visible back; inspectors become bottom sheets or full-screen detail pages; settings sidebars become a top select/tabs; toolbars wrap and reduce secondary buttons to icon-only with tooltips; controls grow to 40px, touch targets 44px; cards recalc columns via the min-card formula (often 1 column); use bottom sheets for pickers/menus where hover cards fail; keep the same tokens, radius, type ladder shifted up one step if needed for legibility (body 14–15px), and all state/copy rules. Test touch and keyboard.



## Accessibility & Interaction Contract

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



## Reference Implementation — Resonitex Pages

> **What this chapter is for:** The pages below are one complete, production application built with this design system (Resonitex). Use them as a *worked reference* and source of exact defaults, not as a required page list. When designing your own app, start from **Page Archetypes & Recipes** and this chapter's measurements to see how an archetype is filled in for a real domain. All rules here are examples unless they also appear in the universal sections (Colors, Typography, Layout, Components, Do's and Don'ts).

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
- **Status bar**: full-width row h **26px**, directly on frame, px **14**, gap **7**, items center; all text **11px** `muted_foreground`, tabular numerals; left-to-right (signed in): 6×6 dot → connection label → "·" → presence label → "·" → `@username` (in `foreground`) → "·" → 12px users icon + "Online friends: N" → spacer → "{used} of {total}" storage text + 72×6px storage progress (accent fill; Danger tone when ≥90% full) → right-aligned task trigger (idle: `Resonitex {version}` + subtle chevron; active tasks: 4px mini progress bar + percent + count, or flowing indeterminate bar + count; opens the task drawer popover upward). Dot colour: when Connected/Demo, presence colour of the selected online status (online green, away yellow, busy red, sociable (blue), invisible/offline faint #71706b-ish); otherwise connection colour (Connected green, Connecting/Reconnecting yellow, Demo blue, Offline red). Connection labels: "Offline", "Connecting", "Connected", "Reconnecting in {seconds}s", "Demo data". Social-presence labels: "Looking to socialize", "Online", "Away", "Busy", "Invisible". Signed-out (Login screen): "Not signed in · api.resonite.com" left, version right.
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

## Reference Pattern — Rich Text Rendering Policy

> **What this chapter is for:** Resonitex renders Resonite user content (inline rich text in messages, names, bios). Keep this chapter if your product ingests user-authored markup; otherwise treat it as a reusable policy example: strip styling in chrome, allow emphasis in user prose, clamp user-controlled size/colour in message bodies.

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

## Reference Implementation — Iconography, Imagery & Assets

> **What this chapter is for:** The exact icons, logo, tray icon, placeholder states and screenshot of the reference app. For a new app, reuse the iconography rules (24-grid stroke icons, monochrome, semantic colours, size ladder) and swap the asset set for your own brand.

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

## Desktop Integration Patterns (Reference: Resonitex)

> **What this chapter is for:** Reusable desktop-app patterns (window lifecycle, framing, tray, notifications, update checks, demo data) with Resonitex's exact behaviour as the reference implementation. Keep the patterns; adapt the copy and labels.

### Window lifecycle, frame & transparency

- **Window**: 1160×680 (min 860×540), centered; app id `com.resonitex.Resonitex`; single instance enforced via `cpui_desktop::SingleInstance` (a second launch forwards activation to the existing window and exits).
- **Window frame** (Settings → Appearance → Window): `Follow desktop` (auto: uses system decorations only on Linux when the desktop hides decorations), `App frame` (custom 40px title bar, panel toggle + page title + minimize/maximize/restore/close), `System decorations` (desktop draws title bar; app uses the 4px accent sidebar handle). In system-decorations mode window content has no outer border; a 26px status bar always remains.
- **Close behavior** (Settings → Appearance → Window): `Quit` (default) or `Close to tray`. Close-to-tray closes/hides the window but keeps the CPUI app, network session, SQLite store, media session cache and tray alive; incoming events still trigger desktop notifications; tray Show (or reopened/notification click) opens a window with the same state — no reconnect. If the tray is unavailable, selecting Close to tray is rejected with the danger toast "The system tray is unavailable. Closing the window will quit Resonitex." Quit cleans up immediately.
- **Backgrounded state** (minimized, tray-hidden, closed-to-tray, unfocused with pause_loading_when_unfocused): rendering paints only the flat frame-coloured backdrop (no panes, no animations, no background ensure/load); loads and animations pause; session cache spills drafts; animations resume on show. Custom-minimize is tracked app-side (Wayland-safe).
- **Transparency sliders** (0–100% in 1% steps, stored as opacity = 1 − value; saved when pointer released): **Window transparency** applies only to the outermost frame backdrop; **Background card transparency** applies to the rail and panes (`panel_bg`); text, controls, foreground cards, dialogs/menus/popups/toasts stay opaque. 0% = fully opaque. Windows transparency is enabled at window creation only if a slider was below 100% on startup.
- **Status bar** as described in Shell: connection dot/label, presence label, @username, online friends count (threshold configurable: Looking to socialize counts Sociable+Online+Away+Busy? CPUI list: Sociable, Online, Away, Busy; Choosing a more available status counts fewer friends — see prefs), storage usage + 72px bar (Danger ≥90%), and the right-hand task trigger (version when idle; compact task progress while active; opens the task drawer).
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

## Appendix — Reference Copy Inventory (Resonitex)

> **What this appendix is for:** Every English string of the reference app, verbatim. In your project do not copy these strings wholesale; use the patterns and examples in **Voice & Content Strategy** and build your own catalog with the same key conventions. This appendix is also the lookup table for all quoted copy in the reference chapters.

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

- Status bar separators are literal `"·"` texts and the username is rendered as `@{username}`; the signed-out status bar reads `Not signed in · api.resonite.com`; the task trigger/drawer footer use `Resonitex {CARGO_PKG_VERSION}`. Task drawer strings use the `tasks-*` / `task-*` FTL keys.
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

- Format: YAML front matter + interleaved `yaml` token blocks (each top-level key defined exactly once: `colors`, `typography`, `spacing`, `rounded`, `motion`, `components`), all ten standard sections in spec order (Overview, Colors, Typography, Layout, Elevation & Depth, Shapes, Motion & Micro-interaction, Voice & Content Strategy, Components, Do's and Don'ts) followed by additional sections: *Accessibility & Interaction Contract*, *Using This System in a New Project*, *Page Archetypes & Recipes*, CPUI Foundation, CPUI Widget Reference, Theme Catalogue, *Reference Implementation — Resonitex Pages*, *Reference Pattern — Rich Text*, *Reference Implementation — Iconography, Imagery & Assets*, *Desktop Integration Patterns*, *Appendix — Reference Copy Inventory*, and Appendices A–E. Unknown sections are preserved per spec.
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
- **Layouts**: rail 52↔184 (default expanded); list pane 304 (220–460); chat column max 820; detail panes 300 (chats/inventory), contact panel max 720, 380 (worlds), 390 (mods), settings nav 188 / content max 880, status max 1140, activity max 860, login 360 feature + max 460 form; palettes grid min 180 (inventory), 212 (worlds), 220 (discover), 300 (events); breakpoints compact 860 (login), 1000 (inventory/mods), 1080 (worlds/discover), 900 (status columns), 720 (chat details).






### Appendix E — Document History

- **2027-01-01 (v2)** — re-positioned as a portable design system: rewrote Overview and Do's/Don'ts as tiered guidance; added *Using This System in a New Project* (fit/tuning, bootstrap with a self-contained CPUI theme + shell scaffold, palette/font/theme recipes, archetype mapping, build order, microcopy formulas, glossary, accessibility baseline, test matrix, worked example *Lumen*, non-CPUI CSS/toolkit mapping, extension guide, design-review checklist); added *Page Archetypes & Recipes* (cross-cutting conventions + archetypes A–L); enriched Colors/Typography/Layout/Shapes/Motion/Voice/Components with portable recipes, selection tables, composition patterns, component template and failure-mode guidance; moved all Resonitex-specific chapters under clearly marked reference headings; corrected the unified 12px message-bubble radius (commit 0e4910f) and shared reveal/token timings.
- **2027-01-01 (v1)** — initial exhaustive extraction of Resonitex (3733 lines).
