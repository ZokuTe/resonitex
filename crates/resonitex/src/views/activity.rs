use chrono::{DateTime, Datelike, FixedOffset, Timelike, Utc};
use cpui::{Style, Ui};

use crate::events::Event;
use crate::format;
use crate::i18n::Language;
use crate::state::{ActivityFilter, ActivityTab, Root};
use crate::theme;
use crate::ui::rtf::{RtfOptions, plain_text, rtf_label};
use crate::ui::widgets::{card_media_state, card_shell, icon_button, pane_style, section_label};

pub(crate) enum ActivityFeedRow {
    Day(DateTime<Utc>),
    Event(usize),
}

pub(crate) struct CommunityEventCard {
    pub id: String,
    pub title: String,
    pub description: String,
    pub when: String,
    pub date: Option<String>,
    pub meta: String,
    pub tags: Vec<String>,
    pub image_url: Option<String>,
    pub web_url: Option<String>,
}

pub(crate) const COMMUNITY_EVENT_DESC_CHARS: usize = 240;
pub(crate) const COMMUNITY_EVENT_TITLE_CHARS: usize = 160;
pub(crate) const COMMUNITY_EVENT_TAG_LIMIT: usize = 2;

pub(crate) struct CommunityEventsCache {
    pub language: Language,
    pub offset_seconds: i32,
    pub cards: std::sync::Arc<Vec<CommunityEventCard>>,
}

fn truncate_chars(text: &str, max: usize) -> String {
    if max == 0 {
        return String::new();
    }
    if text.chars().count() <= max {
        return text.to_string();
    }
    let mut output: String = text.chars().take(max.saturating_sub(1)).collect();
    output.push('…');
    output
}

fn fixed_offset(offset_seconds: i32) -> FixedOffset {
    FixedOffset::east_opt(offset_seconds)
        .or_else(|| FixedOffset::east_opt(0))
        .expect("zero UTC offset is valid")
}

fn clock_in(at: DateTime<Utc>, offset: &FixedOffset) -> String {
    let local = at.with_timezone(offset);
    format!("{:02}:{:02}", local.hour(), local.minute())
}

fn full_date_in(at: DateTime<Utc>, offset: &FixedOffset, language: Language) -> String {
    let local = at.with_timezone(offset);
    match language {
        Language::En => local.format("%-d %B %Y").to_string(),
        Language::Zh | Language::Ja => local.format("%Y年%-m月%-d日").to_string(),
    }
}

fn event_date_in(
    at: DateTime<Utc>,
    offset: &FixedOffset,
    language: Language,
) -> Option<(String, String)> {
    let local = at.with_timezone(offset);
    let month = match language {
        Language::En => local.format("%b").to_string().to_uppercase(),
        _ => format!("{}月", local.month()),
    };
    Some((local.day().to_string(), month))
}

#[cfg(test)]
pub(crate) fn group_activity_rows(
    rows: &[(crate::store::EventRow, String)],
    offset_seconds: i32,
) -> Vec<ActivityFeedRow> {
    let offset = fixed_offset(offset_seconds);
    let mut feed = Vec::new();
    let mut last_day = None;
    for (index, (event, _)) in rows.iter().enumerate() {
        let day = event.at.with_timezone(&offset).date_naive();
        if last_day != Some(day) {
            last_day = Some(day);
            feed.push(ActivityFeedRow::Day(event.at));
        }
        feed.push(ActivityFeedRow::Event(index));
    }
    feed
}

pub(crate) fn group_activity_indices(
    events: &[crate::store::EventRow],
    indices: &[usize],
    offset_seconds: i32,
) -> Vec<ActivityFeedRow> {
    let offset = fixed_offset(offset_seconds);
    let mut feed = Vec::new();
    let mut last_day = None;
    for (position, &event_index) in indices.iter().enumerate() {
        let Some(event) = events.get(event_index) else {
            continue;
        };
        let day = event.at.with_timezone(&offset).date_naive();
        if last_day != Some(day) {
            last_day = Some(day);
            feed.push(ActivityFeedRow::Day(event.at));
        }
        feed.push(ActivityFeedRow::Event(position));
    }
    feed
}

