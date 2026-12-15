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
        .size(px(size + 24.0))
        .rounded_full()
        .cursor_pointer()
        .text_color(color)
        .hover(|s| s.bg(theme::alpha(theme::TEXT, 0.07)))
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PillTone {
    Filled,
    Tonal,
    Quiet,
    Danger,
}

/// M3 Expressive-style pill button used by newer surfaces.
pub fn pill_button(
    id: impl Into<ElementId>,
    icon_name: Option<&'static str>,
    label: impl Into<SharedString>,
    tone: PillTone,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let label: SharedString = label.into();
    let fg: Rgba = match tone {
        PillTone::Filled => theme::c(theme::on_accent()),
        PillTone::Tonal => theme::c(theme::accent()),
        PillTone::Quiet => theme::c(theme::TEXT_DIM),
        PillTone::Danger => theme::c(theme::RED),
    };
    let mut button = div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .gap(px(6.0))
        .h(px(36.0))
        .px(px(14.0))
        .rounded_full()
        .text_size(px(theme::FS_SMALL + 0.5))
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .text_color(fg)
        .cursor_pointer()
        .on_click(on_click);
    button = match tone {
        PillTone::Filled => button
            .bg(theme::c(theme::accent()))
            .hover(|s| s.bg(theme::c(theme::accent_hover()))),
        PillTone::Tonal => button
            .bg(theme::c(theme::accent_dim()))
            .hover(|s| s.bg(theme::alpha(theme::accent(), 0.24))),
        PillTone::Quiet => button
            .bg(theme::c(theme::PANEL_SOFT))
            .border_1()
            .border_color(theme::c(theme::BORDER))
            .hover(|s| {
                s.bg(theme::c(theme::HOVER))
                    .text_color(theme::c(theme::TEXT))
            }),
        PillTone::Danger => button
            .bg(theme::alpha(theme::RED, 0.12))
            .border_1()
            .border_color(theme::alpha(theme::RED, 0.28))
            .hover(|s| s.bg(theme::alpha(theme::RED, 0.2))),
    };
    if let Some(icon_name) = icon_name {
        button = button.child(icon(icon_name, 13.0, fg));
    }
    button.child(label)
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
        .px(px(16.0))
        .rounded_full()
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
        .px(px(15.0))
        .rounded_full()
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
        .px(px(15.0))
        .rounded_full()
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
        .px(px(15.0))
        .rounded_full()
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
        .h(px(30.0))
        .px(px(13.0))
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
        .text_size(px(theme::FS_SMALL))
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
        .h(px(25.0))
        .px(px(10.0))
        .rounded_full()
        .bg(theme::alpha(theme::TEXT, 0.045))
        .border_1()
        .border_color(theme::c(theme::BORDER))
        .text_size(px(theme::FS_MICRO + 0.4))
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
        .gap(px(12.0))
        .size_full()
        .px(px(32.0))
        .child(
            div()
                .flex()
                .items_center()
                .justify_center()
                .size(px(56.0))
                .rounded(px(theme::RADIUS_MD))
                .bg(theme::c(theme::PANEL_SOFT))
                .border_1()
                .border_color(theme::c(theme::BORDER))
                .child(icon(icon_name, 22.0, theme::c(theme::TEXT_MUTED))),
        )
        .child(
            div()
                .text_size(px(15.0))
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

/// Icon action for a connected pill group. The hit area is inset from the
/// group border so hover/selected backgrounds are complete rounded pills.
pub fn group_icon_button(
    id: impl Into<ElementId>,
    name: &'static str,
    color: Rgba,
    active: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> gpui::AnyElement {
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .size(px(34.0))
        .flex_shrink_0()
        .rounded_full()
        .cursor_pointer()
        .when(active, |el| el.bg(theme::alpha(theme::accent(), 0.14)))
        .when(!active, |el| {
            el.hover(|s| s.bg(theme::alpha(theme::TEXT, 0.07)))
        })
        .on_click(on_click)
        .child(icon(name, 15.0, color))
        .into_any_element()
}

/// A connected pill container for icon actions, matching M3 Expressive
/// connected button groups.
pub fn pill_group(children: Vec<gpui::AnyElement>) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .justify_center()
        .flex_shrink_0()
        .h(px(theme::CONTROL_HEIGHT))
        .p(px(3.0))
        .rounded_full()
        .border_1()
        .border_color(theme::c(theme::BORDER))
        .bg(theme::c(theme::PANEL_SOFT))
        .children(children)
}

pub fn pill_group_divider() -> gpui::AnyElement {
    div()
        .w(px(1.0))
        .h(px(16.0))
        .flex_shrink_0()
        .bg(theme::c(theme::BORDER))
        .into_any_element()
}

/// Shared page header title block for consistent hierarchy across pages.
pub fn page_title(
    title: impl Into<SharedString>,
    subtitle: impl Into<SharedString>,
) -> impl IntoElement {
    let title: SharedString = title.into();
    let subtitle: SharedString = subtitle.into();
    div()
        .flex()
        .flex_col()
        .gap(px(2.0))
        .child(
            div()
                .w_full()
                .min_w(px(0.0))
                .truncate()
                .text_size(px(theme::FS_PAGE_TITLE))
                .line_height(px(theme::PAGE_TITLE_LINE))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .child(title),
        )
        .child(
            div()
                .w_full()
                .min_w(px(0.0))
                .truncate()
                .text_size(px(theme::FS_PAGE_SUBTITLE))
                .text_color(theme::c(theme::TEXT_MUTED))
                .child(subtitle),
        )
}

/// Column count and card width for a wrapping card grid.
///
/// `available` is the space inside the grid's horizontal padding. The result
/// subtracts the cards' 1px borders as well as the gaps, so a row of cards
/// fills the available width instead of leaving a strip on the right.
pub fn card_grid(available: f32, gap: f32, target: f32) -> (f32, f32) {
    let available = available.max(1.0);
    let mut columns = ((available + gap) / (target + gap)).floor().max(1.0);
    for _ in 0..24 {
        let width = (available - gap * (columns - 1.0) - 2.0 * columns) / columns;
        if width > target * 1.4 && columns < 24.0 {
            columns += 1.0;
            continue;
        }
        if width < target * 0.7 && columns > 1.0 {
            columns -= 1.0;
            continue;
        }
        return (columns, width.max(1.0));
    }
    (columns, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn card_grid_fills_the_available_width() {
        for available in [320.0, 500.0, 700.0, 1000.0, 1418.0, 1900.0] {
            let gap = 10.0;
            let (columns, width) = card_grid(available, gap, 196.0);
            let total = columns * width + (columns - 1.0) * gap + 2.0 * columns;
            assert!(
                (total - available).abs() < 0.01,
                "{columns} columns at {width} fill {total}, not {available}"
            );
        }
    }
}
