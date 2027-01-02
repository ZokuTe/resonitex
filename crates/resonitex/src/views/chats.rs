use std::borrow::Cow;
use std::path::{Path, PathBuf};

use chrono::Local;
use cpui::{Bitmap, CursorIcon, FontWeight, Key, Place, Response, Scrollbar, Sizing, Style, Ui};

use crate::format;
use crate::state::{
    ImagePreview, MessagePayload, OriginalImageState, ReplyTarget, Root, UiEvent, parse_record,
};
use crate::store::{Delivery, MessageKind, StoredMessage};
use crate::theme;
use crate::ui::rtf::{RtfOptions, plain_text, rtf_label};
use crate::ui::widgets::{icon_button, pane_style};

/// Corner radius shared by text bubbles and every rich message card.
const MESSAGE_CARD_RADIUS: f32 = 12.0;
/// How many small icon buttons fit side by side in the hover action rail.
const MESSAGE_ACTION_SLOTS: f32 = 2.0;
/// Gap between the message bubble column and its action rail.
const MESSAGE_ROW_GAP: f32 = 9.0;

/// Minimum and maximum magnification relative to the fit-to-window size.
const IMAGE_PREVIEW_MIN_ZOOM: f32 = 0.25;
const IMAGE_PREVIEW_MAX_ZOOM: f32 = 16.0;
/// Margin around the fitted image and the space kept clear for the top toolbar.
const IMAGE_PREVIEW_MARGIN: f32 = 24.0;
const IMAGE_PREVIEW_TOP: f32 = 56.0;
/// Wheel distance that doubles or halves the zoom (matches CPUI's own wheel pinch).
const IMAGE_PREVIEW_WHEEL_ZOOM: f32 = 200.0;
/// Factor of one keyboard or toolbar zoom step.
const IMAGE_PREVIEW_STEP_ZOOM: f32 = 1.25;

impl Root {
    pub(crate) fn render_thread_list(&mut self, ui: &mut Ui<'_>) {
        let query = self.chat_search.trim().to_lowercase();
        let thread_list = self.filtered_threads();
        let threads = &thread_list;
        let active = self.selected_peer.clone();
        let empty_key = if query.is_empty() {
            "chats-empty"
        } else {
            "chats-no-match"
        };

        ui.column().fill().children(|ui| {
            ui.row()
                .w_fill()
                .px(16)
                .pt(12)
                .pb(8)
                .gap(8)
                .items_center()
                .children(|ui| {
                    ui.column().gap(1).children(|ui| {
                        ui.text(self.l10n.display("chats-title"))
                            .text_size(18.0)
                            .font_semibold();
                        ui.text(self.l10n.display("chats-list-title"))
                            .text_size(11.0)
                            .muted();
                    });
                    ui.spacer();
                });
            ui.column().w_fill().px(16).pb(10).children(|ui| {
                ui.text_input(&mut self.chat_search)
                    .placeholder(self.l10n.display("placeholder-chat-search"))
                    .aria_label(self.l10n.display("placeholder-chat-search"))
                    .reject_multiline_paste()
                    .w_fill();
            });
            if threads.is_empty() {
                ui.column().p(16).children(|ui| {
                    ui.text(self.l10n.display(empty_key)).text_sm().muted();
                });
            } else {
                let len = threads.len();
                let now = Local::now();
                ui.column()
                    .w_fill()
                    .h_fill()
                    .min_h(0)
                    .px(8)
                    .pb(8)
                    .children(|ui| {
                        ui.list(len)
                            .estimated_row_height(64)
                            .fill()
                            .scrollbar(Scrollbar::Auto)
                            .scrollbar_gutter()
                            .row_key(|index| thread_list[index].peer_id.clone())
                            .show(|ui, index| {
                                let thread = thread_list[index].clone();
                                let is_active = active.as_deref() == Some(thread.peer_id.as_str());
                                let t = ui.theme();
                                let selected_bg = t.accent.alpha(0.13);
                                // Keep the selected tint visible under hover and press.
                                let hover_bg = if is_active {
                                    t.accent.alpha(0.2)
                                } else {
                                    t.muted
                                };
                                let pressed_bg = if is_active {
                                    t.accent.alpha(0.26)
                                } else {
                                    t.secondary
                                };
                                let (_, row) = ui
                                    .row()
                                    .w_fill()
                                    .min_h(62)
                                    .px(8)
                                    .gap(10)
                                    .items_center()
                                    .rounded(10.0)
                                    .when(is_active, move |c| c.bg(selected_bg))
                                    .hover(move |s| s.bg(hover_bg))
                                    .active(move |s| s.bg(pressed_bg))
                                    .children_with_response(|ui| {
                                        self.ensure_person_avatar_by_id(&thread.peer_id);
                                        if let Some(person) = self.people.get(&thread.peer_id) {
                                            let avatar = crate::ui::widgets::avatar_cache(
                                                ui,
                                                &self.avatars,
                                                person,
                                                36.0,
                                                true,
                                            );
                                            let display_name = plain_text(&person.display_name);
                                            let username = person.username.clone();
                                            let status =
                                                plain_text(&person.status_line(&self.l10n));
                                            let presence =
                                                theme::presence_color(person.presence.as_ref());
                                            avatar_hover_card(
                                                ui,
                                                &avatar,
                                                &display_name,
                                                &username,
                                                &status,
                                                presence,
                                            );
                                        }
                                        ui.column().w_fill().gap(2).children(|ui| {
                                            ui.row().w_fill().gap(4).items_center().children(
                                                |ui| {
                                                    rtf_label(
                                                        ui,
                                                        &thread.name,
                                                        RtfOptions::new(
                                                            theme::FS_BODY,
                                                            18.0,
                                                            theme::TEXT,
                                                        )
                                                        .weight(FontWeight::MEDIUM)
                                                        .truncate(true),
                                                    );
                                                    ui.spacer();
                                                    let time = format::list_time_at(
                                                        thread.at, &now, &self.l10n,
                                                    );
                                                    ui.text(time)
                                                        .text_size(10.5)
                                                        .muted()
                                                        .tabular_nums(true);
                                                },
                                            );
                                            ui.row().w_fill().gap(6).items_center().children(
                                                |ui| {
                                                    ui.container(
                                                        Style::default().w_fill().min_w(0),
                                                    )
                                                    .children(|ui| {
                                                        rtf_label(
                                                            ui,
                                                            &thread.preview,
                                                            RtfOptions::new(
                                                                11.8,
                                                                16.0,
                                                                if thread.unread > 0 {
                                                                    theme::TEXT_DIM
                                                                } else {
                                                                    theme::TEXT_MUTED
                                                                },
                                                            )
                                                            .truncate(true),
                                                        );
                                                    });
                                                    if thread.unread > 0 {
                                                        ui.badge(thread.unread.min(99)).warning();
                                                    }
                                                },
                                            );
                                        });
                                    });
                                if row.clicked() {
                                    self.open_thread(thread.peer_id.clone());
                                }
                            });
                    });
            }
        });
    }

    pub(crate) fn render_chats(&mut self, ui: &mut Ui<'_>) {
        let Some(peer) = self
            .selected_peer
            .clone()
            .filter(|id| self.people.contains_key(id))
        else {
            let t = ui.theme();
            ui.container(pane_style(&t).w_fill()).children(|ui| {
                ui.empty(self.l10n.display("chats-none-selected"))
                    .icon(cpui::IconName::MessageSquare)
                    .description(self.l10n.display("chats-none-selected-body"));
            });
            return;
        };
        let show_detail = self.detail_open && ui.available_width() >= 720.0;
        if !show_detail
            && (self.profile_worlds_for.is_some()
                || self.profile_worlds_loading
                || !self.profile_worlds.is_empty())
        {
            self.clear_profile_worlds();
        }
        self.ensure_person_avatar_by_id(&peer);
        self.handle_dropped_media(ui, &peer);
        let t = ui.theme();
        ui.row().fill().gap(6).children(|ui| {
            ui.container(pane_style(&t).w_fill().min_w(0))
                .children(|ui| {
                    self.render_chat_header(ui, &peer);
                    if self.chat_search_open {
                        ui.separator();
                        self.render_chat_search_bar(ui);
                    }
                    ui.separator();
                    self.render_messages(ui, &peer);
                    self.render_composer(ui);
                });
            if show_detail {
                let person = self.people.get(&peer).cloned();
                ui.container(pane_style(&t).w(300)).children(|ui| {
                    ui.scroll().fill().children(|ui| {
                        if let Some(person) = &person {
                            self.render_person_panel(ui, person.as_ref(), false);
                        }
                    });
                });
            }
        });
        if ui.files_hovering() && self.image_preview.is_none() {
            self.render_drop_overlay(ui);
        }
    }

