use cpui::{FontWeight, Style, Ui};

use crate::discover::{DiscoverCategory, DiscoverItem, DiscoverSource};
use crate::state::Root;
use crate::theme;
use crate::ui::rtf::{RtfOptions, plain_text, rtf_label};
use crate::ui::widgets::{icon_button, section_label};

impl Root {
    pub(crate) fn render_discover(&mut self, ui: &mut Ui<'_>) {
        let thumbnails: Vec<String> = self
            .discover_items
            .iter()
            .filter_map(|item| item.thumbnail.clone())
            .collect();
        for url in thumbnails {
            self.ensure_asset_image(&url);
        }
        let selected = self.discover_selected.as_ref().and_then(|key| {
            self.discover_items
                .iter()
                .find(|item| &item.key() == key)
                .cloned()
        });
        let compact = ui.available_width() < 1080.0;
        let t = ui.theme();
        ui.row().fill().bg(t.background).children(|ui| {
            if compact && selected.is_some() {
                ui.column().w_fill().h_fill().children(|ui| {
                    self.render_discover_detail(ui, selected.as_ref().unwrap());
                });
                return;
            }
            self.render_discover_filters(ui);
            ui.column().w_fill().h_fill().min_w(0).children(|ui| {
                self.render_discover_header(ui);
                let loading = self.discover_loading;
                let error = self.discover_error.is_some();
                if loading && self.discover_items.is_empty() {
                    ui.column()
                        .fill()
                        .justify_center()
                        .items_center()
                        .gap(6)
                        .children(|ui| {
                            ui.heading(self.l10n.text("discover-loading"));
                            ui.text(self.l10n.text("discover-loading-body")).muted();
                        });
                } else if error && self.discover_items.is_empty() {
                    ui.column()
                        .fill()
                        .justify_center()
                        .items_center()
                        .gap(8)
                        .children(|ui| {
                            ui.text(self.l10n.text("discover-error")).muted();
                            if ui.button(self.l10n.text("common-retry")).clicked() {
                                self.reload_discover();
                            }
                        });
                } else if self.discover_items.is_empty() {
                    ui.column()
                        .fill()
                        .justify_center()
                        .items_center()
                        .gap(6)
                        .children(|ui| {
                            ui.heading(self.l10n.text("discover-empty"));
                            ui.text(self.l10n.text("discover-empty-body")).muted();
                        });
                } else {
                    let selected_key = self.discover_selected.clone();
                    let items = self.discover_items.clone();
                    let inner = (ui.available_width() - 36.0).max(220.0);
                    let columns = (((inner + 12.0) / (220.0 + 12.0)).floor() as u32).max(1);
                    ui.scroll().fill().children(|ui| {
                        ui.grid_cols(columns)
                            .w_fill()
                            .px(18)
                            .py(14)
                            .gap(12)
                            .children(|ui| {
                                for item in items {
                                    self.render_discover_card(ui, &item, selected_key.as_deref());
                                }
                            });
                    });
                }
            });
            if selected.is_some() && !compact {
                ui.container(Style::default().w(1).h_fill().bg(t.border));
                ui.column().w(360).h_fill().bg(t.surface).children(|ui| {
                    self.render_discover_detail(ui, selected.as_ref().unwrap());
                });
            }
        });
    }

