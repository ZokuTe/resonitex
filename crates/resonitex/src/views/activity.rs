use gpui::{AnyElement, Context, Window, div, prelude::*, px};

use crate::format;
use crate::state::{ActivityFilter, Page, Root};
use crate::theme;
use crate::ui::rtf::{RtfOptions, rtf_label};
use crate::ui::widgets::{empty_state, filter_pill, icon, section_label};

impl Root {
    pub(crate) fn render_activity(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let filter = self.activity_filter;
        let events: Vec<_> = self
            .events
            .iter()
            .filter(|event| match filter {
                ActivityFilter::All => true,
                ActivityFilter::Presence => event.kind == "presence",
                ActivityFilter::Contacts => event.kind == "contact",
            })
            .cloned()
            .collect();

        let mut rows: Vec<AnyElement> = Vec::new();
        let mut last_day: Option<(i32, u32, u32)> = None;
        for event in events {
            let day = format::day_key(event.at);
            if last_day != Some(day) {
                last_day = Some(day);
                rows.push(
                    div()
                        .pt(px(18.0))
                        .pb(px(6.0))
                        .child(section_label(format::day_label(event.at, &self.l10n)))
                        .into_any_element(),
                );
            }
            let icon_name = if event.kind == "contact" {
                "users"
            } else {
                "world"
            };
            let color = if event.kind == "contact" {
                theme::accent()
            } else {
                theme::BLUE
            };
            let user_id = event.user_id.clone();
            let person = user_id.as_ref().and_then(|id| self.people.get(id)).cloned();
            let mut row = div()
                .id(gpui::SharedString::from(format!("event-{}", event.id)))
                .flex()
                .items_center()
                .gap(px(10.0))
                .h(px(38.0))
                .px(px(8.0))
                .rounded(px(6.0))
                .text_size(px(12.5))
                .text_color(theme::c(theme::TEXT_DIM))
                .child(
                    div()
                        .w(px(42.0))
                        .flex_shrink_0()
                        .text_size(px(theme::FS_MICRO))
                        .text_color(theme::c(theme::TEXT_FAINT))
                        .child(format::clock(event.at)),
                )
                .child(match &person {
                    Some(person) => {
                        crate::ui::widgets::avatar(&self.avatars, person, 20.0).into_any_element()
                    }
                    None => div()
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(20.0))
                        .rounded_full()
                        .bg(theme::c(theme::CARD))
                        .child(icon(icon_name, 10.0, theme::c(color)))
                        .into_any_element(),
                })
                .child(div().flex_1().min_w_0().child({
                    let localized = match (event.i18n_key.as_deref(), event.i18n_args.as_deref()) {
                        (Some(key), Some(args)) => {
                            serde_json::from_str::<std::collections::HashMap<String, String>>(args)
                                .ok()
                                .map(|args| self.l10n.text_map(key, &args))
                        }
                        _ => None,
                    };
                    let detail = localized.unwrap_or_else(|| event.detail.clone());
                    rtf_label(
                        &detail,
                        RtfOptions::new(12.5, 16.0, theme::TEXT_DIM).truncate(true),
                    )
                }));
            if let Some(user_id) = user_id {
                row = row
                    .cursor_pointer()
                    .hover(|s| s.bg(theme::c(theme::HOVER)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if this.people.contains_key(&user_id) {
                            this.page_contact = Some(user_id.clone());
                            this.set_page(Page::Contacts, cx);
                        }
                    }));
            }
            rows.push(row.into_any_element());
        }

        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .rounded_tl(px(theme::WINDOW_RADIUS))
            .bg(theme::c(theme::BG))
            .child(
                div()
                    .h(px(theme::COMPACT_HEADER_HEIGHT))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .border_b_1()
                    .border_color(theme::c(theme::BORDER))
                    .child(
                        div()
                            .w_full()
                            .max_w(px(760.0))
                            .mx_auto()
                            .px(px(20.0))
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(px(theme::FS_SMALL))
                                    .text_color(theme::c(theme::TEXT_MUTED))
                                    .child(self.l10n.text("activity-subtitle")),
                            )
                            .child(
                                div()
                                    .flex()
                                    .gap(px(6.0))
                                    .child(filter_pill(
                                        "activity-all",
                                        self.l10n.text("activity-filter-all"),
                                        filter == ActivityFilter::All,
                                        cx.listener(|this, _, _, cx| {
                                            this.activity_filter = ActivityFilter::All;
                                            cx.notify();
                                        }),
                                    ))
                                    .child(filter_pill(
                                        "activity-presence",
                                        self.l10n.text("activity-filter-presence"),
                                        filter == ActivityFilter::Presence,
                                        cx.listener(|this, _, _, cx| {
                                            this.activity_filter = ActivityFilter::Presence;
                                            cx.notify();
                                        }),
                                    ))
                                    .child(filter_pill(
                                        "activity-contacts",
                                        self.l10n.text("activity-filter-contacts"),
                                        filter == ActivityFilter::Contacts,
                                        cx.listener(|this, _, _, cx| {
                                            this.activity_filter = ActivityFilter::Contacts;
                                            cx.notify();
                                        }),
                                    )),
                            ),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .id("activity-scroll")
                    .overflow_y_scroll()
                    .child(
                        div().w_full().px(px(20.0)).child(
                            div()
                                .w_full()
                                .max_w(px(760.0))
                                .mx_auto()
                                .pb(px(24.0))
                                .children(rows),
                        ),
                    )
                    .when(self.events.is_empty(), |el| {
                        el.child(empty_state(
                            "activity",
                            self.l10n.text("activity-empty-title"),
                            self.l10n.text("activity-empty-body"),
                        ))
                    }),
            )
            .into_any_element()
    }
}
