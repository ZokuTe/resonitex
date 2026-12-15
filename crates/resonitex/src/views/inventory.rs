use gpui::{AnyElement, ClipboardItem, Context, ObjectFit, Window, div, img, prelude::*, px};

use resonite_api::models::{Record, RecordKind};

use crate::format;
use crate::state::{Dialog, InventoryView, Root};
use crate::theme;
use crate::ui::rtf::{RtfOptions, rtf_label};
use crate::ui::widgets::{
    danger_button, danger_button_disabled, divider, empty_state, group_icon_button, icon,
    pill_group, pill_group_divider, primary_button, secondary_button, section_label, tag,
};

const DETAILS_WIDTH: f32 = 292.0;

impl Root {
    pub(crate) fn render_inventory(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let query = self.inventory_search.read(cx).text().trim().to_lowercase();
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
            let folder_order = b.is_directory().cmp(&a.is_directory());
            folder_order.then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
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
        let viewport_width: f32 = window.viewport_size().width.into();
        let detail_available = viewport_width >= 960.0;
        let detail_open = self.inventory_detail_open && detail_available;
        let view = self.inventory_view;
        let loading = self.inventory_loading;
        let error = self.inventory_error.clone();

        let header = self.render_inventory_header(window, cx);
        let storage = if self.inventory_read_only {
            self.render_shared_bar()
        } else {
            self.render_storage_bar()
        };
        let upload = self.render_upload_progress();

        let content: AnyElement = if loading && self.inventory_records.is_empty() {
            empty_state(
                "inbox",
                self.l10n.text("inventory-loading"),
                self.l10n.text("inventory-loading-body"),
            )
            .into_any_element()
        } else if let Some(error) = error {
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
                        .child(error),
                )
                .child(secondary_button(
                    "inventory-retry",
                    self.l10n.text("common-retry"),
                    cx.listener(|this, _, _, cx| this.refresh_inventory(cx)),
                ))
                .into_any_element()
        } else if records.is_empty() {
            empty_state(
                "inbox",
                self.l10n.text("inventory-empty"),
                self.l10n.text("inventory-empty-body"),
            )
            .into_any_element()
        } else {
            match view {
                InventoryView::Icons => self.render_inventory_icons(&records, cx),
                InventoryView::Details => self.render_inventory_details_list(&records, cx),
            }
        };

