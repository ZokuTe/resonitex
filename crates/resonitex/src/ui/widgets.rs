use std::sync::Arc;

use gpui::{
    App, ClickEvent, ElementId, Image, ObjectFit, Rgba, SharedString, Window, div, img, prelude::*,
    px, svg,
};

use crate::state::Person;
use crate::theme;

pub fn icon(name: &'static str, size: f32, color: Rgba) -> impl IntoElement {
    svg()
        .path(format!("icons/{name}.svg"))
        .size(px(size))
        .flex_shrink_0()
        .text_color(color)
}

pub fn icon_button(
    id: impl Into<ElementId>,
    name: &'static str,
    size: f32,
    color: Rgba,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .size(px(size + 14.0))
        .rounded(px(theme::RADIUS_SM))
        .cursor_pointer()
        .text_color(color)
        .hover(|s| s.bg(theme::c(theme::HOVER)))
        .on_click(on_click)
        .child(icon(name, size, color))
}

pub fn avatar(
    avatars: &std::collections::HashMap<String, Arc<Image>>,
    person: &Person,
    size: f32,
) -> impl IntoElement {
    let tint = theme::avatar_tint(&person.id);
    let mut circle = div()
        .flex()
        .items_center()
        .justify_center()
        .size(px(size))
        .rounded_full()
        .bg(tint)
        .overflow_hidden()
        .flex_shrink_0()
        .text_color(theme::c(theme::TEXT))
        .text_size(px((size * 0.36).max(10.0)))
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .line_height(px(size));
    if let Some(image) = avatars.get(&person.id) {
        circle = circle.child(
            img(image.clone())
                .size(px(size))
                .rounded_full()
                .object_fit(ObjectFit::Cover),
        );
    } else {
        circle = circle.child(person.initial());
    }
    circle
}

pub fn avatar_with_dot(
    avatars: &std::collections::HashMap<String, Arc<Image>>,
    person: &Person,
    size: f32,
    ring: u32,
    show_dot: bool,
) -> impl IntoElement {
    let dot = person
        .presence
        .as_ref()
        .map(|p| theme::presence_color(Some(p)));
    div()
        .relative()
        .flex_shrink_0()
        .size(px(size))
        .child(avatar(avatars, person, size))
        .when(show_dot, |el| {
            el.child(
                div()
                    .absolute()
                    .right(px(-1.0))
                    .bottom(px(-1.0))
                    .size(px(if size >= 40.0 { 11.0 } else { 9.0 }))
                    .rounded_full()
                    .bg(dot.unwrap_or(theme::c(theme::TEXT_FAINT)))
                    .border_2()
                    .border_color(theme::c(ring)),
            )
        })
}

pub fn section_label(text: impl Into<SharedString>) -> impl IntoElement {
    div()
        .text_size(px(theme::FS_MICRO))
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .text_color(theme::c(theme::TEXT_MUTED))
        .child(text.into().to_uppercase())
}

pub fn primary_button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .h(px(36.0))
        .px(px(15.0))
        .rounded(px(theme::RADIUS_SM))
        .bg(theme::c(theme::accent()))
        .text_color(theme::c(theme::on_accent()))
        .text_size(px(theme::FS_SMALL + 0.5))
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .cursor_pointer()
        .hover(|s| s.bg(theme::c(theme::accent_hover())))
        .on_click(on_click)
        .child(label.into())
}

pub fn secondary_button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .h(px(36.0))
        .px(px(14.0))
        .rounded(px(theme::RADIUS_SM))
        .border_1()
        .border_color(theme::c(theme::BORDER_STRONG))
        .text_color(theme::c(theme::TEXT))
        .text_size(px(theme::FS_SMALL + 0.5))
        .font_weight(gpui::FontWeight::MEDIUM)
        .cursor_pointer()
        .hover(|s| s.bg(theme::c(theme::HOVER)))
        .on_click(on_click)
        .child(label.into())
}

pub fn danger_button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .h(px(36.0))
        .px(px(14.0))
        .rounded(px(theme::RADIUS_SM))
        .border_1()
        .border_color(theme::c(theme::SUB_RED))
        .text_color(theme::c(theme::RED))
        .text_size(px(theme::FS_SMALL + 0.5))
        .font_weight(gpui::FontWeight::MEDIUM)
        .cursor_pointer()
        .hover(|s| s.bg(theme::c(theme::DARK_RED)))
        .on_click(on_click)
        .child(label.into())
}

