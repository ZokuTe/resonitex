use std::cell::RefCell;
use std::collections::HashMap;
use std::fmt::{Display, Write as _};

use cpui::{Bitmap, Color, FontWeight, IconName, Response, Ui};

use crate::state::Person;
use crate::theme;

/// Aspect ratio used for the preview area at the top of every media card.
pub const CARD_MEDIA_ASPECT: f32 = 16.0 / 9.0;

const CARD_INSET: f32 = 4.0;
const CARD_RADIUS: f32 = 12.0;
const CARD_INNER_RADIUS: f32 = 8.0;
const CARD_CONTAIN_PADDING: f32 = 0.84;
const CARD_CONTAIN_MAX_SIDE: f32 = 512.0;

const PANE_GAP: f32 = 6.0;
const PANE_RADIUS: f32 = 10.0;

/// The transparent backdrop for a multi-pane page: bordered panes sit directly
/// on the shell's frame backdrop with a 6px gap between them. The shell already
/// provides the background and window margin, so no extra fill is added here;
/// this also lets the window backdrop's transparency show through the gaps.
pub fn pane_frame_style(_t: &cpui::Theme) -> cpui::Style {
    cpui::Style::row().fill().gap(PANE_GAP)
}

/// The flat inner surface card used by settings and detail sections.
pub fn surface_card_style(t: &cpui::Theme, padding: f32, gap: f32) -> cpui::Style {
    cpui::Style::column()
        .w_fill()
        .p(padding)
        .gap(gap)
        .rounded(10.0)
        .bg(t.surface)
        .border(1, t.border)
}

/// A column card inside [`pane_frame_style`]. Every pane shares the same
/// background layer and border instead of being separated by background color.
pub fn pane_style(t: &cpui::Theme) -> cpui::Style {
    cpui::Style::column()
        .h_fill()
        .rounded(PANE_RADIUS)
        .bg(theme::panel_bg(t))
        .border(1, t.border)
        .overflow_hidden()
}

/// Center-crops `bitmap` to `aspect` (width / height) so it can fill a card
/// preview without being stretched.
pub fn cover_bitmap(bitmap: &Bitmap, aspect: f32) -> Bitmap {
    let (width, height) = bitmap.size();
    if width == 0 || height == 0 || aspect <= 0.0 {
        return bitmap.clone();
    }
    let source_aspect = width as f32 / height as f32;
    let (crop_w, crop_h) = if source_aspect > aspect {
        let crop_w = ((height as f32 * aspect).round() as u32).clamp(1, width);
        (crop_w, height)
    } else {
        let crop_h = ((width as f32 / aspect).round() as u32).clamp(1, height);
        (width, crop_h)
    };
    if crop_w == width && crop_h == height {
        return bitmap.clone();
    }
    let x0 = (width - crop_w) / 2;
    let y0 = (height - crop_h) / 2;
    let rgba = bitmap.rgba();
    let row_len = crop_w as usize * 4;
    let mut out = Vec::with_capacity(row_len * crop_h as usize);
    for y in y0..y0 + crop_h {
        let start = ((y * width + x0) as usize) * 4;
        out.extend_from_slice(&rgba[start..start + row_len]);
    }
    Bitmap::from_rgba(crop_w, crop_h, out).unwrap_or_else(|| bitmap.clone())
}

/// Read-only borrowed RGBA view so `contain_bitmap` can resample directly
/// from a `Bitmap` without copying its pixels first.
struct BorrowedRgba<'a> {
    width: u32,
    height: u32,
    pixels: &'a [u8],
}

impl image::GenericImageView for BorrowedRgba<'_> {
    type Pixel = image::Rgba<u8>;

    fn dimensions(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    fn get_pixel(&self, x: u32, y: u32) -> Self::Pixel {
        let i = ((y * self.width + x) as usize) * 4;
        let pixel = &self.pixels[i..i + 4];
        image::Rgba([pixel[0], pixel[1], pixel[2], pixel[3]])
    }
}