        let mut row = div().flex_1().min_w_0().min_h_0().flex().child(content);
        if detail_open {
            row = row.child(
                div()
                    .w(px(DETAILS_WIDTH))
                    .h_full()
                    .flex_shrink_0()
                    .bg(theme::c(theme::PANEL))
                    .border_l_1()
                    .border_color(theme::c(theme::BORDER))
                    .child(
                        div()
                            .id("inventory-details-scroll")
                            .size_full()
                            .overflow_y_scroll()
                            .child(match selected {
                                Some(record) => self.render_record_panel(&record, cx),
                                None => empty_state(
                                    "inbox",
                                    self.l10n.text("inventory-select"),
                                    self.l10n.text("inventory-select-body"),
                                )
                                .into_any_element(),
                            }),
                    ),
            );
        }

        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .rounded_tl(px(theme::WINDOW_RADIUS))
            .bg(theme::c(theme::BG))
            .child(header)
            .child(storage)
            .child(upload)
            .child(row)
            .into_any_element()
    }

    fn render_inventory_header(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let viewport_width: f32 = window.viewport_size().width.into();
        let compact = viewport_width < 900.0;
        let detail_available = viewport_width >= 960.0;
        let view = self.inventory_view;
        let detail_open = self.inventory_detail_open;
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
        let mut crumbs = Vec::new();
        let mut absolute = root_path.clone();
        for (index, parent) in parents.iter().enumerate() {
            crumbs.push(inventory_parent_crumb(index, parent.label.clone(), cx));
        }
        if !parents.is_empty() || !relative.is_empty() {
            crumbs.push(inventory_crumb(
                "root",
                root_label.clone(),
                root_path.clone(),
                relative.is_empty(),
                cx,
            ));
        }
        for (index, segment) in relative.iter().enumerate() {
            absolute = format!("{absolute}\\{segment}");
            crumbs.push(inventory_crumb(
                &format!("path-{index}"),
                segment.clone(),
                absolute.clone(),
                index + 1 == relative.len(),
                cx,
            ));
        }

        let can_up = path != root_path;
        let title = if let Some(segment) = relative.last() {
            segment.clone()
        } else if let Some(parent) = parents.last() {
            parent.label.clone()
        } else {
            self.l10n.text("inventory-all-items")
        };

        let mut view_actions = vec![
            group_icon_button(
                "inventory-view-icons",
                "grid",
                if view == InventoryView::Icons {
                    theme::c(theme::accent())
                } else {
                    theme::c(theme::TEXT_MUTED)
                },
                view == InventoryView::Icons,
                cx.listener(|this, _, _, cx| this.set_inventory_view(InventoryView::Icons, cx)),
            ),
            group_icon_button(
                "inventory-view-details",
                "list",
                if view == InventoryView::Details {
                    theme::c(theme::accent())
                } else {
                    theme::c(theme::TEXT_MUTED)
                },
                view == InventoryView::Details,
                cx.listener(|this, _, _, cx| this.set_inventory_view(InventoryView::Details, cx)),
            ),
        ];
        if detail_available {
            view_actions.push(pill_group_divider());
            view_actions.push(group_icon_button(
                "inventory-detail-toggle",
                "panel",
                if detail_open {
                    theme::c(theme::accent())
                } else {
                    theme::c(theme::TEXT_MUTED)
                },
                detail_open,
                cx.listener(|this, _, _, cx| {
                    this.inventory_detail_open = !this.inventory_detail_open;
                    cx.notify();
                }),
            ));
        }

        let nav_actions = vec![
            group_icon_button(
                "inventory-home",
                "home",
                if read_only {
                    theme::c(theme::accent())
                } else {
                    theme::c(theme::TEXT_MUTED)
                },
                read_only,
                cx.listener(|this, _, _, cx| this.open_personal_inventory(cx)),
            ),
            group_icon_button(
                "inventory-up",
                "chevron-left",
                if can_up {
                    theme::c(theme::TEXT_DIM)
                } else {
                    theme::c(theme::TEXT_FAINT)
                },
                false,
                cx.listener(|this, _, _, cx| this.inventory_up(cx)),
            ),
            pill_group_divider(),
            group_icon_button(
                "inventory-refresh",
                "refresh",
                theme::c(theme::TEXT_MUTED),
                false,
                cx.listener(|this, _, _, cx| this.refresh_inventory(cx)),
            ),
        ];

        let mut actions = div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .child(
                div()
                    .w(px(if compact { 140.0 } else { 190.0 }))
                    .child(self.inventory_search.clone()),
            )
            .child(pill_group(view_actions))
            .child(pill_group(nav_actions));
        if !read_only {
            actions = actions.child(pill_group(vec![
                group_icon_button(
                    "inventory-new-folder",
                    "folder-plus",
                    theme::c(theme::TEXT_DIM),
                    false,
                    cx.listener(|this, _, window, cx| this.start_new_folder(window, cx)),
                ),
                group_icon_button(
                    "inventory-upload",
                    "upload",
                    theme::c(theme::TEXT_DIM),
                    false,
                    cx.listener(|this, _, _, cx| this.pick_inventory_upload(cx)),
                ),
            ]));
        }

        let mut crumbs_row = div()
            .h(px(16.0))
            .flex()
            .items_center()
            .gap(px(2.0))
            .min_w(px(0.0))
            .overflow_hidden();
        for crumb in crumbs {
            crumbs_row = crumbs_row.child(crumb);
        }

        let mut title_column = div()
            .flex_1()
            .min_w(px(0.0))
            .flex()
            .flex_col()
            .gap(px(1.0))
            .child(
                div()
                    .w_full()
                    .min_w(px(0.0))
                    .truncate()
                    .text_size(px(theme::FS_PAGE_TITLE))
                    .line_height(px(theme::PAGE_TITLE_LINE))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .child(title),
            );
        if !parents.is_empty() || !relative.is_empty() {
            title_column = title_column.child(crumbs_row);
        }

        div()
            .h(px(theme::HEADER_HEIGHT))
            .flex_shrink_0()
            .flex()
            .items_center()
            .gap(px(14.0))
            .px(px(20.0))
            .border_b_1()
            .border_color(theme::c(theme::BORDER))
            .child(title_column)
            .child(actions)
            .into_any_element()
    }

    fn render_upload_progress(&mut self) -> AnyElement {
        let Some(upload) = &self.inventory_upload else {
            return div().into_any_element();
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
        div()
            .h(px(34.0))
            .flex_shrink_0()
            .flex()
            .items_center()
            .gap(px(10.0))
            .px(px(20.0))
            .border_b_1()
            .border_color(theme::c(theme::BORDER))
            .text_size(px(theme::FS_MICRO))
            .text_color(theme::c(theme::accent()))
            .child(stage)
            .child(
                div()
                    .flex_1()
                    .h(px(3.0))
                    .rounded_full()
                    .bg(theme::c(theme::CARD))
                    .overflow_hidden()
                    .child(
                        div()
                            .h_full()
                            .w(px(fraction.clamp(0.03, 1.0) * 360.0))
                            .rounded_full()
                            .bg(theme::c(theme::accent())),
                    ),
            )
            .into_any_element()
    }

    fn render_shared_bar(&mut self) -> AnyElement {
        let owner = self
            .inventory_owner_name
            .clone()
            .unwrap_or_else(|| self.inventory_owner.clone());
        let text = self
            .l10n
            .text_with("inventory-shared", &[("owner", owner.as_str())]);
        div()
            .h(px(34.0))
            .flex_shrink_0()
            .flex()
            .items_center()
            .gap(px(8.0))
            .px(px(20.0))
            .border_b_1()
            .border_color(theme::c(theme::BORDER))
            .text_size(px(theme::FS_MICRO))
            .text_color(theme::c(theme::TEXT_MUTED))
            .child(icon("users", 12.0, theme::c(theme::BLUE)))
            .child(text)
            .child(div().flex_1())
            .child(
                div()
                    .text_size(px(theme::FS_MICRO))
                    .text_color(theme::c(theme::TEXT_FAINT))
                    .child(self.l10n.text("inventory-read-only")),
            )
            .into_any_element()
    }

    fn render_storage_bar(&mut self) -> AnyElement {
        let Some(storage) = &self.inventory_storage else {
            return div().into_any_element();
        };
        let used = format::bytes(storage.used_bytes);
        let total = format::bytes(storage.ceiling());
        let fraction = storage.fraction();
        let text = self.l10n.text_with(
            "inventory-storage",
            &[("used", used.as_str()), ("total", total.as_str())],
        );
        div()
            .h(px(34.0))
            .flex_shrink_0()
            .flex()
            .items_center()
            .gap(px(10.0))
            .px(px(20.0))
            .border_b_1()
            .border_color(theme::c(theme::BORDER))
            .text_size(px(theme::FS_MICRO))
            .text_color(theme::c(theme::TEXT_MUTED))
            .child(text)
            .child(
                div()
                    .flex_1()
                    .h(px(3.0))
                    .rounded_full()
                    .bg(theme::c(theme::CARD))
                    .overflow_hidden()
                    .child(
                        div()
                            .h_full()
                            .w(px((fraction * 360.0).clamp(2.0, 360.0)))
                            .rounded_full()
                            .bg(theme::c(if fraction > 0.9 {
                                theme::RED
                            } else {
                                theme::accent()
                            })),
                    ),
            )
            .into_any_element()
    }

    fn render_inventory_icons(&mut self, records: &[Record], cx: &mut Context<Self>) -> AnyElement {
        let selected = self.inventory_selected.clone();
        let me = self.me_id.clone();
        let folders: Vec<&Record> = records
            .iter()
            .filter(|record| record.is_directory() || record.is_link())
            .collect();
        let files: Vec<&Record> = records
            .iter()
            .filter(|record| !record.is_directory() && !record.is_link())
            .collect();

        let mut folder_cards = Vec::new();
        {
            for record in &folders {
                let id = record.id.clone();
                let is_selected = selected.as_deref() == Some(id.as_str());
                let own = record.owner_id.as_deref() == Some(me.as_str()) && !record.is_link();
                // A link is already blue; the corner marks a public directory
                // that is shared without being a link.
                let shared = record.is_public && !record.is_link();
                let (bg, border, icon_color) = if own {
                    (theme::DARK_YELLOW, theme::SUB_YELLOW, theme::HERO_YELLOW)
                } else {
                    (theme::DARK_CYAN, theme::SUB_CYAN, theme::HERO_CYAN)
                };
                folder_cards.push(
                    div()
                        .id(gpui::SharedString::from(format!("inventory-folder-{}", id)))
                        .w(px(154.0))
                        .h(px(46.0))
                        .px(px(10.0))
                        .relative()
                        .flex()
                        .items_center()
                        .gap(px(7.0))
                        .rounded(px(theme::RADIUS_MD))
                        .overflow_hidden()
                        .border_1()
                        .border_color(if is_selected {
                            theme::accent_line()
                        } else {
                            theme::c(border)
                        })
                        .bg(theme::c(if is_selected { theme::CARD } else { bg }))
                        .cursor_pointer()
                        .when(!is_selected, |el| {
                            el.hover(|s| s.bg(theme::c(theme::HOVER)))
                        })
                        .on_click(cx.listener({
                            let id = id.clone();
                            move |this, event: &gpui::ClickEvent, window, cx| {
                                window.blur(cx);
                                this.select_inventory(id.clone(), cx);
                                if event.click_count() >= 2 {
                                    this.activate_inventory(id.clone(), cx);
                                }
                            }
                        }))
                        .child(icon("folder", 17.0, theme::c(icon_color)))
                        .child(
                            div()
                                .w(px(110.0))
                                .h(px(18.0))
                                .flex_shrink_0()
                                .flex()
                                .items_center()
                                .truncate()
                                .text_size(px(theme::FS_SMALL))
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .text_color(theme::c(theme::TEXT))
                                .child(short_folder_name(&plain_name(&record.name))),
                        )
                        .when(shared && !self.inventory_read_only, |el| {
                            el.child(
                                div()
                                    .absolute()
                                    .top(px(6.0))
                                    .right(px(6.0))
                                    .size(px(6.0))
                                    .rounded_full()
                                    .bg(theme::c(theme::HERO_CYAN)),
                            )
                        })
                        .into_any_element(),
                );
            }
        }

        let tiles: Vec<AnyElement> = files
            .iter()
            .map(|record| {
                let record = *record;
                let id = record.id.clone();
                let selected = selected.as_deref() == Some(id.as_str());
                let thumb = record_visual(&self.asset_images, record, 56.0);
                div()
                    .id(gpui::SharedString::from(format!("inventory-tile-{}", id)))
                    .w(px(154.0))
                    .h(px(126.0))
                    .p(px(10.0))
                    .flex()
                    .flex_col()
                    .relative()
                    .overflow_hidden()
                    .rounded(px(theme::RADIUS_MD))
                    .border_1()
                    .border_color(if selected {
                        theme::accent_line()
                    } else {
                        theme::c(theme::BORDER)
                    })
                    .bg(theme::c(if selected {
                        theme::accent_wash()
                    } else {
                        theme::PANEL
                    }))
                    .cursor_pointer()
                    .when(!selected, |el| el.hover(|s| s.bg(theme::c(theme::HOVER))))
                    .on_click(cx.listener({
                        let id = id.clone();
                        move |this, event: &gpui::ClickEvent, window, cx| {
                            window.blur(cx);
                            this.select_inventory(id.clone(), cx);
                            if event.click_count() >= 2 {
                                this.activate_inventory(id.clone(), cx);
                            }
                        }
                    }))
                    .child(
                        div()
                            .flex()
                            .flex_1()
                            .items_center()
                            .justify_center()
                            .child(thumb),
                    )
                    .child(
                        div()
                            .h(px(32.0))
                            .w_full()
                            .flex()
                            .items_end()
                            .justify_center()
                            .child(
                                div()
                                    .w_full()
                                    .line_clamp(2)
                                    .line_height(px(15.0))
                                    .text_center()
                                    .text_size(px(theme::FS_SMALL))
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(theme::c(theme::TEXT))
                                    .child(plain_name(&record.name)),
                            ),
                    )
                    .into_any_element()
            })
            .collect();

        let mut content = div()
            .id("inventory-icons-scroll")
            .flex_1()
            .min_w_0()
            .min_h_0()
            .overflow_y_scroll()
            .p(px(20.0));
        if !folder_cards.is_empty() {
            content = content
                .child(
                    div()
                        .mb(px(9.0))
                        .child(section_label(self.l10n.text("inventory-folders"))),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(px(8.0))
                        .mb(px(18.0))
                        .children(folder_cards),
                );
        }
        content = content
            .child(
                div()
                    .mb(px(9.0))
                    .child(section_label(self.l10n.text("inventory-items"))),
            )
            .child(div().flex().flex_wrap().gap(px(8.0)).children(tiles));
        if files.is_empty() {
            content = content.child(
                div()
                    .py(px(18.0))
                    .text_size(px(theme::FS_SMALL))
                    .text_color(theme::c(theme::TEXT_MUTED))
                    .child(self.l10n.text("inventory-empty-items")),
            );
        }
        content.into_any_element()
    }

    fn render_inventory_details_list(
        &mut self,
        records: &[Record],
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let selected = self.inventory_selected.clone();
        let mut rows = Vec::new();
        rows.push(inventory_table_header(&self.l10n));
        for record in records {
            let id = record.id.clone();
            let is_selected = selected.as_deref() == Some(id.as_str());
            let typ = record_type_label(&self.l10n, record.kind());
            let modified = record
                .last_modification_time
                .map(|time| format::full_date(time, &self.l10n))
                .unwrap_or_default();
            let size = record_size(record, &self.l10n);
            rows.push(
                div()
                    .id(gpui::SharedString::from(format!("inventory-row-{}", id)))
                    .flex()
                    .items_center()
                    .h(px(44.0))
                    .px(px(12.0))
                    .border_b_1()
                    .border_color(theme::c(theme::BORDER))
                    .cursor_pointer()
                    .when(is_selected, |el| el.bg(theme::c(theme::accent_wash())))
                    .when(!is_selected, |el| {
                        el.hover(|s| s.bg(theme::c(theme::HOVER)))
                    })
                    .on_click(cx.listener({
                        let id = id.clone();
                        move |this, event: &gpui::ClickEvent, window, cx| {
                            window.blur(cx);
                            this.select_inventory(id.clone(), cx);
                            if event.click_count() >= 2 {
                                this.activate_inventory(id.clone(), cx);
                            }
                        }
                    }))
                    .child(div().w(px(34.0)).flex_shrink_0().child(record_visual(
                        &self.asset_images,
                        record,
                        22.0,
                    )))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(px(theme::FS_SMALL))
                            .child(plain_name(&record.name)),
                    )
                    .child(
                        div()
                            .w(px(96.0))
                            .truncate()
                            .text_size(px(theme::FS_MICRO))
                            .text_color(theme::c(theme::TEXT_MUTED))
                            .child(typ),
                    )
                    .child(
                        div()
                            .w(px(142.0))
                            .truncate()
                            .text_size(px(theme::FS_MICRO))
                            .text_color(theme::c(theme::TEXT_MUTED))
                            .child(modified),
                    )
                    .child(
                        div()
                            .w(px(72.0))
                            .text_right()
                            .text_size(px(theme::FS_MICRO))
                            .text_color(theme::c(theme::TEXT_MUTED))
                            .child(size),
                    )
                    .into_any_element(),
            );
        }
        div()
            .id("inventory-details-list-scroll")
            .flex_1()
            .min_w_0()
            .min_h_0()
            .overflow_y_scroll()
            .p(px(20.0))
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .rounded(px(theme::RADIUS_MD))
                    .border_1()
                    .border_color(theme::c(theme::BORDER))
                    .bg(theme::c(theme::PANEL))
                    .overflow_hidden()
                    .children(rows),
            )
            .into_any_element()
    }

    fn render_record_panel(&mut self, record: &Record, cx: &mut Context<Self>) -> AnyElement {
        let id = record.id.clone();
        let name = record.name.clone();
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
        let deleted_id = id.clone();
        let mut panel = div()
            .w_full()
            .flex()
            .flex_col()
            .px(px(20.0))
            .py(px(18.0))
            .gap(px(14.0));

        panel = panel.child(if let Some(image) = preview_image {
            let (width, height) = detail_image_size(preview_dims);
            div()
                .w_full()
                .flex()
                .justify_center()
                .child(
                    div()
                        .w(px(width))
                        .h(px(height))
                        .rounded(px(theme::RADIUS_MD))
                        .overflow_hidden()
                        .bg(theme::c(theme::CARD))
                        .child(img(image).size_full().object_fit(ObjectFit::Contain)),
                )
                .into_any_element()
        } else {
            div()
                .w_full()
                .flex()
                .justify_center()
                .py(px(4.0))
                .child(record_visual(&self.asset_images, record, 54.0))
                .into_any_element()
        });

        panel = panel.child(
            div()
                .w_full()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(3.0))
                .child(
                    div().w_full().min_w_0().child(rtf_label(
                        &name,
                        RtfOptions::new(20.0, 26.0, theme::TEXT)
                            .weight(gpui::FontWeight::SEMIBOLD)
                            .message(),
                    )),
                )
                .child(
                    div()
                        .text_size(px(theme::FS_SMALL))
                        .text_color(theme::c(theme::TEXT_MUTED))
                        .child(kind.clone()),
                )
                .child(
                    div()
                        .w_full()
                        .min_w_0()
                        .text_size(px(theme::FS_MICRO))
                        .text_color(theme::c(theme::TEXT_FAINT))
                        .child(path.clone()),
                ),
        );

        let mut actions = div().flex().items_center().gap(px(7.0)).flex_wrap();
        if can_download {
            let id = id.clone();
            actions = actions.child(primary_button(
                "inventory-download",
                self.l10n.text("inventory-download"),
                cx.listener(move |this, _, _, cx| this.download_inventory_record(&id, cx)),
            ));
        }
        let copy_id = id.clone();
        let resrec_copy = resrec.clone();
        actions = actions.child(secondary_button(
            "inventory-copy-url",
            self.l10n.text("inventory-copy-url"),
            move |_, _, app| {
                if !resrec_copy.is_empty() {
                    app.write_to_clipboard(ClipboardItem::new_string(resrec_copy.clone()));
                }
            },
        ));
        if !self.inventory_read_only {
            actions = actions.child(danger_button(
                "inventory-delete",
                self.l10n.text("common-delete"),
                cx.listener(move |this, _, window, cx| {
                    this.start_delete(deleted_id.clone(), window, cx);
                }),
            ));
        }
        let _ = copy_id;
        panel = panel.child(actions);
        panel = panel.child(divider());

        let mut details = div().flex().flex_col().gap(px(7.0));
        details = details
            .child(detail_row(self.l10n.text("inventory-type").as_str(), kind))
            .child(detail_row(self.l10n.text("inventory-size").as_str(), size))
            .child(detail_row(
                self.l10n.text("inventory-modified").as_str(),
                modified,
            ))
            .child(detail_row(
                self.l10n.text("inventory-created").as_str(),
                created,
            ))
            .child(detail_row(
                self.l10n.text("inventory-owner").as_str(),
                owner,
            ))
            .child(detail_row(
                self.l10n.text("inventory-record-id").as_str(),
                id.clone(),
            ));
        if !record.is_directory() {
            if let Some(uri) = record.asset_uri.clone() {
                details =
                    details.child(detail_row(self.l10n.text("inventory-asset").as_str(), uri));
            }
        }
        if let Some(uri) = record.thumbnail_uri.clone().filter(|uri| !uri.is_empty()) {
            details = details.child(detail_row(
                self.l10n.text("inventory-thumbnail").as_str(),
                uri,
            ));
        }
        panel = panel.child(details);

        if let Some(description) = record.description.clone().filter(|d| !d.trim().is_empty()) {
            panel = panel.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .child(section_label(self.l10n.text("inventory-description")))
                    .child(
                        div()
                            .text_size(px(12.0))
                            .line_height(px(18.0))
                            .text_color(theme::c(theme::TEXT_DIM))
                            .child(description),
                    ),
            );
        }

        if !tags.is_empty() {
            let mut tag_rows = div().flex().flex_wrap().gap(px(4.0));
            for item in tags.iter().take(24) {
                tag_rows = tag_rows.child(tag(item.clone()));
            }
            panel = panel.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .child(section_label(self.l10n.text("inventory-tags")))
                    .child(tag_rows),
            );
        }

        if is_directory {
            let open_id = id.clone();
            panel = panel.child(secondary_button(
                "inventory-open-folder",
                self.l10n.text("inventory-open-folder"),
                cx.listener(move |this, _, _, cx| this.activate_inventory(open_id.clone(), cx)),
            ));
        }

        panel.into_any_element()
    }

    pub(crate) fn render_new_folder_dialog(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        crate::views::dialog_panel(
            self.l10n.text("inventory-new-folder"),
            div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(
                    div()
                        .text_size(px(12.5))
                        .text_color(theme::c(theme::TEXT_DIM))
                        .child(self.l10n.text("inventory-new-folder-body")),
                )
                .child(self.folder_input.clone())
                .into_any_element(),
            div()
                .flex()
                .justify_end()
                .gap(px(8.0))
                .child(secondary_button(
                    "dialog-cancel-folder",
                    self.l10n.text("common-cancel"),
                    cx.listener(|this, _, _, cx| {
                        this.dialog = Dialog::None;
                        cx.notify();
                    }),
                ))
                .child(primary_button(
                    "dialog-create-folder",
                    self.l10n.text("inventory-create-folder"),
                    cx.listener(|this, _, _, cx| this.create_folder(cx)),
                ))
                .into_any_element(),
            cx,
        )
    }

    pub(crate) fn render_delete_record_dialog(
        &mut self,
        id: &str,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let record = self
            .inventory_records
            .iter()
            .find(|record| record.id == id)
            .cloned();
        let raw_name = record
            .as_ref()
            .map(|record| record.name.clone())
            .unwrap_or_else(|| id.to_string());
        let name = plain_name(&raw_name);
        let is_folder = record.as_ref().is_some_and(Record::is_directory);
        let typed = self.delete_confirm.read(cx).text().trim().to_string();
        let valid = !is_folder || typed.eq_ignore_ascii_case(crate::inventory::DELETE_CONFIRMATION);
        let id = id.to_string();
        let body_key = if is_folder {
            "inventory-delete-folder-body"
        } else {
            "inventory-delete-body"
        };
        let mut body = div().flex().flex_col().gap(px(7.0)).child(
            div()
                .text_size(px(13.0))
                .line_height(px(19.0))
                .text_color(theme::c(theme::TEXT_DIM))
                .child(self.l10n.text_with(body_key, &[("name", name.as_str())])),
        );
        if is_folder {
            body = body.child(self.delete_confirm.clone());
        }
        body = body.child(
            div()
                .text_size(px(12.0))
                .text_color(theme::c(theme::TEXT_MUTED))
                .child(self.l10n.text("inventory-delete-note")),
        );
        let confirm: AnyElement = if valid {
            danger_button(
                "dialog-confirm-delete-record",
                self.l10n.text("common-delete"),
                cx.listener(move |this, _, _, cx| this.delete_inventory_record(id.clone(), cx)),
            )
            .into_any_element()
        } else {
            danger_button_disabled(
                "dialog-confirm-delete-record",
                self.l10n.text("common-delete"),
            )
            .into_any_element()
        };
        crate::views::dialog_panel(
            self.l10n.text("inventory-delete-title"),
            body.into_any_element(),
            div()
                .flex()
                .justify_end()
                .gap(px(8.0))
                .child(secondary_button(
                    "dialog-cancel-delete-record",
                    self.l10n.text("common-cancel"),
                    cx.listener(|this, _, _, cx| {
                        this.dialog = Dialog::None;
                        cx.notify();
                    }),
                ))
                .child(confirm)
                .into_any_element(),
            cx,
        )
    }
}

