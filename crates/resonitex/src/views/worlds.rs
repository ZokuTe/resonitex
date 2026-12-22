use cpui::{FontWeight, Ui};
use resonite_api::models::{Record, Session};

use crate::format;
use crate::state::{Root, WorldCategory};
use crate::theme;
use crate::ui::rtf::{RtfOptions, plain_text, rtf_label};
use crate::ui::widgets::{
    card_media, card_shell, icon_button, pane_frame_style, pane_style, section_label,
};

const PANORAMA_ASPECT: f32 = 640.0 / 345.0;

impl Root {
    pub(crate) fn render_worlds(&mut self, ui: &mut Ui<'_>) {
        let category = self.world_category;
        let sessions_mode = category.is_sessions();
        let sessions = if sessions_mode {
            self.visible_sessions()
        } else {
            Vec::new()
        };
        let worlds = if sessions_mode {
            Vec::new()
        } else {
            self.worlds.clone()
        };
        let urls: Vec<String> = if sessions_mode {
            sessions.iter().filter_map(Session::thumbnail).collect()
        } else {
            worlds.iter().filter_map(Record::thumbnail_url).collect()
        };
        for url in urls {
            self.ensure_asset_image(&url);
        }
        let selected_world = self.selected_world.clone();
        let selected_session = self.selected_session.clone();
        let has_detail = selected_world.is_some() || selected_session.is_some();
        let compact = ui.available_width() < 1080.0;
        let show_compact_detail = compact && has_detail && self.world_preview_open;
        let t = ui.theme();

        ui.container(pane_frame_style(&t)).children(|ui| {
            if show_compact_detail {
                ui.container(pane_style(&t).w_fill().min_w(0))
                    .children(|ui| {
                        if let Some(record) = selected_world.clone() {
                            self.render_world_panel(ui, &record);
                        } else if let Some(session) = selected_session.clone() {
                            self.render_session_panel(ui, &session);
                        }
                    });
                return;
            }
            ui.container(pane_style(&t).w(168))
                .children(|ui| self.render_world_categories(ui));
            ui.container(pane_style(&t).w_fill().min_w(0))
                .children(|ui| {
                    self.render_worlds_header(ui, sessions_mode);
                    let loading = self.worlds_loading || self.sessions_loading;
                    let error = self
                        .worlds_error
                        .clone()
                        .or_else(|| self.sessions_error.clone());
                    if loading && worlds.is_empty() && sessions.is_empty() {
                        ui.column()
                            .fill()
                            .justify_center()
                            .items_center()
                            .gap(6)
                            .children(|ui| {
                                ui.heading(self.l10n.text("worlds-loading"));
                                ui.text(self.l10n.text("worlds-loading-body")).muted();
                            });
                    } else if let Some(error) = error {
                        ui.column()
                            .fill()
                            .justify_center()
                            .items_center()
                            .gap(8)
                            .children(|ui| {
                                ui.text(error).muted();
                                if ui.button(self.l10n.text("common-retry")).clicked() {
                                    self.reload_worlds();
                                }
                            });
                    } else if sessions_mode && sessions.is_empty() {
                        empty(
                            ui,
                            &self.l10n.text("worlds-no-sessions"),
                            &self.l10n.text("worlds-no-sessions-body"),
                        );
                    } else if !sessions_mode && worlds.is_empty() {
                        empty(
                            ui,
                            &self.l10n.text("worlds-empty"),
                            &self.l10n.text("worlds-empty-body"),
                        );
                    } else {
                        let selected_world_id = selected_world.as_ref().map(|w| w.id.clone());
                        let selected_session_id =
                            selected_session.as_ref().and_then(|s| s.session_id.clone());
                        ui.scroll().fill().children(|ui| {
                            ui.grid(212).w_fill().px(18).py(14).gap(12).children(|ui| {
                                if sessions_mode {
                                    for session in sessions.clone() {
                                        self.render_session_card(
                                            ui,
                                            &session,
                                            selected_session_id.as_deref(),
                                        );
                                    }
                                } else {
                                    for record in worlds.clone() {
                                        self.render_world_card(
                                            ui,
                                            &record,
                                            selected_world_id.as_deref(),
                                        );
                                    }
                                }
                            });
                        });
                    }
                });
            if has_detail && !compact {
                ui.container(pane_style(&t).w(380)).children(|ui| {
                    if let Some(record) = selected_world.clone() {
                        self.render_world_panel(ui, &record);
                    } else if let Some(session) = selected_session.clone() {
                        self.render_session_panel(ui, &session);
                    }
                });
            }
        });
    }