pub(crate) fn build_event_cards(
    events: &[Event],
    language: Language,
    offset_seconds: i32,
) -> Vec<CommunityEventCard> {
    let offset = fixed_offset(offset_seconds);
    events
        .iter()
        .map(|event| {
            let start = event.start();
            let end = event.end();
            let when = start
                .map(|time| {
                    let start_text = format!(
                        "{} · {}",
                        full_date_in(time, &offset, language),
                        clock_in(time, &offset)
                    );
                    match end {
                        Some(end) if end.date_naive() == time.date_naive() => {
                            format!("{start_text}–{}", clock_in(end, &offset))
                        }
                        _ => start_text,
                    }
                })
                .unwrap_or_default();
            let date = start
                .and_then(|time| event_date_in(time, &offset, language))
                .map(|(day, month)| format!("{day} {month}"));
            let mut meta = event.community_name.clone();
            if let Some(location) = event
                .location_str
                .as_deref()
                .filter(|value| !value.is_empty())
            {
                if !meta.is_empty() {
                    meta.push_str(" · ");
                }
                meta.push_str(location);
            }
            CommunityEventCard {
                id: event.id.clone(),
                title: truncate_chars(&event.name, COMMUNITY_EVENT_TITLE_CHARS),
                description: truncate_chars(
                    &plain_text(&event.description),
                    COMMUNITY_EVENT_DESC_CHARS,
                ),
                when,
                date,
                meta,
                tags: event
                    .tags()
                    .into_iter()
                    .take(COMMUNITY_EVENT_TAG_LIMIT)
                    .collect(),
                image_url: event.image_url(),
                web_url: event.web_url(),
            }
        })
        .collect()
}

impl Root {
    pub(crate) fn ensure_community_events_locale(&mut self) {
        if self.window_hidden
            || self.page != crate::state::Page::Activity
            || self.activity_tab != ActivityTab::Events
        {
            return;
        }
        let language = self.l10n.language();
        let offset_seconds = format::local_offset_seconds();
        let mismatch = self.community_events_cache.as_ref().is_some_and(|cache| {
            cache.language != language || cache.offset_seconds != offset_seconds
        }) || self.community_events_request.is_some_and(
            |(requested_language, requested_offset)| {
                requested_language != language || requested_offset != offset_seconds
            },
        );
        if mismatch {
            self.clear_community_events();
            self.load_community_events();
        }
    }

    pub(crate) fn community_event_cards(&mut self) -> std::sync::Arc<Vec<CommunityEventCard>> {
        self.ensure_community_events_locale();
        self.community_events_cache.as_ref().map_or_else(
            || std::sync::Arc::new(Vec::new()),
            |cache| cache.cards.clone(),
        )
    }

    pub(crate) fn activity_feed_rows(
        &mut self,
    ) -> (
        std::sync::Arc<Vec<usize>>,
        std::sync::Arc<Vec<String>>,
        std::sync::Arc<Vec<ActivityFeedRow>>,
    ) {
        let filter = self.activity_filter;
        let language = self.l10n.language();
        let revision = self.activity_revision;
        let offset_seconds = format::local_offset_seconds();
        if let Some(cache) = &self.activity_view_cache
            && cache.filter == filter
            && cache.language == language
            && cache.revision == revision
            && cache.offset_seconds == offset_seconds
        {
            return (
                cache.indices.clone(),
                cache.localized.clone(),
                cache.feed.clone(),
            );
        }
        let indices: Vec<usize> = self
            .events
            .iter()
            .enumerate()
            .filter(|(_, event)| match filter {
                ActivityFilter::All => true,
                ActivityFilter::Presence => event.kind == "presence",
                ActivityFilter::Contacts => event.kind == "contact",
            })
            .map(|(index, _)| index)
            .collect();
        let localized: Vec<String> = indices
            .iter()
            .map(|&index| {
                let event = &self.events[index];
                let localized = match (event.i18n_key.as_deref(), event.i18n_args.as_deref()) {
                    (Some(key), Some(args)) => {
                        serde_json::from_str::<std::collections::HashMap<String, String>>(args)
                            .ok()
                            .map(|args| self.l10n.text_map(key, &args))
                    }
                    _ => None,
                };
                localized.unwrap_or_else(|| event.detail.clone())
            })
            .collect();
        let indices = std::sync::Arc::new(indices);
        let localized = std::sync::Arc::new(localized);
        let feed = std::sync::Arc::new(group_activity_indices(
            &self.events,
            &indices,
            offset_seconds,
        ));
        self.activity_view_cache = Some(crate::state::ActivityViewCache {
            filter,
            language,
            revision,
            offset_seconds,
            indices: indices.clone(),
            localized: localized.clone(),
            feed: feed.clone(),
        });
        (indices, localized, feed)
    }