    fn render_discover_filters(&mut self, ui: &mut Ui<'_>) {
        let active_source = self.discover_source;
        let active_category = self.discover_category;
        let t = ui.theme();
        ui.column().w(168).h_fill().bg(t.background).children(|ui| {
            ui.scroll().fill().children(|ui| {
                ui.column().w_fill().p(8).gap(2).children(|ui| {
                    section_label(ui, &self.l10n.text("discover-sources"));
                    for source in DiscoverSource::ALL {
                        let label = source_label(&self.l10n, source);
                        let selected = active_source == source;
                        let rt = ui.theme();
                        let bg = if selected { rt.muted } else { rt.background };
                        let hover_bg = rt.muted;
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
                                let color = if selected {
                                    rt.accent
                                } else {
                                    rt.muted_foreground
                                };
                                crate::ui::widgets::icon(ui, source_icon(source), 14.0, color);
                                ui.text(label.clone()).text_sm();
                            });
                        if row.clicked() {
                            self.set_discover_source(source);
                        }
                    }
                    section_label(ui, &self.l10n.text("discover-categories"));
                    for category in DiscoverCategory::ALL {
                        let label = category_label(&self.l10n, category);
                        let selected = active_category == category;
                        let rt = ui.theme();
                        let bg = if selected { rt.muted } else { rt.background };
                        let hover_bg = rt.muted;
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
                                let color = if selected {
                                    rt.accent
                                } else {
                                    rt.muted_foreground
                                };
                                crate::ui::widgets::icon(ui, category_icon(category), 14.0, color);
                                ui.text(label.clone()).text_sm();
                            });
                        if row.clicked() {
                            self.set_discover_category(category);
                        }
                    }
                });
            });
        });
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
        let t = ui.theme();
        ui.column()
            .w_fill()
            .p(12)
            .gap(8)
            .bg(t.background)
            .children(|ui| {
                ui.row().w_fill().items_center().gap(8).children(|ui| {
                    ui.column().w_fill().gap(1).children(|ui| {
                        ui.text(title.clone()).text_size(20.0).font_semibold();
                        ui.text(subtitle.clone()).text_sm().muted();
                    });
                    if self.discover_loading {
                        ui.spinner();
                    }
                    if icon_button(ui, "refresh", self.l10n.text("common-refresh")) {
                        self.reload_discover();
                    }
                });
                ui.row().w_fill().gap(8).items_center().children(|ui| {
                    let input = ui
                        .text_input(&mut self.discover_search)
                        .placeholder(self.l10n.text("discover-search-placeholder"))
                        .response();
                    if input.submitted() {
                        self.run_discover_search();
                    }
                    if ui
                        .button("")
                        .small()
                        .icon(crate::ui::widgets::map_icon("search"))
                        .icon_only()
                        .tooltip(self.l10n.text("common-search"))
                        .clicked()
                    {
                        self.run_discover_search();
                    }
                });
            });
    }

    fn render_discover_card(
        &mut self,
        ui: &mut Ui<'_>,
        item: &DiscoverItem,
        selected: Option<&str>,
    ) {
        let key = item.key();
        let active = selected == Some(key.as_str());
        let image = item
            .thumbnail
            .as_ref()
            .and_then(|url| self.asset_images.get(url))
            .cloned();
        let failed = item
            .thumbnail
            .as_ref()
            .is_some_and(|url| self.asset_image_failed.contains(url));
        let title = short_label(&plain_text(&item.title), 26);
        let owner = short_label(&plain_text(&item.owner_name), 28);
        let category = category_label(&self.l10n, item.category());
        let source = item_source_label(&self.l10n, item);
        let click_key = key.clone();
        let current = item.clone();
        let t = ui.theme();
        let border = if active { t.accent } else { t.border };
        let (_, card) = ui
            .column()
            .w_fill()
            .rounded(12.0)
            .bg(t.surface)
            .border(1, border)
            .hover(move |s| s.bg(t.muted))
            .children_with_response(|ui| {
                ui.container(Style::column().w_fill().h(132).bg(t.muted))
                    .children(|ui| {
                        if let Some(image) = &image {
                            ui.image(image).size(cpui::Sizing::FILL, 112);
                        } else {
                            ui.row()
                                .fill()
                                .justify_center()
                                .items_center()
                                .children(|ui| {
                                    let color = if failed {
                                        theme::c(theme::RED)
                                    } else {
                                        t.muted_foreground
                                    };
                                    crate::ui::widgets::icon(
                                        ui,
                                        if failed { "alert" } else { "image" },
                                        22.0,
                                        color,
                                    );
                                });
                        }
                    });
                ui.column().w_fill().p(10).gap(3).children(|ui| {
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
            self.select_discover(click_key);
            let _ = current;
        }
    }

    fn render_discover_detail(&mut self, ui: &mut Ui<'_>, item: &DiscoverItem) {
        let image = item
            .thumbnail
            .as_ref()
            .and_then(|url| self.asset_images.get(url))
            .cloned();
        let t = ui.theme();
        ui.column().w_fill().h_fill().bg(t.surface).children(|ui| {
            ui.row().w_fill().p(8).items_center().children(|ui| {
                ui.text(self.l10n.text("discover-details")).font_medium();
                ui.spacer();
                if icon_button(ui, "x", self.l10n.text("common-cancel")) {
                    self.close_discover();
                }
            });
            ui.scroll().fill().children(|ui| {
                ui.column().w_fill().p(14).gap(10).children(|ui| {
                    if let Some(image) = &image {
                        ui.container(Style::column().w_fill().rounded(8.0).bg(t.muted))
                            .children(|ui| {
                                ui.image(image).size(cpui::Sizing::FILL, 190);
                            });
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
                            RtfOptions::new(theme::FS_SMALL, 18.0, theme::TEXT_DIM).emphasis(),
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
                        if ui
                            .button(self.l10n.text("discover-copy-record"))
                            .small()
                            .primary()
                            .disabled(item.record_uri().is_none())
                            .clicked()
                        {
                            self.copy_discover_record();
                        }
                        if ui
                            .button(self.l10n.text("discover-open-page"))
                            .small()
                            .disabled(item.item_id.is_none())
                            .clicked()
                        {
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