fn short_folder_name(label: &str) -> String {
    // Sarasa's UI face is roughly 6.1px per Latin glyph at this size; keep the
    // label narrow enough for the 116px text slot even when an ellipsis is
    // needed. CJK glyphs count as two Latin units.
    let units = |text: &str| {
        text.chars()
            .map(|ch| if ch.is_ascii() { 1.0 } else { 2.0 })
            .sum::<f32>()
    };
    if units(label) <= 19.0 {
        return label.to_string();
    }
    let mut used = 0.0;
    let mut output = String::new();
    for ch in label.chars() {
        let width = if ch.is_ascii() { 1.0 } else { 2.0 };
        if used + width > 18.0 {
            output.push('…');
            return output;
        }
        used += width;
        output.push(ch);
    }
    output
}

fn short_crumb(label: &str) -> String {
    const MAX: usize = 20;
    let count = label.chars().count();
    if count <= MAX {
        return label.to_string();
    }
    let mut text: String = label.chars().take(MAX.saturating_sub(1)).collect();
    text.push('…');
    text
}

fn inventory_parent_crumb(index: usize, label: String, cx: &mut Context<Root>) -> AnyElement {
    div()
        .id(gpui::SharedString::from(format!("crumb-parent-{index}")))
        .flex()
        .items_center()
        .gap(px(4.0))
        .child(
            div()
                .id(gpui::SharedString::from(format!(
                    "crumb-parent-link-{index}"
                )))
                .max_w(px(170.0))
                .h(px(16.0))
                .truncate()
                .cursor_pointer()
                .text_size(px(theme::FS_SMALL))
                .line_height(px(16.0))
                .text_color(theme::c(theme::TEXT_MUTED))
                .hover(|s| s.text_color(theme::c(theme::TEXT)))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.open_inventory_location(index, cx);
                }))
                .child(short_crumb(&label)),
        )
        .child(icon("chevron-right", 11.0, theme::c(theme::TEXT_FAINT)))
        .into_any_element()
}