    pub(crate) fn render_activity(&mut self, ui: &mut Ui<'_>) {
        let t = ui.theme();
        ui.container(pane_style(&t).w_fill().min_w(0))
            .children(|ui| self.render_activity_content(ui));
    }

    fn render_activity_content(&mut self, ui: &mut Ui<'_>) {
        if self.activity_tab == ActivityTab::Events {
            self.render_events(ui);
        } else {
            self.render_activity_feed(ui);
        }
    }

    fn activity_tabs(&mut self, ui: &mut Ui<'_>) {
        let mut selected = self.activity_tab;
        let feed_label = self.l10n.text("activity-tab-feed");
        let events_label = self.l10n.text("activity-tab-events");
        let aria = self.l10n.text("activity-title");
        let changed = ui
            .segmented(&mut selected)
            .small()
            .aria_label(aria)
            .children(|group| {
                group.item(ActivityTab::Feed, feed_label.as_str());
                group.item(ActivityTab::Events, events_label.as_str());
            });
        if changed {
            self.set_activity_tab(selected);
        }
    }

    fn render_activity_feed(&mut self, ui: &mut Ui<'_>) {
        let l10n_title = self.l10n.text("activity-title");
        let l10n_sub = self.l10n.text("activity-subtitle");
        ui.column().fill().children(|ui| {
            ui.row().w_fill().justify_center().children(|ui| {
                ui.column()
                    .w_fill()
                    .max_w(860)
                    .px(18)
                    .pt(14)
                    .pb(10)
                    .gap(8)
                    .children(|ui| {
                        ui.row().w_fill().items_center().children(|ui| {
                            ui.column().gap(1).children(|ui| {
                                ui.text(l10n_title).text_size(20.0).font_semibold();
                                ui.text(l10n_sub).text_size(12.2).muted();
                            });
                            ui.spacer();
                            self.activity_tabs(ui);
                        });
                        let mut selected_filter = self.activity_filter;
                        let all_label = self.l10n.text("activity-filter-all");
                        let presence_label = self.l10n.text("activity-filter-presence");
                        let contacts_label = self.l10n.text("activity-filter-contacts");
                        let aria = self.l10n.text("activity-filter-all");
                        if ui
                            .segmented(&mut selected_filter)
                            .small()
                            .aria_label(aria)
                            .children(|group| {
                                group.item(ActivityFilter::All, all_label.as_str());
                                group.item(ActivityFilter::Presence, presence_label.as_str());
                                group.item(ActivityFilter::Contacts, contacts_label.as_str());
                            })
                        {
                            self.activity_filter = selected_filter;
                        }
                    });
            });
            // Recompute after the header controls: switching tabs clears
            // `self.events` and switching filters changes the index list, so a
            // snapshot taken before this point would be stale for the list
            // rendered below.
            let (indices, localized, feed) = self.activity_feed_rows();
            ui.separator();
            if indices.is_empty() {
                ui.empty(self.l10n.text("activity-empty-title"))
                    .icon(cpui::IconName::History)
                    .description(self.l10n.text("activity-empty-body"));
            } else {
                ui.row()
                    .w_fill()
                    .h_fill()
                    .min_h(0)
                    .justify_center()
                    .children(|ui| {
                        ui.container(Style::column().fill().max_w(860).px(18).py(10))
                            .children(|ui| {
                                let key_feed = feed.clone();
                                let key_indices = indices.clone();
                                ui.list(feed.len())
                                    .estimated_row_height(48)
                                    .scrollbar(cpui::Scrollbar::Auto)
                                    .scrollbar_gutter()
                                    .fill()
                                    .row_key(move |row| match &key_feed[row] {
                                        ActivityFeedRow::Day(at) => {
                                            (0u8, 0usize, at.timestamp_millis())
                                        }
                                        ActivityFeedRow::Event(position) => (
                                            1,
                                            key_indices
                                                .get(*position)
                                                .copied()
                                                .unwrap_or(usize::MAX),
                                            0,
                                        ),
                                    })
                                    .show(|ui, row| match &feed[row] {
                                        ActivityFeedRow::Day(at) => {
                                            let label = format::day_label(*at, &self.l10n);
                                            ui.container(Style::default().w_fill().pt(8).pb(4))
                                                .children(|ui| {
                                                    section_label(ui, &label);
                                                });
                                        }
                                        ActivityFeedRow::Event(position) => {
                                            let Some(&event_index) = indices.get(*position) else {
                                                return;
                                            };
                                            let Some(event) = self.events.get(event_index) else {
                                                // A click earlier in this frame may
                                                // have switched pages/tabs and
                                                // cleared the events list.
                                                return;
                                            };
                                            let (event_at, is_contact, user_id) = (
                                                event.at,
                                                event.kind == "contact",
                                                event.user_id.clone(),
                                            );
                                            let Some(detail) = localized.get(*position) else {
                                                return;
                                            };
                                            let icon_name =
                                                if is_contact { "users" } else { "world" };
                                            let theme = ui.theme();
                                            let color = if is_contact {
                                                theme.accent
                                            } else {
                                                theme::c(theme::BLUE)
                                            };
                                            let person = user_id
                                                .as_ref()
                                                .and_then(|id| self.people.get(id))
                                                .cloned();
                                            let tt = ui.theme();
                                            let (_, row) = ui
                                                .row()
                                                .w_fill()
                                                .min_h(42)
                                                .px(10)
                                                .gap(10)
                                                .items_center()
                                                .rounded(8.0)
                                                .text_size(12.5)
                                                .text_color(tt.muted_foreground)
                                                .hover(move |s| s.bg(tt.muted))
                                                .active(move |s| s.bg(tt.secondary))
                                                .children_with_response(|ui| {
                                                    ui.text(format::clock(event_at))
                                                        .text_size(11.0)
                                                        .muted()
                                                        .tabular_nums(true)
                                                        .w(44);
                                                    if let Some(person) = &person {
                                                        self.ensure_person_avatar(person);
                                                        crate::ui::widgets::avatar_cache(
                                                            ui,
                                                            &self.avatars,
                                                            person,
                                                            22.0,
                                                            false,
                                                        );
                                                    } else {
                                                        crate::ui::widgets::icon(
                                                            ui, icon_name, 15.0, color,
                                                        );
                                                    }
                                                    rtf_label(
                                                        ui,
                                                        detail,
                                                        RtfOptions::new(
                                                            12.5,
                                                            17.0,
                                                            theme::TEXT_DIM,
                                                        )
                                                        .truncate(true),
                                                    );
                                                });
                                            if row.clicked() {
                                                if let Some(user_id) = user_id {
                                                    if self.people.contains_key(&user_id) {
                                                        self.open_contact(user_id);
                                                    }
                                                }
                                            }
                                        }
                                    });
                            });
                    });
            }
        });
    }

