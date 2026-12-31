use std::sync::Arc;

use cpui::{CursorIcon, FontWeight, Style, Ui};
use resonite_api::models::{Record, Session};

use crate::format;
use crate::state::{Root, WorldCategory};
use crate::theme;
use crate::ui::rtf::{RtfOptions, plain_text, rtf_label};
use crate::ui::widgets::{
    card_media_state, card_shell, icon_button, map_icon, pane_frame_style, pane_style,
    section_label,
};

const PANORAMA_ASPECT: f32 = 640.0 / 345.0;

impl Root {
    pub(crate) fn render_worlds(&mut self, ui: &mut Ui<'_>) {
        let category = self.world_category;
        let sessions_mode = category.is_sessions();
        let sessions = if sessions_mode {
            self.visible_sessions()
        } else {
            Arc::new(Vec::new())
        };
        let worlds = if sessions_mode {
            Arc::new(Vec::new())
        } else {
            self.worlds.clone()
        };
        let selected_world = self.selected_world.clone();
        let selected_session = self.selected_session.clone();
        let selected_world_id = selected_world.as_ref().map(|world| world.id.clone());
        let selected_session_id = selected_session
            .as_ref()
            .and_then(|session| session.session_id.clone());
        let has_detail = selected_world.is_some() || selected_session.is_some();
        let compact = ui.available_width() < 1080.0;
        let show_compact_detail = compact && has_detail && self.world_preview_open;
        let t = ui.theme();

        ui.container(pane_frame_style(&t)).children(|ui| {
            if show_compact_detail {
                ui.container(pane_style(&t).w_fill().min_w(0))
                    .children(|ui| {
                        if let Some(record) = &selected_world {
                            self.render_world_panel(ui, record.as_ref());
                        } else if let Some(session) = &selected_session {
                            self.render_session_panel(ui, session.as_ref());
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
                            .gap(8)
                            .children(|ui| {
                                crate::ui::loading::loading_logo(ui, 56.0);
                                ui.heading(self.l10n.text("worlds-loading"));
                                ui.text(self.l10n.text("worlds-loading-body")).muted();
                            });
                    } else if let Some(error) =
                        error.filter(|_| worlds.is_empty() && sessions.is_empty())
                    {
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
                        let (title_key, body_key) = match category {
                            WorldCategory::Favorites => {
                                ("worlds-empty-favorites", "worlds-empty-favorites-body")
                            }
                            WorldCategory::Recent => {
                                ("worlds-empty-recent", "worlds-empty-recent-body")
                            }
                            _ => ("worlds-empty", "worlds-empty-body"),
                        };
                        empty(ui, &self.l10n.text(title_key), &self.l10n.text(body_key));
                    } else {
                        let inner = (ui.available_width() - 36.0).max(212.0);
                        let columns = (((inner + 12.0) / (212.0 + 12.0)).floor() as usize).max(1);
                        let count = if sessions_mode {
                            sessions.len()
                        } else {
                            worlds.len()
                        };
                        let rows = count.div_ceil(columns);
                        let card_width =
                            (inner - 12.0 * (columns.saturating_sub(1)) as f32) / columns as f32;
                        let row_height = card_width * PANORAMA_ASPECT + 104.0;
                        let key_worlds = worlds.clone();
                        let key_sessions = sessions.clone();
                        ui.container(Style::column().fill().px(18).py(14))
                            .children(|ui| {
                                let list = ui
                                    .list(rows)
                                    .estimated_row_height(row_height)
                                    .scrollbar(cpui::Scrollbar::Auto)
                                    .fill()
                                    .row_key(move |row| {
                                        let start = row * columns;
                                        if sessions_mode {
                                            key_sessions
                                                .get(start)
                                                .and_then(|session| session.session_id.clone())
                                                .map(|id| format!("s:{id}"))
                                                .unwrap_or_else(|| format!("srow:{row}"))
                                        } else {
                                            key_worlds
                                                .get(start)
                                                .map(|record| format!("w:{}", record.id))
                                                .unwrap_or_else(|| format!("wrow:{row}"))
                                        }
                                    })
                                    .show(|ui, row| {
                                        let start = row * columns;
                                        let end = (start + columns).min(count);
                                        ui.container(Style::default().w_fill().pb(12)).children(
                                            |ui| {
                                                ui.grid_cols(columns as u32)
                                                    .w_fill()
                                                    .gap(12)
                                                    .children(|ui| {
                                                        if sessions_mode {
                                                            for session in &sessions[start..end] {
                                                                self.render_session_card(
                                                                    ui,
                                                                    session,
                                                                    selected_session_id.as_deref(),
                                                                );
                                                            }
                                                        } else {
                                                            for record in &worlds[start..end] {
                                                                self.render_world_card(
                                                                    ui,
                                                                    record,
                                                                    selected_world_id.as_deref(),
                                                                );
                                                            }
                                                        }
                                                    });
                                            },
                                        );
                                    });
                                if self.worlds_scroll_to_top && !self.worlds_loading {
                                    ui.set_scroll_offset(&list, 0.0);
                                    self.worlds_scroll_to_top = false;
                                }
                                if loading {
                                    // Overlay the loading animation on the
                                    // list area without hiding the current
                                    // page or its preview card.
                                    let t = ui.theme();
                                    ui.container(
                                        Style::default()
                                            .absolute()
                                            .inset_x(0)
                                            .top(8)
                                            .h(36.0)
                                            .justify_center()
                                            .items_center(),
                                    )
                                    .children(|ui| {
                                        ui.container(
                                            Style::row()
                                                .items_center()
                                                .gap(8)
                                                .px(12)
                                                .py(6)
                                                .rounded(999.0)
                                                .bg(t.surface)
                                                .border(1, t.border),
                                        )
                                        .children(|ui| {
                                            crate::ui::loading::loading_logo(ui, 22.0);
                                            ui.text(self.l10n.text("worlds-loading"))
                                                .text_size(11.5)
                                                .muted();
                                        });
                                    });
                                }
                            });
                    }
                });
            if has_detail && !compact {
                ui.container(pane_style(&t).w(380)).children(|ui| {
                    if let Some(record) = &selected_world {
                        self.render_world_panel(ui, record.as_ref());
                    } else if let Some(session) = &selected_session {
                        self.render_session_panel(ui, session.as_ref());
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
                    WorldCategory::Favorites,
                    WorldCategory::Recent,
                ],
            ),
        ];
        let section_labels: Vec<String> = sections
            .iter()
            .map(|(key, _)| self.l10n.text(key))
            .collect();
        let labels: Vec<Vec<String>> = sections
            .iter()
            .map(|(_, categories)| {
                categories
                    .iter()
                    .map(|category| self.l10n.text(category.label_key()))
                    .collect()
            })
            .collect();
        let mut selected = active;
        ui.scroll()
            .fill()
            .scrollbar(cpui::Scrollbar::Auto)
            .children(|ui| {
                ui.column().w_fill().p(8).gap(2).children(|ui| {
                    for (section_index, (_, categories)) in sections.iter().enumerate() {
                        ui.sidebar_label(section_labels[section_index].as_str());
                        for (category_index, category) in categories.iter().enumerate() {
                            ui.sidebar_item(
                                &mut selected,
                                *category,
                                labels[section_index][category_index].as_str(),
                            )
                            .icon(crate::ui::widgets::map_icon(world_category_icon(*category)));
                        }
                    }
                });
            });
        if selected != active {
            self.set_world_category(selected);
        }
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
        ui.column().w_fill().p(12).gap(8).children(|ui| {
            ui.row().w_fill().items_center().gap(10).children(|ui| {
                ui.column().w_fill().gap(1).children(|ui| {
                    ui.text(title.clone()).text_size(20.0).font_semibold();
                    ui.text(subtitle.clone())
                        .text_sm()
                        .muted()
                        .tabular_nums(true);
                });
                if !sessions_mode {
                    if icon_button(ui, "refresh", self.l10n.text("common-refresh")) {
                        self.reload_worlds();
                    }
                    if icon_button(ui, "chevron-left", self.l10n.text("worlds-page-prev"))
                        && can_prev
                    {
                        self.previous_worlds_page();
                    }
                    if icon_button(ui, "chevron-right", self.l10n.text("worlds-page-next"))
                        && can_next
                    {
                        self.next_worlds_page();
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
                    let search_label = self.l10n.text("placeholder-world-search");
                    if ui
                        .text_input(&mut self.world_search)
                        .placeholder(search_label.clone())
                        .aria_label(search_label)
                        .reject_multiline_paste()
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
        let sessions = self.session_count_for_world(world);
        let thumb_url = world.thumbnail_url();
        if let Some(url) = &thumb_url {
            self.ensure_asset_image(url, crate::media::AssetVariant::Cover);
        }
        let image = thumb_url
            .as_ref()
            .and_then(|url| self.asset_image(url, crate::media::AssetVariant::Cover));
        let failed = thumb_url
            .as_ref()
            .is_some_and(|url| self.asset_image_failed.contains(url));
        let loading = thumb_url.as_ref().is_some_and(|url| {
            !failed && !self.has_asset_image(url, crate::media::AssetVariant::Cover)
        });
        let name = plain_text(&world.name);
        let t = ui.theme();
        let card = card_shell(ui, active, |ui| {
            card_media_state(ui, image.as_ref(), loading, |ui| {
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
                    ui.text(owner).text_size(10.5).muted().truncate();
                    ui.row().gap(8).items_center().children(|ui| {
                        ui.text(format!("{sessions}"))
                            .text_size(10.5)
                            .muted()
                            .tabular_nums(true);
                        ui.text(visits.clone())
                            .text_size(10.5)
                            .muted()
                            .tabular_nums(true);
                    });
                });
        });
        if card.clicked() {
            self.view_world(world.clone());
        }
    }

    fn render_session_card(
        &mut self,
        ui: &mut Ui<'_>,
        session: &Arc<Session>,
        selected: Option<&str>,
    ) {
        let id = session.session_id.clone().unwrap_or_default();
        let active = selected == Some(id.as_str());
        let thumb_url = session.thumbnail();
        if let Some(url) = &thumb_url {
            self.ensure_asset_image(url, crate::media::AssetVariant::Cover);
        }
        let image = thumb_url
            .as_ref()
            .and_then(|url| self.asset_image(url, crate::media::AssetVariant::Cover));
        let loading = thumb_url.as_ref().is_some_and(|url| {
            !self.asset_image_failed.contains(url)
                && !self.has_asset_image(url, crate::media::AssetVariant::Cover)
        });
        let users = session.user_count();
        let name = plain_text(session.name());
        let host = session.host().to_string();
        let headless = session.headless_host;
        let public = session.is_public();
        let t = ui.theme();
        let max_users = session.max_users;
        let headless_label = self.l10n.text("worlds-headless");
        let public_label = self.l10n.text("worlds-public");
        let card = card_shell(ui, active, |ui| {
            card_media_state(ui, image.as_ref(), loading, |ui| {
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
                            .muted()
                            .tabular_nums(true);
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
            self.open_session(Arc::clone(session));
        }
    }

    fn render_world_panel(&mut self, ui: &mut Ui<'_>, world: &Record) {
        let url = world.thumbnail_url();
        let owner = world
            .owner_name
            .as_deref()
            .or(world.owner_id.as_deref())
            .unwrap_or("");
        let description = world.description.as_deref().unwrap_or("");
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
        let launch_unavailable = self.l10n.text("worlds-join-unavailable");
        let tags: Vec<&str> = world
            .tags
            .iter()
            .filter(|value| !value.contains(':') && value.as_str() != "world")
            .take(10)
            .map(String::as_str)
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
        ui.column().w_fill().h_fill().children(|ui| {
            ui.row()
                .w_fill()
                .h(42)
                .px(10)
                .gap(8)
                .items_center()
                .children(|ui| {
                    ui.text("360°").text_size(10.5).muted();
                    ui.spacer();
                    let favorite = self.is_world_favorite(&world.id);
                    let favorite_label = if favorite {
                        self.l10n.text("worlds-favorite-remove")
                    } else {
                        self.l10n.text("worlds-favorite-add")
                    };
                    if ui
                        .button(favorite_label.clone())
                        .ghost()
                        .small()
                        .icon(map_icon("star"))
                        .icon_only()
                        .tooltip(favorite_label)
                        .when(favorite, |b| b.primary())
                        .clicked()
                    {
                        self.toggle_world_favorite(world);
                    }
                    if icon_button(ui, "refresh", self.l10n.text("common-refresh")) {
                        self.reset_panorama();
                    }
                    if icon_button(ui, "x", self.l10n.text("common-cancel")) {
                        self.close_world_preview();
                    }
                });
            ui.scroll()
                .fill()
                .scrollbar(cpui::Scrollbar::Auto)
                .children(|ui| {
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
                            ui.text(owner).text_sm().muted();
                            ui.row().gap(4).flex_wrap().children(|ui| {
                                ui.badge(public_label.clone());
                                ui.badge(listed_label.clone());
                                ui.badge(visits_label.clone());
                            });
                            if !description.is_empty() {
                                section_label(ui, &self.l10n.text("worlds-description"));
                                rtf_label(
                                    ui,
                                    description,
                                    RtfOptions::new(theme::FS_SMALL, 18.0, theme::TEXT_DIM)
                                        .message()
                                        .selectable(true),
                                );
                            }
                            if !tags.is_empty() {
                                section_label(ui, &self.l10n.text("worlds-tags"));
                                ui.row().gap(4).flex_wrap().children(|ui| {
                                    for tag in &tags {
                                        ui.badge(*tag);
                                    }
                                });
                            }
                            section_label(ui, &self.l10n.text("worlds-details"));
                            ui.description_list().children(|list| {
                                list.item(self.l10n.text("worlds-created")).text(created);
                                list.item(self.l10n.text("worlds-modified")).text(modified);
                                list.item(self.l10n.text("worlds-record-id"))
                                    .text(world.id.as_str());
                            });
                            section_label(ui, &self.l10n.text("worlds-sessions"));
                            if sessions.is_empty() {
                                ui.text(self.l10n.text("worlds-no-active-sessions"))
                                    .text_sm()
                                    .muted();
                            } else {
                                for session in sessions.iter() {
                                    let hover_bg = ui.theme().muted;
                                    let pressed_bg = ui.theme().secondary;
                                    let (_, row) = ui
                                        .row()
                                        .w_fill()
                                        .min_h(32)
                                        .gap(6)
                                        .items_center()
                                        .hover(move |s| s.bg(hover_bg))
                                        .active(move |s| s.bg(pressed_bg))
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
                                            .muted()
                                            .tabular_nums(true);
                                        });
                                    if row.clicked() {
                                        self.open_session(Arc::clone(session));
                                    }
                                }
                            }
                        });
                    });
                });
            ui.row().w_fill().p(10).gap(6).flex_wrap().children(|ui| {
                let join = ui
                    .button(self.l10n.text("worlds-join"))
                    .primary()
                    .small()
                    .disabled(!can_launch);
                let join = if can_launch {
                    join
                } else {
                    join.focusable_when_disabled(true)
                        .tooltip(launch_unavailable.clone())
                        .aria_description(launch_unavailable)
                };
                if join.clicked() {
                    self.launch_world(world);
                }
                if ui
                    .button(self.l10n.text("worlds-copy-link"))
                    .small()
                    .clicked()
                {
                    self.copy_world_link(world);
                }
                if ui
                    .button(self.l10n.text("worlds-open-web"))
                    .small()
                    .clicked()
                {
                    self.open_world_web(world);
                }
            });
        });
    }

    fn render_session_panel(&mut self, ui: &mut Ui<'_>, session: &Session) {
        let url = session.thumbnail();
        let users = session.user_count();
        let tags: Vec<&str> = session.tags.iter().take(10).map(String::as_str).collect();
        ui.column().w_fill().h_fill().children(|ui| {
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
            ui.scroll()
                .fill()
                .scrollbar(cpui::Scrollbar::Auto)
                .children(|ui| {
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
                            ui.text(session.host()).text_sm().muted();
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
                                    .as_deref()
                                    .or(user.user_id.as_deref())
                                    .unwrap_or_default();
                                let color = if user.is_present {
                                    theme::GREEN
                                } else {
                                    theme::TEXT_FAINT
                                };
                                ui.row().gap(6).min_h(24).items_center().children(|ui| {
                                    crate::ui::widgets::icon(ui, "users", 12.0, theme::c(color));
                                    ui.text(name).text_sm().muted();
                                });
                            }
                            section_label(ui, &self.l10n.text("worlds-details"));
                            let began = session
                                .session_begin_time
                                .map(|time| format::full_date(time, &self.l10n))
                                .unwrap_or_default();
                            let updated = session
                                .last_update
                                .map(|time| format::full_date(time, &self.l10n))
                                .unwrap_or_default();
                            let session_id = session.session_id.as_deref().unwrap_or_default();
                            ui.description_list().children(|list| {
                                list.item(self.l10n.text("worlds-begin")).text(began);
                                list.item(self.l10n.text("worlds-updated")).text(updated);
                                list.item(self.l10n.text("worlds-session-id"))
                                    .text(session_id);
                            });
                            if !tags.is_empty() {
                                section_label(ui, &self.l10n.text("worlds-tags"));
                                ui.row().gap(4).flex_wrap().children(|ui| {
                                    for tag in &tags {
                                        ui.badge(*tag);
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
                    self.launch_session(session);
                }
                if ui
                    .button(self.l10n.text("worlds-copy-link"))
                    .small()
                    .clicked()
                {
                    self.copy_session_link(session);
                }
                if ui
                    .button(self.l10n.text("worlds-open-web"))
                    .small()
                    .clicked()
                {
                    self.open_session_web(session);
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
                            if self.panorama_is_loading() {
                                crate::ui::loading::loading_logo(ui, 36.0);
                            } else {
                                crate::ui::widgets::icon(ui, "world", 28.0, t.muted_foreground);
                            }
                        });
                }
            });
        if response.hovered() || self.panorama_drag.is_some() {
            ui.grab(&response);
            ui.set_cursor(if self.panorama_drag.is_some() {
                CursorIcon::Grabbing
            } else {
                CursorIcon::Grab
            });
        }
        if let Some(pinch) = ui.pinch_on(&response) {
            self.panorama_pinch(pinch.factor);
        }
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
    ui.empty(title.to_string())
        .icon(cpui::IconName::Globe)
        .description(body.to_string());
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
        WorldCategory::Favorites => "star",
        WorldCategory::Recent => "clock",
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