    fn handle_dropped_media(&mut self, ui: &mut Ui<'_>, peer: &str) {
        if self.image_preview.is_some() {
            return;
        }
        let dropped = ui.dropped_files();
        if dropped.is_empty() {
            return;
        }
        // The upload pipeline carries one attachment at a time, so take the
        // first dropped file that matches the attachment picker's rules.
        let Some(path) = dropped
            .iter()
            .find(|path| is_supported_media_path(path))
            .cloned()
        else {
            return;
        };
        self.on_ui_event(UiEvent::MediaPicked {
            peer_id: peer.to_string(),
            path,
        });
    }

    fn render_drop_overlay(&self, ui: &mut Ui<'_>) {
        let t = ui.theme();
        ui.overlay(Place::Fill).children(|ui| {
            ui.container(
                Style::row()
                    .fill()
                    .justify_center()
                    .items_center()
                    .bg(t.accent.alpha(0.06)),
            )
            .children(|ui| {
                ui.container(
                    Style::row()
                        .p(14)
                        .px(20)
                        .gap(8)
                        .items_center()
                        .rounded(12.0)
                        .bg(t.surface)
                        .border(1, t.accent)
                        .border_dashed(),
                )
                .children(|ui| {
                    crate::ui::widgets::icon(ui, "paperclip", 16.0, t.accent);
                    ui.text(self.l10n.display("chats-drop-hint"))
                        .text_size(theme::FS_SMALL)
                        .font_medium()
                        .text_color(t.foreground);
                });
            });
        });
    }

    fn render_chat_header(&mut self, ui: &mut Ui<'_>, peer: &str) {
        self.ensure_person_avatar_by_id(peer);
        let (status, pinned, display_name, presence_color) = match self.people.get(peer) {
            Some(person) => (
                plain_text(&person.status_line(&self.l10n)),
                person.meta.pinned,
                plain_text(&person.display_name),
                theme::presence_color(person.presence.as_ref()),
            ),
            None => (
                String::new(),
                false,
                String::new(),
                theme::presence_color(None),
            ),
        };
        let detail_open = self.detail_open;

        ui.row()
            .w_fill()
            .min_h(64)
            .px(16)
            .gap(10)
            .items_center()
            .children(|ui| {
                if let Some(person) = self.people.get(peer) {
                    let avatar =
                        crate::ui::widgets::avatar_cache(ui, &self.avatars, person, 36.0, true);
                    let username = person.username.clone();
                    avatar_hover_card(
                        ui,
                        &avatar,
                        &display_name,
                        &username,
                        &status,
                        presence_color,
                    );
                }
                ui.column().w_fill().min_w(0).gap(1).children(|ui| {
                    ui.row().w_fill().gap(6).items_center().children(|ui| {
                        ui.text(display_name)
                            .text_size(15.0)
                            .font_semibold()
                            .truncate();
                        if self.demo {
                            ui.badge(self.l10n.display("status-demo"));
                        }
                    });
                    ui.row()
                        .w_fill()
                        .min_w(0)
                        .gap(5)
                        .items_center()
                        .children(|ui| {
                            ui.container(
                                Style::default().w(6).h(6).rounded(999.0).bg(presence_color),
                            );
                            ui.text(status).text_sm().muted().truncate();
                        });
                });
                if icon_button(
                    ui,
                    "pin",
                    self.l10n
                        .display(if pinned { "common-unpin" } else { "common-pin" }),
                ) {
                    self.toggle_pin(peer);
                }
                if icon_button(ui, "panel", self.l10n.display("contacts-details")) {
                    self.detail_open = !detail_open;
                    if !self.detail_open {
                        self.clear_profile_worlds();
                    }
                }
            });
    }

    fn render_messages(&mut self, ui: &mut Ui<'_>, peer: &str) {
        let thread = self.thread_messages.clone();
        let me = self.me_id.clone();
        self.ensure_person_avatar_by_id(peer);

        if thread.messages.is_empty() {
            let name = self
                .people
                .get(peer)
                .map(|person| plain_text(&person.display_name))
                .unwrap_or_default();
            ui.empty(
                self.l10n
                    .display_with("chats-no-messages", &[("name", name.as_str())]),
            )
            .icon(cpui::IconName::MessageSquare)
            .description(self.l10n.display("chats-send-first"));
            return;
        }

        let last_outgoing = thread.messages.iter().rposition(|m| m.is_outgoing(&me));
        let pane = self.chat_pane_width(ui);
        let len = thread.messages.len();
        let active_match = if self.chat_search_open {
            self.chat_search_matches
                .get(self.chat_search_index)
                .copied()
        } else {
            None
        };
        ui.row()
            .w_fill()
            .h_fill()
            .min_h(0)
            .justify_center()
            .px(16)
            .children(|ui| {
                ui.column()
                    .w_fill()
                    .max_w(820)
                    .h_fill()
                    .min_h(0)
                    .children(|ui| {
                        let list = ui
                            .list(len)
                            .estimated_row_height(72)
                            .fill()
                            .stick_to_end()
                            .scrollbar(Scrollbar::Auto)
                            .scrollbar_gutter()
                            .row_key(|index| thread.messages[index].id.clone())
                            .show(|ui, index| {
                                let message = &thread.messages[index];
                                let payload = thread.payload(index);
                                let outgoing = message.is_outgoing(&me);
                                let previous = index.checked_sub(1).map(|i| &thread.messages[i]);
                                let day = format::day_key(message.sent_at);
                                let prev_day = previous.map(|prev| format::day_key(prev.sent_at));
                                let grouped = previous.is_some_and(|prev| {
                                    prev.sender_id == message.sender_id
                                        && (message.sent_at - prev.sent_at).num_seconds().abs()
                                            < 300
                                        && prev_day == Some(day)
                                });
                                let new_day = prev_day != Some(day);
                                ui.column().w_fill().children(|ui| {
                                    if new_day {
                                        let label = format::day_label(message.sent_at, &self.l10n);
                                        day_divider(ui, &label);
                                    }
                                    self.render_message_ui(
                                        ui,
                                        message,
                                        payload,
                                        peer,
                                        outgoing,
                                        grouped,
                                        Some(index) == last_outgoing,
                                        active_match == Some(index),
                                        pane,
                                    );
                                });
                            });
                        if let Some(target) = self.chat_search_scroll_to.take() {
                            ui.scroll_to_row(&list, target);
                        }
                    });
            });
    }

