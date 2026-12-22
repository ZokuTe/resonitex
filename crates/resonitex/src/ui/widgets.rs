use std::collections::HashMap;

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

const PANE_INSET: f32 = 6.0;
const PANE_GAP: f32 = 6.0;
const PANE_RADIUS: f32 = 10.0;

/// The frame-colored backdrop for a multi-pane page, matching the shell:
/// bordered cards sit inside it with a 6px gap and inset.
pub fn pane_frame_style(t: &cpui::Theme) -> cpui::Style {
    cpui::Style::row()
        .fill()
        .p(PANE_INSET)
        .gap(PANE_GAP)
        .bg(theme::frame_color(t))
}

/// A column card inside [`pane_frame_style`]. Every pane shares the same
/// background layer and border instead of being separated by background color.
pub fn pane_style(t: &cpui::Theme) -> cpui::Style {
    cpui::Style::column()
        .h_fill()
        .rounded(PANE_RADIUS)
        .bg(t.background)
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
    let Some(source) = image::RgbaImage::from_raw(width, height, bitmap.rgba().to_vec()) else {
        return bitmap.clone();
    };
    let resized = image::imageops::resize(
        &source,
        draw_w,
        draw_h,
        image::imageops::FilterType::CatmullRom,
    );
    let mut canvas = image::RgbaImage::new(canvas_w, canvas_h);
    image::imageops::overlay(
        &mut canvas,
        &resized,
        i64::from((canvas_w - draw_w) / 2),
        i64::from((canvas_h - draw_h) / 2),
    );
    Bitmap::from_rgba(canvas_w, canvas_h, canvas.into_raw()).unwrap_or_else(|| bitmap.clone())
}

/// The outer card for a media tile. It carries the card's base surface (the
/// third background level) and the text; the image sits in its own inner card
/// drawn by [`card_media`].
pub fn card_shell(ui: &mut Ui<'_>, selected: bool, content: impl FnOnce(&mut Ui<'_>)) -> Response {
    let t = ui.theme();
    let border = if selected { t.accent } else { t.border };
    let border_width = if selected { 2 } else { 1 };
    let hover_bg = t.muted;
    let (_, response) = ui
        .column()
        .w_fill()
        .rounded(CARD_RADIUS)
        .bg(t.surface)
        .border(border_width, border)
        .p(CARD_INSET)
        .hover(move |s| s.bg(hover_bg))
        .children_with_response(content);
    response
}

/// The image card nested inside a media tile. The preview keeps a fixed
/// aspect ratio, has its own rounded frame, and clips the cover-cropped bitmap.
pub fn card_media(ui: &mut Ui<'_>, image: Option<&Bitmap>, fallback: impl FnOnce(&mut Ui<'_>)) {
    let t = ui.theme();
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
            ui.image(image)
                .size(cpui::Sizing::Percent(1.0), cpui::Sizing::Percent(1.0));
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
        "arrow-up" => IconName::ArrowUp,
        "chat" => IconName::MessageSquare,
        "check" => IconName::Check,
        "compass" => IconName::Compass,
        "chevron-down" => IconName::ChevronDown,
        "chevron-left" => IconName::ChevronLeft,
        "chevron-right" => IconName::ChevronRight,
        "copy" => IconName::Copy,
        "download" => IconName::Download,
        "edit" => IconName::Edit,
        "external" => IconName::ExternalLink,
        "eye" => IconName::Eye,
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
        "user" => IconName::User,
        _ => IconName::Circle,
    }
}

/// Emits a built-in icon at the requested size and color. CPUI sizes icons
/// from the inherited text size, so a zero-gap row carries the size.
pub fn icon(ui: &mut Ui, name: &str, size: f32, color: Color) {
    ui.row()
        .gap(0)
        .text_size((size - 2.0).max(1.0))
        .text_color(color)
        .children(|ui| {
            ui.icon(map_icon(name));
        });
}

/// A borderless icon button; returns true when clicked.
pub fn icon_button(ui: &mut Ui, name: &str, tooltip: impl Into<String>) -> bool {
    let tooltip = tooltip.into();
    ui.button("")
        .ghost()
        .icon(map_icon(name))
        .tooltip(tooltip.clone())
        .aria_label(tooltip)
        .clicked()
}

