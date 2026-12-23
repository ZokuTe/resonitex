use chrono::{Datelike, Local};
use cpui::{Style, Ui};

use crate::events::Event;
use crate::format;
use crate::state::{ActivityFilter, ActivityTab, Page, Root};
use crate::theme;
use crate::ui::rtf::{RtfOptions, plain_text, rtf_label};
use crate::ui::widgets::{
    avatar, card_media_state, card_shell, icon_button, pane_style, section_label,
};

impl Root {
    fn activity_feed_rows(&mut self) -> std::sync::Arc<Vec<(crate::store::EventRow, String)>> {
        let filter = self.activity_filter;
        let language = self.l10n.language();
        let revision = self.activity_revision;
        if let Some(cache) = &self.activity_view_cache
            && cache.filter == filter
            && cache.language == language
            && cache.revision == revision
        {
            return cache.rows.clone();
        }
        let rows: Vec<(crate::store::EventRow, String)> = self
            .events
            .iter()
            .filter(|event| match filter {
                ActivityFilter::All => true,
                ActivityFilter::Presence => event.kind == "presence",
                ActivityFilter::Contacts => event.kind == "contact",
            })
            .map(|event| {
                let localized = match (event.i18n_key.as_deref(), event.i18n_args.as_deref()) {
                    (Some(key), Some(args)) => {
                        serde_json::from_str::<std::collections::HashMap<String, String>>(args)
                            .ok()
                            .map(|args| self.l10n.text_map(key, &args))
                    }
                    _ => None,
                };
                (
                    event.clone(),
                    localized.unwrap_or_else(|| event.detail.clone()),
                )
            })
            .collect();
        let rows = std::sync::Arc::new(rows);
        self.activity_view_cache = Some(crate::state::ActivityViewCache {
            filter,
            language,
            revision,
            rows: rows.clone(),
        });
        rows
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
        let filter = self.activity_filter;
        let events = self.activity_feed_rows();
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
                        let mut selected_filter = filter;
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
            ui.separator();
            if events.is_empty() {
                ui.empty(self.l10n.text("activity-empty-title"))
                    .icon(cpui::IconName::History)
                    .description(self.l10n.text("activity-empty-body"));
            } else {
                enum FeedRow {
                    Day(String),
                    Event(usize),
                }
                let mut feed_rows = Vec::new();
                let mut last_day = None;
                for (index, (event, _)) in events.iter().enumerate() {
                    let day = format::day_key(event.at);
                    if last_day != Some(day) {
                        last_day = Some(day);
                        feed_rows.push(FeedRow::Day(format::day_label(event.at, &self.l10n)));
                    }
                    feed_rows.push(FeedRow::Event(index));
                }
                ui.row()
                    .w_fill()
                    .h_fill()
                    .min_h(0)
                    .justify_center()
                    .children(|ui| {
                        ui.container(Style::column().fill().max_w(860).px(18).py(10))
                            .children(|ui| {
                                ui.list(feed_rows.len())
                                    .estimated_row_height(48)
                                    .fill()
                                    .show(|ui, row| match &feed_rows[row] {
                                        FeedRow::Day(label) => {
                                            ui.container(Style::default().w_fill().pt(8).pb(4))
                                                .children(|ui| {
                                                    section_label(ui, label);
                                                });
                                        }
                                        FeedRow::Event(index) => {
                                            let (event, detail) = &events[*index];
                                            let icon_name = if event.kind == "contact" {
                                                "users"
                                            } else {
                                                "world"
                                            };
                                            let theme = ui.theme();
                                            let color = if event.kind == "contact" {
                                                theme.accent
                                            } else {
                                                theme::c(theme::BLUE)
                                            };
                                            let person = event
                                                .user_id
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
                                                    ui.text(format::clock(event.at))
                                                        .text_size(11.0)
                                                        .muted()
                                                        .w(44);
                                                    if let Some(person) = &person {
                                                        self.ensure_person_avatar(person);
                                                        avatar(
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
                                                if let Some(user_id) = event.user_id.clone() {
                                                    if self.people.contains_key(&user_id) {
                                                        self.page_contact = Some(user_id);
                                                        self.set_page(Page::Contacts);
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
        let events = self.community_events.clone();
        let l10n = &self.l10n;
        let title = l10n.text("activity-title");
        let loading = self.community_events_loading;
        let subtitle = if loading && self.community_events.is_empty() {
            l10n.text("events-loading")
        } else {
            l10n.text_with(
                "events-subtitle",
                &[("count", self.community_events.len().to_string().as_str())],
            )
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
                        ui.text(subtitle.clone()).text_size(12.2).muted();
                    });
                    ui.spacer();
                    if icon_button(ui, "refresh", self.l10n.text("common-refresh")) {
                        self.load_community_events();
                    }
                    self.activity_tabs(ui);
                });
            if loading && events.is_empty() {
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
            } else if let Some(_error) = error.filter(|_| events.is_empty()) {
                ui.empty(self.l10n.text("events-error")).children(|ui| {
                    if ui.button(self.l10n.text("common-retry")).clicked() {
                        self.load_community_events();
                    }
                });
            } else if events.is_empty() {
                ui.empty(self.l10n.text("events-empty"))
                    .icon(cpui::IconName::History)
                    .description(self.l10n.text("events-empty-body"));
            } else {
                let inner = (ui.available_width() - 36.0).max(280.0);
                let columns = (((inner + 12.0) / (300.0 + 12.0)).floor() as usize).max(1);
                let rows = events.len().div_ceil(columns);
                let card_width =
                    (inner - 12.0 * (columns.saturating_sub(1)) as f32) / columns as f32;
                let row_height = card_width * crate::ui::widgets::CARD_MEDIA_ASPECT + 160.0;
                ui.container(Style::column().fill().px(18).py(14))
                    .children(|ui| {
                        ui.list(rows)
                            .estimated_row_height(row_height)
                            .fill()
                            .show(|ui, row| {
                                let start = row * columns;
                                let end = (start + columns).min(events.len());
                                ui.container(Style::default().w_fill().pb(12))
                                    .children(|ui| {
                                        ui.grid_cols(columns as u32).w_fill().gap(12).children(
                                            |ui| {
                                                for event in &events[start..end] {
                                                    self.render_event_card(ui, event);
                                                }
                                            },
                                        );
                                    });
                            });
                    });
            }
        });
    }

    fn render_event_card(&mut self, ui: &mut Ui<'_>, event: &Event) {
        let id = event.id.clone();
        let favorite = self.prefs.event_favorites.iter().any(|value| value == &id);
        let open_url = event.web_url();
        let title = event.name.clone();
        let community = event.community_name.clone();
        let description = plain_text(&event.description);
        let when = event
            .start()
            .map(|time| {
                let start = format!(
                    "{} · {}",
                    format::full_date(time, &self.l10n),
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
        let date = event_date(event, &self.l10n);
        let tags = event.tags();
        let location = event
            .location_str
            .as_deref()
            .filter(|value| !value.is_empty())
            .map(str::to_string);
        let image_url = event.image_url();
        if let Some(url) = image_url.as_ref() {
            self.ensure_asset_image(url);
        }
        let image = image_url
            .as_ref()
            .and_then(|url| self.asset_covers.get(url))
            .cloned();
        let loading = image_url.as_ref().is_some_and(|url| {
            !self.asset_image_failed.contains(url) && !self.asset_covers.contains_key(url)
        });
        let t = ui.theme();
        let favorite_id = id.clone();
        let card = card_shell(ui, false, |ui| {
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
                        ui.text(when.clone()).text_size(10.5).text_color(t.accent);
                        ui.spacer();
                        if let Some((day, month)) = &date {
                            ui.text(format!("{day} {month}")).text_size(10.5).muted();
                        }
                        let pin_color = if favorite {
                            t.accent
                        } else {
                            t.muted_foreground
                        };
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
                            self.toggle_event_favorite(favorite_id.clone());
                        }
                        let _ = pin_color;
                    });
                    ui.text(title.clone()).font_semibold().line_clamp(2);
                    let mut meta = community;
                    if let Some(location) = location {
                        if !meta.is_empty() {
                            meta.push_str(" · ");
                        }
                        meta.push_str(&location);
                    }
                    ui.text(meta).text_size(10.5).muted().truncate();
                    if !description.is_empty() {
                        ui.text(description).text_sm().muted().line_clamp(2);
                    }
                    if !tags.is_empty() {
                        ui.row().gap(4).children(|ui| {
                            for tag in tags.into_iter().take(2) {
                                ui.badge(tag);
                            }
                        });
                    }
                });
        });
        if card.clicked() {
            if let Some(url) = open_url {
                crate::state::open_external(url);
            }
        }
    }
}

fn event_date(event: &Event, l10n: &crate::i18n::Localizer) -> Option<(String, String)> {
    let local = event.start()?.with_timezone(&Local);
    let month = match l10n.language() {
        crate::i18n::Language::En => local.format("%b").to_string().to_uppercase(),
        _ => format!("{}月", local.month()),
    };
    Some((local.day().to_string(), month))
}