    fn render_chat_search_bar(&mut self, ui: &mut Ui<'_>) {
        if ui.take_key(Key::Escape) {
            self.close_chat_search();
            return;
        }
        let mut query_changed = false;
        let mut submitted = false;
        let mut input_response = None;
        ui.row()
            .w_fill()
            .px(16)
            .py(8)
            .gap(6)
            .items_center()
            .children(|ui| {
                let muted = ui.theme().muted_foreground;
                crate::ui::widgets::icon(ui, "search", 14.0, muted);
                let response = ui
                    .text_input(&mut self.chat_search_query)
                    .placeholder(self.l10n.display("chat-search-placeholder"))
                    .aria_label(self.l10n.display("chat-search-placeholder"))
                    .reject_multiline_paste()
                    .w_fill()
                    .response();
                query_changed = response.changed();
                submitted = response.submitted();
                input_response = Some(response);
            });
        if let Some(response) = &input_response
            && self.chat_search_focus
        {
            ui.focus(response);
            self.chat_search_focus = false;
        }
        let query = self.chat_search_query.trim().to_lowercase();
        if query_changed || query != self.chat_search_applied {
            self.chat_search_applied = query.clone();
            self.chat_search_matches.clear();
            if !query.is_empty() {
                let thread = self.thread_messages.clone();
                for (index, message) in thread.messages.iter().enumerate() {
                    let text = message_copy_text(message, thread.payload(index), &self.l10n)
                        .to_lowercase();
                    if text.contains(&query) {
                        self.chat_search_matches.push(index);
                    }
                }
            }
            self.chat_search_index = self.chat_search_matches.len().saturating_sub(1);
            self.chat_search_scroll_to = self.chat_search_matches.last().copied();
        }
        let total = self.chat_search_matches.len();
        let count_label = if query.is_empty() {
            String::new()
        } else if total == 0 {
            self.l10n.text("chat-search-no-results")
        } else {
            format!("{} / {total}", self.chat_search_index.min(total - 1) + 1)
        };
        let mut prev_clicked = false;
        let mut next_clicked = false;
        ui.row()
            .w_fill()
            .px(16)
            .pb(8)
            .gap(6)
            .items_center()
            .children(|ui| {
                if !count_label.is_empty() {
                    ui.text(count_label.clone())
                        .text_size(11.0)
                        .muted()
                        .tabular_nums(true);
                }
                ui.spacer();
                if ui
                    .button(self.l10n.display("chat-search-prev"))
                    .ghost()
                    .small()
                    .icon(crate::ui::widgets::map_icon("chevron-up"))
                    .icon_only()
                    .tooltip(self.l10n.display("chat-search-prev"))
                    .disabled(total == 0)
                    .clicked()
                {
                    prev_clicked = true;
                }
                if ui
                    .button(self.l10n.display("chat-search-next"))
                    .ghost()
                    .small()
                    .icon(crate::ui::widgets::map_icon("chevron-down"))
                    .icon_only()
                    .tooltip(self.l10n.display("chat-search-next"))
                    .disabled(total == 0)
                    .clicked()
                {
                    next_clicked = true;
                }
                if ui
                    .button(self.l10n.display("chat-search-close"))
                    .ghost()
                    .small()
                    .icon(crate::ui::widgets::map_icon("x"))
                    .icon_only()
                    .tooltip(self.l10n.display("chat-search-close"))
                    .clicked()
                {
                    self.close_chat_search();
                }
            });
        let mut step = 0i32;
        if submitted {
            step = if ui.input().shift { -1 } else { 1 };
        }
        if prev_clicked {
            step = -1;
        }
        if next_clicked {
            step = 1;
        }
        if step != 0 && total > 0 {
            let current = self.chat_search_index.min(total - 1) as i32;
            let next = (current + step).rem_euclid(total as i32) as usize;
            self.chat_search_index = next;
            self.chat_search_scroll_to = self.chat_search_matches.get(next).copied();
        }
    }

    fn chat_pane_width(&self, ui: &mut Ui<'_>) -> f32 {
        let (window_w, _) = ui.window_size();
        let sidebar = if self.sidebar_expanded { 220.0 } else { 52.0 };
        // Shell margins, sidebar, gap, borders and the resizable conversation list
        // with its 6px divider strip.
        let estimated =
            (window_w - 14.0 - sidebar - 6.0 - 2.0 - self.split_list_width - 6.0).max(120.0);
        ui.available_width().min(estimated)
    }

    #[allow(clippy::too_many_arguments)]
    fn render_message_ui(
        &mut self,
        ui: &mut Ui<'_>,
        message: &StoredMessage,
        payload: &MessagePayload,
        peer: &str,
        outgoing: bool,
        grouped: bool,
        show_receipt: bool,
        highlighted: bool,
        pane: f32,
    ) {
        let t = ui.theme();
        ui.row()
            .w_fill()
            .gap(MESSAGE_ROW_GAP)
            .mt(if grouped { 4 } else { 12 })
            .children(|ui| {
                if outgoing {
                    ui.spacer();
                } else if grouped {
                    ui.container(Style::default().w(28).h(1));
                } else if let Some(person) = self.people.get(peer) {
                    crate::ui::widgets::avatar_cache(ui, &self.avatars, person, 28.0, false);
                }
                let card_bg = t.surface;
                let card_border = if highlighted { t.accent } else { t.border };
                let action_button = t.control_height_sm;
                let action_rail = action_button * MESSAGE_ACTION_SLOTS;
                let action_reserve = action_rail + MESSAGE_ROW_GAP;
                let max_col = if outgoing {
                    (pane - 8.0 - action_reserve).clamp(160.0, 560.0)
                } else {
                    (pane - 41.0 - action_reserve).clamp(160.0, 560.0)
                };
                let header_offset = if outgoing { action_reserve } else { 0.0 };
                let mut column = Style::column().max_w(max_col + action_reserve).gap(3);
                if outgoing {
                    column = column.items_end();
                }
                let show_delivery =
                    outgoing && (show_receipt || message.delivery != Delivery::Sent);
                ui.container(column).children(|ui| {
                    if !grouped {
                        ui.row()
                            .gap(6)
                            .items_center()
                            .mr(header_offset)
                            .text_size(10.5)
                            .muted()
                            .children(|ui| {
                                if !outgoing {
                                    let name = self
                                        .people
                                        .get(peer)
                                        .map(|person| plain_text(&person.display_name))
                                        .unwrap_or_default();
                                    ui.text(name).text_size(10.5).muted();
                                }
                                ui.text(format::clock(message.sent_at))
                                    .text_size(10.5)
                                    .muted()
                                    .tabular_nums(true);
                            });
                    }
                    ui.row().gap(MESSAGE_ROW_GAP).items_end().children(|ui| {
                        let mut bubble_column = Style::column().max_w(max_col);
                        if outgoing {
                            bubble_column = bubble_column.items_end();
                        }
                        let mut rtf_response = None;
                        let (_, bubble_box) =
                            ui.container(bubble_column)
                                .children_with_response(|ui| match message.kind() {
                                    MessageKind::Text => {
                                        let bg = if outgoing { t.muted } else { card_bg };
                                        ui.container(
                                            Style::column()
                                                .p(9)
                                                .px(12)
                                                .rounded(MESSAGE_CARD_RADIUS)
                                                .bg(bg)
                                                .border(1, card_border),
                                        )
                                        .children(|ui| {
                                            rtf_response = Some(rtf_label(
                                                ui,
                                                &message.body,
                                                RtfOptions::new(13.2, 19.5, theme::TEXT)
                                                    .message()
                                                    .selectable(true),
                                            ));
                                        });
                                    }
                                    MessageKind::Invite => {
                                        self.render_invite_bubble(
                                            ui,
                                            &message.body,
                                            payload,
                                            card_bg,
                                            card_border,
                                            max_col,
                                        );
                                    }
                                    MessageKind::Sound => {
                                        self.render_sound_bubble(
                                            ui,
                                            message,
                                            payload,
                                            card_bg,
                                            card_border,
                                            max_col,
                                        );
                                    }
                                    MessageKind::Object => {
                                        self.render_object_bubble(
                                            ui,
                                            message,
                                            payload,
                                            card_bg,
                                            card_border,
                                            max_col,
                                        );
                                    }
                                    MessageKind::InviteRequest => {
                                        meta_bubble(
                                            ui,
                                            "user-plus",
                                            self.l10n.display("message-join"),
                                            card_bg,
                                            card_border,
                                        );
                                    }
                                    MessageKind::Credit => {
                                        meta_bubble(
                                            ui,
                                            "check",
                                            self.l10n.display("message-credit"),
                                            card_bg,
                                            card_border,
                                        );
                                    }
                                    MessageKind::Other => {
                                        meta_bubble(
                                            ui,
                                            "alert",
                                            self.l10n.display("message-unsupported"),
                                            card_bg,
                                            card_border,
                                        );
                                    }
                                });

                        let copy_text = message_copy_text(message, payload, &self.l10n);
                        let mut menu_copy = false;
                        let mut menu_reply = false;
                        let menu_target = rtf_response.unwrap_or(bubble_box);
                        ui.context_menu(&menu_target).children(|ui| {
                            if !copy_text.is_empty()
                                && ui.menu_item(self.l10n.display("message-copy")).clicked()
                            {
                                menu_copy = true;
                            }
                            if ui.menu_item(self.l10n.display("message-reply")).clicked() {
                                menu_reply = true;
                            }
                        });
                        if menu_copy {
                            self.copy_to_clipboard(copy_text.clone());
                        }
                        if menu_reply {
                            self.start_reply_to(message, payload);
                        }

                        // The rail shares the bubble's row so its bottom edge
                        // lines up with the message card's bottom edge. Hovering
                        // anywhere in that row (bubble plus action rail) keeps
                        // the buttons visible while the pointer moves onto them.
                        let show_actions =
                            pointer_over_message(ui.pointer(), bubble_box.rect(), action_reserve);
                        ui.container(Style::row().w(action_rail).h(action_button).items_center())
                            .children(|ui| {
                                if show_actions {
                                    if matches!(message.kind(), MessageKind::Object) {
                                        if let MessagePayload::Object(Some(object)) = payload {
                                            if ui
                                                .button(self.l10n.display("inventory-download"))
                                                .ghost()
                                                .small()
                                                .icon(crate::ui::widgets::map_icon("download"))
                                                .icon_only()
                                                .tooltip(self.l10n.display("inventory-download"))
                                                .clicked()
                                            {
                                                self.download_object_to_downloads(object);
                                            }
                                        }
                                    } else if !copy_text.is_empty() {
                                        ui.copy_button(copy_text.clone())
                                            .small()
                                            .aria_label(self.l10n.display("message-copy"));
                                    }
                                    if crate::ui::widgets::icon_button_small(
                                        ui,
                                        "quote",
                                        self.l10n.display("message-reply"),
                                    ) {
                                        self.start_reply_to(message, payload);
                                    }
                                }
                            });
                    });
                    if show_delivery {
                        let read = message.delivery == Delivery::Sent && message.read_at.is_some();
                        let (label_key, color) = match message.delivery {
                            Delivery::Pending => ("message-sending", t.muted_foreground),
                            Delivery::Failed => ("message-failed", t.danger),
                            Delivery::Sent if read => ("message-read", t.accent),
                            Delivery::Sent => ("message-sent", t.muted_foreground),
                        };
                        ui.row()
                            .gap(4)
                            .mr(header_offset)
                            .items_center()
                            .children(|ui| {
                                ui.text(self.l10n.display(label_key))
                                    .text_size(10.5)
                                    .text_color(color);
                                if message.delivery == Delivery::Failed {
                                    if ui
                                        .button(self.l10n.display("common-retry"))
                                        .link()
                                        .small()
                                        .clicked()
                                    {
                                        self.retry_message(&message.id);
                                    }
                                }
                            });
                    }
                });
            });
    }