    fn render_events(&mut self, ui: &mut Ui<'_>) {
        let cards = self.community_event_cards();
        let title = self.l10n.text("activity-title");
        let loading = self.community_events_loading;
        let subtitle = if loading && cards.is_empty() {
            self.l10n.text("events-loading")
        } else {
            let count = cards.len().to_string();
            self.l10n
                .text_with("events-subtitle", &[("count", count.as_str())])
        };
        let error = self.community_events_error.clone();
        ui.column().fill().children(|ui| {
            ui.row()
                .w_fill()
                .px(18)
                .pt(14)
                .pb(10)
                .gap(10)
                .items_center()
                .children(|ui| {
                    ui.column().gap(1).children(|ui| {
                        ui.text(title.clone()).text_size(20.0).font_semibold();
                        ui.text(subtitle.clone())
                            .text_size(12.2)
                            .muted()
                            .tabular_nums(true);
                    });
                    ui.spacer();
                    if icon_button(ui, "refresh", self.l10n.text("common-refresh")) {
                        self.load_community_events();
                    }
                    self.activity_tabs(ui);
                });
            if loading && cards.is_empty() {
                ui.column()
                    .fill()
                    .items_center()
                    .justify_center()
                    .gap(6)
                    .children(|ui| {
                        crate::ui::loading::loading_logo(ui, 56.0);
                        ui.heading(self.l10n.text("events-loading"));
                        ui.text(self.l10n.text("events-loading-body")).muted();
                    });
            } else if let Some(_error) = error.filter(|_| cards.is_empty()) {
                ui.empty(self.l10n.text("events-error")).children(|ui| {
                    if ui.button(self.l10n.text("common-retry")).clicked() {
                        self.load_community_events();
                    }
                });
            } else if cards.is_empty() {
                ui.empty(self.l10n.text("events-empty"))
                    .icon(cpui::IconName::History)
                    .description(self.l10n.text("events-empty-body"));
            } else {
                let inner = (ui.available_width() - 36.0).max(280.0);
                let columns = (((inner + 12.0) / (300.0 + 12.0)).floor() as usize).max(1);
                let count = cards.len();
                let rows = count.div_ceil(columns);
                let card_width =
                    (inner - 12.0 * (columns.saturating_sub(1)) as f32) / columns as f32;
                let row_height = card_width * crate::ui::widgets::CARD_MEDIA_ASPECT + 160.0;
                let key_cards = cards.clone();
                ui.container(Style::column().fill().px(18).py(14))
                    .children(|ui| {
                        ui.list(rows)
                            .estimated_row_height(row_height)
                            .scrollbar(cpui::Scrollbar::Auto)
                            .fill()
                            .row_key(move |row| {
                                key_cards
                                    .get(row * columns)
                                    .map(|card| card.id.clone())
                                    .unwrap_or_else(|| format!("row:{row}"))
                            })
                            .show(|ui, row| {
                                let start = row * columns;
                                let end = (start + columns).min(count);
                                ui.container(Style::default().w_fill().pb(12))
                                    .children(|ui| {
                                        ui.grid_cols(columns as u32).w_fill().gap(12).children(
                                            |ui| {
                                                for card in &cards[start..end] {
                                                    self.render_event_card(ui, card);
                                                }
                                            },
                                        );
                                    });
                            });
                    });
            }
        });
    }