fn inventory_crumb(
    key: &str,
    label: String,
    target: String,
    active: bool,
    cx: &mut Context<Root>,
) -> AnyElement {
    div()
        .id(gpui::SharedString::from(format!("crumb-{key}")))
        .flex()
        .items_center()
        .gap(px(4.0))
        .child(
            div()
                .id(gpui::SharedString::from(format!("crumb-link-{key}")))
                .max_w(px(170.0))
                .h(px(16.0))
                .truncate()
                .cursor_pointer()
                .text_size(px(theme::FS_SMALL))
                .line_height(px(16.0))
                .text_color(theme::c(if active {
                    theme::TEXT
                } else {
                    theme::TEXT_MUTED
                }))
                .when(!active, |el| {
                    el.hover(|s| s.text_color(theme::c(theme::TEXT)))
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    if !active {
                        this.open_inventory_path(target.clone(), cx);
                    }
                }))
                .child(short_crumb(&label)),
        )
        .when(!active, |el| {
            el.child(icon("chevron-right", 11.0, theme::c(theme::TEXT_FAINT)))
        })
        .into_any_element()
}

fn inventory_table_header(l10n: &crate::i18n::Localizer) -> AnyElement {
    div()
        .flex()
        .items_center()
        .h(px(36.0))
        .px(px(12.0))
        .border_b_1()
        .border_color(theme::c(theme::BORDER))
        .text_size(px(theme::FS_MICRO))
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .text_color(theme::c(theme::TEXT_MUTED))
        .child(div().w(px(34.0)))
        .child(div().flex_1().child(l10n.text("inventory-name")))
        .child(div().w(px(96.0)).child(l10n.text("inventory-type")))
        .child(div().w(px(142.0)).child(l10n.text("inventory-modified")))
        .child(
            div()
                .w(px(72.0))
                .text_right()
                .child(l10n.text("inventory-size")),
        )
        .into_any_element()
}