    pub(crate) fn open_image_preview(
        &mut self,
        url: String,
        title: String,
        source_url: Option<String>,
        original_url: Option<String>,
        download_url: Option<String>,
        download_name: String,
    ) {
        let original_state = if original_url.as_deref() == Some(url.as_str()) {
            crate::state::OriginalImageState::Ready
        } else {
            crate::state::OriginalImageState::Idle
        };
        self.image_preview = Some(ImagePreview {
            url,
            title,
            source_url,
            original_url,
            download_url,
            download_name,
            original_state,
            original_request: None,
            zoom: 1.0,
            pan: (0.0, 0.0),
            clear_focus: true,
        });
    }

    pub(crate) fn render_image_preview(&mut self, ui: &mut Ui<'_>) {
        let Some(mut preview) = self.image_preview.take() else {
            return;
        };
        if ui.take_key(Key::Escape) {
            return;
        }
        let focus_stage = preview.clear_focus;
        if focus_stage {
            ui.clear_focus();
            preview.clear_focus = false;
        }

        self.ensure_asset_image(&preview.url, crate::media::AssetVariant::Preview);
        // Keep the already decoded card image visible until the high-resolution
        // preview decode arrives, so opening the viewer never flashes empty.
        let bitmap = self
            .asset_image(&preview.url, crate::media::AssetVariant::Preview)
            .or_else(|| self.asset_image(&preview.url, crate::media::AssetVariant::Original));
        let failed = bitmap.is_none() && self.asset_image_failed.contains(&preview.url);
        let dims = bitmap
            .as_ref()
            .map(Bitmap::size)
            .or_else(|| self.asset_image_dims(&preview.url));
        let (window_w, window_h) = ui.window_size();
        let area_w = (window_w - 2.0 * IMAGE_PREVIEW_MARGIN).max(1.0);
        let area_h = (window_h - IMAGE_PREVIEW_TOP - IMAGE_PREVIEW_MARGIN).max(1.0);
        let center = (window_w / 2.0, IMAGE_PREVIEW_TOP + area_h / 2.0);
        let pointer = ui.pointer();
        let scale = ui.scale_factor();
        let base = dims.map(|(image_width, image_height)| {
            let image_width = image_width.max(1) as f32;
            let image_height = image_height.max(1) as f32;
            let fit = (area_w / image_width).min(area_h / image_height).min(1.0);
            (image_width * fit, image_height * fit)
        });
        let typed = ui.input().text.clone();
        let scroll = ui.input().scroll;
        let input_down = ui.input().down;
        let input_pressed = ui.input().pressed;
        let shown_title = if preview.title.trim().is_empty() {
            self.l10n.text("message-item")
        } else {
            preview.title.clone()
        };
        let stage_label = if shown_title.trim().is_empty() {
            self.l10n.text("image-preview-stage")
        } else {
            shown_title.clone()
        };
        let scrim = ui.theme().scrim.alpha(0.86);
        let mut close = false;
        let mut pointer_inside_image = false;
        let mut dragging_now = false;
        let mut background_clicked = false;

        ui.overlay(Place::Fill).children(|ui| {
            let (_, stage) = ui
                .container(Style::column().fill().bg(scrim).overflow_hidden())
                .children_with_response(|ui| {
                    // A focusable full-stage surface takes pinch zoom and keys, and
                    // gives assistive technology a named region for the viewer.
                    let area = ui
                        .custom_area(0, Sizing::FILL, Sizing::FILL)
                        .keys(&[Key::Escape])
                        .aria_role(cpui::accesskit::Role::Group)
                        .aria_label(stage_label.as_str())
                        .aria_description(self.l10n.display("image-preview-keys"))
                        .response();
                    if focus_stage {
                        ui.focus(&area);
                    }
                    let pinch = ui.pinch_on(&area);
                    let mut display_rect: Option<(f32, f32, f32, f32)> = None;
                    if let Some((base_w, base_h)) = base {
                        // Plain wheel zooms around the pointer; the overlay blocks the page's
                        // own scroll area, so this is the only consumer of the wheel here.
                        if scroll != 0.0 {
                            let factor = (-scroll / IMAGE_PREVIEW_WHEEL_ZOOM).exp();
                            let anchor = pointer.unwrap_or(center);
                            apply_preview_zoom(&mut preview, factor, anchor, center);
                        }
                        if let Some(pinch) = pinch {
                            let rect = area.rect();
                            let anchor = (rect.x + pinch.center.0, rect.y + pinch.center.1);
                            apply_preview_zoom(&mut preview, pinch.factor, anchor, center);
                        }
                        for ch in typed.chars() {
                            match ch {
                                '+' | '=' => apply_preview_zoom(
                                    &mut preview,
                                    IMAGE_PREVIEW_STEP_ZOOM,
                                    center,
                                    center,
                                ),
                                '-' | '_' => apply_preview_zoom(
                                    &mut preview,
                                    1.0 / IMAGE_PREVIEW_STEP_ZOOM,
                                    center,
                                    center,
                                ),
                                '0' => reset_preview_zoom(&mut preview),
                                _ => {}
                            }
                        }

                        // Left-button drag pans the zoomed image; the transient drag state
                        // lives in CPUI locals and drops with the viewer.
                        let drag =
                            ui.local_mut("preview-drag", PreviewDragState::default, |drag| {
                                if drag.dragging {
                                    if input_down {
                                        if let (Some(current), Some(last)) =
                                            (pointer, drag.last_pointer)
                                        {
                                            preview.pan.0 += current.0 - last.0;
                                            preview.pan.1 += current.1 - last.1;
                                        }
                                        drag.last_pointer = pointer;
                                    } else {
                                        drag.dragging = false;
                                        drag.last_pointer = None;
                                    }
                                } else if input_pressed
                                    && pointer.is_some_and(|(_, y)| y >= IMAGE_PREVIEW_TOP)
                                {
                                    drag.dragging = true;
                                    drag.last_pointer = pointer;
                                }
                                *drag
                            });
                        dragging_now = drag.dragging;

                        let width = snap_physical_size(base_w * preview.zoom, scale);
                        let height = snap_physical_size(base_h * preview.zoom, scale);
                        let max_pan_x = ((width - area_w) / 2.0).max(0.0);
                        let max_pan_y = ((height - area_h) / 2.0).max(0.0);
                        preview.pan.0 = preview.pan.0.clamp(-max_pan_x, max_pan_x);
                        preview.pan.1 = preview.pan.1.clamp(-max_pan_y, max_pan_y);
                        let image_left =
                            snap_physical(center.0 + preview.pan.0 - width / 2.0, scale);
                        let image_top =
                            snap_physical(center.1 + preview.pan.1 - height / 2.0, scale);
                        display_rect = Some((image_left, image_top, width, height));
                        pointer_inside_image = pointer.is_some_and(|(x, y)| {
                            x >= image_left
                                && x <= image_left + width
                                && y >= image_top
                                && y <= image_top + height
                        });
                    }
                    background_clicked = area.clicked();
                    match (&bitmap, display_rect) {
                        (Some(image), Some((image_left, image_top, width, height))) => {
                            ui.container(
                                Style::default()
                                    .absolute()
                                    .left(image_left)
                                    .top(image_top)
                                    .w(width)
                                    .h(height),
                            )
                            .children(|ui| {
                                ui.image(image).size(width, height).alt(shown_title.clone());
                            });
                        }
                        (None, _) if failed => {
                            ui.container(Style::row().fill().justify_center().items_center())
                                .children(|ui| {
                                    let color = ui.theme().foreground;
                                    ui.text(self.l10n.display("image-unavailable"))
                                        .text_color(color)
                                        .text_sm();
                                });
                        }
                        _ => {
                            ui.container(Style::row().fill().justify_center().items_center())
                                .children(|ui| {
                                    ui.spinner().size(24);
                                });
                        }
                    }
                });
            ui.grab(&stage);
            if stage.hovered() {
                ui.set_cursor(if dragging_now {
                    CursorIcon::Grabbing
                } else if pointer_inside_image {
                    CursorIcon::Grab
                } else {
                    CursorIcon::Default
                });
            }
            if (stage.clicked() || background_clicked) && pointer.is_some() && !pointer_inside_image
            {
                close = true;
            }
            let t = ui.theme();
            let status_key = match preview.original_state {
                OriginalImageState::Loading => Some("image-original-loading"),
                OriginalImageState::NotImage => Some("image-not-image"),
                OriginalImageState::Failed => Some("image-original-failed"),
                _ => None,
            };
            if let Some(status_key) = status_key {
                ui.container(
                    Style::row()
                        .absolute()
                        .left(12.0)
                        .top(12.0)
                        .p(6)
                        .px(10)
                        .items_center()
                        .rounded(10.0)
                        .bg(t.surface)
                        .border(1, t.border),
                )
                .children(|ui| {
                    ui.text(self.l10n.display(status_key))
                        .text_size(12.5)
                        .font_medium();
                });
            }
            let mut zoom_changed = false;
            let (_, _) = ui
                .container(
                    Style::row()
                        .absolute()
                        .right(12.0)
                        .top(12.0)
                        .max_w((window_w - 24.0).max(120.0).min(420.0))
                        .p(6)
                        .px(10)
                        .gap(8)
                        .items_center()
                        .rounded(10.0)
                        .bg(t.surface)
                        .border(1, t.border),
                )
                .children_with_response(|ui| {
                    ui.text(shown_title.clone())
                        .text_size(12.5)
                        .font_medium()
                        .truncate();
                    ui.text(format_args!("{}%", (preview.zoom * 100.0).round() as i32))
                        .text_size(11.0)
                        .muted()
                        .tabular_nums(true);
                    if ui
                        .button(self.l10n.display("image-zoom-out"))
                        .ghost()
                        .small()
                        .icon(crate::ui::widgets::map_icon("minus"))
                        .icon_only()
                        .tooltip(self.l10n.display("image-zoom-out"))
                        .repeat_on_hold()
                        .clicked()
                    {
                        apply_preview_zoom(
                            &mut preview,
                            1.0 / IMAGE_PREVIEW_STEP_ZOOM,
                            center,
                            center,
                        );
                        zoom_changed = true;
                    }
                    if ui
                        .button(self.l10n.display("image-zoom-in"))
                        .ghost()
                        .small()
                        .icon(crate::ui::widgets::map_icon("plus"))
                        .icon_only()
                        .tooltip(self.l10n.display("image-zoom-in"))
                        .repeat_on_hold()
                        .clicked()
                    {
                        apply_preview_zoom(&mut preview, IMAGE_PREVIEW_STEP_ZOOM, center, center);
                        zoom_changed = true;
                    }
                    let original_disabled = matches!(
                        preview.original_state,
                        OriginalImageState::Loading | OriginalImageState::Ready
                    );
                    if ui
                        .button(self.l10n.display("image-original"))
                        .ghost()
                        .small()
                        .icon(crate::ui::widgets::map_icon("image"))
                        .icon_only()
                        .tooltip(self.l10n.display("image-original"))
                        .disabled(original_disabled)
                        .clicked()
                    {
                        self.start_preview_original(&mut preview);
                    }
                    if ui
                        .button(self.l10n.display("image-copy"))
                        .ghost()
                        .small()
                        .icon(crate::ui::widgets::map_icon("copy"))
                        .icon_only()
                        .tooltip(self.l10n.display("image-copy"))
                        .disabled(bitmap.is_none())
                        .clicked()
                        && let Some(image) = bitmap.as_ref()
                        && let Some(clipboard) = cpui::ClipboardImage::from_bitmap(image)
                    {
                        ui.copy_image(clipboard);
                    }
                    let save_available = bitmap.is_some()
                        || preview.source_url.is_some()
                        || preview.original_url.is_some()
                        || preview.download_url.is_some();
                    if ui
                        .button(self.l10n.display("image-save"))
                        .ghost()
                        .small()
                        .icon(crate::ui::widgets::map_icon("download"))
                        .icon_only()
                        .tooltip(self.l10n.display("image-save"))
                        .disabled(!save_available)
                        .clicked()
                        && !self.save_preview_original(&preview, &shown_title)
                        && let Some(image) = bitmap.as_ref()
                    {
                        self.save_preview_image(image, &shown_title);
                    }
                    if ui
                        .button(self.l10n.display("window-close"))
                        .ghost()
                        .small()
                        .icon(crate::ui::widgets::map_icon("x"))
                        .icon_only()
                        .tooltip(self.l10n.display("window-close"))
                        .clicked()
                    {
                        close = true;
                    }
                });
            if zoom_changed {
                if let Some((base_w, base_h)) = base {
                    let width = snap_physical_size(base_w * preview.zoom, scale);
                    let height = snap_physical_size(base_h * preview.zoom, scale);
                    let max_pan_x = ((width - area_w) / 2.0).max(0.0);
                    let max_pan_y = ((height - area_h) / 2.0).max(0.0);
                    preview.pan.0 = preview.pan.0.clamp(-max_pan_x, max_pan_x);
                    preview.pan.1 = preview.pan.1.clamp(-max_pan_y, max_pan_y);
                }
                ui.request_repaint();
            }
        });

        if !close {
            self.image_preview = Some(preview);
        }
    }