    fn render_world_categories(&mut self, ui: &mut Ui<'_>) {
        let active = self.world_category;
        let sections: [(&str, &[WorldCategory]); 4] = [
            (
                "worlds-section-worlds",
                &[
                    WorldCategory::All,
                    WorldCategory::Featured,
                    WorldCategory::Mmc26,
                    WorldCategory::Published,
                ],
            ),
            (
                "worlds-section-sessions",
                &[
                    WorldCategory::ActiveSessions,
                    WorldCategory::FriendSessions,
                    WorldCategory::HeadlessSessions,
                ],
            ),
            (
                "worlds-section-tags",
                &[
                    WorldCategory::Social,
                    WorldCategory::Avatars,
                    WorldCategory::Games,
                    WorldCategory::Art,
                    WorldCategory::Tutorial,
                    WorldCategory::Education,
                ],
            ),
            (
                "worlds-section-more",
                &[
                    WorldCategory::Random,
                    WorldCategory::Mine,
                    WorldCategory::Groups,
                ],
            ),
        ];
        ui.scroll().fill().children(|ui| {
            ui.column().w_fill().p(8).gap(2).children(|ui| {
                for (section_key, categories) in sections {
                    section_label(ui, &self.l10n.text(section_key));
                    for category in categories {
                        let label = self.l10n.text(category.label_key());
                        let selected = active == *category;
                        let row_theme = ui.theme();
                        let bg = if selected {
                            row_theme.accent.alpha(0.16)
                        } else {
                            row_theme.background
                        };
                        let hover_bg = row_theme.muted;
                        let (_, row) = ui
                            .row()
                            .w_fill()
                            .h(32)
                            .px(8)
                            .gap(8)
                            .items_center()
                            .rounded(6.0)
                            .bg(bg)
                            .hover(|s| s.bg(hover_bg))
                            .children_with_response(|ui| {
                                let icon_color = if selected {
                                    row_theme.accent
                                } else {
                                    row_theme.muted_foreground
                                };
                                crate::ui::widgets::icon(
                                    ui,
                                    world_category_icon(*category),
                                    14.0,
                                    icon_color,
                                );
                                ui.text(label.clone()).text_sm();
                            });
                        if row.clicked() {
                            self.set_world_category(*category);
                        }
                    }
                }
            });
        });
    }

    fn render_worlds_header(&mut self, ui: &mut Ui<'_>, sessions_mode: bool) {
        let category = self.world_category;
        let title = self.l10n.text(category.label_key());
        let count = if sessions_mode {
            self.visible_sessions().len()
        } else {
            self.worlds.len()
        };
        let range = if sessions_mode {
            self.l10n.text_with(
                "worlds-range-sessions",
                &[("count", count.to_string().as_str())],
            )
        } else if self.worlds.is_empty() {
            "0 – 0".to_string()
        } else {
            format!(
                "{} – {}",
                self.worlds_offset + 1,
                self.worlds_offset + self.worlds.len() as u32
            )
        };
        let can_prev = !sessions_mode && self.worlds_offset > 0;
        let can_next = !sessions_mode && self.worlds_has_more;
        let error = if sessions_mode {
            self.sessions_error.is_some()
        } else {
            self.worlds_error.is_some()
        };
        let subtitle = if error {
            self.l10n.text("worlds-error")
        } else {
            range
        };
        let t = ui.theme();
        ui.column()
            .w_fill()
            .p(12)
            .gap(8)
            .bg(t.background)
            .children(|ui| {
                ui.row().w_fill().items_center().gap(10).children(|ui| {
                    ui.column().w_fill().gap(1).children(|ui| {
                        ui.text(title.clone()).text_size(20.0).font_semibold();
                        ui.text(subtitle.clone()).text_sm().muted();
                    });
                    if !sessions_mode {
                        if icon_button(ui, "refresh", self.l10n.text("common-refresh")) {
                            self.reload_worlds();
                        }
                        if icon_button(ui, "chevron-left", self.l10n.text("worlds-section-worlds"))
                            && can_prev
                        {
                            self.previous_worlds_page();
                        }
                        if icon_button(ui, "chevron-right", self.l10n.text("worlds-section-more"))
                            && can_next
                        {
                            self.load_more_worlds();
                        }
                    } else if icon_button(ui, "refresh", self.l10n.text("common-refresh")) {
                        self.reload_worlds();
                    }
                });
                ui.row()
                    .w_fill()
                    .gap(8)
                    .items_center()
                    .flex_wrap()
                    .children(|ui| {
                        if ui
                            .text_input(&mut self.world_search)
                            .placeholder(self.l10n.text("placeholder-world-search"))
                            .submitted()
                        {
                            self.reload_worlds();
                        }
                        if ui
                            .button(self.l10n.text("common-refresh"))
                            .small()
                            .ghost()
                            .clicked()
                        {
                            self.reload_worlds();
                        }
                        if sessions_mode {
                            let f = self.session_filters;
                            if ui
                                .button(self.l10n.text("worlds-filter-ended"))
                                .small()
                                .when(f.include_ended, |b| b.primary())
                                .when(!f.include_ended, |b| b.ghost())
                                .clicked()
                            {
                                self.toggle_include_ended();
                            }
                            if ui
                                .button(self.l10n.text("worlds-filter-empty"))
                                .small()
                                .when(f.include_empty_headless, |b| b.primary())
                                .when(!f.include_empty_headless, |b| b.ghost())
                                .clicked()
                            {
                                self.toggle_empty_headless();
                            }
                            let min_label = self.l10n.text_with(
                                "worlds-filter-users",
                                &[("count", f.min_active_users.to_string().as_str())],
                            );
                            if ui
                                .button(min_label)
                                .small()
                                .when(f.min_active_users > 0, |b| b.primary())
                                .when(f.min_active_users == 0, |b| b.ghost())
                                .clicked()
                            {
                                self.cycle_min_active_users();
                            }
                        }
                    });
            });
    }

