use cpui::{FontWeight, Style, Ui};

use crate::discover::{DiscoverCategory, DiscoverItem, DiscoverSource};
use crate::state::Root;
use crate::theme;
use crate::ui::rtf::{RtfOptions, plain_text, rtf_label};
use crate::ui::widgets::{
    card_media, card_media_state, card_shell, icon_button, pane_frame_style, pane_style,
    section_label,
};

impl Root {
    pub(crate) fn render_discover(&mut self, ui: &mut Ui<'_>) {
        let items = self.discover_items.clone();
        let selected_index = self
            .discover_selected
            .as_deref()
            .and_then(|key| items.iter().position(|item| item.matches_key(key)));
        let compact = ui.available_width() < 1080.0;
        let t = ui.theme();
        ui.container(pane_frame_style(&t)).children(|ui| {
            if compact && let Some(index) = selected_index {
                ui.container(pane_style(&t).w_fill().min_w(0))
                    .children(|ui| {
                        self.render_discover_detail(ui, &items[index]);
                    });
                return;
            }
            ui.container(pane_style(&t).w(168))
                .children(|ui| self.render_discover_filters(ui));
            ui.container(pane_style(&t).w_fill().min_w(0))
                .children(|ui| {
                    self.render_discover_header(ui);
                    let loading = self.discover_loading;
                    let error = self.discover_error.is_some();
                    if loading && self.discover_items.is_empty() {
                        ui.column()
                            .fill()
                            .justify_center()
                            .items_center()
                            .gap(8)
                            .children(|ui| {
                                crate::ui::loading::loading_logo(ui, 56.0);
                                ui.heading(self.l10n.text("discover-loading"));
                                ui.text(self.l10n.text("discover-loading-body")).muted();
                            });
                    } else if error && self.discover_items.is_empty() {
                        ui.empty(self.l10n.text("discover-error")).children(|ui| {
                            if ui.button(self.l10n.text("common-retry")).clicked() {
                                self.reload_discover();
                            }
                        });
                    } else if self.discover_items.is_empty() {
                        ui.empty(self.l10n.text("discover-empty"))
                            .icon(cpui::IconName::Compass)
                            .description(self.l10n.text("discover-empty-body"));
                    } else {
                        let inner = (ui.available_width() - 36.0).max(220.0);
                        let columns = (((inner + 12.0) / (220.0 + 12.0)).floor() as usize).max(1);
                        let rows = items.len().div_ceil(columns);
                        let card_width =
                            (inner - 12.0 * (columns.saturating_sub(1)) as f32) / columns as f32;
                        let row_height = card_width * crate::ui::widgets::CARD_MEDIA_ASPECT + 104.0;
                        let key_items = items.clone();
                        ui.container(Style::column().fill().px(18).py(14))
                            .children(|ui| {
                                ui.list(rows)
                                    .estimated_row_height(row_height)
                                    .scrollbar(cpui::Scrollbar::Auto)
                                    .fill()
                                    .row_key(move |row| {
                                        let start = row * columns;
                                        key_items
                                            .get(start)
                                            .map(|item| {
                                                item.item_id.clone().unwrap_or_else(|| {
                                                    format!(
                                                        "{}:{}",
                                                        item.owner_id,
                                                        item.record_id
                                                            .clone()
                                                            .unwrap_or_else(|| item.title.clone())
                                                    )
                                                })
                                            })
                                            .unwrap_or_else(|| format!("row:{row}"))
                                    })
                                    .show(|ui, row| {
                                        let start = row * columns;
                                        let end = (start + columns).min(items.len());
                                        ui.container(Style::default().w_fill().pb(12)).children(
                                            |ui| {
                                                ui.grid_cols(columns as u32)
                                                    .w_fill()
                                                    .gap(12)
                                                    .children(|ui| {
                                                        for (offset, item) in
                                                            items[start..end].iter().enumerate()
                                                        {
                                                            self.render_discover_card(
                                                                ui,
                                                                item,
                                                                selected_index
                                                                    == Some(start + offset),
                                                            );
                                                        }
                                                    });
                                            },
                                        );
                                    });
                            });
                    }
                });
            if let Some(index) = selected_index
                && !compact
            {
                ui.container(pane_style(&t).w(360)).children(|ui| {
                    self.render_discover_detail(ui, &items[index]);
                });
            }
        });
    }