    fn save_preview_image(&mut self, bitmap: &Bitmap, title: &str) {
        let dir = self.prefs.image_save_dir();
        if let Err(error) = std::fs::create_dir_all(&dir) {
            let error = error.to_string();
            let text = self
                .l10n
                .text_with("image-save-failed", &[("error", error.as_str())]);
            self.notify_error(text);
            return;
        }
        let path = unique_png_path(&dir, title);
        let (width, height) = bitmap.size();
        let Some(image) = image::RgbaImage::from_raw(width, height, bitmap.rgba().to_vec()) else {
            self.notify_error(self.l10n.text("image-save-failed-invalid"));
            return;
        };
        match image.save_with_format(&path, image::ImageFormat::Png) {
            Ok(()) => {
                let path = path.display().to_string();
                let text = self
                    .l10n
                    .text_with("image-saved", &[("path", path.as_str())]);
                self.notify_info(text);
            }
            Err(error) => {
                let error = error.to_string();
                let text = self
                    .l10n
                    .text_with("image-save-failed", &[("error", error.as_str())]);
                self.notify_error(text);
            }
        }
    }

    fn render_invite_bubble(
        &mut self,
        ui: &mut Ui<'_>,
        body: &str,
        payload: &MessagePayload,
        bg: cpui::Color,
        border: cpui::Color,
        max_w: f32,
    ) {
        let MessagePayload::Invite(Some(invite)) = payload else {
            ui.container(
                Style::column()
                    .p(10)
                    .rounded(MESSAGE_CARD_RADIUS)
                    .bg(bg)
                    .border(1, border),
            )
            .children(|ui| {
                rtf_label(
                    ui,
                    body,
                    RtfOptions::new(13.2, 19.5, theme::TEXT)
                        .message()
                        .selectable(true),
                );
            });
            return;
        };
        let name = match invite.name.as_deref() {
            Some(name) => Cow::Borrowed(name),
            None => Cow::Owned(self.l10n.text("message-session-invite")),
        };
        let description = invite.description.as_deref().unwrap_or("");
        let meta = invite.meta.as_str();
        let url = invite.url.as_deref();
        ui.container(
            Style::column()
                .max_w(max_w.min(326.0))
                .p(12)
                .gap(8)
                .rounded(MESSAGE_CARD_RADIUS)
                .bg(bg)
                .border(1, border),
        )
        .children(|ui| {
            let accent = ui.theme().accent;
            ui.row()
                .gap(6)
                .items_center()
                .text_color(accent)
                .children(|ui| {
                    crate::ui::widgets::icon(ui, "world", 12.0, accent);
                    ui.text(self.l10n.display("message-session-invite-label"))
                        .text_color(accent)
                        .text_size(10.5);
                });
            rtf_label(
                ui,
                name.as_ref(),
                RtfOptions::new(13.5, 19.0, theme::TEXT).weight(FontWeight::SEMIBOLD),
            );
            if !description.is_empty() {
                rtf_label(
                    ui,
                    description,
                    RtfOptions::new(theme::FS_SMALL, 18.0, theme::TEXT_DIM).emphasis(),
                );
            }
            if !meta.is_empty() {
                ui.text(meta).text_size(10.5).muted();
            }
            if let Some(url) = url
                && !url.is_empty()
                && ui
                    .button(self.l10n.display("message-copy-session-link"))
                    .link()
                    .small()
                    .clicked()
            {
                self.copy_to_clipboard(url.to_string());
            }
        });
    }