/// Scales `bitmap` to fit inside an `aspect` (width / height) canvas with
/// transparent margins and centers it, for icons on transparent backgrounds.
pub fn contain_bitmap(bitmap: &Bitmap, aspect: f32) -> Bitmap {
    let (width, height) = bitmap.size();
    if width == 0 || height == 0 || aspect <= 0.0 {
        return bitmap.clone();
    }
    let padding = CARD_CONTAIN_PADDING;
    // Size the canvas to fit the padded source at native resolution, without
    // growing past the cache's 512px bound.
    let base_height = (height as f32 / padding).max(width as f32 / (padding * aspect));
    let base_width = base_height * aspect;
    let fit = (CARD_CONTAIN_MAX_SIDE / base_width.max(base_height)).min(1.0);
    let canvas_w = ((base_width * fit).round() as u32).max(1);
    let canvas_h = ((base_height * fit).round() as u32).max(1);
    let inner_w = (canvas_w as f32 * padding).max(1.0);
    let inner_h = (canvas_h as f32 * padding).max(1.0);
    let scale = (inner_w / width as f32).min(inner_h / height as f32);
    let draw_w = ((width as f32 * scale).round() as u32).clamp(1, canvas_w);
    let draw_h = ((height as f32 * scale).round() as u32).clamp(1, canvas_h);
    let x0 = (canvas_w - draw_w) / 2;
    let y0 = (canvas_h - draw_h) / 2;
    if draw_w == width && draw_h == height {
        let rgba = bitmap.rgba();
        let mut canvas = vec![0u8; canvas_w as usize * canvas_h as usize * 4];
        let row_len = width as usize * 4;
        for y in 0..height {
            let source_start = y as usize * row_len;
            let dest_start = ((y0 + y) as usize * canvas_w as usize + x0 as usize) * 4;
            canvas[dest_start..dest_start + row_len]
                .copy_from_slice(&rgba[source_start..source_start + row_len]);
        }
        return Bitmap::from_rgba(canvas_w, canvas_h, canvas).unwrap_or_else(|| bitmap.clone());
    }
    let source = BorrowedRgba {
        width,
        height,
        pixels: bitmap.rgba(),
    };
    let resized = image::imageops::resize(
        &source,
        draw_w,
        draw_h,
        image::imageops::FilterType::CatmullRom,
    );
    let mut canvas = image::RgbaImage::new(canvas_w, canvas_h);
    image::imageops::overlay(&mut canvas, &resized, i64::from(x0), i64::from(y0));
    Bitmap::from_rgba(canvas_w, canvas_h, canvas.into_raw()).unwrap_or_else(|| bitmap.clone())
}

/// The outer card for a media tile. It carries the card's base surface (the
/// third background level) and the text; the image sits in its own inner card
/// drawn by [`card_media`].
pub fn card_shell(ui: &mut Ui<'_>, selected: bool, content: impl FnOnce(&mut Ui<'_>)) -> Response {
    let t = ui.theme();
    let border = if selected { t.accent } else { t.border };
    let bg = if selected {
        t.surface.mix(t.accent, 0.07)
    } else {
        t.surface
    };
    let hover_bg = t.muted;
    let active_bg = t.secondary;
    let (_, response) = ui
        .column()
        .w_fill()
        .rounded(CARD_RADIUS)
        .bg(bg)
        .border(1, border)
        .p(CARD_INSET)
        .when(selected, move |s| s.bg(bg))
        .when(!selected, move |s| {
            s.hover(move |s| s.bg(hover_bg))
                .active(move |s| s.bg(active_bg))
        })
        .children_with_response(content);
    response
}

/// The image card nested inside a media tile. The preview keeps a fixed
/// aspect ratio, has its own rounded frame, and clips the cover-cropped bitmap.
/// Newly loaded images fade in over the theme's feedback motion.
pub fn card_media(ui: &mut Ui<'_>, image: Option<&Bitmap>, fallback: impl FnOnce(&mut Ui<'_>)) {
    card_media_state(ui, image, false, fallback);
}