    fn render_discover_filters(&mut self, ui: &mut Ui<'_>) {
        let mut selected_source = self.discover_source;
        let mut selected_category = self.discover_category;
        let sources_label = self.l10n.text("discover-sources");
        let categories_label = self.l10n.text("discover-categories");
        let source_labels: Vec<String> = DiscoverSource::ALL
            .iter()
            .map(|source| source_label(&self.l10n, *source))
            .collect();
        let category_labels: Vec<String> = DiscoverCategory::ALL
            .iter()
            .map(|category| category_label(&self.l10n, *category))
            .collect();
        ui.scroll()
            .fill()
            .scrollbar(cpui::Scrollbar::Auto)
            .children(|ui| {
                ui.column().w_fill().p(8).gap(2).children(|ui| {
                    ui.sidebar_label(sources_label);
                    for (index, source) in DiscoverSource::ALL.into_iter().enumerate() {
                        ui.sidebar_item(
                            &mut selected_source,
                            source,
                            source_labels[index].as_str(),
                        )
                        .icon(crate::ui::widgets::map_icon(source_icon(source)));
                    }
                    ui.sidebar_label(categories_label);
                    for (index, category) in DiscoverCategory::ALL.into_iter().enumerate() {
                        ui.sidebar_item(
                            &mut selected_category,
                            category,
                            category_labels[index].as_str(),
                        )
                        .icon(crate::ui::widgets::map_icon(category_icon(category)));
                    }
                });
            });
        if selected_source != self.discover_source {
            self.set_discover_source(selected_source);
        }
        if selected_category != self.discover_category {
            self.set_discover_category(selected_category);
        }
    }

    fn render_discover_header(&mut self, ui: &mut Ui<'_>) {
        let count = self.discover_items.len();
        let subtitle = if self.discover_loading {
            self.l10n.text("discover-subtitle-loading")
        } else if self.discover_error.is_some() && count == 0 {
            self.l10n.text("discover-subtitle-error")
        } else if self.discover_query.is_empty() {
            self.l10n.text("discover-subtitle-browse")
        } else {
            self.l10n.text_with(
                "discover-subtitle-results",
                &[("count", count.to_string().as_str())],
            )
        };
        let title = self.l10n.text("discover-title");
        ui.column().w_fill().p(12).gap(8).children(|ui| {
            ui.row().w_fill().items_center().gap(8).children(|ui| {
                ui.column().w_fill().gap(1).children(|ui| {
                    ui.text(title.clone()).text_size(20.0).font_semibold();
                    ui.text(subtitle.clone())
                        .text_sm()
                        .muted()
                        .tabular_nums(true);
                });
                if self.discover_loading {
                    ui.spinner().size(18);
                }
                if icon_button(ui, "refresh", self.l10n.text("common-refresh")) {
                    self.reload_discover();
                }
            });
            ui.row().w_fill().gap(8).items_center().children(|ui| {
                let search_label = self.l10n.text("discover-search-placeholder");
                let input = ui
                    .text_input(&mut self.discover_search)
                    .placeholder(search_label.clone())
                    .aria_label(search_label)
                    .reject_multiline_paste()
                    .response();
                if input.submitted() {
                    self.run_discover_search();
                }
                let search_button = self.l10n.text("common-search");
                if ui
                    .button(search_button.clone())
                    .small()
                    .icon(crate::ui::widgets::map_icon("search"))
                    .icon_only()
                    .tooltip(search_button)
                    .clicked()
                {
                    self.run_discover_search();
                }
            });
        });
    }