fn record_visual(
    images: &std::collections::HashMap<String, std::sync::Arc<gpui::Image>>,
    record: &Record,
    size: f32,
) -> AnyElement {
    if let Some(url) = record.thumbnail_url() {
        if let Some(image) = images.get(&url) {
            return img(image.clone())
                .size(px(size))
                .rounded(px(8.0))
                .object_fit(ObjectFit::Cover)
                .into_any_element();
        }
    }
    let icon_name = match record.kind() {
        RecordKind::Directory => "folder",
        RecordKind::Link => "link",
        RecordKind::Audio => "music",
        RecordKind::World => "world",
        RecordKind::Texture => "image",
        RecordKind::Object => "package",
        RecordKind::Unknown => "file",
    };
    let color = match record.kind() {
        RecordKind::Directory | RecordKind::Link => theme::accent(),
        RecordKind::Audio => theme::BLUE,
        RecordKind::World => theme::GREEN,
        _ => theme::TEXT_MUTED,
    };
    div()
        .flex()
        .items_center()
        .justify_center()
        .size(px(size))
        .child(icon(icon_name, size * 0.52, theme::c(color)))
        .into_any_element()
}

pub(crate) fn record_type_label(l10n: &crate::i18n::Localizer, kind: RecordKind) -> String {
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

pub(crate) fn record_size(record: &Record, l10n: &crate::i18n::Localizer) -> String {
    if record.is_directory() {
        return "—".into();
    }
    let bytes = record.size_bytes();
    if bytes == 0 {
        "—".into()
    } else {
        let _ = l10n;
        format::bytes(bytes)
    }
}

fn detail_image_size(dims: Option<(u32, u32)>) -> (f32, f32) {
    let (width, height) = dims.unwrap_or((1, 1));
    let width = width.max(1) as f32;
    let height = height.max(1) as f32;
    let scale = (252.0 / width).min(300.0 / height);
    ((width * scale).max(1.0), (height * scale).max(1.0))
}

fn plain_name(name: &str) -> String {
    crate::ui::rtf::plain_text(name).replace(['\n', '\r'], " ")
}

fn detail_row(label: &str, value: String) -> AnyElement {
    div()
        .flex()
        .items_start()
        .gap(px(8.0))
        .text_size(px(11.5))
        .line_height(px(16.0))
        .child(
            div()
                .w(px(74.0))
                .flex_shrink_0()
                .text_color(theme::c(theme::TEXT_MUTED))
                .child(label.to_string()),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_color(theme::c(theme::TEXT_DIM))
                .child(value),
        )
        .into_any_element()
}

pub(crate) fn record_bubble_visual(
    images: &std::collections::HashMap<String, std::sync::Arc<gpui::Image>>,
    record: &Record,
    size: f32,
) -> AnyElement {
    record_visual(images, record, size)
}
