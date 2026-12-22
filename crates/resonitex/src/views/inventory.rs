use cpui::{FontWeight, Style, Ui};
use resonite_api::models::{Record, RecordKind};

use crate::format;
use crate::i18n::Localizer;
use crate::state::{InventoryView, Root};
use crate::theme;
use crate::ui::rtf::{RtfOptions, plain_text, rtf_label};
use crate::ui::widgets::{icon_button, section_label};

pub(crate) fn record_type_label(l10n: &Localizer, kind: RecordKind) -> String {
    let key = match kind {
        RecordKind::Directory => "inventory-type-folder",
        RecordKind::Object => "inventory-type-object",
        RecordKind::World => "inventory-type-world",
        RecordKind::Link => "inventory-type-link",
        RecordKind::Audio => "inventory-type-audio",
        RecordKind::Texture => "inventory-type-texture",
        RecordKind::Unknown => "inventory-type-file",
    };
    l10n.text(key)
}

pub(crate) fn record_size(record: &Record, l10n: &Localizer) -> String {
    let _ = l10n;
    if record.is_directory() {
        return "—".into();
    }
    let bytes = record.size_bytes();
    if bytes == 0 {
        "—".into()
    } else {
        format::bytes(bytes)
    }
}

impl Root {
    pub(crate) fn render_inventory(&mut self, ui: &mut Ui<'_>) {
        let query = self.inventory_search.trim().to_lowercase();
        let mut records: Vec<Record> = self
            .inventory_records
            .iter()
            .filter(|record| {
                query.is_empty()
                    || record.name.to_lowercase().contains(&query)
                    || record
                        .tags
                        .iter()
                        .any(|tag| tag.to_lowercase().contains(&query))
            })
            .cloned()
            .collect();
        records.sort_by(|a, b| {
            b.is_directory()
                .cmp(&a.is_directory())
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
        for record in &records {
            if let Some(url) = record.thumbnail_url() {
                self.ensure_asset_image(&url);
            }
        }
        let selected = self
            .inventory_selected
            .as_ref()
            .and_then(|id| self.inventory_records.iter().find(|r| &r.id == id))
            .cloned();
        let compact = ui.available_width() < 1000.0;
        let detail_open = self.inventory_detail_open && !compact;
        let view = self.inventory_view;
        let loading = self.inventory_loading;
        let error = self.inventory_error.clone();
        let t = ui.theme();

        ui.row().fill().bg(t.background).children(|ui| {
            if compact && self.inventory_selected.is_some() {
                ui.column().w_fill().h_fill().min_w(0).children(|ui| {
                    ui.scroll().fill().children(|ui| {
                        if let Some(record) = selected.clone() {
                            self.render_record_panel(ui, &record);
                        }
                    });
                });
                return;
            }
            ui.column().w_fill().h_fill().min_w(0).children(|ui| {
                self.render_inventory_header(ui, &records);
                self.render_storage_bar(ui);
                self.render_upload_progress(ui);
                if loading && self.inventory_records.is_empty() {
                    ui.column()
                        .fill()
                        .justify_center()
                        .items_center()
                        .gap(6)
                        .children(|ui| {
                            ui.heading(self.l10n.text("inventory-loading"));
                            ui.text(self.l10n.text("inventory-loading-body")).muted();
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
                                self.refresh_inventory();
                            }
                        });
                } else if records.is_empty() {
                    ui.column()
                        .fill()
                        .justify_center()
                        .items_center()
                        .gap(6)
                        .children(|ui| {
                            ui.heading(self.l10n.text("inventory-empty"));
                            ui.text(self.l10n.text("inventory-empty-body")).muted();
                        });
                } else {
                    match view {
                        InventoryView::Icons => self.render_icons(ui, &records),
                        InventoryView::Details => self.render_details_list(ui, &records),
                    }
                }
            });
            if detail_open {
                ui.container(Style::default().w(1).h_fill().bg(t.border));
                ui.column().w(300).h_fill().bg(t.surface).children(|ui| {
                    ui.scroll().fill().children(|ui| match selected.clone() {
                        Some(record) => self.render_record_panel(ui, &record),
                        None => {
                            ui.column().p(16).gap(6).children(|ui| {
                                ui.text(self.l10n.text("inventory-select")).font_medium();
                                ui.text(self.l10n.text("inventory-select-body"))
                                    .text_sm()
                                    .muted();
                            });
                        }
                    });
                });
            }
        });

        // Keyboard shortcuts for resrec links, checked after inputs have had
        // their chance to claim the keys.
        let copy = ui.key_pressed(cpui::Key::Copy);
        let paste = ui.shortcut_pressed(cpui::Shortcut::command('v'));
        if copy {
            self.copy_inventory_selection();
        }
        if paste {
            let text = ui.clipboard_text();
            self.paste_inventory_link(text);
        }
    }

    fn render_inventory_header(&mut self, ui: &mut Ui<'_>, _records: &[Record]) {
        let path = self.inventory_path.clone();
        let root_path = self.inventory_root_path.clone();
        let root_label = self.inventory_root_label.clone();
        let read_only = self.inventory_read_only;
        let relative: Vec<String> = if path == root_path {
            Vec::new()
        } else {
            path.strip_prefix(&root_path)
                .unwrap_or(&path)
                .trim_start_matches('\\')
                .split('\\')
                .filter(|part| !part.is_empty())
                .map(str::to_string)
                .collect()
        };
        let parents = self.inventory_parents.clone();
        let view = self.inventory_view;
        let detail_open = self.inventory_detail_open;
        let can_up = path != root_path;
        let title = if let Some(segment) = relative.last() {
            segment.clone()
        } else if let Some(parent) = parents.last() {
            parent.label.clone()
        } else {
            self.l10n.text("inventory-all-items")
        };
        let t = ui.theme();
        ui.column()
            .w_fill()
            .px(18)
            .pt(14)
            .pb(10)
            .gap(6)
            .bg(t.background)
            .children(|ui| {
                ui.row()
                    .w_fill()
                    .items_center()
                    .gap(8)
                    .flex_wrap()
                    .children(|ui| {
                        ui.text(title.clone()).text_size(20.0).font_semibold();
                        ui.row().gap(2).items_center().children(|ui| {
                            for (index, parent) in parents.iter().enumerate() {
                                if ui
                                    .button(short_crumb(&parent.label))
                                    .link()
                                    .small()
                                    .clicked()
                                {
                                    self.open_inventory_location(index);
                                }
                                ui.text("›").muted();
                            }
                            if !parents.is_empty() || !relative.is_empty() {
                                let active = relative.is_empty();
                                if ui
                                    .button(short_crumb(&root_label))
                                    .link()
                                    .small()
                                    .disabled(active)
                                    .clicked()
                                {
                                    self.open_inventory_path(root_path.clone());
                                }
                            }
                            let mut absolute = root_path.clone();
                            for (index, segment) in relative.iter().enumerate() {
                                ui.text("›").muted();
                                absolute = format!("{absolute}\\{segment}");
                                if ui
                                    .button(short_crumb(segment))
                                    .link()
                                    .small()
                                    .disabled(index + 1 == relative.len())
                                    .clicked()
                                {
                                    self.open_inventory_path(absolute.clone());
                                }
                            }
                        });
                        ui.spacer();
                        if ui
                            .button("")
                            .ghost()
                            .icon(crate::ui::widgets::map_icon("home"))
                            .icon_only()
                            .tooltip(self.l10n.text("inventory-all-items"))
                            .clicked()
                        {
                            self.open_personal_inventory();
                        }
                        if ui
                            .button("")
                            .ghost()
                            .icon(crate::ui::widgets::map_icon("chevron-left"))
                            .icon_only()
                            .disabled(!can_up)
                            .tooltip(self.l10n.text("inventory-open-folder"))
                            .clicked()
                        {
                            self.inventory_up();
                        }
                        if ui
                            .button("")
                            .ghost()
                            .icon(crate::ui::widgets::map_icon("refresh"))
                            .icon_only()
                            .tooltip(self.l10n.text("common-refresh"))
                            .clicked()
                        {
                            self.refresh_inventory();
                        }
                    });
                ui.row()
                    .w_fill()
                    .gap(6)
                    .items_center()
                    .flex_wrap()
                    .children(|ui| {
                        ui.row()
                            .w_fill()
                            .min_w(240)
                            .max_w(396)
                            .gap(6)
                            .items_center()
                            .children(|ui| {
                                ui.text_input(&mut self.inventory_search)
                                    .placeholder(self.l10n.text("placeholder-inventory-search"))
                                    .w_fill();
                                if ui
                                    .button("")
                                    .small()
                                    .icon(crate::ui::widgets::map_icon("grid"))
                                    .icon_only()
                                    .tooltip(self.l10n.text("inventory-view-icons"))
                                    .when(view == InventoryView::Icons, |b| b.outline())
                                    .when(view != InventoryView::Icons, |b| b.ghost())
                                    .clicked()
                                {
                                    self.set_inventory_view(InventoryView::Icons);
                                }
                                if ui
                                    .button("")
                                    .small()
                                    .icon(crate::ui::widgets::map_icon("list"))
                                    .icon_only()
                                    .tooltip(self.l10n.text("inventory-view-details"))
                                    .when(view == InventoryView::Details, |b| b.outline())
                                    .when(view != InventoryView::Details, |b| b.ghost())
                                    .clicked()
                                {
                                    self.set_inventory_view(InventoryView::Details);
                                }
                                if ui
                                    .button("")
                                    .small()
                                    .icon(crate::ui::widgets::map_icon("panel"))
                                    .icon_only()
                                    .tooltip(self.l10n.text("inventory-details-toggle"))
                                    .when(detail_open, |b| b.outline())
                                    .when(!detail_open, |b| b.ghost())
                                    .clicked()
                                {
                                    self.inventory_detail_open = !self.inventory_detail_open;
                                }
                            });
                        ui.spacer();
                        if !read_only {
                            if ui
                                .button(self.l10n.text("inventory-create-folder"))
                                .icon(crate::ui::widgets::map_icon("folder-plus"))
                                .clicked()
                            {
                                self.start_new_folder();
                            }
                            if ui
                                .button(self.l10n.text("inventory-upload"))
                                .icon(crate::ui::widgets::map_icon("upload"))
                                .clicked()
                            {
                                self.pick_inventory_upload();
                            }
                        }
                    });
            });
    }

    fn render_upload_progress(&mut self, ui: &mut Ui<'_>) {
        let Some(upload) = &self.inventory_upload else {
            return;
        };
        let (stage, fraction) = match upload.stage {
            crate::net::UploadStage::Reading => (self.l10n.text("inventory-stage-reading"), 0.05),
            crate::net::UploadStage::Preprocessing => {
                (self.l10n.text("inventory-stage-preprocessing"), 0.2)
            }
            crate::net::UploadStage::Uploading => {
                let done = upload.done.to_string();
                let total = upload.total.to_string();
                (
                    self.l10n.text_with(
                        "inventory-stage-uploading",
                        &[("done", done.as_str()), ("total", total.as_str())],
                    ),
                    if upload.total == 0 {
                        0.5
                    } else {
                        0.25 + upload.done as f32 / upload.total as f32 * 0.65
                    },
                )
            }
            crate::net::UploadStage::Saving => (self.l10n.text("inventory-stage-saving"), 0.95),
        };
        let accent = ui.theme().accent;
        ui.row()
            .w_fill()
            .px(14)
            .py(6)
            .gap(10)
            .items_center()
            .children(|ui| {
                ui.text(stage).text_size(10.5).text_color(accent);
                ui.progress(Some(fraction as f64)).w_fill();
            });
    }

    fn render_storage_bar(&mut self, ui: &mut Ui<'_>) {
        let t = ui.theme();
        if self.inventory_read_only {
            let owner = self
                .inventory_owner_name
                .clone()
                .unwrap_or_else(|| self.inventory_owner.clone());
            let text = self
                .l10n
                .text_with("inventory-shared", &[("owner", owner.as_str())]);
            ui.row()
                .w_fill()
                .px(14)
                .py(6)
                .gap(8)
                .items_center()
                .children(|ui| {
                    crate::ui::widgets::icon(ui, "users", 12.0, theme::c(theme::BLUE));
                    ui.text(text).text_size(10.5).muted();
                    ui.spacer();
                    ui.text(self.l10n.text("inventory-read-only"))
                        .text_size(10.5)
                        .muted();
                });
            return;
        }
        let Some(storage) = &self.inventory_storage else {
            return;
        };
        let used = format::bytes(storage.used_bytes);
        let total = format::bytes(storage.ceiling());
        let fraction = storage.fraction();
        let text = self.l10n.text_with(
            "inventory-storage",
            &[("used", used.as_str()), ("total", total.as_str())],
        );
        let color = if fraction > 0.9 { t.danger } else { t.accent };
        ui.row()
            .w_fill()
            .px(14)
            .py(6)
            .gap(10)
            .items_center()
            .children(|ui| {
                ui.text(text).text_size(11.0).muted();
                ui.progress(Some(fraction as f64)).w(200);
                let _ = color;
            });
    }

    fn render_icons(&mut self, ui: &mut Ui<'_>, records: &[Record]) {
        let selected = self.inventory_selected.clone();
        let me = self.me_id.clone();
        let folders: Vec<Record> = records
            .iter()
            .filter(|r| r.is_directory() || r.is_link())
            .cloned()
            .collect();
        let files: Vec<Record> = records
            .iter()
            .filter(|r| !r.is_directory() && !r.is_link())
            .cloned()
            .collect();
        let inner = (ui.available_width() - 28.0).max(180.0);
        let columns = (((inner + 12.0) / (180.0 + 12.0)).floor() as u32).max(1);
        ui.scroll().fill().children(|ui| {
            ui.column().w_fill().p(14).gap(12).children(|ui| {
                if !folders.is_empty() {
                    section_label(ui, &self.l10n.text("inventory-folders"));
                    ui.grid_cols(columns).w_fill().gap(12).children(|ui| {
                        for record in folders {
                            let id = record.id.clone();
                            let is_selected = selected.as_deref() == Some(id.as_str());
                            let own = record.owner_id.as_deref() == Some(me.as_str())
                                && !record.is_link();
                            // Functional folder colours: own folders are warm
                            // gold, other folders and links are cool blue. Each
                            // appearance uses its own tint so light mode does
                            // not render dark blocks on a light surface.
                            let rt = ui.theme();
                            let dark = rt.is_dark();
                            let (bg, border_color, hover_bg, icon_color) = if own {
                                if dark {
                                    (
                                        theme::c(theme::FOLDER_OWN_BG),
                                        theme::c(theme::FOLDER_OWN_BORDER),
                                        theme::c(theme::FOLDER_OWN_HOVER),
                                        theme::c(theme::FOLDER_OWN_FG),
                                    )
                                } else {
                                    (
                                        theme::c(theme::FOLDER_OWN_BG_LIGHT),
                                        theme::c(theme::FOLDER_OWN_BORDER_LIGHT),
                                        theme::c(theme::FOLDER_OWN_HOVER_LIGHT),
                                        theme::c(theme::FOLDER_OWN_FG_LIGHT),
                                    )
                                }
                            } else if dark {
                                (
                                    theme::c(theme::FOLDER_OTHER_BG),
                                    theme::c(theme::FOLDER_OTHER_BORDER),
                                    theme::c(theme::FOLDER_OTHER_HOVER),
                                    theme::c(theme::FOLDER_OTHER_FG),
                                )
                            } else {
                                (
                                    theme::c(theme::FOLDER_OTHER_BG_LIGHT),
                                    theme::c(theme::FOLDER_OTHER_BORDER_LIGHT),
                                    theme::c(theme::FOLDER_OTHER_HOVER_LIGHT),
                                    theme::c(theme::FOLDER_OTHER_FG_LIGHT),
                                )
                            };
                            let label = plain_text(&record.name).replace(['\n', '\r'], " ");
                            let id_click = id.clone();
                            let id_activate = id.clone();
                            let border = if is_selected { rt.accent } else { border_color };
                            let record_icon =
                                record.is_link().then_some("link").unwrap_or("folder");
                            let shared = record.is_public && !record.is_link();
                            let label_color = if dark {
                                theme::c(theme::FOLDER_LABEL_DARK)
                            } else if own {
                                theme::c(theme::FOLDER_OWN_LABEL_LIGHT)
                            } else {
                                theme::c(theme::FOLDER_OTHER_LABEL_LIGHT)
                            };
                            let mark_color = if dark {
                                theme::c(theme::SHARED_MARK)
                            } else {
                                theme::c(theme::SHARED_MARK_LIGHT)
                            };
                            let (_, card) = ui
                                .row()
                                .w_fill()
                                .h(48)
                                .px(10)
                                .gap(8)
                                .items_center()
                                .rounded(10.0)
                                .bg(bg)
                                .border(1, border)
                                .hover(move |s| s.bg(hover_bg))
                                .children_with_response(|ui| {
                                    crate::ui::widgets::icon(ui, record_icon, 16.0, icon_color);
                                    ui.text(label.clone())
                                        .text_color(label_color)
                                        .text_size(11.8)
                                        .font_medium()
                                        .line_clamp(2);
                                    if shared {
                                        // Corner mark for a public shared folder.
                                        ui.container(
                                            Style::default()
                                                .w(10)
                                                .h(10)
                                                .rounded(999.0)
                                                .bg(mark_color)
                                                .border(2, bg)
                                                .absolute()
                                                .top(5)
                                                .right(5),
                                        );
                                    }
                                });
                            if card.clicked() {
                                self.select_inventory(id_click);
                                if card.double_clicked() {
                                    self.activate_inventory(id_activate);
                                }
                            }
                        }
                    });
                }
                section_label(ui, &self.l10n.text("inventory-items"));
                if files.is_empty() {
                    ui.text(self.l10n.text("inventory-empty-items"))
                        .text_sm()
                        .muted();
                } else {
                    ui.grid_cols(columns).w_fill().gap(12).children(|ui| {
                        for record in files {
                            let id = record.id.clone();
                            let is_selected = selected.as_deref() == Some(id.as_str());
                            let thumb_url = record.thumbnail_url();
                            let image = thumb_url
                                .as_ref()
                                .and_then(|url| self.asset_images.get(url))
                                .cloned();
                            let rt = ui.theme();
                            let bg = rt.surface;
                            let border = if is_selected { rt.accent } else { rt.border };
                            let border_width = if is_selected { 2 } else { 1 };
                            let hover_bg = rt.muted;
                            let preview_bg = if is_selected {
                                rt.accent.alpha(0.10)
                            } else {
                                rt.muted
                            };
                            let name = plain_text(&record.name).replace(['\n', '\r'], " ");
                            let id_click = id.clone();
                            let id_activate = id.clone();
                            let kind = record.kind();
                            let (_, card) = ui
                                .column()
                                .w_fill()
                                .h(136)
                                .rounded(10.0)
                                .bg(bg)
                                .border(border_width, border)
                                .hover(move |s| s.bg(hover_bg))
                                .children_with_response(|ui| {
                                    ui.container(
                                        Style::column()
                                            .w_fill()
                                            .h(94)
                                            .bg(preview_bg)
                                            .justify_center()
                                            .items_center(),
                                    )
                                    .children(|ui| {
                                        if let Some(image) = &image {
                                            ui.image(image).size(72, 72);
                                        } else {
                                            let theme = ui.theme();
                                            crate::ui::widgets::icon(
                                                ui,
                                                record_icon(kind),
                                                30.0,
                                                record_icon_color(&theme, kind),
                                            );
                                        }
                                    });
                                    ui.container(Style::default().w_fill().h(1).bg(border));
                                    ui.container(
                                        Style::row()
                                            .w_fill()
                                            .h(41)
                                            .px(8)
                                            .items_center()
                                            .justify_center(),
                                    )
                                    .children(|ui| {
                                        ui.text(name.clone()).text_sm().font_medium().line_clamp(2);
                                    });
                                });
                            if card.clicked() {
                                self.select_inventory(id_click);
                                if card.double_clicked() {
                                    self.activate_inventory(id_activate);
                                }
                            }
                        }
                    });
                }
            });
        });
    }

    fn render_details_list(&mut self, ui: &mut Ui<'_>, records: &[Record]) {
        let selected = self.inventory_selected.clone();
        ui.scroll().fill().children(|ui| {
            ui.column().w_fill().p(14).children(|ui| {
                let name_label = self.l10n.text("inventory-name");
                let type_label = self.l10n.text("inventory-type");
                let modified_label = self.l10n.text("inventory-modified");
                let size_label = self.l10n.text("inventory-size");
                let columns = [
                    cpui::TableColumn::new(&name_label),
                    cpui::TableColumn::new(&type_label),
                    cpui::TableColumn::new(&modified_label),
                    cpui::TableColumn::new(&size_label),
                ];
                let mut selected_index = records
                    .iter()
                    .position(|record| selected.as_deref() == Some(record.id.as_str()));
                let clicked_record = std::cell::RefCell::new(None);
                let double_record = std::cell::RefCell::new(None);
                let response = ui
                    .table(&columns, records.len())
                    .selected(&mut selected_index)
                    .show(|row, index| {
                        let record = &records[index];
                        let typ = record_type_label(&self.l10n, record.kind());
                        let modified = record
                            .last_modification_time
                            .map(|time| format::full_date(time, &self.l10n))
                            .unwrap_or_default();
                        let size = record_size(record, &self.l10n);
                        let r = row.response();
                        if r.clicked() {
                            *clicked_record.borrow_mut() = Some(record.id.clone());
                            if r.double_clicked() {
                                *double_record.borrow_mut() = Some(record.id.clone());
                            }
                        }
                        row.text(plain_text(&record.name).replace(['\n', '\r'], " "));
                        row.text(typ);
                        row.text(modified);
                        row.text(size);
                    });
                let _ = response;
                let clicked = clicked_record.into_inner();
                let double = double_record.into_inner();
                if let Some(id) = clicked {
                    self.select_inventory(id);
                }
                if let Some(id) = double {
                    self.activate_inventory(id);
                }
            });
        });
    }

    fn render_record_panel(&mut self, ui: &mut Ui<'_>, record: &Record) {
        let id = record.id.clone();
        let kind = record_type_label(&self.l10n, record.kind());
        let path = record
            .path
            .clone()
            .filter(|path| !path.is_empty())
            .unwrap_or_else(|| "Inventory".into());
        let size = record_size(record, &self.l10n);
        let modified = record
            .last_modification_time
            .map(|time| format::full_date(time, &self.l10n))
            .unwrap_or_else(|| "—".into());
        let created = record
            .creation_time
            .map(|time| format::full_date(time, &self.l10n))
            .unwrap_or_else(|| "—".into());
        let owner = record
            .owner_name
            .clone()
            .or_else(|| record.owner_id.clone())
            .unwrap_or_default();
        let resrec = record.resrec_url().unwrap_or_default();
        let can_download = !self.demo && !record.is_directory() && record.download_uri().is_some();
        let is_directory = record.is_directory();
        let tags = record.tags.clone();
        let preview_uri = record.image_url().or_else(|| record.thumbnail_url());
        if let Some(url) = &preview_uri {
            self.ensure_asset_image(url);
        }
        let preview_image = preview_uri
            .as_ref()
            .and_then(|url| self.asset_images.get(url))
            .cloned();
        let preview_dims = preview_uri
            .as_ref()
            .and_then(|url| self.asset_image_dims.get(url))
            .copied();
        let t = ui.theme();
        ui.column().w_fill().p(16).gap(12).children(|ui| {
            ui.row().w_fill().justify_end().children(|ui| {
                if icon_button(ui, "x", self.l10n.text("common-cancel")) {
                    self.inventory_selected = None;
                }
            });
            if let Some(image) = &preview_image {
                let (width, height) = detail_image_size(preview_dims);
                ui.row().w_fill().justify_center().children(|ui| {
                    ui.image(image).size(width, height);
                });
            } else {
                ui.row().w_fill().justify_center().py(4).children(|ui| {
                    ui.container(
                        Style::row()
                            .w(44)
                            .h(44)
                            .rounded(10.0)
                            .bg(ui.theme().muted)
                            .justify_center()
                            .items_center(),
                    )
                    .children(|ui| {
                        let theme = ui.theme();
                        crate::ui::widgets::icon(
                            ui,
                            record_icon(record.kind()),
                            22.0,
                            record_icon_color(&theme, record.kind()),
                        );
                    });
                });
            }
            rtf_label(
                ui,
                &record.name,
                RtfOptions::new(20.0, 26.0, theme::TEXT)
                    .weight(FontWeight::SEMIBOLD)
                    .message(),
            );
            ui.text(kind.clone()).text_size(12.2).muted();
            ui.text(path.clone()).text_size(11.5).muted().truncate();
            ui.row().w_fill().gap(6).flex_wrap().children(|ui| {
                if can_download
                    && ui
                        .button(self.l10n.text("inventory-download"))
                        .primary()
                        .small()
                        .clicked()
                {
                    self.download_inventory_record(&id);
                }
                if ui
                    .button(self.l10n.text("inventory-copy-url"))
                    .small()
                    .clicked()
                {
                    if !resrec.is_empty() {
                        self.copy_to_clipboard(resrec.clone());
                    }
                }
            });
            if is_directory {
                if ui
                    .button(self.l10n.text("inventory-open-folder"))
                    .small()
                    .clicked()
                {
                    self.activate_inventory(id.clone());
                }
            }
            ui.container(Style::default().w_fill().h(1).bg(t.border));
            detail_row(ui, &self.l10n.text("inventory-type"), kind);
            detail_row(ui, &self.l10n.text("inventory-size"), size);
            detail_row(ui, &self.l10n.text("inventory-modified"), modified);
            detail_row(ui, &self.l10n.text("inventory-created"), created);
            detail_row(ui, &self.l10n.text("inventory-owner"), owner);
            detail_row(ui, &self.l10n.text("inventory-record-id"), id.clone());
            if !record.is_directory() {
                if let Some(uri) = record.asset_uri.clone() {
                    detail_row(ui, &self.l10n.text("inventory-asset"), uri);
                }
            }
            if let Some(uri) = record.thumbnail_uri.clone().filter(|uri| !uri.is_empty()) {
                detail_row(ui, &self.l10n.text("inventory-thumbnail"), uri);
            }
            if let Some(description) = record.description.clone().filter(|d| !d.trim().is_empty()) {
                section_label(ui, &self.l10n.text("inventory-description"));
                ui.text(description).text_sm().muted();
            }
            if !tags.is_empty() {
                section_label(ui, &self.l10n.text("inventory-tags"));
                ui.row().w_fill().flex_wrap().gap(4).children(|ui| {
                    for tag in tags.iter().take(24) {
                        ui.badge(tag.clone());
                    }
                });
            }
            if !self.inventory_read_only {
                ui.container(Style::default().w_fill().h(1).bg(ui.theme().border));
                ui.row().w_fill().children(|ui| {
                    if ui
                        .button(self.l10n.text("common-delete"))
                        .small()
                        .outline()
                        .clicked()
                    {
                        self.start_delete(id.clone());
                    }
                });
            }
        });
    }
}

fn detail_image_size(dims: Option<(u32, u32)>) -> (f32, f32) {
    let (width, height) = dims.unwrap_or((1, 1));
    let width = width.max(1) as f32;
    let height = height.max(1) as f32;
    let scale = (252.0 / width).min(260.0 / height);
    ((width * scale).max(1.0), (height * scale).max(1.0))
}

fn record_icon(kind: RecordKind) -> &'static str {
    match kind {
        RecordKind::Directory => "folder",
        RecordKind::Link => "link",
        RecordKind::Audio => "music",
        RecordKind::World => "world",
        RecordKind::Texture => "image",
        RecordKind::Object => "package",
        RecordKind::Unknown => "file",
    }
}

fn record_icon_color(theme: &cpui::Theme, kind: RecordKind) -> cpui::Color {
    match kind {
        RecordKind::Directory | RecordKind::Link => theme.accent,
        RecordKind::Audio => theme::c(theme::BLUE),
        RecordKind::World => theme::c(theme::GREEN),
        _ => theme::c(theme::TEXT_MUTED),
    }
}

fn short_folder_name(label: &str) -> String {
    short_crumb(label)
}

fn short_crumb(label: &str) -> String {
    const MAX: usize = 20;
    if label.chars().count() <= MAX {
        return label.to_string();
    }
    let mut text: String = label.chars().take(MAX.saturating_sub(1)).collect();
    text.push('…');
    text
}

fn detail_row(ui: &mut Ui<'_>, label: &str, value: String) {
    ui.row().w_fill().gap(8).items_start().children(|ui| {
        ui.text(label.to_string()).text_size(11.5).muted().w(76);
        ui.text(value.clone())
            .text_size(12.0)
            .truncate()
            .tooltip(value);
    });
}