    fn render_discover_card(&mut self, ui: &mut Ui<'_>, item: &DiscoverItem, active: bool) {
        if let Some(url) = item.thumbnail.as_ref() {
            self.ensure_asset_image(url, crate::media::AssetVariant::Contain);
        }
        let image = item
            .thumbnail
            .as_ref()
            .and_then(|url| self.asset_image(url, crate::media::AssetVariant::Contain));
        let failed = item
            .thumbnail
            .as_ref()
            .is_some_and(|url| self.asset_image_failed.contains(url));
        let loading = item.thumbnail.as_ref().is_some_and(|url| {
            !failed && !self.has_asset_image(url, crate::media::AssetVariant::Contain)
        });
        let title = plain_text(&item.title);
        let owner = plain_text(&item.owner_name);
        let category = category_label(&self.l10n, item.category());
        let source = item_source_label(&self.l10n, item);
        let t = ui.theme();
        let card = card_shell(ui, active, |ui| {
            card_media_state(ui, image.as_ref(), loading, |ui| {
                let color = if failed {
                    theme::c(theme::RED)
                } else {
                    t.muted_foreground
                };
                crate::ui::widgets::icon(ui, if failed { "alert" } else { "image" }, 22.0, color);
            });
            ui.column()
                .w_fill()
                .px(6)
                .pt(7)
                .pb(5)
                .gap(3)
                .children(|ui| {
                    ui.row().w_fill().gap(4).items_center().children(|ui| {
                        ui.badge(source.clone());
                        ui.spacer();
                        ui.text(category.clone()).text_size(10.5).muted();
                    });
                    ui.container(Style::default().w_fill().h(34))
                        .children(|ui| {
                            ui.text(title.clone())
                                .font_semibold()
                                .text_size(13.0)
                                .line_clamp(2);
                        });
                    ui.text(owner.clone()).text_size(10.5).muted().truncate();
                });
        });
        if card.clicked() {
            self.select_discover(item.key());
        }
    }