    fn render_sound_bubble(
        &mut self,
        ui: &mut Ui<'_>,
        message: &StoredMessage,
        payload: &MessagePayload,
        bg: cpui::Color,
        border: cpui::Color,
        max_w: f32,
    ) {
        let fallback;
        let title_name = match payload {
            MessagePayload::Sound(Some(name)) => Some(name.as_str()),
            MessagePayload::Sound(None) => None,
            _ => {
                fallback = parse_record(&message.body).map(|record| record.name);
                fallback.as_deref()
            }
        };
        let title = title_name
            .filter(|name| !name.trim().is_empty())
            .map(Cow::Borrowed)
            .unwrap_or_else(|| Cow::Owned(self.l10n.text("message-voice")));
        let playing = self.audio.playing.as_deref() == Some(message.id.as_str());
        let loading = self.audio.loading.as_deref() == Some(message.id.as_str());
        let paused = playing && self.audio.paused;
        let duration = playing.then_some(self.audio.duration).flatten();
        let error = if self.audio.error_id.as_deref() == Some(message.id.as_str()) {
            self.audio.error.clone()
        } else {
            None
        };
        ui.container(
            Style::row()
                .max_w(max_w)
                .gap(10)
                .p(8)
                .items_center()
                .rounded(MESSAGE_CARD_RADIUS)
                .bg(bg)
                .border(1, border),
        )
        .children(|ui| {
            let label = if loading {
                "refresh"
            } else if playing && !paused {
                "pause"
            } else {
                "play"
            };
            if ui
                .button(label)
                .ghost()
                .small()
                .icon(crate::ui::widgets::map_icon(label))
                .disabled(loading)
                .clicked()
            {
                self.toggle_audio_message(&message.id, &message.body);
            }
            let wave_color = if playing {
                ui.theme().accent
            } else {
                ui.theme().muted_foreground.alpha(0.55)
            };
            ui.row().gap(2).items_center().children(|ui| {
                for height in [6.0, 10.0, 15.0, 9.0, 13.0, 7.0, 11.0, 5.0] {
                    ui.container(Style::default().w(2).h(height).rounded(1.0).bg(wave_color));
                }
            });
            ui.column().gap(1).children(|ui| {
                ui.text(title).text_size(theme::FS_SMALL).font_medium();
                let detail = match duration {
                    Some(duration) => {
                        let total = duration.as_secs();
                        format!("{:02}:{:02}", total / 60, total % 60)
                    }
                    None if loading => self.l10n.text("message-audio-loading"),
                    None => self.l10n.text("message-voice"),
                };
                ui.text(detail).text_size(10.5).muted().tabular_nums(true);
            });
            if let Some(error) = error {
                let red = ui.theme().danger;
                ui.text(error).text_size(10.5).text_color(red);
            }
        });
    }

    fn render_object_bubble(
        &mut self,
        ui: &mut Ui<'_>,
        message: &StoredMessage,
        payload: &MessagePayload,
        bg: cpui::Color,
        border: cpui::Color,
        max_w: f32,
    ) {
        let fallback;
        let object = match payload {
            MessagePayload::Object(Some(payload)) => payload,
            MessagePayload::Object(None) => {
                meta_bubble(ui, "package", self.l10n.display("message-item"), bg, border);
                return;
            }
            _ => match parse_record(&message.body) {
                Some(parsed) => {
                    fallback = crate::state::ObjectPayload::from_record(parsed);
                    &fallback
                }
                None => {
                    meta_bubble(ui, "package", self.l10n.display("message-item"), bg, border);
                    return;
                }
            },
        };
        let title = object.name.as_str();
        let kind = crate::views::inventory::record_type_label(&self.l10n, object.kind);
        let size = if object.size_bytes == 0 {
            "—".to_string()
        } else {
            format::bytes(object.size_bytes)
        };
        let meta = if size == "—" {
            kind
        } else {
            format!("{kind} · {size}")
        };
        let thumbnail_url = object.preview_url.as_deref();
        if let Some(url) = thumbnail_url {
            self.ensure_asset_image(url, crate::media::AssetVariant::Original);
        }
        let image = thumbnail_url
            .and_then(|url| self.asset_image(url, crate::media::AssetVariant::Original));
        let dims = thumbnail_url.and_then(|url| self.asset_image_dims(url));
        let preview_title = {
            let plain = plain_text(title);
            if plain.trim().is_empty() {
                self.l10n.text("message-item")
            } else {
                plain
            }
        };
        let (mut display_w, mut display_h) = image_size(dims);
        if display_w > max_w {
            let scale = max_w / display_w;
            display_w = max_w;
            display_h = (display_h * scale).max(48.0);
        }
        let url = object.resrec_url.as_deref();
        ui.container(
            Style::column()
                .w(display_w)
                .rounded(MESSAGE_CARD_RADIUS)
                .bg(bg)
                .border(1, border)
                .max_h(1024.0)
                .overflow_hidden(),
        )
        .children(|ui| {
            if let Some(image) = image {
                let (_, image_hit) = ui
                    .container(
                        Style::column()
                            .w(display_w)
                            .h(display_h)
                            .bg(ui.theme().muted),
                    )
                    .hover(move |s| s.opacity(0.92))
                    .active(move |s| s.opacity(0.82))
                    .children_with_response(|ui| {
                        ui.image(&image)
                            .size(display_w, display_h)
                            .alt(preview_title.clone());
                    });
                if image_hit.hovered() {
                    ui.set_cursor(CursorIcon::ZoomIn);
                }
                if image_hit.clicked()
                    && let Some(url) = thumbnail_url
                {
                    self.open_image_preview(
                        url.to_string(),
                        preview_title.clone(),
                        object.source_url.clone(),
                        object.original_url.clone(),
                        object.download_url.clone(),
                        object.download_name.clone(),
                    );
                }
            } else {
                ui.container(
                    Style::row()
                        .w(display_w)
                        .h(76)
                        .justify_center()
                        .items_center(),
                )
                .children(|ui| {
                    crate::ui::widgets::icon(ui, "package", 36.0, ui.theme().muted_foreground);
                });
            }
            ui.column().w_fill().p(10).gap(2).children(|ui| {
                if title.trim().is_empty() {
                    ui.text(self.l10n.display("message-item")).font_medium();
                } else {
                    rtf_label(
                        ui,
                        title,
                        RtfOptions::new(theme::FS_SMALL, 18.0, theme::TEXT).message(),
                    );
                }
                ui.row().w_fill().items_center().gap(6).children(|ui| {
                    ui.text(meta)
                        .text_size(10.5)
                        .muted()
                        .truncate()
                        .tabular_nums(true);
                    ui.spacer();
                    if let Some(url) = url {
                        ui.copy_button(url)
                            .small()
                            .aria_label(self.l10n.display("common-copy-id"));
                    }
                });
            });
        });
    }

