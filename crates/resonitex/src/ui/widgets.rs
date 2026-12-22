use std::collections::HashMap;

use cpui::{Color, FontWeight, IconName, Response, Ui};

use crate::state::Person;
use crate::theme;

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
