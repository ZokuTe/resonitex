use gpui::{AnyElement, Context, ObjectFit, Window, div, img, prelude::*, px};

use crate::events::Event;
use crate::format;
use crate::state::{ActivityFilter, ActivityTab, Page, Root};
use crate::theme;
use crate::ui::rtf::{RtfOptions, rtf_label};
use crate::ui::widgets::{empty_state, filter_pill, icon, section_label};

impl Root {
    pub(crate) fn render_activity(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if self.activity_tab == ActivityTab::Events {
            return self.render_events(cx);
        }
        self.render_activity_feed(cx)
    }

    fn render_activity_feed(&mut self, cx: &mut Context<Self>) -> AnyElement {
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
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(activity_tabs(self, cx))
                                    .child(
                                        div()
                                            .min_w_0()
                                            .truncate()
                                            .text_size(px(theme::FS_SMALL))
                                            .text_color(theme::c(theme::TEXT_MUTED))
                                            .child(self.l10n.text("activity-subtitle")),
                                    ),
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

impl Root {
    fn render_events(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let events = self.community_events.clone();
        let favorites = self.prefs.event_favorites.clone();
        let loading = self.community_events_loading;
        let error = self.community_events_error.clone();
        let thumbnails: Vec<String> = events.iter().filter_map(Event::image_url).collect();
        for url in thumbnails {
            self.ensure_asset_image(&url);
        }

        let content: AnyElement = if loading && events.is_empty() {
            empty_state(
                "activity",
                self.l10n.text("events-loading"),
                self.l10n.text("events-loading-body"),
            )
            .into_any_element()
        } else if let Some(error) = error.filter(|_| events.is_empty()) {
            let _ = error;
            div()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(12.0))
                .size_full()
                .child(
                    div()
                        .max_w(px(420.0))
                        .text_center()
                        .text_size(px(theme::FS_SMALL))
                        .line_height(px(18.0))
                        .text_color(theme::c(theme::TEXT_MUTED))
                        .child(self.l10n.text("events-error")),
                )
                .child(crate::ui::widgets::secondary_button(
                    "events-retry",
                    self.l10n.text("common-retry"),
                    cx.listener(|this, _, _, cx| this.load_community_events(cx)),
                ))
                .into_any_element()
        } else if events.is_empty() {
            empty_state(
                "activity",
                self.l10n.text("events-empty"),
                self.l10n.text("events-empty-body"),
            )
            .into_any_element()
        } else {
            let mut rows = div().flex().flex_col().gap(px(7.0)).py(px(14.0));
            for event in events {
                rows = rows.child(event_row(
                    &self.l10n,
                    &self.asset_images,
                    &event,
                    favorites.iter().any(|id| id == &event.id),
                    cx,
                ));
            }
            div()
                .id("events-scroll")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .child(
                    div()
                        .w_full()
                        .max_w(px(760.0))
                        .mx_auto()
                        .px(px(20.0))
                        .child(rows),
                )
                .into_any_element()
        };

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
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(activity_tabs(self, cx))
                                    .child(
                                        div()
                                            .text_size(px(theme::FS_SMALL))
                                            .text_color(theme::c(theme::TEXT_MUTED))
                                            .child(
                                                self.l10n.text_with(
                                                    "events-subtitle",
                                                    &[(
                                                        "count",
                                                        self.community_events
                                                            .len()
                                                            .to_string()
                                                            .as_str(),
                                                    )],
                                                ),
                                            ),
                                    ),
                            )
                            .child(crate::ui::widgets::icon_button(
                                "events-refresh",
                                "refresh",
                                14.0,
                                theme::c(theme::TEXT_MUTED),
                                cx.listener(|this, _, _, cx| this.load_community_events(cx)),
                            )),
                    ),
            )
            .child(content)
            .into_any_element()
    }
}

fn activity_tabs(root: &Root, cx: &mut Context<Root>) -> AnyElement {
    div()
        .flex()
        .items_center()
        .gap(px(6.0))
        .child(crate::ui::widgets::filter_pill(
            "activity-tab-feed",
            root.l10n.text("activity-tab-feed"),
            root.activity_tab == ActivityTab::Feed,
            cx.listener(|this, _, _, cx| this.set_activity_tab(ActivityTab::Feed, cx)),
        ))
        .child(crate::ui::widgets::filter_pill(
            "activity-tab-events",
            root.l10n.text("activity-tab-events"),
            root.activity_tab == ActivityTab::Events,
            cx.listener(|this, _, _, cx| this.set_activity_tab(ActivityTab::Events, cx)),
        ))
        .into_any_element()
}

