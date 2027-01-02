use std::sync::Arc;

use crate::inventory::RecordCategory;
use cpui::{FontWeight, Response, Style, Ui};
use resonite_api::models::{Record, RecordKind};

use crate::format;
use crate::i18n::Localizer;
use crate::state::{AllRecordsCounts, InventoryView, Root};
use crate::theme;
use crate::ui::rtf::{RtfOptions, plain_text, rtf_label};
use crate::ui::widgets::{
    card_media_state, icon_button, pane_frame_style, pane_style, section_label,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum GridRow {
    FolderHeader,
    Folder(usize),
    ItemsHeader,
    File(usize),
    EmptyItems,
}

pub(crate) fn grid_row_count(folders: &[usize], files: &[usize], columns: usize) -> usize {
    let columns = columns.max(1);
    let folder_rows = folders.len().div_ceil(columns);
    let file_rows = files.len().div_ceil(columns);
    let folder_part = if folders.is_empty() {
        0
    } else {
        1 + folder_rows
    };
    let file_part = if files.is_empty() { 1 } else { file_rows };
    folder_part + 1 + file_part
}

pub(crate) fn grid_row(row: usize, folders: &[usize], files: &[usize], columns: usize) -> GridRow {
    let columns = columns.max(1);
    let mut index = 0;
    if !folders.is_empty() {
        if row == 0 {
            return GridRow::FolderHeader;
        }
        let folder_rows = folders.len().div_ceil(columns);
        if row <= folder_rows {
            return GridRow::Folder(row - 1);
        }
        index = 1 + folder_rows;
    }
    if row == index {
        return GridRow::ItemsHeader;
    }
    index += 1;
    if files.is_empty() {
        return GridRow::EmptyItems;
    }
    GridRow::File(row - index)
}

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

fn category_label(l10n: &Localizer, category: RecordCategory) -> String {
    l10n.text(match category {
        RecordCategory::Visible => "all-records-category-visible",
        RecordCategory::BrokenPath => "all-records-category-broken",
        RecordCategory::MessageItem => "all-records-category-message",
        RecordCategory::Special => "all-records-category-special",
        RecordCategory::Deleted => "all-records-category-deleted",
    })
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
        if self.inventory_all_records {
            self.render_all_records(ui);
            return;
        }
        let compact = ui.available_width() < 1000.0;
        let detail_open = self.inventory_detail_open && !compact;
        let need_selected =
            self.inventory_selected.is_some() && (compact || self.inventory_detail_open);
        let selected = if need_selected {
            self.inventory_selected
                .as_ref()
                .and_then(|id| self.inventory_records.iter().find(|r| &r.id == id))
                .cloned()
        } else {
            None
        };
        let compact_detail = compact && selected.is_some();
        let records = self.inventory_records.clone();
        let (order, folders, files) = if compact_detail {
            (
                Arc::new(Vec::new()),
                Arc::new(Vec::new()),
                Arc::new(Vec::new()),
            )
        } else {
            self.inventory_list_view()
        };
        let view = self.inventory_view;
        let loading = self.inventory_loading;
        let error = self.inventory_error.clone();
        let t = ui.theme();

        ui.container(pane_frame_style(&t)).children(|ui| {
            if compact_detail {
                ui.container(pane_style(&t).w_fill().min_w(0))
                    .children(|ui| {
                        ui.scroll().fill().children(|ui| {
                            if let Some(record) = &selected {
                                self.render_record_panel(ui, record);
                            }
                        });
                    });
                return;
            }
            ui.container(pane_style(&t).w_fill().min_w(0))
                .children(|ui| {
                    self.render_inventory_header(ui);
                    self.render_storage_bar(ui);
                    self.render_upload_progress(ui);
                    if loading && records.is_empty() {
                        ui.column()
                            .fill()
                            .justify_center()
                            .items_center()
                            .gap(8)
                            .children(|ui| {
                                crate::ui::loading::loading_logo(ui, 56.0);
                                ui.heading(self.l10n.display("inventory-loading"));
                                ui.text(self.l10n.display("inventory-loading-body")).muted();
                            });
                    } else if let Some(error) = error {
                        ui.empty(error).children(|ui| {
                            if ui.button(self.l10n.display("common-retry")).clicked() {
                                self.refresh_inventory();
                            }
                        });
                    } else if order.is_empty() {
                        ui.empty(self.l10n.display("inventory-empty"))
                            .icon(cpui::IconName::Folder)
                            .description(self.l10n.display("inventory-empty-body"));
                    } else {
                        match view {
                            InventoryView::Icons => {
                                self.render_icons(ui, records.as_slice(), &folders, &files)
                            }
                            InventoryView::Details => {
                                self.render_details_list(ui, records.as_slice(), &order)
                            }
                        }
                    }
                });
            if detail_open {
                ui.container(pane_style(&t).w(300)).children(|ui| {
                    ui.scroll().fill().children(|ui| {
                        if let Some(record) = &selected {
                            self.render_record_panel(ui, record);
                        } else {
                            ui.column().p(16).gap(6).children(|ui| {
                                ui.text(self.l10n.display("inventory-select")).font_medium();
                                ui.text(self.l10n.display("inventory-select-body"))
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
        if ui.back_pressed() {
            if matches!(self.dialog, crate::state::Dialog::None) {
                self.inventory_up();
            } else {
                self.close_dialog_state();
                self.dialog_shown = None;
            }
        }
    }

    fn render_inventory_header(&mut self, ui: &mut Ui<'_>) {
        let trail = self.inventory_trail.clone();
        let read_only = self.inventory_read_only;
        let can_all_records = !read_only && self.inventory_owner == self.me_id;
        let view = self.inventory_view;
        let detail_open = self.inventory_detail_open;
        let can_up = trail.len() > 1;
        let title = if trail.len() > 1 {
            trail
                .last()
                .map(|location| location.label.clone())
                .unwrap_or_default()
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
            .children(|ui| {
                ui.row()
                    .w_fill()
                    .items_center()
                    .gap(8)
                    .flex_wrap()
                    .children(|ui| {
                        ui.text(title.clone()).text_size(20.0).font_semibold();
                        ui.spacer();
                        if can_all_records
                            && icon_button(ui, "archive", self.l10n.display("all-records-open"))
                        {
                            self.open_all_records();
                        }
                        if !read_only {
                            if icon_button(
                                ui,
                                "folder-plus",
                                self.l10n.display("inventory-create-folder"),
                            ) {
                                self.start_new_folder();
                            }
                            if icon_button(ui, "upload", self.l10n.display("inventory-upload")) {
                                self.pick_inventory_upload();
                            }
                        }
                        if icon_button(ui, "home", self.l10n.display("inventory-all-items")) {
                            self.open_personal_inventory();
                        }
                        if ui
                            .button(self.l10n.display("inventory-open-folder"))
                            .ghost()
                            .icon(crate::ui::widgets::map_icon("chevron-left"))
                            .icon_only()
                            .disabled(!can_up)
                            .tooltip(self.l10n.display("inventory-open-folder"))
                            .clicked()
                        {
                            self.inventory_up();
                        }
                        if icon_button(ui, "refresh", self.l10n.display("common-refresh")) {
                            self.refresh_inventory();
                        }
                    });
                if trail.len() > 1 {
                    ui.breadcrumb().children(|path| {
                        let last = trail.len() - 1;
                        for (index, location) in trail.iter().enumerate() {
                            if index == last {
                                path.current(short_crumb(&location.label));
                            } else if path.item(short_crumb(&location.label)).clicked() {
                                self.open_inventory_location(index);
                            }
                        }
                    });
                } else {
                    // Keep the header height stable at the inventory root, where
                    // the breadcrumb has nothing to show.
                    ui.row().w_fill().h(t.control_height_sm).children(|_| {});
                }
                ui.row().w_fill().gap(6).items_center().children(|ui| {
                    ui.row()
                        .w_fill()
                        .min_w(240)
                        .max_w(396)
                        .gap(6)
                        .items_center()
                        .children(|ui| {
                            ui.text_input(&mut self.inventory_search)
                                .placeholder(self.l10n.display("placeholder-inventory-search"))
                                .aria_label(self.l10n.display("placeholder-inventory-search"))
                                .reject_multiline_paste()
                                .w_fill();
                            if ui
                                .button(self.l10n.display("inventory-view-icons"))
                                .small()
                                .icon(crate::ui::widgets::map_icon("grid"))
                                .icon_only()
                                .tooltip(self.l10n.display("inventory-view-icons"))
                                .when(view == InventoryView::Icons, |b| b.outline())
                                .when(view != InventoryView::Icons, |b| b.ghost())
                                .clicked()
                            {
                                self.set_inventory_view(InventoryView::Icons);
                            }
                            if ui
                                .button(self.l10n.display("inventory-view-details"))
                                .small()
                                .icon(crate::ui::widgets::map_icon("list"))
                                .icon_only()
                                .tooltip(self.l10n.display("inventory-view-details"))
                                .when(view == InventoryView::Details, |b| b.outline())
                                .when(view != InventoryView::Details, |b| b.ghost())
                                .clicked()
                            {
                                self.set_inventory_view(InventoryView::Details);
                            }
                            if ui
                                .button(self.l10n.display("inventory-details-toggle"))
                                .small()
                                .icon(crate::ui::widgets::map_icon("panel"))
                                .icon_only()
                                .tooltip(self.l10n.display("inventory-details-toggle"))
                                .when(detail_open, |b| b.outline())
                                .when(!detail_open, |b| b.ghost())
                                .clicked()
                            {
                                self.inventory_detail_open = !self.inventory_detail_open;
                            }
                        });
                });
            });
    }

    fn render_upload_progress(&mut self, ui: &mut Ui<'_>) {
        let Some(upload) = &self.inventory_upload else {
            return;
        };
        if upload.path != self.inventory_path {
            return;
        }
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
                ui.text(stage)
                    .text_size(10.5)
                    .text_color(accent)
                    .tabular_nums(true);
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
            ui.row()
                .w_fill()
                .px(14)
                .py(6)
                .gap(8)
                .items_center()
                .children(|ui| {
                    crate::ui::widgets::icon(ui, "users", 12.0, theme::c(theme::BLUE));
                    ui.text(
                        self.l10n
                            .display_with("inventory-shared", &[("owner", owner.as_str())]),
                    )
                    .text_size(10.5)
                    .muted();
                    ui.spacer();
                    ui.text(self.l10n.display("inventory-read-only"))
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
        let color = if fraction > 0.9 { t.danger } else { t.accent };
        ui.row()
            .w_fill()
            .px(14)
            .py(6)
            .gap(10)
            .items_center()
            .children(|ui| {
                ui.text(self.l10n.display_with(
                    "inventory-storage",
                    &[("used", used.as_str()), ("total", total.as_str())],
                ))
                .text_size(11.0)
                .muted()
                .tabular_nums(true);
                ui.progress(Some(fraction as f64)).w(200);
                let _ = color;
            });
    }

    fn render_icons(
        &mut self,
        ui: &mut Ui<'_>,
        records: &[Record],
        folders: &[usize],
        files: &[usize],
    ) {
        let selected = self.inventory_selected.clone();
        let me = self.me_id.clone();
        let inner = (ui.available_width() - 28.0).max(180.0);
        let columns = (((inner + 12.0) / (180.0 + 12.0)).floor() as usize).max(1);
        let rows = grid_row_count(folders, files, columns);

        let folders_label = self.l10n.text("inventory-folders");
        let items_label = self.l10n.text("inventory-items");
        ui.container(Style::column().fill().p(14)).children(|ui| {
            ui.list(rows)
                .estimated_row_height(132)
                .fill()
                .row_key(move |row| match grid_row(row, folders, files, columns) {
                    GridRow::FolderHeader => "folder-header".to_string(),
                    GridRow::ItemsHeader => "items-header".to_string(),
                    GridRow::EmptyItems => "empty-items".to_string(),
                    GridRow::Folder(folder_row) => {
                        let start = folder_row * columns;
                        folders
                            .get(start)
                            .and_then(|index| records.get(*index))
                            .map(|record| format!("folder:{}", record.id))
                            .unwrap_or_else(|| format!("folder-row:{folder_row}"))
                    }
                    GridRow::File(file_row) => {
                        let start = file_row * columns;
                        files
                            .get(start)
                            .and_then(|index| records.get(*index))
                            .map(|record| format!("file:{}", record.id))
                            .unwrap_or_else(|| format!("file-row:{file_row}"))
                    }
                })
                .show(|ui, row| match grid_row(row, folders, files, columns) {
                    GridRow::FolderHeader => {
                        ui.container(Style::default().w_fill().pt(2).pb(8))
                            .children(|ui| {
                                section_label(ui, &folders_label);
                            });
                    }
                    GridRow::ItemsHeader => {
                        ui.container(Style::default().w_fill().pt(8).pb(8))
                            .children(|ui| {
                                section_label(ui, &items_label);
                            });
                    }
                    GridRow::EmptyItems => {
                        ui.text(self.l10n.display("inventory-empty-items"))
                            .text_sm()
                            .muted();
                    }
                    GridRow::Folder(grid_row) => {
                        let start = grid_row * columns;
                        let end = (start + columns).min(folders.len());
                        ui.container(Style::default().w_fill().pb(12))
                            .children(|ui| {
                                ui.grid_cols(columns as u32)
                                    .w_fill()
                                    .gap(12)
                                    .children(|ui| {
                                        for index in &folders[start..end] {
                                            let record = &records[*index];
                                            let id = record.id.clone();
                                            let is_selected =
                                                selected.as_deref() == Some(id.as_str());
                                            let own = record.owner_id.as_deref()
                                                == Some(me.as_str())
                                                && !record.is_link();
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
                                            let label =
                                                plain_text(&record.name).replace(['\n', '\r'], " ");
                                            let id_click = id.clone();
                                            let id_activate = id.clone();
                                            let border =
                                                if is_selected { rt.accent } else { border_color };
                                            let record_icon = record
                                                .is_link()
                                                .then_some("link")
                                                .unwrap_or("folder");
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
                                            let hover_bg_effective = if is_selected {
                                                bg.mix(hover_bg, 0.6)
                                            } else {
                                                hover_bg
                                            };
                                            let active_bg_effective = if is_selected {
                                                bg.mix(rt.accent, 0.22)
                                            } else {
                                                border_color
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
                                                .hover(move |s| s.bg(hover_bg_effective))
                                                .active(move |s| s.bg(active_bg_effective))
                                                .children_with_response(|ui| {
                                                    crate::ui::widgets::icon(
                                                        ui,
                                                        record_icon,
                                                        16.0,
                                                        icon_color,
                                                    );
                                                    ui.text(label.clone())
                                                        .text_color(label_color)
                                                        .text_size(11.8)
                                                        .font_medium()
                                                        .line_clamp(2);
                                                    if shared {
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
                            });
                    }
                    GridRow::File(grid_row) => {
                        let start = grid_row * columns;
                        let end = (start + columns).min(files.len());
                        ui.container(Style::default().w_fill().pb(12))
                            .children(|ui| {
                                ui.grid_cols(columns as u32)
                                    .w_fill()
                                    .gap(12)
                                    .children(|ui| {
                                        for index in &files[start..end] {
                                            let record = &records[*index];
                                            let id = record.id.clone();
                                            let is_selected =
                                                selected.as_deref() == Some(id.as_str());
                                            let thumb_url = record.thumbnail_url();
                                            if let Some(url) = &thumb_url {
                                                self.ensure_asset_image(
                                                    url,
                                                    crate::media::AssetVariant::Contain,
                                                );
                                            }
                                            let image = thumb_url.as_ref().and_then(|url| {
                                                self.asset_image(
                                                    url,
                                                    crate::media::AssetVariant::Contain,
                                                )
                                            });
                                            let loading = thumb_url.as_ref().is_some_and(|url| {
                                                !self.asset_image_failed.contains(url)
                                                    && !self.has_asset_image(
                                                        url,
                                                        crate::media::AssetVariant::Contain,
                                                    )
                                            });
                                            let name =
                                                plain_text(&record.name).replace(['\n', '\r'], " ");
                                            let id_click = id.clone();
                                            let id_activate = id.clone();
                                            let kind = record.kind();
                                            let card =
                                                inventory_card_shell(ui, is_selected, |ui| {
                                                    card_media_state(
                                                        ui,
                                                        image.as_ref(),
                                                        loading,
                                                        |ui| {
                                                            let theme = ui.theme();
                                                            crate::ui::widgets::icon(
                                                                ui,
                                                                record_icon(kind),
                                                                30.0,
                                                                record_icon_color(&theme, kind),
                                                            );
                                                        },
                                                    );
                                                    ui.container(
                                                        Style::column().w_fill().h(40).px(4).pt(6),
                                                    )
                                                    .children(|ui| {
                                                        ui.text(name)
                                                            .text_sm()
                                                            .font_medium()
                                                            .line_clamp(2);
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
                            });
                    }
                });
        });
    }

    fn render_details_list(&mut self, ui: &mut Ui<'_>, records: &[Record], order: &[usize]) {
        let selected = self.inventory_selected.clone();
        let selected_index = order
            .iter()
            .position(|&index| selected.as_deref() == Some(records[index].id.as_str()));
        let mut sort = self.inventory_sort;
        ui.scroll().fill().children(|ui| {
            ui.column().fill().p(14).children(|ui| {
                let name_label = self.l10n.text("inventory-name");
                let type_label = self.l10n.text("inventory-type");
                let modified_label = self.l10n.text("inventory-modified");
                let size_label = self.l10n.text("inventory-size");
                let columns = [
                    cpui::TableColumn::new(&name_label).sortable(),
                    cpui::TableColumn::new(&type_label).sortable(),
                    cpui::TableColumn::new(&modified_label).sortable(),
                    cpui::TableColumn::new(&size_label)
                        .sortable()
                        .align(cpui::Align::End),
                ];
                let mut selected_index = selected_index;
                let clicked_record = std::cell::RefCell::new(None);
                let double_record = std::cell::RefCell::new(None);
                let response = ui
                    .table(&columns, order.len())
                    .h_fill()
                    .striped()
                    .empty(self.l10n.display("inventory-empty-items"))
                    .selected(&mut selected_index)
                    .sort(&mut sort)
                    .show(|row, index| {
                        let record = &records[order[index]];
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
                        row.text(modified).tabular_nums(true);
                        row.text(size).tabular_nums(true);
                    });
                if response.sort_changed() {
                    self.inventory_sort = sort;
                    self.inventory_list_view = None;
                }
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

    fn render_all_records(&mut self, ui: &mut Ui<'_>) {
        let compact = ui.available_width() < 1000.0;
        let detail_open = self.inventory_detail_open && !compact;
        let selected_id = self.all_records_selected.clone();
        let selected = selected_id
            .as_ref()
            .and_then(|id| self.all_records.iter().find(|record| &record.id == id))
            .cloned();
        let compact_detail = compact && selected.is_some();
        let records_snapshot = self.all_records.clone();
        let (order, categories, counts) = if compact_detail {
            (
                Arc::new(Vec::new()),
                Arc::new(Vec::new()),
                AllRecordsCounts::default(),
            )
        } else {
            self.all_records_view()
        };
        let loading = self.all_records_loading;
        let error = self.all_records_error.clone();
        let records_empty = self.all_records.is_empty();
        let t = ui.theme();

        ui.container(pane_frame_style(&t)).children(|ui| {
            if compact_detail {
                ui.container(pane_style(&t).w_fill().min_w(0))
                    .children(|ui| {
                        ui.scroll().fill().children(|ui| {
                            if let Some(record) = &selected {
                                self.render_all_record_panel(ui, record);
                            }
                        });
                    });
                return;
            }
            ui.container(pane_style(&t).w_fill().min_w(0))
                .children(|ui| {
                    self.render_all_records_header(ui, counts, order.len());
                    if !self.inventory_all_records {
                        return;
                    }
                    self.render_storage_bar(ui);
                    if loading && records_empty {
                        ui.column()
                            .fill()
                            .justify_center()
                            .items_center()
                            .gap(8)
                            .children(|ui| {
                                crate::ui::loading::loading_logo(ui, 56.0);
                                ui.heading(self.l10n.display("all-records-loading"));
                                ui.text(self.l10n.display("all-records-loading-body"))
                                    .muted();
                            });
                    } else if let Some(error) = error {
                        ui.empty(error).children(|ui| {
                            if ui.button(self.l10n.display("common-retry")).clicked() {
                                self.load_all_records();
                            }
                        });
                    } else if order.is_empty() {
                        ui.empty(self.l10n.display("all-records-empty"))
                            .icon(cpui::IconName::Archive)
                            .description(self.l10n.display("all-records-empty-body"));
                    } else {
                        self.render_all_records_table(ui, &records_snapshot, &order, &categories);
                    }
                });
            if self.inventory_all_records && detail_open {
                ui.container(pane_style(&t).w(300)).children(|ui| {
                    ui.scroll().fill().children(|ui| {
                        if let Some(record) = &selected {
                            self.render_all_record_panel(ui, record);
                        } else {
                            ui.column().p(16).gap(6).children(|ui| {
                                ui.text(self.l10n.display("all-records-select"))
                                    .font_medium();
                                ui.text(self.l10n.display("all-records-select-body"))
                                    .text_sm()
                                    .muted();
                            });
                        }
                    });
                });
            }
        });

        if ui.key_pressed(cpui::Key::Copy) {
            self.copy_inventory_selection();
        }
        if ui.back_pressed() {
            if matches!(self.dialog, crate::state::Dialog::None) {
                self.close_all_records();
            } else {
                self.close_dialog_state();
                self.dialog_shown = None;
            }
        }
    }

    fn render_all_records_header(
        &mut self,
        ui: &mut Ui<'_>,
        counts: AllRecordsCounts,
        visible_count: usize,
    ) {
        let total = counts.total.to_string();
        let visible = counts.visible.to_string();
        let broken = counts.broken_path.to_string();
        let message = counts.message_items.to_string();
        let special = counts.special.to_string();
        let deleted = counts.deleted.to_string();
        let summary = self.l10n.text_with(
            "all-records-summary",
            &[
                ("total", total.as_str()),
                ("visible", visible.as_str()),
                ("broken", broken.as_str()),
                ("message", message.as_str()),
                ("special", special.as_str()),
                ("deleted", deleted.as_str()),
            ],
        );
        ui.column()
            .w_fill()
            .px(18)
            .pt(14)
            .pb(10)
            .gap(6)
            .children(|ui| {
                ui.row()
                    .w_fill()
                    .items_center()
                    .gap(8)
                    .flex_wrap()
                    .children(|ui| {
                        ui.text(self.l10n.display("all-records-title"))
                            .text_size(20.0)
                            .font_semibold();
                        ui.spacer();
                        if icon_button(ui, "refresh", self.l10n.display("common-refresh")) {
                            self.load_all_records();
                        }
                        if icon_button(ui, "chevron-left", self.l10n.display("all-records-back")) {
                            self.close_all_records();
                        }
                    });
                ui.text(summary).text_size(11.0).muted().tabular_nums(true);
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
                                ui.text_input(&mut self.all_records_search)
                                    .placeholder(
                                        self.l10n.display("all-records-search-placeholder"),
                                    )
                                    .aria_label(self.l10n.display("all-records-search-placeholder"))
                                    .reject_multiline_paste()
                                    .w_fill();
                            });
                        let mut selected_filter = self.all_records_filter;
                        let aria = self.l10n.text("all-records-filter-aria");
                        if ui
                            .segmented(&mut selected_filter)
                            .small()
                            .aria_label(aria)
                            .children(|group| {
                                for filter in crate::state::AllRecordsFilter::ALL {
                                    group.item(filter, self.l10n.display(filter.label_key()));
                                }
                            })
                        {
                            self.all_records_filter = selected_filter;
                            self.all_records_list_view = None;
                        }
                    });
                ui.text(self.l10n.display(self.all_records_filter.hint_key()))
                    .text_size(10.5)
                    .muted();
                let checked_count = self.all_records_checked.len();
                let busy = self.all_records_busy;
                ui.row()
                    .w_fill()
                    .gap(8)
                    .items_center()
                    .flex_wrap()
                    .children(|ui| {
                        if checked_count > 0 {
                            let count = checked_count.to_string();
                            ui.text(self.l10n.text_with(
                                "all-records-selected-count",
                                &[("count", count.as_str())],
                            ))
                            .text_size(11.0)
                            .muted()
                            .tabular_nums(true);
                            let delete_reason =
                                busy.then(|| self.l10n.text("all-records-busy-reason"));
                            let delete_button = ui
                                .button(self.l10n.display("all-records-delete-selected"))
                                .small()
                                .danger()
                                .disabled(delete_reason.is_some());
                            let delete_button = if let Some(reason) = delete_reason {
                                delete_button
                                    .focusable_when_disabled(true)
                                    .tooltip(reason.clone())
                                    .aria_description(reason)
                            } else {
                                delete_button
                            };
                            if delete_button.clicked() {
                                self.start_delete_selected_many();
                            }
                            if ui
                                .button(self.l10n.display("all-records-clear-selection"))
                                .small()
                                .ghost()
                                .clicked()
                            {
                                self.clear_all_records_selection();
                            }
                        } else {
                            ui.text(self.l10n.display("all-records-multi-hint"))
                                .text_size(10.5)
                                .muted();
                        }
                        ui.spacer();
                        let select_reason = if visible_count == 0 {
                            Some(self.l10n.text("all-records-select-none"))
                        } else if busy {
                            Some(self.l10n.text("all-records-busy-reason"))
                        } else {
                            None
                        };
                        let select_button = ui
                            .button(self.l10n.display("all-records-select-all"))
                            .small()
                            .ghost()
                            .disabled(select_reason.is_some());
                        let select_button = if let Some(reason) = select_reason {
                            select_button
                                .focusable_when_disabled(true)
                                .tooltip(reason.clone())
                                .aria_description(reason)
                        } else {
                            select_button
                        };
                        if select_button.clicked() {
                            self.select_all_visible_all_records();
                        }
                    });
            });
    }

    fn render_all_records_table(
        &mut self,
        ui: &mut Ui<'_>,
        records: &Arc<Vec<Record>>,
        order: &[usize],
        categories: &[RecordCategory],
    ) {
        let selected_id = self.all_records_selected.clone();
        let selected_index = selected_id.as_ref().and_then(|id| {
            order
                .iter()
                .position(|&index| records.get(index).is_some_and(|record| record.id == *id))
        });
        let name_label = self.l10n.text("inventory-name");
        let type_label = self.l10n.text("inventory-type");
        let state_label = self.l10n.text("all-records-column-state");
        let path_label = self.l10n.text("all-records-column-path");
        let columns = [
            cpui::TableColumn::new(&name_label),
            cpui::TableColumn::new(&type_label),
            cpui::TableColumn::new(&state_label),
            cpui::TableColumn::new(&path_label),
        ];
        let mut selected_index = selected_index;
        let mut checked_indices: std::collections::BTreeSet<usize> = order
            .iter()
            .enumerate()
            .filter_map(|(position, &record_index)| {
                records
                    .get(record_index)
                    .filter(|record| self.all_records_checked.contains(&record.id))
                    .map(|_| position)
            })
            .collect();
        let mut selection_changed = false;
        let mut activated = None;
        ui.scroll().fill().children(|ui| {
            ui.column().fill().p(14).children(|ui| {
                let response = ui
                    .table(&columns, order.len())
                    .h_fill()
                    .striped()
                    .selected(&mut selected_index)
                    .selection(&mut checked_indices)
                    .show(|row, index| {
                        let Some(&record_index) = order.get(index) else {
                            return;
                        };
                        let Some(record) = records.get(record_index) else {
                            return;
                        };
                        let category = categories
                            .get(record_index)
                            .copied()
                            .unwrap_or(RecordCategory::Special);
                        let typ = record_type_label(&self.l10n, record.kind());
                        let state = category_label(&self.l10n, category);
                        let path = record
                            .path
                            .clone()
                            .filter(|path| !path.trim().is_empty())
                            .unwrap_or_else(|| self.l10n.text("all-records-no-path"));
                        row.text(plain_text(&record.name).replace(['\n', '\r'], " "));
                        row.text(typ);
                        row.text(state);
                        row.text(path);
                    });
                selection_changed = response.changed();
                activated = response.activated();
            });
        });
        for (position, &record_index) in order.iter().enumerate() {
            if let Some(record) = records.get(record_index) {
                if checked_indices.contains(&position) {
                    self.all_records_checked.insert(record.id.clone());
                } else {
                    self.all_records_checked.remove(&record.id);
                }
            }
        }
        if selection_changed || activated.is_some() {
            let selected_row = selected_index
                .filter(|row| checked_indices.contains(row))
                .or(activated);
            self.all_records_selected = selected_row
                .and_then(|row| order.get(row))
                .and_then(|&record_index| records.get(record_index))
                .map(|record| record.id.clone());
        }
    }

    fn render_all_record_panel(&mut self, ui: &mut Ui<'_>, record: &Record) {
        let id = record.id.clone();
        let kind = record_type_label(&self.l10n, record.kind());
        let reachable = self.all_records_reachable();
        let (_, categories, _) = self.all_records_view();
        let category = self
            .all_records
            .iter()
            .position(|candidate| candidate.id == id)
            .and_then(|index| categories.get(index).copied())
            .unwrap_or_else(|| crate::inventory::record_category(record, &reachable));
        let category_text = category_label(&self.l10n, category);
        let path = record.path.clone().filter(|path| !path.trim().is_empty());
        let path_text = path
            .clone()
            .unwrap_or_else(|| self.l10n.text("all-records-no-path"));
        let missing = path
            .as_deref()
            .map(|path| {
                crate::inventory::missing_ancestors_from(&self.all_records, &reachable, path)
            })
            .unwrap_or_default();
        let missing_text = missing
            .iter()
            .map(|(parent, name)| crate::inventory::child_record_path(parent, name))
            .collect::<Vec<_>>()
            .join(", ");
        let repair_hint = self.l10n.text_with(
            "all-records-repair-hint",
            &[("folders", missing_text.as_str())],
        );
        let busy = self.all_records_busy;
        let busy_reason = self.l10n.text("all-records-busy-reason");
        let move_block = Root::move_block_key(record);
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
        let tags = record.tags.clone();
        let preview_uri = record.image_url().or_else(|| record.thumbnail_url());
        if let Some(url) = &preview_uri {
            self.ensure_asset_image(url, crate::media::AssetVariant::Original);
        }
        let preview_image = preview_uri
            .as_ref()
            .and_then(|url| self.asset_image(url, crate::media::AssetVariant::Original));
        let preview_dims = preview_uri
            .as_ref()
            .and_then(|url| self.asset_image_dims(url));

        let move_reason = move_block
            .map(|key| self.l10n.text(key))
            .or_else(|| busy.then(|| busy_reason.clone()));
        let repair_reason = if missing.is_empty() {
            Some(self.l10n.text("all-records-repair-unavailable"))
        } else if busy {
            Some(busy_reason.clone())
        } else {
            None
        };

        ui.column().w_fill().p(16).gap(12).children(|ui| {
            ui.row().w_fill().justify_end().children(|ui| {
                if icon_button(ui, "x", self.l10n.display("all-records-close-details")) {
                    self.all_records_selected = None;
                }
            });
            if let Some(image) = &preview_image {
                let (width, height) = detail_image_size(preview_dims);
                ui.row().w_fill().justify_center().children(|ui| {
                    ui.container(
                        Style::column()
                            .w(width)
                            .h(height)
                            .rounded(10.0)
                            .bg(ui.theme().muted)
                            .overflow_hidden(),
                    )
                    .children(|ui| {
                        ui.image(image)
                            .size(cpui::Sizing::Percent(1.0), cpui::Sizing::Percent(1.0));
                    });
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
                    .message()
                    .selectable(true),
            );
            ui.text(kind.clone()).text_size(12.2).muted();
            ui.text(category_text.clone()).text_size(11.5).muted();
            ui.text(path_text)
                .text_size(11.5)
                .muted()
                .truncate_middle()
                .selectable();
            if category == RecordCategory::BrokenPath {
                ui.text(self.l10n.display("all-records-broken-warning"))
                    .text_sm()
                    .muted();
            } else if category == RecordCategory::Deleted {
                ui.text(self.l10n.display("all-records-deleted-warning"))
                    .text_sm()
                    .muted();
            } else if category == RecordCategory::MessageItem {
                ui.text(self.l10n.display("all-records-chat-warning"))
                    .text_sm()
                    .muted();
            } else if category == RecordCategory::Special {
                ui.text(self.l10n.display("all-records-special-warning"))
                    .text_sm()
                    .muted();
            }
            ui.row().w_fill().gap(6).flex_wrap().children(|ui| {
                if !resrec.is_empty()
                    && ui
                        .button(self.l10n.display("inventory-copy-url"))
                        .small()
                        .clicked()
                {
                    self.copy_to_clipboard(resrec.clone());
                    self.notify_info(self.l10n.text("inventory-url-copied"));
                }
                if can_download
                    && ui
                        .button(self.l10n.display("inventory-download"))
                        .small()
                        .clicked()
                {
                    self.download_inventory_record(&id);
                }
                let move_label = self.l10n.text("all-records-move");
                let move_button = ui
                    .button(move_label)
                    .small()
                    .outline()
                    .disabled(move_reason.is_some());
                let move_button = if let Some(reason) = move_reason.clone() {
                    move_button
                        .focusable_when_disabled(true)
                        .tooltip(reason.clone())
                        .aria_description(reason)
                } else {
                    move_button
                };
                if move_button.clicked() {
                    self.start_move_record(id.clone());
                }
                if category == RecordCategory::BrokenPath {
                    let repair_label = self.l10n.text("all-records-repair");
                    let repair_button = ui
                        .button(repair_label)
                        .small()
                        .outline()
                        .disabled(repair_reason.is_some());
                    let repair_button = if let Some(reason) = repair_reason.clone() {
                        repair_button
                            .focusable_when_disabled(true)
                            .tooltip(reason.clone())
                            .aria_description(reason)
                    } else {
                        repair_button
                    };
                    if repair_button.clicked() {
                        self.repair_all_record_path(&id);
                    }
                }
                let delete_reason = busy.then(|| busy_reason.clone());
                let delete_button = ui
                    .button(self.l10n.display("common-delete"))
                    .small()
                    .danger()
                    .disabled(delete_reason.is_some());
                let delete_button = if let Some(reason) = delete_reason {
                    delete_button
                        .focusable_when_disabled(true)
                        .tooltip(reason.clone())
                        .aria_description(reason)
                } else {
                    delete_button
                };
                if delete_button.clicked() {
                    self.start_delete_all(id.clone());
                }
            });
            if category == RecordCategory::BrokenPath && !missing.is_empty() {
                ui.text(repair_hint).text_size(10.5).muted().selectable();
            }
            ui.separator();
            ui.description_list().children(|list| {
                list.item(self.l10n.display("inventory-type")).text(kind);
                list.item(self.l10n.display("all-records-column-state"))
                    .text(category_text);
                list.item(self.l10n.display("inventory-size"))
                    .children(|ui| {
                        ui.text(size.as_str()).w_fill().tabular_nums(true);
                    });
                list.item(self.l10n.display("inventory-modified"))
                    .children(|ui| {
                        ui.text(modified.as_str()).w_fill().tabular_nums(true);
                    });
                list.item(self.l10n.display("inventory-created"))
                    .children(|ui| {
                        ui.text(created.as_str()).w_fill().tabular_nums(true);
                    });
                list.item(self.l10n.display("inventory-owner")).text(owner);
                list.item(self.l10n.display("inventory-record-id"))
                    .text(id.clone());
                if !record.is_directory() {
                    if let Some(uri) = record.asset_uri.clone() {
                        list.item(self.l10n.display("inventory-asset")).text(uri);
                    }
                }
                if let Some(uri) = record.thumbnail_uri.clone().filter(|uri| !uri.is_empty()) {
                    list.item(self.l10n.display("inventory-thumbnail"))
                        .text(uri);
                }
            });
            if let Some(description) = record.description.clone().filter(|d| !d.trim().is_empty()) {
                section_label(ui, &self.l10n.text("inventory-description"));
                ui.text(description).text_sm().muted().selectable();
            }
            if !tags.is_empty() {
                section_label(ui, &self.l10n.text("inventory-tags"));
                ui.row().w_fill().flex_wrap().gap(4).children(|ui| {
                    for tag in tags.iter().take(24) {
                        ui.badge(tag.clone());
                    }
                });
            }
        });
    }

    fn render_record_panel(&mut self, ui: &mut Ui<'_>, record: &Record) {
        let id = record.id.clone();
        let kind = record_type_label(&self.l10n, record.kind());
        let path = record
            .path
            .clone()
            .filter(|path| !path.is_empty())
            .unwrap_or_else(|| self.l10n.text("nav-inventory"));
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
            self.ensure_asset_image(url, crate::media::AssetVariant::Original);
        }
        let preview_image = preview_uri
            .as_ref()
            .and_then(|url| self.asset_image(url, crate::media::AssetVariant::Original));
        let preview_dims = preview_uri
            .as_ref()
            .and_then(|url| self.asset_image_dims(url));
        ui.column().w_fill().p(16).gap(12).children(|ui| {
            ui.row().w_fill().justify_end().children(|ui| {
                if icon_button(ui, "x", self.l10n.display("common-cancel")) {
                    self.inventory_selected = None;
                }
            });
            if let Some(image) = &preview_image {
                let (width, height) = detail_image_size(preview_dims);
                ui.row().w_fill().justify_center().children(|ui| {
                    ui.container(
                        Style::column()
                            .w(width)
                            .h(height)
                            .rounded(10.0)
                            .bg(ui.theme().muted)
                            .overflow_hidden(),
                    )
                    .children(|ui| {
                        ui.image(image)
                            .size(cpui::Sizing::Percent(1.0), cpui::Sizing::Percent(1.0));
                    });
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
                    .message()
                    .selectable(true),
            );
            ui.text(kind.clone()).text_size(12.2).muted();
            ui.text(path.clone())
                .text_size(11.5)
                .muted()
                .truncate_middle()
                .selectable();
            ui.row().w_fill().gap(6).flex_wrap().children(|ui| {
                if can_download
                    && ui
                        .button(self.l10n.display("inventory-download"))
                        .primary()
                        .small()
                        .clicked()
                {
                    self.download_inventory_record(&id);
                }
                if ui
                    .button(self.l10n.display("inventory-copy-url"))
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
                    .button(self.l10n.display("inventory-open-folder"))
                    .small()
                    .clicked()
                {
                    self.activate_inventory(id.clone());
                }
            }
            ui.separator();
            ui.description_list().children(|list| {
                list.item(self.l10n.display("inventory-type")).text(kind);
                list.item(self.l10n.display("inventory-size"))
                    .children(|ui| {
                        ui.text(size.as_str()).w_fill().tabular_nums(true);
                    });
                list.item(self.l10n.display("inventory-modified"))
                    .children(|ui| {
                        ui.text(modified.as_str()).w_fill().tabular_nums(true);
                    });
                list.item(self.l10n.display("inventory-created"))
                    .children(|ui| {
                        ui.text(created.as_str()).w_fill().tabular_nums(true);
                    });
                list.item(self.l10n.display("inventory-owner")).text(owner);
                list.item(self.l10n.display("inventory-record-id"))
                    .text(id.clone());
                if !record.is_directory() {
                    if let Some(uri) = record.asset_uri.clone() {
                        list.item(self.l10n.display("inventory-asset")).text(uri);
                    }
                }
                if let Some(uri) = record.thumbnail_uri.clone().filter(|uri| !uri.is_empty()) {
                    list.item(self.l10n.display("inventory-thumbnail"))
                        .text(uri);
                }
            });
            if let Some(description) = record.description.clone().filter(|d| !d.trim().is_empty()) {
                section_label(ui, &self.l10n.text("inventory-description"));
                ui.text(description).text_sm().muted().selectable();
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
                ui.separator();
                ui.row().w_fill().children(|ui| {
                    if ui
                        .button(self.l10n.display("common-delete"))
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

fn inventory_card_shell(
    ui: &mut Ui<'_>,
    selected: bool,
    content: impl FnOnce(&mut Ui<'_>),
) -> Response {
    let t = ui.theme();
    let border = if selected { t.accent } else { t.border };
    let bg = if selected {
        t.surface.mix(t.accent, 0.07)
    } else {
        t.surface
    };
    let hover_bg = if selected {
        bg.mix(t.muted, 0.55)
    } else {
        t.muted
    };
    let active_bg = if selected {
        bg.mix(t.accent, 0.16)
    } else {
        t.secondary
    };
    let (_, response) = ui
        .column()
        .w_fill()
        .rounded(12.0)
        .bg(bg)
        .border(1, border)
        .p(4.0)
        .hover(move |s| s.bg(hover_bg))
        .active(move |s| s.bg(active_bg))
        .children_with_response(content);
    response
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
        _ => theme.muted_foreground,
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    fn expected_rows(folders: usize, files: usize, columns: usize) -> Vec<GridRow> {
        let folder_rows = folders.div_ceil(columns);
        let file_rows = files.div_ceil(columns);
        let mut rows = Vec::new();
        if folders > 0 {
            rows.push(GridRow::FolderHeader);
            rows.extend((0..folder_rows).map(GridRow::Folder));
        }
        rows.push(GridRow::ItemsHeader);
        if files == 0 {
            rows.push(GridRow::EmptyItems);
        } else {
            rows.extend((0..file_rows).map(GridRow::File));
        }
        rows
    }

    #[test]
    fn grid_rows_match_icon_layout_for_all_combinations() {
        for folders_len in 0..4 {
            for files_len in 0..4 {
                for columns in 1..5 {
                    let folders: Vec<usize> = (10..10 + folders_len).collect();
                    let files: Vec<usize> = (100..100 + files_len).collect();
                    let expected = expected_rows(folders_len, files_len, columns);
                    assert_eq!(
                        grid_row_count(&folders, &files, columns),
                        expected.len(),
                        "count for {folders_len} folders, {files_len} files, {columns} columns"
                    );
                    let actual: Vec<GridRow> = (0..expected.len())
                        .map(|row| grid_row(row, &folders, &files, columns))
                        .collect();
                    assert_eq!(
                        actual, expected,
                        "rows for {folders_len} folders, {files_len} files, {columns} columns"
                    );
                }
            }
        }
    }
}
