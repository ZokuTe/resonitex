use std::collections::HashSet;
use std::sync::Arc;

use cpui::{Key, Place, Style, Ui};
use resonite_api::models::Record;

use super::{PAGE_KEYS, page_index};
use crate::state::{Page, Root, SettingsTab};
use crate::ui::rtf::plain_text;
use crate::ui::widgets::icon;

pub(crate) enum PaletteAction {
    Page(Page),
    SettingsTab(SettingsTab),
    Thread(String),
    World(Arc<Record>),
}

pub(crate) struct PaletteEntry {
    key: String,
    pub(crate) title: String,
    subtitle: String,
    icon: &'static str,
    pub(crate) action: PaletteAction,
}

const PALETTE_PAGES: [Page; 9] = [
    Page::Chats,
    Page::Contacts,
    Page::Worlds,
    Page::Discover,
    Page::Inventory,
    Page::Mods,
    Page::Activity,
    Page::Status,
    Page::Settings,
];

const PALETTE_ROW: f32 = 42.0;

impl Root {
    pub(crate) fn palette_entries(&self) -> Vec<PaletteEntry> {
        let l = &self.l10n;
        let query = self.palette_query.trim().to_lowercase();
        let group_pages = l.text("palette-group-pages");
        let group_settings = l.text("palette-group-settings");
        let group_contacts = l.text("palette-group-contacts");
        let group_worlds = l.text("palette-group-worlds");
        let group_favorites = l.text("palette-group-favorites");
        let recent_label = l.text("worlds-cat-recent");
        let matches = |title: &str, subtitle: &str| {
            query.is_empty()
                || title.to_lowercase().contains(&query)
                || subtitle.to_lowercase().contains(&query)
        };
        let mut entries = Vec::new();

        for page in PALETTE_PAGES {
            let title = l.text(PAGE_KEYS[page_index(page)]);
            if matches(&title, &group_pages) {
                entries.push(PaletteEntry {
                    key: format!("page:{}", page.icon()),
                    title,
                    subtitle: group_pages.clone(),
                    icon: page.icon(),
                    action: PaletteAction::Page(page),
                });
            }
        }

        for tab in SettingsTab::ALL {
            let title = l.text(tab.title_key());
            if matches(&title, &group_settings) {
                entries.push(PaletteEntry {
                    key: format!("settings:{}", tab.code()),
                    title,
                    subtitle: group_settings.clone(),
                    icon: tab.icon(),
                    action: PaletteAction::SettingsTab(tab),
                });
            }
        }

        let mut seen_worlds = HashSet::new();
        for record in &self.world_favorites {
            let title = plain_text(&record.name);
            if matches(&title, &group_favorites) && seen_worlds.insert(record.id.clone()) {
                entries.push(PaletteEntry {
                    key: format!("world:{}", record.id),
                    title,
                    subtitle: group_favorites.clone(),
                    icon: "star",
                    action: PaletteAction::World(Arc::new(record.clone())),
                });
                if query.is_empty() && entries.len() >= 24 {
                    break;
                }
            }
        }
        let recent_limit = if query.is_empty() { 8 } else { 20 };
        let mut recent_count = 0;
        for record in &self.world_recents {
            if recent_count >= recent_limit {
                break;
            }
            let title = plain_text(&record.name);
            if matches(&title, &recent_label) && seen_worlds.insert(record.id.clone()) {
                entries.push(PaletteEntry {
                    key: format!("world:{}", record.id),
                    title,
                    subtitle: recent_label.clone(),
                    icon: "clock",
                    action: PaletteAction::World(Arc::new(record.clone())),
                });
                recent_count += 1;
            }
        }

        if !query.is_empty() {
            let mut people: Vec<_> = self
                .people
                .values()
                .filter(|person| person.id != self.me_id)
                .map(|person| {
                    let title = plain_text(&person.display_name);
                    let title = if title.trim().is_empty() {
                        person.username.clone()
                    } else {
                        title
                    };
                    let subtitle = format!("{group_contacts} · @{}", person.username);
                    (title, subtitle, person.id.clone())
                })
                .filter(|(title, subtitle, _)| matches(title, subtitle))
                .collect();
            people.sort_by(|a, b| a.0.to_lowercase().cmp(&b.0.to_lowercase()));
            for (title, subtitle, peer_id) in people.into_iter().take(20) {
                entries.push(PaletteEntry {
                    key: format!("contact:{peer_id}"),
                    title,
                    subtitle,
                    icon: "chat",
                    action: PaletteAction::Thread(peer_id),
                });
            }

            let mut world_count = 0;
            for record in self.worlds.iter() {
                if world_count >= 20 {
                    break;
                }
                let title = plain_text(&record.name);
                if matches(&title, &group_worlds) && seen_worlds.insert(record.id.clone()) {
                    entries.push(PaletteEntry {
                        key: format!("world:{}", record.id),
                        title,
                        subtitle: group_worlds.clone(),
                        icon: "world",
                        action: PaletteAction::World(Arc::new(record.clone())),
                    });
                    world_count += 1;
                }
            }
        }

        entries
    }