    fn render_event_card(&mut self, ui: &mut Ui<'_>, card: &CommunityEventCard) {
        let favorite = self
            .prefs
            .event_favorites
            .iter()
            .any(|value| value == &card.id);
        if let Some(url) = card.image_url.as_deref() {
            self.ensure_asset_image(url, crate::media::AssetVariant::Cover);
        }
        let image = card
            .image_url
            .as_deref()
            .and_then(|url| self.asset_image(url, crate::media::AssetVariant::Cover));
        let loading = card.image_url.as_deref().is_some_and(|url| {
            !self.asset_image_failed.contains(url)
                && !self.has_asset_image(url, crate::media::AssetVariant::Cover)
        });
        let t = ui.theme();
        let response = card_shell(ui, false, |ui| {
            card_media_state(ui, image.as_ref(), loading, |ui| {
                crate::ui::widgets::icon(ui, "world", 28.0, t.accent);
            });
            ui.column()
                .w_fill()
                .px(6)
                .pt(8)
                .pb(6)
                .gap(4)
                .children(|ui| {
                    ui.row().w_fill().items_center().children(|ui| {
                        ui.text(card.when.clone())
                            .text_size(10.5)
                            .text_color(t.accent)
                            .tabular_nums(true);
                        ui.spacer();
                        if let Some(date) = &card.date {
                            ui.text(date.clone())
                                .text_size(10.5)
                                .muted()
                                .tabular_nums(true);
                        }
                        let pin_label = if favorite {
                            self.l10n.text("common-unpin")
                        } else {
                            self.l10n.text("common-pin")
                        };
                        if ui
                            .button(pin_label.clone())
                            .ghost()
                            .small()
                            .icon(crate::ui::widgets::map_icon("pin"))
                            .icon_only()
                            .tooltip(pin_label)
                            .clicked()
                        {
                            self.toggle_event_favorite(card.id.clone());
                        }
                    });
                    ui.text(card.title.clone()).font_semibold().line_clamp(2);
                    ui.text(card.meta.clone())
                        .text_size(10.5)
                        .muted()
                        .truncate();
                    if !card.description.is_empty() {
                        ui.text(card.description.clone())
                            .text_sm()
                            .muted()
                            .line_clamp(2);
                    }
                    if !card.tags.is_empty() {
                        ui.row().gap(4).children(|ui| {
                            for tag in card.tags.iter().take(2) {
                                ui.badge(tag.as_str());
                            }
                        });
                    }
                });
        });
        if response.clicked() {
            if let Some(url) = card.web_url.as_ref() {
                crate::state::open_external(url.clone());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::EventRow;

    fn at(value: &str) -> DateTime<Utc> {
        value.parse().expect("timestamp")
    }

    fn event_row(at: DateTime<Utc>) -> (EventRow, String) {
        (
            EventRow {
                id: 0,
                at,
                kind: "presence".into(),
                user_id: None,
                detail: at.to_rfc3339(),
                i18n_key: None,
                i18n_args: None,
            },
            String::new(),
        )
    }

    #[test]
    fn activity_rows_group_at_local_day_boundaries() {
        let times = [
            at("2026-01-01T23:50:00Z"),
            at("2026-01-01T23:55:00Z"),
            at("2026-01-02T00:05:00Z"),
            at("2026-01-02T12:00:00Z"),
        ];
        let rows: Vec<_> = times.into_iter().map(event_row).collect();
        let feed = group_activity_rows(&rows, 0);
        assert_eq!(feed.len(), 6);
        assert!(matches!(&feed[0], ActivityFeedRow::Day(value) if value == &times[0]));
        assert!(matches!(&feed[1], ActivityFeedRow::Event(0)));
        assert!(matches!(&feed[2], ActivityFeedRow::Event(1)));
        assert!(matches!(&feed[3], ActivityFeedRow::Day(value) if value == &times[2]));
        assert!(matches!(&feed[4], ActivityFeedRow::Event(2)));
        assert!(matches!(&feed[5], ActivityFeedRow::Event(3)));

        let shifted = [at("2026-01-01T22:30:00Z"), at("2026-01-01T23:30:00Z")];
        let rows: Vec<_> = shifted.into_iter().map(event_row).collect();
        let feed = group_activity_rows(&rows, 3600);
        assert_eq!(feed.len(), 4);
        assert!(matches!(&feed[0], ActivityFeedRow::Day(value) if value == &shifted[0]));
        assert!(matches!(&feed[1], ActivityFeedRow::Event(0)));
        assert!(matches!(&feed[2], ActivityFeedRow::Day(value) if value == &shifted[1]));
        assert!(matches!(&feed[3], ActivityFeedRow::Event(1)));
    }

    #[test]
    fn build_event_cards_formats_fields_and_links() {
        let event = Event {
            id: "E-1".into(),
            name: "Build Night".into(),
            description: "Hello world".into(),
            session_image: Some("https://img.example/a.png".into()),
            location_str: Some("VR".into()),
            location_web_session_url: Some("https://session.example/1".into()),
            start_time: "2026-01-02T15:30:00Z".into(),
            end_time: Some("2026-01-02T17:00:00Z".into()),
            community_name: "Resonite".into(),
            community_url: None,
            tags: "music, resonite, social, extra".into(),
        };
        let cards = build_event_cards(&[event], Language::En, 0);
        assert_eq!(cards.len(), 1);
        let card = &cards[0];
        assert_eq!(card.id, "E-1");
        assert_eq!(card.title, "Build Night");
        assert_eq!(card.description, "Hello world");
        assert_eq!(card.when, "2 January 2026 · 15:30–17:00");
        assert_eq!(card.date.as_deref(), Some("2 JAN"));
        assert_eq!(card.meta, "Resonite · VR");
        assert_eq!(card.tags, ["music", "social"].map(str::to_string));
        assert_eq!(card.image_url.as_deref(), Some("https://img.example/a.png"));
        assert_eq!(card.web_url.as_deref(), Some("https://session.example/1"));
    }

    #[test]
    fn build_event_cards_preserves_utc_day_end_and_offset_date() {
        let multi_day = Event {
            id: "E-2".into(),
            name: "Late Show".into(),
            description: "Party".into(),
            session_image: None,
            location_str: None,
            location_web_session_url: None,
            start_time: "2026-01-02T23:30:00Z".into(),
            end_time: Some("2026-01-03T00:30:00Z".into()),
            community_name: "Resonite".into(),
            community_url: Some("https://community.example".into()),
            tags: "resonite".into(),
        };
        let cards = build_event_cards(&[multi_day], Language::En, 3600);
        let card = &cards[0];
        assert_eq!(card.when, "3 January 2026 · 00:30");
        assert_eq!(card.date.as_deref(), Some("3 JAN"));
        assert_eq!(card.meta, "Resonite");
        assert!(card.tags.is_empty());
        assert_eq!(card.web_url.as_deref(), Some("https://community.example"));
    }
    #[test]
    fn build_event_cards_bounds_title_description_and_tags() {
        let long_title = "é".repeat(COMMUNITY_EVENT_TITLE_CHARS + 40);
        let long_description = format!("<b>{}</b>", "界".repeat(COMMUNITY_EVENT_DESC_CHARS + 30));
        let event = Event {
            id: "E-long".into(),
            name: long_title,
            description: long_description,
            session_image: Some("https://img.example/a.png".into()),
            location_str: None,
            location_web_session_url: Some("https://session.example/1".into()),
            start_time: "2026-01-02T15:30:00Z".into(),
            end_time: None,
            community_name: "Resonite".into(),
            community_url: None,
            tags: "one, two, three, four".into(),
        };
        let cards = build_event_cards(&[event], Language::En, 0);
        let card = &cards[0];
        assert_eq!(card.title.chars().count(), COMMUNITY_EVENT_TITLE_CHARS);
        assert!(card.title.ends_with('…'));
        assert_eq!(card.description.chars().count(), COMMUNITY_EVENT_DESC_CHARS);
        assert!(card.description.ends_with('…'));
        assert!(!card.description.contains('<'));
        assert_eq!(card.tags, ["one", "two"].map(str::to_string));
        assert_eq!(card.image_url.as_deref(), Some("https://img.example/a.png"));
        assert_eq!(card.web_url.as_deref(), Some("https://session.example/1"));
    }

    #[test]
    fn grouped_indices_match_grouped_rows_for_filtered_subsets() {
        let events: Vec<EventRow> = [
            "2026-01-01T23:50:00Z",
            "2026-01-01T23:55:00Z",
            "2026-01-02T00:05:00Z",
            "2026-01-02T12:00:00Z",
        ]
        .into_iter()
        .map(|value| EventRow {
            id: 0,
            at: at(value),
            kind: "presence".into(),
            user_id: None,
            detail: value.into(),
            i18n_key: None,
            i18n_args: None,
        })
        .collect();
        let indices = vec![1usize, 3];
        let rows = vec![
            (events[1].clone(), "second".to_string()),
            (events[3].clone(), "fourth".to_string()),
        ];
        for offset in [0, 3600, -1800] {
            let expected = group_activity_rows(&rows, offset);
            let actual = group_activity_indices(&events, &indices, offset);
            assert_eq!(actual.len(), expected.len());
            for (actual_row, expected_row) in actual.iter().zip(expected.iter()) {
                match (actual_row, expected_row) {
                    (ActivityFeedRow::Day(a), ActivityFeedRow::Day(b)) => assert_eq!(a, b),
                    (ActivityFeedRow::Event(a), ActivityFeedRow::Event(b)) => {
                        assert_eq!(indices[*a], indices[*b])
                    }
                    _ => panic!("feed marker kind mismatch"),
                }
            }
        }
    }
}