pub fn card_media_state(
    ui: &mut Ui<'_>,
    image: Option<&Bitmap>,
    loading: bool,
    fallback: impl FnOnce(&mut Ui<'_>),
) {
    let t = ui.theme();
    let fade = ui.animate("card-media-fade", if image.is_some() { 1.0 } else { 0.0 });
    ui.container(
        cpui::Style::column()
            .w_fill()
            .aspect_ratio(CARD_MEDIA_ASPECT)
            .rounded(CARD_INNER_RADIUS)
            .bg(t.background)
            .border(1, t.border)
            .overflow_hidden(),
    )
    .children(|ui| {
        if let Some(image) = image {
            // Percent sizing (rather than `.fill()`) is required here: a growing
            // child cannot shrink below the bitmap's intrinsic height, which would
            // stretch and clip the preview inside the fixed-aspect frame.
            ui.container(
                cpui::Style::default()
                    .w(cpui::Sizing::Percent(1.0))
                    .h(cpui::Sizing::Percent(1.0))
                    .opacity(fade),
            )
            .children(|ui| {
                ui.image(image)
                    .size(cpui::Sizing::Percent(1.0), cpui::Sizing::Percent(1.0));
            });
        } else if loading {
            ui.row()
                .fill()
                .justify_center()
                .items_center()
                .children(|ui| {
                    ui.skeleton().fill();
                });
        } else {
            ui.row()
                .fill()
                .justify_center()
                .items_center()
                .children(fallback);
        }
    });
}

pub fn map_icon(name: &str) -> IconName {
    match name {
        "activity" => IconName::History,
        "alert" => IconName::Warning,
        "archive" => IconName::Archive,
        "arrow-up" => IconName::ArrowUp,
        "chat" => IconName::MessageSquare,
        "check" => IconName::Check,
        "compass" => IconName::Compass,
        "arrow-down" => IconName::ArrowDown,
        "bookmark" => IconName::Bookmark,
        "chevron-down" => IconName::ChevronDown,
        "chevron-left" => IconName::ChevronLeft,
        "chevron-right" => IconName::ChevronRight,
        "chevron-up" => IconName::ChevronUp,
        "clock" => IconName::Clock,
        "copy" => IconName::Copy,
        "download" => IconName::Download,
        "edit" => IconName::Edit,
        "external" => IconName::ExternalLink,
        "eye" => IconName::Eye,
        "eye-off" => IconName::EyeOff,
        "file" => IconName::File,
        "folder" => IconName::Folder,
        "folder-plus" => IconName::FolderPlus,
        "grid" => IconName::Containers,
        "home" => IconName::Home,
        "image" => IconName::Image,
        "inbox" => IconName::Inbox,
        "link" => IconName::Link,
        "list" => IconName::List,
        "logout" => IconName::LogOut,
        "more" => IconName::More,
        "music" => IconName::Music,
        "note" => IconName::FileText,
        "package" => IconName::Package,
        "paperclip" => IconName::Paperclip,
        "mic" => IconName::Mic,
        "panel" => IconName::Sidebar,
        "pause" => IconName::Pause,
        "play" => IconName::Play,
        "pin" => IconName::Pin,
        "plus" => IconName::Plus,
        "quote" => IconName::Quote,
        "refresh" => IconName::Refresh,
        "search" => IconName::Search,
        "send" => IconName::Send,
        "server" => IconName::Server,
        "stop" => IconName::Stop,
        "settings" => IconName::Settings,
        "tag" => IconName::Tag,
        "trash" => IconName::Trash,
        "upload" => IconName::Upload,
        "user-plus" => IconName::UserPlus,
        "users" => IconName::Users,
        "world" => IconName::Globe,
        "x" => IconName::Close,
        "minus" => IconName::Minus,
        "window-maximize" => IconName::WindowMaximize,
        "window-restore" => IconName::WindowRestore,
        "shuffle" => IconName::Shuffle,
        "star" => IconName::Star,
        "user" => IconName::User,
        _ => IconName::Circle,
    }
}

/// Emits a built-in icon at the requested size and color.
pub fn icon(ui: &mut Ui, name: &str, size: f32, color: Color) {
    ui.icon(map_icon(name)).size(size).text_color(color);
}

/// A borderless icon button; returns true when clicked. The visible label stays
/// the accessible name of the button, as CPUI recommends for icon-only buttons.
pub fn icon_button(ui: &mut Ui, name: &str, label: impl Display) -> bool {
    ui.button(&label)
        .ghost()
        .icon(map_icon(name))
        .icon_only()
        .tooltip(&label)
        .clicked()
}

/// A small borderless icon button matching `ui.copy_button(...).small()`.
pub fn icon_button_small(ui: &mut Ui, name: &str, label: impl Display) -> bool {
    ui.button(&label)
        .ghost()
        .small()
        .icon(map_icon(name))
        .icon_only()
        .tooltip(&label)
        .clicked()
}

/// A small circular colour swatch as an `IconSource`, cached per colour so the
/// segmented controls can show accent dots without allocating every frame.
pub fn dot_bitmap(color: Color) -> Bitmap {
    thread_local! {
        static CACHE: RefCell<HashMap<u32, Bitmap>> = RefCell::new(HashMap::new());
    }
    let key = ((color.a.clamp(0.0, 1.0) * 255.0) as u32) << 24
        | ((color.r.clamp(0.0, 1.0) * 255.0) as u32) << 16
        | ((color.g.clamp(0.0, 1.0) * 255.0) as u32) << 8
        | (color.b.clamp(0.0, 1.0) * 255.0) as u32;
    CACHE.with(|cache| {
        if let Some(bitmap) = cache.borrow().get(&key) {
            return bitmap.clone();
        }
        const SIZE: usize = 16;
        const CENTER: f32 = 7.5;
        const RADIUS: f32 = 5.0;
        let mut rgba = vec![0u8; SIZE * SIZE * 4];
        for y in 0..SIZE {
            for x in 0..SIZE {
                let dx = x as f32 - CENTER;
                let dy = y as f32 - CENTER;
                let distance = (dx * dx + dy * dy).sqrt();
                let coverage = (RADIUS + 0.5 - distance).clamp(0.0, 1.0);
                if coverage <= 0.0 {
                    continue;
                }
                let i = (y * SIZE + x) * 4;
                rgba[i] = (color.r * 255.0) as u8;
                rgba[i + 1] = (color.g * 255.0) as u8;
                rgba[i + 2] = (color.b * 255.0) as u8;
                rgba[i + 3] = (color.a * coverage * 255.0) as u8;
            }
        }
        let bitmap = Bitmap::from_rgba(SIZE as u32, SIZE as u32, rgba).expect("dot bitmap");
        cache.borrow_mut().insert(key, bitmap.clone());
        bitmap
    })
}

#[allow(dead_code)]
pub fn avatar(
    ui: &mut Ui<'_>,
    avatars: &HashMap<String, cpui::Bitmap>,
    person: &Person,
    size: f32,
    show_dot: bool,
) -> Response {
    avatar_with_image(ui, avatars.get(&person.id), person, size, show_dot)
}

/// Avatar widget backed by the bounded [`crate::media::AvatarCache`].
pub fn avatar_cache(
    ui: &mut Ui<'_>,
    avatars: &crate::media::AvatarCache,
    person: &Person,
    size: f32,
    show_dot: bool,
) -> Response {
    avatar_with_image(ui, avatars.get(&person.id), person, size, show_dot)
}

fn avatar_with_image(
    ui: &mut Ui<'_>,
    image: Option<&cpui::Bitmap>,
    person: &Person,
    size: f32,
    show_dot: bool,
) -> Response {
    let tint = theme::avatar_tint(&person.id);
    let build = |ui: &mut Ui<'_>| {
        crate::ui::rtf::with_plain_text(&person.display_name, |name| {
            let name = if name.trim().is_empty() {
                if person.username.trim().is_empty() {
                    "?"
                } else {
                    person.username.as_str()
                }
            } else {
                name
            };
            let foreground = ui.theme().foreground;
            let mut a = ui.avatar(name).size(size).bg(tint).text_color(foreground);
            if let Some(bitmap) = image {
                a = a.image(bitmap);
            }
            a.response()
        })
    };
    if !show_dot {
        return build(ui);
    }
    let t = ui.theme();
    let color = theme::presence_color(person.presence.as_ref());
    let dot = (size * 0.3).clamp(8.0, 16.0);
    let ring = if size >= 48.0 { 2.5 } else { 2.0 };
    let (response, _) = ui
        .container(
            cpui::Style::default()
                .w(size)
                .h(size)
                .justify_center()
                .items_center(),
        )
        .children_with_response(|ui| {
            let response = build(ui);
            ui.container(
                cpui::Style::default()
                    .w(dot)
                    .h(dot)
                    .rounded(999.0)
                    .bg(color)
                    .border(ring, t.background)
                    .absolute()
                    .bottom(0)
                    .right(0),
            );
            response
        });
    response
}