pub fn avatar(
    ui: &mut Ui<'_>,
    avatars: &HashMap<String, cpui::Bitmap>,
    person: &Person,
    size: f32,
    _show_dot: bool,
) -> Response {
    let image = avatars.get(&person.id).cloned();
    let name = crate::ui::rtf::plain_text(&person.display_name);
    let tint = theme::avatar_tint(&person.id);
    let mut a = ui
        .avatar(name)
        .size(size)
        .bg(tint)
        .text_color(theme::c(theme::TEXT));
    if let Some(bitmap) = image.as_ref() {
        a = a.image(bitmap);
    }
    a.response()
}

pub fn section_label(ui: &mut Ui, text: &str) {
    let color = ui.theme().muted_foreground;
    ui.text(text.to_uppercase())
        .text_size(11.5)
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(color);
}

/// A compact choice chip used for filters, tabs and option groups. Selected
/// chips use a quiet accent tint instead of a solid primary fill so they do
/// not compete with the page's main action button.
pub fn choice_button(ui: &mut Ui, label: impl Into<String>, selected: bool) -> bool {
    choice_button_with_dot(ui, label.into(), selected, None)
}

pub fn choice_button_with_dot(
    ui: &mut Ui,
    label: impl Into<String>,
    selected: bool,
    dot: Option<Color>,
) -> bool {
    let t = ui.theme();
    let bg = if selected { t.muted } else { t.background };
    let border = if selected {
        t.accent.alpha(0.38)
    } else {
        t.border
    };
    let fg = if selected {
        t.foreground
    } else {
        t.muted_foreground
    };
    let hover_bg = t.muted;
    let label = label.into();
    let (_, response) = ui
        .row()
        .h(30)
        .px(10)
        .gap(6)
        .items_center()
        .rounded(8.0)
        .bg(bg)
        .border(1, border)
        .hover(move |s| s.bg(hover_bg))
        .children_with_response(|ui| {
            if let Some(dot) = dot {
                ui.container(cpui::Style::default().w(9).h(9).rounded(999.0).bg(dot));
            }
            ui.text(label).text_sm().text_color(fg);
        });
    response.clicked()
}

pub fn badge_text(tone: &str, ui: &mut Ui, text: &str) {
    match tone {
        "success" => {
            ui.badge(text).success();
        }
        "danger" => {
            ui.badge(text).danger();
        }
        "warning" => {
            ui.badge(text).warning();
        }
        _ => {
            ui.badge(text);
        }
    }
}

pub fn divider_h(ui: &mut Ui) {
    let t = ui.theme();
    ui.container(cpui::Style::row().w_fill().h(1).bg(t.border));
}

/// A full-width secondary navigation row. Selected rows stay neutral and rely
/// on the accent icon/text plus a slim indicator rather than a solid fill.
pub fn menu_choice(ui: &mut Ui, label: impl Into<String>, selected: bool) -> bool {
    let t = ui.theme();
    let bg = if selected { t.muted } else { t.background };
    let hover_bg = t.muted;
    let fg = if selected {
        t.foreground
    } else {
        t.muted_foreground
    };
    let label = label.into();
    let (_, response) = ui
        .row()
        .w_fill()
        .h(32)
        .px(8)
        .gap(7)
        .items_center()
        .rounded(6.0)
        .bg(bg)
        .hover(move |s| s.bg(hover_bg))
        .children_with_response(|ui| {
            if selected {
                ui.container(cpui::Style::default().w(3).h(14).rounded(2.0).bg(t.accent));
            }
            ui.text(label).text_sm().text_color(fg);
        });
    response.clicked()
}

/// A settings row with a right-aligned switch and a visible label.
pub fn switch_row(ui: &mut Ui, label: impl Into<String>, value: &mut bool) -> bool {
    let label = label.into();
    let aria = label.clone();
    let mut changed = false;
    ui.row()
        .w_fill()
        .items_center()
        .justify_between()
        .children(|ui| {
            ui.text(label).text_size(13.0);
            let response = ui.switch(value, "").aria_label(aria);
            if response.changed() {
                changed = true;
            }
        });
    changed
}