fn event_row(
    l10n: &crate::i18n::Localizer,
    images: &std::collections::HashMap<String, std::sync::Arc<gpui::Image>>,
    event: &Event,
    favorite: bool,
    cx: &mut Context<Root>,
) -> AnyElement {
    let event_id = event.id.clone();
    let url = event.web_url();
    let title = event.name.clone();
    let community = event.community_name.clone();
    let description = crate::ui::rtf::plain_text(&event.description);
    let when = event
        .start()
        .map(|time| {
            let start = format!(
                "{} · {}",
                format::full_date(time, l10n),
                format::clock(time)
            );
            match event.end() {
                Some(end) if end.date_naive() == time.date_naive() => {
                    format!("{start}–{}", format::clock(end))
                }
                _ => start,
            }
        })
        .unwrap_or_default();
    let tags = event.tags();
    let location = event
        .location_str
        .as_deref()
        .filter(|value| !value.is_empty())
        .map(str::to_string);
    let image = event.image_url().and_then(|url| images.get(&url).cloned());
    let has_image = image.is_some();
    let open_url = url.clone();

    let row = div()
        .id(gpui::SharedString::from(format!("event-card-{event_id}")))
        .flex()
        .items_center()
        .gap(px(12.0))
        .p(px(10.0))
        .rounded(px(theme::RADIUS_MD))
        .border_1()
        .border_color(theme::c(theme::BORDER))
        .bg(theme::c(theme::PANEL))
        .when(open_url.is_some(), |el| {
            el.cursor_pointer().hover(|s| s.bg(theme::c(theme::HOVER)))
        })
        .when_some(open_url, |el, url| {
            el.on_click(cx.listener(move |_, _, _, cx| cx.open_url(&url)))
        })
        .child(
            div()
                .w(px(92.0))
                .h(px(58.0))
                .flex_shrink_0()
                .rounded(px(theme::RADIUS_SM))
                .overflow_hidden()
                .bg(theme::c(theme::CARD))
                .when_some(image, |el, image| {
                    el.child(img(image).size_full().object_fit(ObjectFit::Cover))
                })
                .when(!has_image, |el| {
                    el.flex().items_center().justify_center().child(icon(
                        "activity",
                        20.0,
                        theme::c(theme::TEXT_FAINT),
                    ))
                }),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(
                    div()
                        .truncate()
                        .text_size(px(theme::FS_BODY))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(theme::c(theme::TEXT))
                        .child(title),
                )
                .child(
                    div()
                        .truncate()
                        .text_size(px(theme::FS_MICRO))
                        .text_color(theme::c(theme::TEXT_MUTED))
                        .child(format!("{community} · {when}")),
                )
                .when_some(location, |el, location| {
                    el.child(
                        div()
                            .truncate()
                            .text_size(px(theme::FS_MICRO))
                            .text_color(theme::c(theme::TEXT_FAINT))
                            .child(location),
                    )
                })
                .when(!description.is_empty(), |el| {
                    el.child(
                        div()
                            .truncate()
                            .text_size(px(theme::FS_SMALL))
                            .text_color(theme::c(theme::TEXT_DIM))
                            .child(description),
                    )
                })
                .when(!tags.is_empty(), |el| {
                    el.child(
                        div()
                            .flex()
                            .gap(px(4.0))
                            .children(tags.into_iter().take(3).map(crate::ui::widgets::tag)),
                    )
                }),
        )
        .child(
            div()
                .id(gpui::SharedString::from(format!(
                    "event-favorite-{event_id}"
                )))
                .flex()
                .items_center()
                .justify_center()
                .size(px(32.0))
                .flex_shrink_0()
                .rounded(px(theme::RADIUS_SM))
                .cursor_pointer()
                .hover(|s| s.bg(theme::c(theme::HOVER)))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.toggle_event_favorite(event_id.clone(), cx);
                }))
                .child(icon(
                    "pin",
                    14.0,
                    if favorite {
                        theme::c(theme::accent())
                    } else {
                        theme::c(theme::TEXT_FAINT)
                    },
                )),
        );
    row.into_any_element()
}