struct Uppercase<'a>(&'a str);

impl Display for Uppercase<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        for character in self.0.chars() {
            for upper in character.to_uppercase() {
                f.write_char(upper)?;
            }
        }
        Ok(())
    }
}

pub fn section_label(ui: &mut Ui, text: &str) {
    let color = ui.theme().muted_foreground;
    ui.text(Uppercase(text))
        .text_size(11.5)
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(color);
}

/// A compact choice chip used for filters, tabs and option groups. Selected
/// chips use a quiet accent tint instead of a solid primary fill so they do
/// not compete with the page's main action button.

pub fn divider_h(ui: &mut Ui) {
    ui.separator();
}

/// A full-width secondary navigation row. Selected rows stay neutral and rely
/// on the accent icon/text plus a slim indicator rather than a solid fill.

/// A settings row with a right-aligned switch and a visible label.
pub fn switch_row(ui: &mut Ui, label: impl Display, value: &mut bool) -> bool {
    ui.switch(value, label).label_left().w_fill().changed()
}

#[cfg(test)]
mod card_media_tests {
    use super::*;
    use cpui::{App, Context, Offscreen, Theme, Ui};

    /// A 100 px square centered in a wide transparent bitmap.
    fn square_bitmap() -> Bitmap {
        let (w, h) = (320u32, 180u32);
        let mut pixels = vec![0u8; (w * h * 4) as usize];
        for y in 40..140 {
            for x in 110..210 {
                let i = ((y * w + x) * 4) as usize;
                pixels[i] = 255;
                pixels[i + 3] = 255;
            }
        }
        Bitmap::from_rgba(w, h, pixels).unwrap()
    }