    pub(crate) fn run_palette_action(&mut self, entry: &PaletteEntry) {
        match &entry.action {
            PaletteAction::Page(page) => self.set_page(*page),
            PaletteAction::SettingsTab(tab) => {
                self.set_page(Page::Settings);
                self.set_settings_tab(*tab);
            }
            PaletteAction::Thread(peer) => self.open_thread(peer.clone()),
            PaletteAction::World(record) => {
                self.set_page(Page::Worlds);
                self.view_world(record.clone());
            }
        }
    }

    pub(crate) fn render_command_palette(&mut self, ui: &mut Ui<'_>) {
        if !self.palette_open {
            return;
        }
        if ui.take_key(Key::Escape) {
            self.close_palette();
            return;
        }
        let mut step: i32 = 0;
        if ui.take_key(Key::Down) {
            step += 1;
        }
        if ui.take_key(Key::Up) {
            step -= 1;
        }

        let entries = self.palette_entries();
        if self.palette_index >= entries.len() {
            self.palette_index = entries.len().saturating_sub(1);
        }

        let title = self.l10n.text("palette-title");
        let placeholder = self.l10n.text("palette-placeholder");
        // Retained as the screen-reader summary of the key chips below.
        let hint = self.l10n.text("palette-hint");
        let key_choose = self.l10n.text("palette-key-choose");
        let key_open = self.l10n.text("palette-key-open");
        let key_close = self.l10n.text("palette-key-close");
        let empty = self.l10n.text("palette-empty");
        let palette_shortcut = ui.key_for(crate::AppCommand::CommandPalette);
        let (window_w, window_h) = ui.window_size();
        let panel_w = (window_w - 48.0).clamp(320.0, 620.0);
        let panel_top = (window_h * 0.12).max(32.0).min(window_h * 0.3);
        let panel_max_h = (window_h - panel_top - 24.0).max(160.0);
        let list_max = (window_h * 0.5).max(160.0);
        let list_h = ((entries.len().max(1) as f32) * PALETTE_ROW).min(list_max);
        let t = ui.theme();
        let scrim = t.scrim;
        let selected = self.palette_index;

        let mut changed = false;
        let mut submitted = false;
        let mut chosen: Option<usize> = None;
        let mut panel_rect: Option<cpui::Rect> = None;

        ui.overlay(Place::Fill).children(|ui| {
            let (_, scrim_response) = ui
                .container(Style::column().fill().bg(scrim).items_center())
                .children_with_response(|ui| {
                    let (_, panel) = ui
                        .container(
                            Style::column()
                                .w(panel_w)
                                .max_h(panel_max_h)
                                .mt(panel_top)
                                .rounded(12.0)
                                .bg(t.surface)
                                .border(1, t.border)
                                .overflow_hidden(),
                        )
                        .children_with_response(|ui| {
                            let mut input_response = None;
                            ui.row()
                                .w_fill()
                                .px(12)
                                .py(10)
                                .gap(8)
                                .items_center()
                                .children(|ui| {
                                    icon(ui, "search", 15.0, t.muted_foreground);
                                    let response = ui
                                        .text_input(&mut self.palette_query)
                                        .placeholder(placeholder.as_str())
                                        .aria_label(title.as_str())
                                        .reject_multiline_paste()
                                        .w_fill()
                                        .response();
                                    changed = response.changed();
                                    submitted = response.submitted();
                                    input_response = Some(response);
                                    if let Some(shortcut) = palette_shortcut {
                                        ui.kbd(shortcut).tooltip(title.as_str());
                                    }
                                });
                            if let Some(response) = &input_response
                                && self.palette_focus
                            {
                                ui.focus(response);
                                self.palette_focus = false;
                            }
                            ui.separator();
                            if entries.is_empty() {
                                ui.container(Style::default().w_fill().px(12).py(14))
                                    .children(|ui| {
                                        ui.text(empty.as_str()).text_sm().muted();
                                    });
                            } else {
                                let list = ui
                                    .list(entries.len())
                                    .estimated_row_height(PALETTE_ROW as u32)
                                    .scrollbar(cpui::Scrollbar::Auto)
                                    .scrollbar_gutter()
                                    .w(cpui::Sizing::Grow(1.0))
                                    .h(list_h)
                                    .row_key(|index| entries[index].key.clone())
                                    .show(|ui, index| {
                                        let entry = &entries[index];
                                        let active = index == selected;
                                        let t = ui.theme();
                                        let selected_bg = t.muted;
                                        let hover_bg = t.muted;
                                        let pressed_bg = t.secondary;
                                        let (_, row) = ui
                                            .row()
                                            .w_fill()
                                            .min_h(PALETTE_ROW - 2.0)
                                            .px(12)
                                            .gap(8)
                                            .items_center()
                                            .when(active, move |s| s.bg(selected_bg))
                                            .when(!active, move |s| {
                                                s.hover(move |s| s.bg(hover_bg))
                                                    .active(move |s| s.bg(pressed_bg))
                                            })
                                            .children_with_response(|ui| {
                                                icon(
                                                    ui,
                                                    entry.icon,
                                                    14.0,
                                                    if active {
                                                        t.accent
                                                    } else {
                                                        t.muted_foreground
                                                    },
                                                );
                                                ui.text(entry.title.as_str())
                                                    .text_sm()
                                                    .truncate()
                                                    .layout_priority(3.0);
                                                ui.spacer();
                                                ui.text(entry.subtitle.as_str())
                                                    .text_size(10.5)
                                                    .muted()
                                                    .truncate();
                                            });
                                        if row.clicked() {
                                            chosen = Some(index);
                                        }
                                    });
                                if let Some(target) = self.palette_scroll_to.take() {
                                    ui.scroll_to_row(&list, target);
                                }
                            }
                            ui.separator();
                            ui.container(Style::default().w_fill().px(12).py(7))
                                .children(|ui| {
                                    ui.row().w_fill().gap(12).items_center().children(|ui| {
                                        ui.row().gap(4).items_center().children(|ui| {
                                            ui.kbd("↑");
                                            ui.kbd("↓");
                                            ui.text(key_choose.as_str()).text_size(10.5).muted();
                                        });
                                        ui.row().gap(4).items_center().children(|ui| {
                                            ui.kbd("Enter");
                                            ui.text(key_open.as_str()).text_size(10.5).muted();
                                        });
                                        ui.row().gap(4).items_center().children(|ui| {
                                            ui.kbd("Esc");
                                            ui.text(key_close.as_str()).text_size(10.5).muted();
                                        });
                                        // Visually hidden summary for screen readers; the key
                                        // chips above carry the visible hint.
                                        ui.container(
                                            Style::default().absolute().top(0).left(0).opacity(0.0),
                                        )
                                        .children(|ui| {
                                            ui.text(hint.as_str()).text_size(10.5);
                                        });
                                    });
                                });
                        });
                    panel_rect = Some(panel.rect());
                });
            ui.grab(&scrim_response);
        });

        // A press outside the panel dismisses the palette.
        if ui.input().pressed
            && let (Some(rect), Some((x, y))) = (panel_rect, ui.pointer())
            && !(x >= rect.x && x <= rect.x + rect.w && y >= rect.y && y <= rect.y + rect.h)
        {
            self.close_palette();
            return;
        }

        if changed {
            self.palette_index = 0;
            self.palette_scroll_to = Some(0);
        }
        if !entries.is_empty() {
            if step != 0 {
                let len = entries.len() as i32;
                let next = (self.palette_index as i32 + step).rem_euclid(len) as usize;
                self.palette_index = next;
                self.palette_scroll_to = Some(next);
            }
            if submitted {
                chosen = Some(self.palette_index.min(entries.len() - 1));
            }
        }
        if let Some(index) = chosen
            && let Some(entry) = entries.get(index)
        {
            self.run_palette_action(entry);
            self.close_palette();
        }
    }
}
