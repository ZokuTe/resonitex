use chrono::{Datelike, Local};
use cpui::{Style, Ui};

use crate::events::Event;
use crate::format;
use crate::state::{ActivityFilter, ActivityTab, Page, Root};
use crate::theme;
use crate::ui::rtf::{RtfOptions, plain_text, rtf_label};
use crate::ui::widgets::{avatar, icon_button, section_label};

impl Root {
    pub(crate) fn render_activity(&mut self, ui: &mut Ui<'_>) {
        if self.activity_tab == ActivityTab::Events {
            self.render_events(ui);
        } else {
            self.render_activity_feed(ui);
        }
    }

    fn activity_tabs(&mut self, ui: &mut Ui<'_>) {
        ui.row().gap(6).children(|ui| {
            if crate::ui::widgets::choice_button(
                ui,
                self.l10n.text("activity-tab-feed"),
                self.activity_tab == ActivityTab::Feed,
            ) {
                self.set_activity_tab(ActivityTab::Feed);
            }
            if crate::ui::widgets::choice_button(
                ui,
                self.l10n.text("activity-tab-events"),
                self.activity_tab == ActivityTab::Events,
            ) {
                self.set_activity_tab(ActivityTab::Events);
            }
        });
    }

    fn render_activity_feed(&mut self, ui: &mut Ui<'_>) {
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
        let l10n_title = self.l10n.text("activity-title");
        let l10n_sub = self.l10n.text("activity-subtitle");
        let t = ui.theme();
        ui.column().fill().bg(t.background).children(|ui| {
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
                        ui.row().w_fill().flex_wrap().gap(6).children(|ui| {
                            for (value, key) in [
                                (ActivityFilter::All, "activity-filter-all"),
                                (ActivityFilter::Presence, "activity-filter-presence"),
                                (ActivityFilter::Contacts, "activity-filter-contacts"),
                            ] {
                                if crate::ui::widgets::choice_button(
                                    ui,
                                    self.l10n.text(key),
                                    filter == value,
                                ) {
                                    self.activity_filter = value;
                                }
                            }
                        });
                    });
            });
            ui.container(Style::default().w_fill().h(1).bg(t.border));
            if events.is_empty() {
                ui.column()
                    .fill()
                    .items_center()
                    .justify_center()
                    .gap(6)
                    .children(|ui| {
                        ui.heading(self.l10n.text("activity-empty-title"));
                        ui.text(self.l10n.text("activity-empty-body")).muted();
                    });
            } else {
                ui.scroll().fill().children(|ui| {
                    ui.row().w_fill().justify_center().children(|ui| {
                        ui.column()
                            .w_fill()
                            .max_w(860)
                            .px(18)
                            .py(10)
                            .gap(2)
                            .children(|ui| {
                                let mut last_day = None;
                                for event in events {
                                    let day = format::day_key(event.at);
                                    if last_day != Some(day) {
                                        last_day = Some(day);
                                        section_label(ui, &format::day_label(event.at, &self.l10n));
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
                                    let person = event
                                        .user_id
                                        .as_ref()
                                        .and_then(|id| self.people.get(id))
                                        .cloned();
                                    let localized = match (
                                        event.i18n_key.as_deref(),
                                        event.i18n_args.as_deref(),
                                    ) {
                                        (Some(key), Some(args)) => {
                                            serde_json::from_str::<
                                                std::collections::HashMap<String, String>,
                                            >(args)
                                            .ok()
                                            .map(|args| self.l10n.text_map(key, &args))
                                        }
                                        _ => None,
                                    };
                                    let detail = localized.unwrap_or_else(|| event.detail.clone());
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
                                        .children_with_response(|ui| {
                                            ui.text(format::clock(event.at))
                                                .text_size(11.0)
                                                .muted()
                                                .w(44);
                                            if let Some(person) = &person {
                                                avatar(ui, &self.avatars, person, 22.0, false);
                                            } else {
                                                crate::ui::widgets::icon(
                                                    ui,
                                                    icon_name,
                                                    15.0,
                                                    theme::c(color),
                                                );
                                            }
                                            rtf_label(
                                                ui,
                                                &detail,
                                                RtfOptions::new(12.5, 17.0, theme::TEXT_DIM)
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
        let thumbnails: Vec<String> = events.iter().filter_map(Event::image_url).collect();
        for url in thumbnails {
            self.ensure_asset_image(&url);
        }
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
        let t = ui.theme();
        ui.column().fill().bg(t.background).children(|ui| {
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
                        ui.spinner();
                        ui.heading(self.l10n.text("events-loading"));
                        ui.text(self.l10n.text("events-loading-body")).muted();
                    });
            } else if let Some(_error) = error.filter(|_| events.is_empty()) {
                ui.column()
                    .fill()
                    .items_center()
                    .justify_center()
                    .gap(8)
                    .children(|ui| {
                        ui.text(self.l10n.text("events-error")).muted();
                        if ui.button(self.l10n.text("common-retry")).clicked() {
                            self.load_community_events();
                        }
                    });
            } else if events.is_empty() {
                ui.column()
                    .fill()
                    .items_center()
                    .justify_center()
                    .gap(6)
                    .children(|ui| {
                        ui.heading(self.l10n.text("events-empty"));
                        ui.text(self.l10n.text("events-empty-body")).muted();
                    });
            } else {
                let inner = (ui.available_width() - 36.0).max(280.0);
                let columns = (((inner + 12.0) / (300.0 + 12.0)).floor() as u32).max(1);
                ui.scroll().fill().children(|ui| {
                    ui.grid_cols(columns)
                        .w_fill()
                        .px(18)
                        .py(14)
                        .gap(12)
                        .children(|ui| {
                            for event in events {
                                self.render_event_card(ui, &event);
                            }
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
        let image = event
            .image_url()
            .and_then(|url| self.asset_images.get(&url))
            .cloned();
        let t = ui.theme();
        let favorite_id = id.clone();
        let (_, card) = ui
            .column()
            .w_fill()
            .rounded(12.0)
            .bg(t.surface)
            .border(1, t.border)
            .hover(|s| s.bg(t.muted))
            .children_with_response(|ui| {
                ui.container(Style::column().w_fill().h(150).bg(t.muted))
                    .children(|ui| {
                        if let Some(image) = &image {
                            ui.image(image).size(cpui::Sizing::FILL, 150);
                        } else {
                            ui.row()
                                .fill()
                                .justify_center()
                                .items_center()
                                .children(|ui| {
                                    crate::ui::widgets::icon(ui, "world", 28.0, t.accent);
                                });
                        }
                    });
                ui.column().w_fill().p(12).gap(4).children(|ui| {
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
                        if ui
                            .button("")
                            .ghost()
                            .small()
                            .icon(crate::ui::widgets::map_icon("pin"))
                            .icon_only()
                            .tooltip(if favorite {
                                self.l10n.text("common-unpin")
                            } else {
                                self.l10n.text("common-pin")
                            })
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
                let _ = open::that(url);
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