    fn start_reply_to(&mut self, message: &StoredMessage, payload: &MessagePayload) {
        let text = message_copy_text(message, payload, &self.l10n);
        let single = text.split_whitespace().collect::<Vec<_>>().join(" ");
        let mut snippet: String = single.chars().take(90).collect();
        if single.chars().count() > 90 {
            snippet.push('…');
        }
        if snippet.is_empty() {
            snippet = self.l10n.text("message-unsupported");
        }
        self.reply_target = Some(ReplyTarget {
            message_id: message.id.clone(),
            snippet,
        });
    }

    fn render_composer(&mut self, ui: &mut Ui<'_>) {
        let has_text = !self.composer.trim().is_empty();
        let recording = self.voice_recorder.as_ref().map(|recorder| {
            let seconds = recorder.elapsed().as_secs();
            format!("{:02}:{:02}", seconds / 60, seconds % 60)
        });
        let can_send = has_text && self.selected_peer.is_some() && recording.is_none();
        let progress = self.media_progress.as_ref().map(|progress| {
            let percent = if progress.total == 0 {
                0
            } else {
                (progress.done * 100 / progress.total).min(100)
            };
            let stage = match progress.stage {
                crate::net::UploadStage::Reading => self.l10n.text("media-stage-reading"),
                crate::net::UploadStage::Preprocessing => {
                    self.l10n.text("media-stage-preprocessing")
                }
                crate::net::UploadStage::Uploading => self.l10n.text("media-stage-uploading"),
                crate::net::UploadStage::Saving => self.l10n.text("media-stage-saving"),
            };
            format!("{stage} · {percent}%")
        });
        let t = ui.theme();
        ui.row()
            .w_fill()
            .justify_center()
            .px(16)
            .pt(4)
            .pb(16)
            .children(|ui| {
                ui.container(
                    Style::column()
                        .w_fill()
                        .max_w(820)
                        .p(10)
                        .gap(6)
                        .rounded(12.0)
                        .bg(t.surface)
                        .border(1, t.border),
                )
                .hover(move |s| s.border(1, t.border_strong))
                .focus_within(move |s| s.ring(3, t.ring))
                .children(|ui| {
                    if let Some(reply) = self.reply_target.clone() {
                        ui.container(
                            Style::row()
                                .w_fill()
                                .gap(8)
                                .items_center()
                                .px(8)
                                .py(6)
                                .rounded(8.0)
                                .bg(t.background)
                                .border(1, t.border),
                        )
                        .children(|ui| {
                            crate::ui::widgets::icon(ui, "quote", 12.0, t.accent);
                            ui.column().w_fill().min_w(0).gap(1).children(|ui| {
                                ui.text(reply.snippet.clone())
                                    .text_size(11.5)
                                    .muted()
                                    .truncate();
                            });
                            if ui
                                .button(self.l10n.display("composer-reply-cancel"))
                                .ghost()
                                .small()
                                .icon(crate::ui::widgets::map_icon("x"))
                                .icon_only()
                                .tooltip(self.l10n.display("composer-reply-cancel"))
                                .clicked()
                            {
                                self.reply_target = None;
                            }
                        });
                    }
                    if let Some(progress) = progress {
                        ui.row()
                            .w_fill()
                            .px(4)
                            .items_center()
                            .gap(6)
                            .children(|ui| {
                                ui.text(progress)
                                    .text_size(10.5)
                                    .text_color(t.accent)
                                    .tabular_nums(true);
                                ui.spacer();
                            });
                    }
                    // Both flags are assigned from the widget response right below, so these initialisers are only placeholders.
                    #[allow(unused_assignments)]
                    let mut input_changed = false;
                    #[allow(unused_assignments)]
                    let mut input_submitted = false;
                    let input = ui
                        .text_input(&mut self.composer)
                        .placeholder(self.l10n.display("placeholder-composer"))
                        .aria_label(self.l10n.display("placeholder-composer"))
                        .unframed()
                        .w_fill()
                        .response();
                    input_changed = input.changed();
                    input_submitted = input.submitted();
                    if input_changed {
                        self.sync_composer_draft();
                    }
                    if input.pasted()
                        && let Some(image) = ui.clipboard_image()
                        && let Some(peer) = self.selected_peer.clone()
                    {
                        self.attach_clipboard_image(peer, image);
                    }
                    if input_submitted && can_send {
                        self.send_current();
                    }
                    ui.row()
                        .w_fill()
                        .gap(2)
                        .items_center()
                        .px(2)
                        .children(|ui| {
                            if let Some(time) = recording {
                                let red = ui.theme().danger;
                                ui.container(Style::default().w(7).h(7).rounded(999.0).bg(red));
                                ui.text(time)
                                    .text_color(red)
                                    .font_medium()
                                    .text_size(11.0)
                                    .tabular_nums(true);
                                if ui
                                    .button(self.l10n.display("common-cancel"))
                                    .small()
                                    .ghost()
                                    .clicked()
                                {
                                    self.cancel_voice();
                                }
                                if ui
                                    .button(self.l10n.display("common-stop"))
                                    .small()
                                    .danger()
                                    .clicked()
                                {
                                    self.toggle_voice();
                                }
                            } else {
                                if ui
                                    .button(self.l10n.display("message-item"))
                                    .ghost()
                                    .small()
                                    .icon(crate::ui::widgets::map_icon("paperclip"))
                                    .icon_only()
                                    .tooltip(self.l10n.display("message-item"))
                                    .clicked()
                                {
                                    self.start_media_picker();
                                }
                                if ui
                                    .button(self.l10n.display("message-voice"))
                                    .ghost()
                                    .small()
                                    .icon(crate::ui::widgets::map_icon("mic"))
                                    .icon_only()
                                    .tooltip(self.l10n.display("message-voice"))
                                    .clicked()
                                {
                                    self.toggle_voice();
                                }
                            }
                            ui.spacer();
                            if ui
                                .button(self.l10n.display("message-send"))
                                .primary()
                                .icon(crate::ui::widgets::map_icon("send"))
                                .icon_only()
                                .disabled(!can_send)
                                .tooltip(self.l10n.display("message-send"))
                                .clicked()
                            {
                                self.send_current();
                            }
                        });
                });
            });
    }
}

fn avatar_hover_card(
    ui: &mut Ui<'_>,
    trigger: &Response,
    display_name: &str,
    username: &str,
    status: &str,
    status_color: cpui::Color,
) {
    let name = display_name.trim();
    let username = username.trim().trim_start_matches('@');
    let status = status.trim();
    if name.is_empty() && username.is_empty() && status.is_empty() {
        return;
    }
    ui.hover_card(trigger).children(|ui| {
        ui.column().gap(3).max_w(240.0).children(|ui| {
            let title = if name.is_empty() { username } else { name };
            if !title.is_empty() {
                ui.text(title).font_semibold().truncate();
            }
            if !username.is_empty() {
                ui.text(format_args!("@{username}"))
                    .text_sm()
                    .muted()
                    .truncate();
            }
            if !status.is_empty() {
                ui.row().gap(5).items_center().children(|ui| {
                    ui.container(Style::default().w(6).h(6).rounded(999.0).bg(status_color));
                    ui.text(status).text_sm().muted().truncate();
                });
            }
        });
    });
}

fn is_supported_media_path(path: &Path) -> bool {
    let ext = path
        .extension()
        .and_then(|ext| ext.to_str())
        .map(str::to_ascii_lowercase);
    matches!(
        ext.as_deref(),
        Some("png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp" | "wav" | "ogg" | "mp3" | "flac")
    )
}

fn apply_preview_zoom(
    preview: &mut ImagePreview,
    factor: f32,
    anchor: (f32, f32),
    center: (f32, f32),
) {
    if !(factor.is_finite() && factor > 0.0) {
        return;
    }
    let next = (preview.zoom * factor).clamp(IMAGE_PREVIEW_MIN_ZOOM, IMAGE_PREVIEW_MAX_ZOOM);
    let ratio = next / preview.zoom;
    if (ratio - 1.0).abs() > f32::EPSILON {
        preview.pan.0 = preview.pan.0 * ratio + (anchor.0 - center.0) * (1.0 - ratio);
        preview.pan.1 = preview.pan.1 * ratio + (anchor.1 - center.1) * (1.0 - ratio);
        preview.zoom = next;
    }
}