    struct Card {
        bitmap: Bitmap,
    }

    impl App for Card {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            ui.column().w(300).children(|ui| {
                card_shell(ui, false, |ui| {
                    card_media_state(ui, Some(&self.bitmap), false, |_| {});
                    ui.text("item");
                });
            });
        }
    }

    #[test]
    fn card_media_preserves_bitmap_aspect() {
        let source = square_bitmap();
        let bitmap = contain_bitmap(&source, CARD_MEDIA_ASPECT);
        let mut target = Offscreen::new(360.0, 320.0, 1.0).unwrap();
        let mut ctx = Context::new(Theme::dark());
        let mut app = Card { bitmap };
        ctx.frame(&mut target, &mut app);
        let snap = target.snapshot();
        let mut min = (u32::MAX, u32::MAX);
        let mut max = (0u32, 0u32);
        for y in 0..snap.height {
            for x in 0..snap.width {
                let p = snap.pixels[(y * snap.width + x) as usize];
                let (r, g, b) = ((p >> 16) & 0xff, (p >> 8) & 0xff, p & 0xff);
                if r > 200 && g < 50 && b < 50 {
                    min.0 = min.0.min(x);
                    min.1 = min.1.min(y);
                    max.0 = max.0.max(x);
                    max.1 = max.1.max(y);
                }
            }
        }
        assert!(min.0 != u32::MAX, "bitmap was not drawn");
        let drawn_w = (max.0 - min.0 + 1) as f32;
        let drawn_h = (max.1 - min.1 + 1) as f32;
        assert!(
            (drawn_w / drawn_h - 1.0).abs() < 0.03,
            "square content stretched: {drawn_w} x {drawn_h}"
        );
    }

    #[test]
    fn contain_bitmap_fast_path_preserves_native_pixels() {
        let source = Bitmap::from_rgba(1, 1, vec![255, 0, 0, 255]).expect("one pixel red bitmap");
        let contained = contain_bitmap(&source, CARD_MEDIA_ASPECT);
        let (w, h) = contained.size();
        let rgba = contained.rgba();
        assert!(w > 0 && h > 0);
        assert_eq!(&rgba[0..4], &[255, 0, 0, 255]);
        for i in 4..rgba.len() {
            assert_eq!(rgba[i], 0, "pixel byte {i} should be transparent");
        }
    }

    #[test]
    fn contain_bitmap_matches_owned_resize_reference() {
        let (width, height) = (37u32, 23u32);
        let mut pixels = Vec::with_capacity((width * height * 4) as usize);
        for y in 0..height {
            for x in 0..width {
                pixels.extend_from_slice(&[
                    (x * 7 + y * 3) as u8,
                    (x * 5 + y * 11) as u8,
                    (x * 13 + y * 2) as u8,
                    if (x + y) % 3 == 0 { 128 } else { 255 },
                ]);
            }
        }
        let source = Bitmap::from_rgba(width, height, pixels).unwrap();

        // Reference implementation using the old owned RgbaImage path.
        let aspect = CARD_MEDIA_ASPECT;
        let padding = CARD_CONTAIN_PADDING;
        let base_height = (height as f32 / padding).max(width as f32 / (padding * aspect));
        let base_width = base_height * aspect;
        let fit = (CARD_CONTAIN_MAX_SIDE / base_width.max(base_height)).min(1.0);
        let canvas_w = ((base_width * fit).round() as u32).max(1);
        let canvas_h = ((base_height * fit).round() as u32).max(1);
        let inner_w = (canvas_w as f32 * padding).max(1.0);
        let inner_h = (canvas_h as f32 * padding).max(1.0);
        let scale = (inner_w / width as f32).min(inner_h / height as f32);
        let draw_w = ((width as f32 * scale).round() as u32).clamp(1, canvas_w);
        let draw_h = ((height as f32 * scale).round() as u32).clamp(1, canvas_h);
        let x0 = (canvas_w - draw_w) / 2;
        let y0 = (canvas_h - draw_h) / 2;
        assert!(
            draw_w != width || draw_h != height,
            "test must exercise resize"
        );
        let owned = image::RgbaImage::from_raw(width, height, source.rgba().to_vec()).unwrap();
        let resized = image::imageops::resize(
            &owned,
            draw_w,
            draw_h,
            image::imageops::FilterType::CatmullRom,
        );
        let mut reference = image::RgbaImage::new(canvas_w, canvas_h);
        image::imageops::overlay(&mut reference, &resized, i64::from(x0), i64::from(y0));

        let contained = contain_bitmap(&source, aspect);
        assert_eq!(contained.size(), (canvas_w, canvas_h));
        assert_eq!(contained.rgba(), reference.as_raw().as_slice());
    }

    #[test]
    fn cover_bitmap_crops_centered_rows() {
        let source = Bitmap::from_rgba(
            4,
            2,
            vec![
                1, 0, 0, 255, 2, 0, 0, 255, 3, 0, 0, 255, 4, 0, 0, 255, 5, 0, 0, 255, 6, 0, 0, 255,
                7, 0, 0, 255, 8, 0, 0, 255,
            ],
        )
        .unwrap();
        // 2:1 source cropped to 16:9 keeps 2 rows and crops width to 4? source
        // aspect 2 > 16/9, crop width = round(2 * 16/9) = 4 -> unchanged.
        let same = cover_bitmap(&source, CARD_MEDIA_ASPECT);
        assert_eq!(same.size(), (4, 2));
        assert_eq!(same.rgba(), source.rgba());
        // Square source cropped to 16:9 keeps width and trims rows.
        let square =
            Bitmap::from_rgba(4, 4, (0..64).map(|value| value as u8).collect::<Vec<_>>()).unwrap();
        let cropped = cover_bitmap(&square, CARD_MEDIA_ASPECT);
        assert_eq!(cropped.size(), (4, 2));
        assert_eq!(cropped.rgba(), &square.rgba()[16..48]);
    }
}