    fn render_world_card(&mut self, ui: &mut Ui<'_>, world: &Record, selected: Option<&str>) {
        let id = world.id.clone();
        let active = selected == Some(id.as_str());
        let owner = world
            .owner_name
            .as_deref()
            .or(world.owner_id.as_deref())
            .unwrap_or("")
            .to_string();
        let visits = compact_number(world.visits);
        let sessions = self.sessions_for_world(world).len();
        let thumb_url = world.thumbnail_url();
        let image = thumb_url
            .as_ref()
            .and_then(|url| self.asset_covers.get(url))
            .cloned();
        let failed = thumb_url
            .as_ref()
            .is_some_and(|url| self.asset_image_failed.contains(url));
        let name = short_label(&plain_text(&world.name), 26);
        let t = ui.theme();
        let record = world.clone();
        let card = card_shell(ui, active, |ui| {
            card_media(ui, image.as_ref(), |ui| {
                let color = if failed {
                    theme::c(theme::RED)
                } else {
                    t.muted_foreground
                };
                crate::ui::widgets::icon(ui, if failed { "alert" } else { "world" }, 22.0, color);
            });
            ui.column()
                .w_fill()
                .px(6)
                .pt(7)
                .pb(6)
                .gap(3)
                .children(|ui| {
                    ui.text(name.clone())
                        .font_semibold()
                        .text_size(13.0)
                        .truncate();
                    ui.text(short_label(&owner, 28))
                        .text_size(10.5)
                        .muted()
                        .truncate();
                    ui.row().gap(8).items_center().children(|ui| {
                        ui.text(format!("{sessions}")).text_size(10.5).muted();
                        ui.text(visits.clone()).text_size(10.5).muted();
                    });
                });
        });
        if card.clicked() {
            self.open_world(record);
        }
    }

    fn render_session_card(&mut self, ui: &mut Ui<'_>, session: &Session, selected: Option<&str>) {
        let id = session.session_id.clone().unwrap_or_default();
        let active = selected == Some(id.as_str());
        let thumb_url = session.thumbnail();
        let image = thumb_url
            .as_ref()
            .and_then(|url| self.asset_covers.get(url))
            .cloned();
        let users = session.user_count();
        let name = short_label(&plain_text(session.name()), 26);
        let host = short_label(session.host(), 28);
        let headless = session.headless_host;
        let public = session.is_public();
        let t = ui.theme();
        let current = session.clone();
        let max_users = session.max_users;
        let headless_label = self.l10n.text("worlds-headless");
        let public_label = self.l10n.text("worlds-public");
        let card = card_shell(ui, active, |ui| {
            card_media(ui, image.as_ref(), |ui| {
                crate::ui::widgets::icon(ui, "activity", 22.0, t.muted_foreground);
            });
            ui.column()
                .w_fill()
                .px(6)
                .pt(7)
                .pb(6)
                .gap(3)
                .children(|ui| {
                    ui.text(name.clone())
                        .font_semibold()
                        .text_size(13.0)
                        .truncate();
                    ui.text(host.clone()).text_size(10.5).muted().truncate();
                    ui.row().w_fill().items_center().gap(4).children(|ui| {
                        ui.text(format!("{users} / {max_users}"))
                            .text_size(10.5)
                            .muted();
                        ui.spacer();
                        if headless {
                            ui.badge(headless_label.clone());
                        }
                        if public {
                            ui.badge(public_label.clone()).success();
                        }
                    });
                });
        });
        if card.clicked() {
            self.open_session(current);
        }
    }