fn reset_preview_zoom(preview: &mut ImagePreview) {
    preview.zoom = 1.0;
    preview.pan = (0.0, 0.0);
}

/// Snaps a logical coordinate to the physical pixel grid. CPUI keeps one
/// averaged bitmap copy per drawn physical size; snapping keeps that size
/// constant while the viewer pans instead of averaging a large image again
/// whenever rounding crosses a pixel boundary.
fn snap_physical(value: f32, scale: f32) -> f32 {
    let scale = if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    };
    (value * scale).round() / scale
}

/// Snaps a logical length to the physical pixel grid, keeping at least one
/// physical pixel.
fn snap_physical_size(value: f32, scale: f32) -> f32 {
    let scale = if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    };
    (value * scale).round().max(1.0) / scale
}

#[derive(Clone, Copy, Default)]
struct PreviewDragState {
    dragging: bool,
    last_pointer: Option<(f32, f32)>,
}

fn sanitize_image_stem(title: &str) -> String {
    let mut stem = String::new();
    for character in title.chars() {
        let valid = !character.is_control()
            && !matches!(
                character,
                '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|'
            );
        stem.push(if valid { character } else { '_' });
    }
    let trimmed = stem.trim().trim_matches('.');
    let stem: String = if trimmed.is_empty() {
        "Resonitex image".to_string()
    } else {
        trimmed.chars().take(80).collect()
    };
    stem.trim_end_matches([' ', '.']).to_string()
}

fn unique_png_path(dir: &Path, title: &str) -> PathBuf {
    let stem = sanitize_image_stem(title);
    let first = dir.join(format!("{stem}.png"));
    if !first.exists() {
        return first;
    }
    for index in 2.. {
        let candidate = dir.join(format!("{stem} {index}.png"));
        if !candidate.exists() {
            return candidate;
        }
    }
    unreachable!("numbered image path space exhausted")
}

fn pointer_over_message(
    pointer: Option<(f32, f32)>,
    rect: cpui::Rect,
    action_reserve: f32,
) -> bool {
    let Some((x, y)) = pointer else {
        return false;
    };
    rect.w > 0.0
        && rect.h > 0.0
        && x >= rect.x
        && x <= rect.x + rect.w + action_reserve
        && y >= rect.y
        && y <= rect.y + rect.h
}

/// The plain text the message's copy action puts on the clipboard. Mirrors what
/// the message shows: markup is stripped from text, while rich message kinds
/// use their readable fields instead of their raw record body.
fn message_copy_text(
    message: &StoredMessage,
    payload: &MessagePayload,
    l10n: &crate::i18n::Localizer,
) -> String {
    match message.kind() {
        MessageKind::Text => plain_text(&message.body),
        MessageKind::Invite => match payload {
            MessagePayload::Invite(Some(invite)) => {
                let mut lines = Vec::new();
                if let Some(name) = invite.name.as_deref() {
                    let name = plain_text(name);
                    if !name.trim().is_empty() {
                        lines.push(name);
                    }
                }
                if let Some(description) = invite.description.as_deref() {
                    let description = plain_text(description);
                    if !description.trim().is_empty() {
                        lines.push(description);
                    }
                }
                if !invite.meta.is_empty() {
                    lines.push(invite.meta.clone());
                }
                if let Some(url) = invite.url.as_deref()
                    && !url.is_empty()
                {
                    lines.push(url.to_string());
                }
                lines.join("\n")
            }
            _ => plain_text(&message.body),
        },
        MessageKind::Sound => match payload {
            MessagePayload::Sound(Some(name)) if !name.trim().is_empty() => plain_text(name),
            _ => l10n.text("message-voice"),
        },
        MessageKind::Object => match payload {
            MessagePayload::Object(Some(object)) => {
                let name = plain_text(&object.name);
                match object.resrec_url.as_deref().filter(|url| !url.is_empty()) {
                    Some(url) if !name.trim().is_empty() => format!("{name}\n{url}"),
                    Some(url) => url.to_string(),
                    None => name,
                }
            }
            _ => l10n.text("message-item"),
        },
        MessageKind::InviteRequest => l10n.text("message-join"),
        MessageKind::Credit => l10n.text("message-credit"),
        MessageKind::Other => l10n.text("message-unsupported"),
    }
}

fn day_divider(ui: &mut Ui<'_>, label: &str) {
    let t = ui.theme();
    // The day label is centred inside the 820px message column, with the hairline
    // reaching both edges. The lines fill whatever space remains so they never
    // contribute a large minimum width to the virtual list row.
    ui.row()
        .w_fill()
        .py(9)
        .gap(10)
        .items_center()
        .children(|ui| {
            ui.container(Style::default().w_fill().min_w(16).h(1).bg(t.border));
            ui.text(label).text_size(10.5).muted().tabular_nums(true);
            ui.container(Style::default().w_fill().min_w(16).h(1).bg(t.border));
        });
}

fn meta_bubble(
    ui: &mut Ui<'_>,
    icon_name: &str,
    title: impl std::fmt::Display,
    bg: cpui::Color,
    border: cpui::Color,
) {
    ui.container(
        Style::row()
            .gap(8)
            .p(10)
            .items_center()
            .rounded(MESSAGE_CARD_RADIUS)
            .bg(bg)
            .border(1, border),
    )
    .children(|ui| {
        crate::ui::widgets::icon(ui, icon_name, 14.0, ui.theme().muted_foreground);
        ui.text(title).text_size(theme::FS_SMALL).font_medium();
    });
}

fn image_size(dims: Option<(u32, u32)>) -> (f32, f32) {
    let (width, height) = dims.unwrap_or((1, 1));
    let width = width.max(1) as f32;
    let height = height.max(1) as f32;
    let scale = (300.0 / width).min(300.0 / height);
    let display_w = (width * scale).clamp(160.0, 300.0);
    let display_h = (height * scale).clamp(80.0, 300.0);
    (display_w, display_h)
}

#[cfg(test)]
mod tests {
    use super::{snap_physical, snap_physical_size};

    fn drawn_physical_size(left: f32, top: f32, width: f32, height: f32, scale: f32) -> (i32, i32) {
        let round = |value: f32| (value * scale).round() as i32;
        (
            round(left + width) - round(left),
            round(top + height) - round(top),
        )
    }

    #[test]
    fn preview_image_geometry_keeps_one_physical_size_while_panning() {
        // A large original image fit to the window has a fractional logical
        // size, and zooming keeps it fractional. CPUI's downscaled copy cache
        // is keyed by the rounded drawn physical size: if panning changes that
        // size, every flip re-averages the whole image while dragging.
        let bases = [(1232.0_f32, 820.0_f32), (1093.37, 612.81), (400.0, 300.0)];
        let zooms = [1.0_f32, 1.37, 2.5];
        let scales = [1.0_f32, 1.25, 1.5, 2.0];
        let center = (640.5_f32, 468.25_f32);

        for base in bases {
            for zoom in zooms {
                for scale in scales {
                    let width = snap_physical_size(base.0 * zoom, scale);
                    let height = snap_physical_size(base.1 * zoom, scale);
                    let expected = (
                        (width * scale).round() as i32,
                        (height * scale).round() as i32,
                    );
                    assert_eq!(
                        expected,
                        drawn_physical_size(0.0, 0.0, width, height, scale)
                    );

                    let mut seen = None;
                    for step in 0..400 {
                        let pan = (step as f32 * 0.37 - 70.0, 30.0 - step as f32 * 0.23);
                        let left = snap_physical(center.0 + pan.0 - width / 2.0, scale);
                        let top = snap_physical(center.1 + pan.1 - height / 2.0, scale);
                        let drawn = drawn_physical_size(left, top, width, height, scale);
                        assert_eq!(
                            drawn, expected,
                            "base {base:?} zoom {zoom} scale {scale} pan {pan:?}"
                        );
                        assert_eq!(*seen.get_or_insert(drawn), drawn);
                        assert_eq!((left * scale).fract(), 0.0);
                        assert_eq!((top * scale).fract(), 0.0);
                    }
                }
            }
        }
    }
}