pub fn danger_button_disabled(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
) -> impl IntoElement {
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .h(px(36.0))
        .px(px(14.0))
        .rounded(px(theme::RADIUS_SM))
        .border_1()
        .border_color(theme::c(theme::BORDER))
        .text_color(theme::c(theme::TEXT_FAINT))
        .text_size(px(theme::FS_SMALL + 0.5))
        .font_weight(gpui::FontWeight::MEDIUM)
        .child(label.into())
}

pub fn text_button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    div()
        .id(id)
        .cursor_pointer()
        .text_size(px(theme::FS_SMALL))
        .text_color(theme::c(theme::TEXT_DIM))
        .hover(|s| s.text_color(theme::c(theme::TEXT)))
        .on_click(on_click)
        .child(label.into())
}

pub fn filter_pill(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    active: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let label: SharedString = label.into();
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .h(px(26.0))
        .px(px(11.0))
        .rounded_full()
        .border_1()
        .border_color(if active {
            theme::accent_line()
        } else {
            theme::c(theme::BORDER)
        })
        .bg(if active {
            theme::c(theme::accent_dim())
        } else {
            theme::c(theme::PANEL)
        })
        .text_size(px(theme::FS_SMALL - 0.5))
        .font_weight(gpui::FontWeight::MEDIUM)
        .text_color(if active {
            theme::c(theme::accent())
        } else {
            theme::c(theme::TEXT_DIM)
        })
        .cursor_pointer()
        .when(!active, |el| el.hover(|s| s.bg(theme::c(theme::HOVER))))
        .on_click(on_click)
        .child(label)
}

pub fn badge(label: impl Into<SharedString>, bg: u32, fg: u32) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .justify_center()
        .h(px(18.0))
        .min_w(px(18.0))
        .px(px(6.0))
        .rounded_full()
        .bg(theme::c(bg))
        .text_color(theme::c(fg))
        .text_size(px(theme::FS_MICRO))
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .child(label.into())
}

pub fn tag(tag: impl Into<SharedString>) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .h(px(22.0))
        .px(px(8.0))
        .rounded(px(4.0))
        .bg(theme::c(theme::CARD))
        .border_1()
        .border_color(theme::c(theme::BORDER))
        .text_size(px(theme::FS_SMALL - 0.5))
        .text_color(theme::c(theme::TEXT_DIM))
        .child(tag.into())
}

pub fn empty_state(
    icon_name: &'static str,
    title: impl Into<SharedString>,
    body: impl Into<SharedString>,
) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(10.0))
        .size_full()
        .px(px(32.0))
        .child(
            div()
                .flex()
                .items_center()
                .justify_center()
                .size(px(42.0))
                .rounded_full()
                .bg(theme::c(theme::CARD))
                .child(icon(icon_name, 18.0, theme::c(theme::TEXT_MUTED))),
        )
        .child(
            div()
                .text_size(px(theme::FS_BODY))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(theme::c(theme::TEXT_DIM))
                .child(title.into()),
        )
        .child(
            div()
                .max_w(px(300.0))
                .text_center()
                .text_size(px(theme::FS_SMALL))
                .line_height(px(18.0))
                .text_color(theme::c(theme::TEXT_MUTED))
                .child(body.into()),
        )
}

pub fn divider() -> impl IntoElement {
    div().h(px(1.0)).w_full().bg(theme::c(theme::BORDER))
}

pub fn initials_avatar(id: &str, name: &str, size: f32) -> impl IntoElement {
    let tint = theme::avatar_tint(id);
    let name = crate::ui::rtf::plain_text(name);
    let initial = name
        .trim()
        .chars()
        .next()
        .map(|c| c.to_uppercase().collect::<String>())
        .unwrap_or_else(|| "?".into());
    div()
        .flex()
        .items_center()
        .justify_center()
        .size(px(size))
        .flex_shrink_0()
        .rounded_full()
        .bg(tint)
        .text_color(theme::c(theme::TEXT))
        .text_size(px((size * 0.36).max(10.0)))
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .child(initial)
}