    fn render_world_panel(&mut self, ui: &mut Ui<'_>, world: &Record) {
        let url = world.thumbnail_url();
        let owner = world
            .owner_name
            .as_deref()
            .or(world.owner_id.as_deref())
            .unwrap_or("")
            .to_string();
        let description = world.description.clone().unwrap_or_default();
        let created = world
            .creation_time
            .map(|time| format::full_date(time, &self.l10n))
            .unwrap_or_default();
        let modified = world
            .last_modification_time
            .map(|time| format::full_date(time, &self.l10n))
            .unwrap_or_default();
        let sessions = self.sessions_for_world(world);
        let can_launch = world.resrec_url().is_some();
        let world_copy = world.clone();
        let world_join = world.clone();
        let world_web = world.clone();
        let tags: Vec<String> = world
            .tags
            .iter()
            .filter(|value| !value.contains(':') && value.as_str() != "world")
            .take(10)
            .cloned()
            .collect();
        let public_label = if world.is_public {
            self.l10n.text("worlds-public")
        } else {
            self.l10n.text("worlds-private")
        };
        let listed_label = if world.is_listed {
            self.l10n.text("worlds-listed")
        } else {
            self.l10n.text("worlds-unlisted")
        };
        let visits_label = format!(
            "{} {}",
            self.l10n.text("worlds-visits"),
            compact_number(world.visits)
        );
        let t = ui.theme();
        ui.column()
            .w_fill()
            .h_fill()
            .bg(t.background)
            .children(|ui| {
                ui.row()
                    .w_fill()
                    .h(42)
                    .px(10)
                    .gap(8)
                    .items_center()
                    .children(|ui| {
                        ui.text("360°").text_size(10.5).muted();
                        ui.spacer();
                        if icon_button(ui, "refresh", self.l10n.text("common-refresh")) {
                            self.reset_panorama();
                        }
                        if icon_button(ui, "x", self.l10n.text("common-cancel")) {
                            self.close_world_preview();
                        }
                    });
                ui.scroll().fill().children(|ui| {
                    ui.column().w_fill().children(|ui| {
                        self.render_panorama(ui, url.as_deref());
                        ui.column().w_fill().p(14).gap(10).children(|ui| {
                            rtf_label(
                                ui,
                                &world.name,
                                RtfOptions::new(20.0, 26.0, theme::TEXT)
                                    .weight(FontWeight::SEMIBOLD)
                                    .message(),
                            );
                            ui.text(owner.clone()).text_sm().muted();
                            ui.row().gap(4).flex_wrap().children(|ui| {
                                ui.badge(public_label.clone());
                                ui.badge(listed_label.clone());
                                ui.badge(visits_label.clone());
                            });
                            if !description.is_empty() {
                                section_label(ui, &self.l10n.text("worlds-description"));
                                rtf_label(
                                    ui,
                                    &description,
                                    RtfOptions::new(theme::FS_SMALL, 18.0, theme::TEXT_DIM)
                                        .message(),
                                );
                            }
                            if !tags.is_empty() {
                                section_label(ui, &self.l10n.text("worlds-tags"));
                                ui.row().gap(4).flex_wrap().children(|ui| {
                                    for tag in &tags {
                                        ui.badge(tag.clone());
                                    }
                                });
                            }
                            section_label(ui, &self.l10n.text("worlds-details"));
                            detail_row(ui, &self.l10n.text("worlds-created"), created);
                            detail_row(ui, &self.l10n.text("worlds-modified"), modified);
                            detail_row(ui, &self.l10n.text("worlds-record-id"), world.id.clone());
                            section_label(ui, &self.l10n.text("worlds-sessions"));
                            if sessions.is_empty() {
                                ui.text(self.l10n.text("worlds-no-active-sessions"))
                                    .text_sm()
                                    .muted();
                            } else {
                                for session in sessions {
                                    let current = session.clone();
                                    let hover_bg = ui.theme().muted;
                                    let (_, row) = ui
                                        .row()
                                        .w_fill()
                                        .h(32)
                                        .gap(6)
                                        .items_center()
                                        .hover(|s| s.bg(hover_bg))
                                        .children_with_response(|ui| {
                                            crate::ui::widgets::icon(
                                                ui,
                                                "activity",
                                                12.0,
                                                theme::c(theme::GREEN),
                                            );
                                            ui.text(session.name().to_string())
                                                .text_sm()
                                                .w_fill()
                                                .truncate();
                                            ui.text(format!(
                                                "{} / {}",
                                                session.user_count(),
                                                session.max_users
                                            ))
                                            .text_size(10.5)
                                            .muted();
                                        });
                                    if row.clicked() {
                                        self.open_session(current);
                                    }
                                }
                            }
                        });
                    });
                });
                ui.row().w_fill().p(10).gap(6).flex_wrap().children(|ui| {
                    if ui
                        .button(self.l10n.text("worlds-join"))
                        .primary()
                        .small()
                        .disabled(!can_launch)
                        .clicked()
                    {
                        self.launch_world(&world_join);
                    }
                    if ui
                        .button(self.l10n.text("worlds-copy-link"))
                        .small()
                        .clicked()
                    {
                        self.copy_world_link(&world_copy);
                    }
                    if ui
                        .button(self.l10n.text("worlds-open-web"))
                        .small()
                        .clicked()
                    {
                        self.open_world_web(&world_web);
                    }
                });
            });
    }