    fn render_discover_detail(&mut self, ui: &mut Ui<'_>, item: &DiscoverItem) {
        if let Some(url) = item.thumbnail.as_ref() {
            self.ensure_asset_image(url, crate::media::AssetVariant::Contain);
        }
        let image = item
            .thumbnail
            .as_ref()
            .and_then(|url| self.asset_image(url, crate::media::AssetVariant::Contain));
        let has_record_uri = item.record_uri().is_some();
        let has_page = item.item_id.is_some();
        let copy_unavailable = self.l10n.text("discover-copy-unavailable");
        let open_unavailable = self.l10n.text("discover-open-unavailable");
        ui.column().w_fill().h_fill().children(|ui| {
            ui.row().w_fill().p(8).items_center().children(|ui| {
                ui.text(self.l10n.text("discover-details")).font_medium();
                ui.spacer();
                if icon_button(ui, "x", self.l10n.text("common-cancel")) {
                    self.close_discover();
                }
            });
            ui.scroll()
                .fill()
                .scrollbar(cpui::Scrollbar::Auto)
                .children(|ui| {
                    ui.column().w_fill().p(14).gap(10).children(|ui| {
                        if let Some(image) = &image {
                            card_media(ui, Some(image), |_| {});
                        }
                        rtf_label(
                            ui,
                            &item.title,
                            RtfOptions::new(20.0, 26.0, theme::TEXT).weight(FontWeight::SEMIBOLD),
                        );
                        ui.text(format!("@{}", item.owner_name)).text_sm().muted();
                        ui.row().gap(4).flex_wrap().children(|ui| {
                            ui.badge(item_source_label(&self.l10n, item));
                            ui.badge(category_label(&self.l10n, item.category()));
                        });
                        if !item.description.trim().is_empty() {
                            section_label(ui, &self.l10n.text("discover-description"));
                            rtf_label(
                                ui,
                                &item.description,
                                RtfOptions::new(theme::FS_SMALL, 18.0, theme::TEXT_DIM)
                                    .emphasis()
                                    .selectable(true),
                            );
                        }
                        if let Some(path) = &item.path {
                            section_label(ui, &self.l10n.text("discover-path"));
                            ui.text(path.clone()).text_sm();
                        }
                        if let Some(uri) = item.record_uri() {
                            section_label(ui, &self.l10n.text("discover-record"));
                            ui.text(uri).text_sm();
                        }
                        if item.updated.is_some() {
                            section_label(ui, &self.l10n.text("discover-updated"));
                            ui.text(item.updated.clone().unwrap_or_default()).text_sm();
                        }
                        if !item.tags.is_empty() {
                            section_label(ui, &self.l10n.text("discover-tags"));
                            ui.row().gap(4).flex_wrap().children(|ui| {
                                for tag in item.tags.iter().take(12) {
                                    ui.badge(tag.clone());
                                }
                            });
                        }
                        section_label(ui, &self.l10n.text("discover-record"));
                        ui.row().w_fill().gap(6).flex_wrap().children(|ui| {
                            let copy_record = ui
                                .button(self.l10n.text("discover-copy-record"))
                                .small()
                                .primary()
                                .disabled(!has_record_uri);
                            let copy_record = if has_record_uri {
                                copy_record
                            } else {
                                copy_record
                                    .focusable_when_disabled(true)
                                    .tooltip(copy_unavailable.clone())
                                    .aria_description(copy_unavailable)
                            };
                            if copy_record.clicked() {
                                self.copy_discover_record();
                            }
                            let open_page = ui
                                .button(self.l10n.text("discover-open-page"))
                                .small()
                                .disabled(!has_page);
                            let open_page = if has_page {
                                open_page
                            } else {
                                open_page
                                    .focusable_when_disabled(true)
                                    .tooltip(open_unavailable.clone())
                                    .aria_description(open_unavailable)
                            };
                            if open_page.clicked() {
                                self.open_discover_page();
                            }
                        });
                    });
                });
        });
    }
}

fn source_icon(source: DiscoverSource) -> &'static str {
    match source {
        DiscoverSource::All => "compass",
        DiscoverSource::UniPocket => "package",
        DiscoverSource::ResDex => "server",
    }
}

fn source_label(l10n: &crate::i18n::Localizer, source: DiscoverSource) -> String {
    l10n.text(match source {
        DiscoverSource::All => "discover-source-all",
        DiscoverSource::UniPocket => "discover-source-unipocket",
        DiscoverSource::ResDex => "discover-source-resdex",
    })
}

fn item_source_label(l10n: &crate::i18n::Localizer, item: &DiscoverItem) -> String {
    match (item.source_unipocket, item.source_resdex) {
        (true, true) => l10n.text("discover-source-both"),
        (true, false) => l10n.text("discover-source-unipocket"),
        (false, true) => l10n.text("discover-source-resdex"),
        (false, false) => l10n.text("discover-source-unknown"),
    }
}

fn category_icon(category: DiscoverCategory) -> &'static str {
    match category {
        DiscoverCategory::All => "grid",
        DiscoverCategory::Avatars => "user",
        DiscoverCategory::Models => "package",
        DiscoverCategory::Worlds => "world",
        DiscoverCategory::Audio => "music",
        DiscoverCategory::Visuals => "image",
        DiscoverCategory::Other => "file",
    }
}

fn category_label(l10n: &crate::i18n::Localizer, category: DiscoverCategory) -> String {
    l10n.text(match category {
        DiscoverCategory::All => "discover-cat-all",
        DiscoverCategory::Avatars => "discover-cat-avatars",
        DiscoverCategory::Models => "discover-cat-models",
        DiscoverCategory::Worlds => "discover-cat-worlds",
        DiscoverCategory::Audio => "discover-cat-audio",
        DiscoverCategory::Visuals => "discover-cat-visuals",
        DiscoverCategory::Other => "discover-cat-other",
    })
}