#[cfg(test)]
mod widget_tests {
    use super::*;
    use cpui::{App, Ui};
    use cpui_test::{Harness, Role, Setup};

    #[test]
    fn uppercase_matches_str_to_uppercase() {
        let samples = ["", "grüße", "ß", "σ ς", "ﬃ", "İi", "hello world", "العربية"];
        for sample in samples {
            assert_eq!(
                Uppercase(sample).to_string(),
                sample.to_uppercase(),
                "uppercase mismatch for {sample:?}"
            );
        }
    }

    fn person(id: &str, username: &str, display_name: &str) -> Person {
        Person {
            id: id.to_string(),
            username: username.to_string(),
            display_name: display_name.to_string(),
            icon_url: None,
            registered_at: None,
            contact: None,
            meta: crate::store::ContactMeta::default(),
            presence: None,
        }
    }

    struct AvatarApp {
        avatars: HashMap<String, cpui::Bitmap>,
        people: Vec<Person>,
    }

    impl App for AvatarApp {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            for person in &self.people {
                avatar(ui, &self.avatars, person, 32.0, false);
            }
        }
    }

    #[test]
    fn avatar_labels_use_plain_display_name_with_fallbacks() {
        let app = AvatarApp {
            avatars: HashMap::new(),
            people: vec![
                person("a", "ada", "<b></b>"),
                person("b", "   ", "<b></b>"),
                person("c", "ada", "<b>Ada</b> Lovelace"),
            ],
        };
        let harness = Harness::with(Setup::new(), app);
        let labels = harness
            .all(Role::Image)
            .into_iter()
            .filter_map(|element| element.name().map(str::to_owned))
            .collect::<Vec<_>>();
        assert_eq!(labels, vec!["ada", "?", "Ada Lovelace"]);
    }

    struct CachedAvatarApp {
        cache: crate::media::AvatarCache,
        people: Vec<Person>,
    }

    impl App for CachedAvatarApp {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            for person in &self.people {
                avatar_cache(ui, &self.cache, person, 32.0, false);
            }
        }
    }

    #[test]
    fn avatar_cache_widget_renders_cached_bitmap_and_labels() {
        let mut cache = crate::media::AvatarCache::new(crate::media::AVATAR_CACHE_BUDGET_BYTES);
        cache.insert(
            "a",
            "https://example.test/a.png",
            Bitmap::from_rgba(1, 1, vec![255, 0, 0, 255]).unwrap(),
        );
        let app = CachedAvatarApp {
            cache,
            people: vec![person("a", "ada", "Ada"), person("b", "grace", "Grace")],
        };
        let harness = Harness::with(Setup::new(), app);
        let labels = harness
            .all(Role::Image)
            .into_iter()
            .filter_map(|element| element.name().map(str::to_owned))
            .collect::<Vec<_>>();
        assert_eq!(labels, vec!["Ada", "Grace"]);
    }
}