    fn render_session_panel(&mut self, ui: &mut Ui<'_>, session: &Session) {
        let url = session.thumbnail();
        let users = session.user_count();
        let current = session.clone();
        let copy = session.clone();
        let web = session.clone();
        let tags: Vec<String> = session.tags.iter().take(10).cloned().collect();
        let t = ui.theme();
        ui.column()
            .w_fill()
            .h_fill()
            .bg(t.background)
            .children(|ui| {
                ui.row()
                    .w_fill()
                    .h(42)
                    .px(10)
                    .gap(8)
                    .items_center()
                    .children(|ui| {
                        ui.text("360°").text_size(10.5).muted();
                        ui.spacer();
                        if icon_button(ui, "refresh", self.l10n.text("common-refresh")) {
                            self.reset_panorama();
                        }
                        if icon_button(ui, "x", self.l10n.text("common-cancel")) {
                            self.close_world_preview();
                        }
                    });
                ui.scroll().fill().children(|ui| {
                    ui.column().w_fill().children(|ui| {
                        self.render_panorama(ui, url.as_deref());
                        ui.column().w_fill().p(14).gap(10).children(|ui| {
                            rtf_label(
                                ui,
                                session.name(),
                                RtfOptions::new(20.0, 26.0, theme::TEXT)
                                    .weight(FontWeight::SEMIBOLD)
                                    .message(),
                            );
                            ui.text(session.host().to_string()).text_sm().muted();
                            ui.row().gap(4).flex_wrap().children(|ui| {
                                ui.badge(session.access_label().to_string());
                                if session.headless_host {
                                    ui.badge(self.l10n.text("worlds-headless"));
                                }
                                ui.badge(format!(
                                    "{} {} / {}",
                                    self.l10n.text("worlds-users"),
                                    users,
                                    session.max_users
                                ));
                            });
                            section_label(ui, &self.l10n.text("worlds-users"));
                            for user in &session.session_users {
                                let name = user
                                    .username
                                    .clone()
                                    .unwrap_or_else(|| user.user_id.clone().unwrap_or_default());
                                let color = if user.is_present {
                                    theme::GREEN
                                } else {
                                    theme::TEXT_FAINT
                                };
                                ui.row().gap(6).h(24).items_center().children(|ui| {
                                    crate::ui::widgets::icon(ui, "users", 12.0, theme::c(color));
                                    ui.text(name).text_sm().muted();
                                });
                            }
                            section_label(ui, &self.l10n.text("worlds-details"));
                            detail_row(
                                ui,
                                &self.l10n.text("worlds-begin"),
                                session
                                    .session_begin_time
                                    .map(|time| format::full_date(time, &self.l10n))
                                    .unwrap_or_default(),
                            );
                            detail_row(
                                ui,
                                &self.l10n.text("worlds-updated"),
                                session
                                    .last_update
                                    .map(|time| format::full_date(time, &self.l10n))
                                    .unwrap_or_default(),
                            );
                            detail_row(
                                ui,
                                &self.l10n.text("worlds-session-id"),
                                session.session_id.clone().unwrap_or_default(),
                            );
                            if !tags.is_empty() {
                                section_label(ui, &self.l10n.text("worlds-tags"));
                                ui.row().gap(4).flex_wrap().children(|ui| {
                                    for tag in &tags {
                                        ui.badge(tag.clone());
                                    }
                                });
                            }
                        });
                    });
                });
                ui.row().w_fill().p(10).gap(6).flex_wrap().children(|ui| {
                    if ui
                        .button(self.l10n.text("worlds-join"))
                        .primary()
                        .small()
                        .clicked()
                    {
                        self.launch_session(&current);
                    }
                    if ui
                        .button(self.l10n.text("worlds-copy-link"))
                        .small()
                        .clicked()
                    {
                        self.copy_session_link(&copy);
                    }
                    if ui
                        .button(self.l10n.text("worlds-open-web"))
                        .small()
                        .clicked()
                    {
                        self.open_session_web(&web);
                    }
                });
            });
    }

    fn render_panorama(&mut self, ui: &mut Ui<'_>, _url: Option<&str>) {
        self.prepare_panorama();
        let frame = self.panorama_frame.clone();
        let t = ui.theme();
        let (_, response) = ui
            .column()
            .w_fill()
            .aspect_ratio(PANORAMA_ASPECT)
            .bg(t.muted)
            .overflow_hidden()
            .children_with_response(|ui| {
                if let Some(bitmap) = &frame {
                    ui.image(bitmap)
                        .size(cpui::Sizing::Percent(1.0), cpui::Sizing::Percent(1.0));
                } else {
                    ui.row()
                        .fill()
                        .justify_center()
                        .items_center()
                        .children(|ui| {
                            crate::ui::widgets::icon(ui, "world", 28.0, t.muted_foreground);
                        });
                }
            });
        let pointer = ui.input().pointer;
        let pressed = ui.input().pressed;
        let down = ui.input().down;
        if let Some((x, y)) = pointer {
            if self.panorama_drag.is_none() && response.hovered() && pressed {
                self.panorama_drag_start(x, y);
            }
            if self.panorama_drag.is_some() {
                if down {
                    self.panorama_drag_move(x, y);
                } else {
                    self.finish_panorama_drag();
                }
            }
        } else if self.panorama_drag.is_some() && !down {
            self.finish_panorama_drag();
        }
        let hint = self.l10n.text("worlds-panorama-hint");
        ui.row().w_fill().px(12).py(6).children(|ui| {
            ui.text(hint).text_size(10.5).muted();
        });
    }
}

fn empty(ui: &mut Ui<'_>, title: &str, body: &str) {
    ui.column()
        .fill()
        .justify_center()
        .items_center()
        .gap(6)
        .children(|ui| {
            ui.heading(title.to_string());
            ui.text(body.to_string()).muted();
        });
}

fn detail_row(ui: &mut Ui<'_>, label: &str, value: String) {
    ui.row().w_fill().gap(10).children(|ui| {
        ui.text(label.to_string()).text_size(10.5).muted().w(90);
        ui.text(value.clone()).text_sm().truncate().tooltip(value);
    });
}

fn world_category_icon(category: WorldCategory) -> &'static str {
    match category {
        WorldCategory::ActiveSessions
        | WorldCategory::FriendSessions
        | WorldCategory::HeadlessSessions => "activity",
        WorldCategory::Social => "users",
        WorldCategory::Avatars => "user",
        WorldCategory::Games => "play",
        WorldCategory::Art => "image",
        WorldCategory::Tutorial | WorldCategory::Education => "note",
        WorldCategory::Random => "shuffle",
        WorldCategory::Mine | WorldCategory::Groups => "folder",
        _ => "world",
    }
}

fn compact_number(value: u64) -> String {
    if value >= 1_000_000 {
        format!("{:.1}M", value as f64 / 1_000_000.0)
    } else if value >= 10_000 {
        format!("{:.1}k", value as f64 / 1_000.0)
    } else {
        value.to_string()
    }
}

fn short_label(text: &str, max_units: usize) -> String {
    let mut used = 0usize;
    let mut output = String::new();
    for ch in text.chars() {
        let width = if ch.is_ascii() { 1 } else { 2 };
        if used + width > max_units {
            output.push('…');
            return output;
        }
        used += width;
        output.push(ch);
    }
    output
}
