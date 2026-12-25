use std::borrow::Cow;

use chrono::Local;
use cpui::{FontWeight, Style, Ui};

use crate::format;
use crate::state::{MessagePayload, Root, parse_record};
use crate::store::{Delivery, MessageKind, StoredMessage};
use crate::theme;
use crate::ui::rtf::{RtfOptions, plain_text, rtf_label};
use crate::ui::widgets::{icon_button, pane_style};

impl Root {
    pub(crate) fn render_thread_list(&mut self, ui: &mut Ui<'_>) {
        let query = self.chat_search.trim().to_lowercase();
        let thread_list = self.filtered_threads();
        let threads = &thread_list;
        let active = self.selected_peer.clone();
        let title = self.l10n.text("chats-title");
        let list_title = self.l10n.text("chats-list-title");
        let empty = if query.is_empty() {
            self.l10n.text("chats-empty")
        } else {
            self.l10n.text("chats-no-match")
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
                        ui.text(title).text_size(18.0).font_semibold();
                        ui.text(list_title).text_size(11.0).muted();
                    });
                    ui.spacer();
                });
            ui.column().w_fill().px(16).pb(10).children(|ui| {
                let search_label = self.l10n.text("placeholder-chat-search");
                ui.text_input(&mut self.chat_search)
                    .placeholder(search_label.clone())
                    .aria_label(search_label)
                    .w_fill();
            });
            if threads.is_empty() {
                ui.column().p(16).children(|ui| {
                    ui.text(empty).text_sm().muted();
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
                            .show(|ui, index| {
                                let thread = thread_list[index].clone();
                                let is_active = active.as_deref() == Some(thread.peer_id.as_str());
                                let t = ui.theme();
                                let selected_bg = t.accent.alpha(0.13);
                                let hover_bg = t.muted;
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
                                    .children_with_response(|ui| {
                                        self.ensure_person_avatar_by_id(&thread.peer_id);
                                        if let Some(person) = self.people.get(&thread.peer_id) {
                                            crate::ui::widgets::avatar_cache(
                                                ui,
                                                &self.avatars,
                                                person,
                                                36.0,
                                                true,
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
                                                    ui.text(time).text_size(10.5).muted();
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
                ui.empty(self.l10n.text("chats-none-selected"))
                    .icon(cpui::IconName::MessageSquare)
                    .description(self.l10n.text("chats-none-selected-body"));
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
        let t = ui.theme();
        ui.row().fill().gap(6).children(|ui| {
            ui.container(pane_style(&t).w_fill().min_w(0))
                .children(|ui| {
                    self.render_chat_header(ui, &peer);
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
                    crate::ui::widgets::avatar_cache(ui, &self.avatars, person, 36.0, true);
                }
                ui.column().w_fill().min_w(0).gap(1).children(|ui| {
                    ui.row().w_fill().gap(6).items_center().children(|ui| {
                        ui.text(display_name)
                            .text_size(15.0)
                            .font_semibold()
                            .truncate();
                        if self.demo {
                            ui.badge(self.l10n.text("status-demo"));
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
                    if pinned {
                        self.l10n.text("common-unpin")
                    } else {
                        self.l10n.text("common-pin")
                    },
                ) {
                    self.toggle_pin(peer);
                }
                if icon_button(ui, "panel", &self.l10n.text("contacts-details")) {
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
            let text = {
                let name = self
                    .people
                    .get(peer)
                    .map(|person| plain_text(&person.display_name))
                    .unwrap_or_default();
                self.l10n
                    .text_with("chats-no-messages", &[("name", name.as_str())])
            };
            ui.empty(text)
                .icon(cpui::IconName::MessageSquare)
                .description(self.l10n.text("chats-send-first"));
            return;
        }

        let last_outgoing = thread.messages.iter().rposition(|m| m.is_outgoing(&me));
        let pane = self.chat_pane_width(ui);
        let len = thread.messages.len();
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
                        ui.list(len)
                            .estimated_row_height(72)
                            .fill()
                            .stick_to_end()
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
                                        pane,
                                    );
                                });
                            });
                    });
            });
    }

    fn chat_pane_width(&self, ui: &mut Ui<'_>) -> f32 {
        let (window_w, _) = ui.window_size();
        let sidebar = if self.sidebar_expanded { 220.0 } else { 52.0 };
        // Shell margins, sidebar, gap, borders, and the 304px conversation list.
        let estimated = (window_w - 14.0 - sidebar - 6.0 - 2.0 - 305.0).max(120.0);
        ui.available_width().min(estimated)
    }

    fn render_message_ui(
        &mut self,
        ui: &mut Ui<'_>,
        message: &StoredMessage,
        payload: &MessagePayload,
        peer: &str,
        outgoing: bool,
        grouped: bool,
        show_receipt: bool,
        pane: f32,
    ) {
        let t = ui.theme();
        ui.row()
            .w_fill()
            .gap(9)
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
                let card_border = t.border;
                let max_col = if outgoing {
                    (pane - 8.0).clamp(160.0, 560.0)
                } else {
                    (pane - 41.0).clamp(160.0, 560.0)
                };
                let mut column = Style::column().max_w(max_col).gap(3);
                if outgoing {
                    column = column.items_end();
                }
                ui.container(column).children(|ui| {
                    if !grouped {
                        ui.row()
                            .gap(6)
                            .items_center()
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
                                    .muted();
                            });
                    }
                    match message.kind() {
                        MessageKind::Text => {
                            if outgoing {
                                ui.container(
                                    Style::column()
                                        .p(9)
                                        .px(12)
                                        .rounded(14.0)
                                        .bg(t.muted)
                                        .border(1, t.border),
                                )
                                .children(|ui| {
                                    rtf_label(
                                        ui,
                                        &message.body,
                                        RtfOptions::new(13.2, 19.5, theme::TEXT)
                                            .message()
                                            .selectable(true),
                                    );
                                });
                            } else {
                                ui.container(
                                    Style::column()
                                        .p(9)
                                        .px(12)
                                        .rounded(14.0)
                                        .bg(card_bg)
                                        .border(1, card_border),
                                )
                                .children(|ui| {
                                    rtf_label(
                                        ui,
                                        &message.body,
                                        RtfOptions::new(13.2, 19.5, theme::TEXT)
                                            .message()
                                            .selectable(true),
                                    );
                                });
                            }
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
                                &self.l10n.text("message-join"),
                                card_bg,
                                card_border,
                            );
                        }
                        MessageKind::Credit => {
                            meta_bubble(
                                ui,
                                "check",
                                &self.l10n.text("message-credit"),
                                card_bg,
                                card_border,
                            );
                        }
                        MessageKind::Other => {
                            meta_bubble(
                                ui,
                                "alert",
                                &self.l10n.text("message-unsupported"),
                                card_bg,
                                card_border,
                            );
                        }
                    }
                    let show_delivery =
                        outgoing && (show_receipt || message.delivery != Delivery::Sent);
                    if show_delivery {
                        let read = message.delivery == Delivery::Sent && message.read_at.is_some();
                        let (label, color) = match message.delivery {
                            Delivery::Pending => {
                                (self.l10n.text("message-sending"), t.muted_foreground)
                            }
                            Delivery::Failed => (self.l10n.text("message-failed"), t.danger),
                            Delivery::Sent if read => (self.l10n.text("message-read"), t.accent),
                            Delivery::Sent => (self.l10n.text("message-sent"), t.muted_foreground),
                        };
                        ui.row().gap(4).items_center().children(|ui| {
                            ui.text(label).text_size(10.5).text_color(color);
                            if message.delivery == Delivery::Failed {
                                if ui
                                    .button(self.l10n.text("common-retry"))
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
            ui.container(Style::column().p(10).rounded(12.0).bg(bg).border(1, border))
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
                .rounded(12.0)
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
                    ui.text(self.l10n.text("message-session-invite-label"))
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
                    .button(self.l10n.text("message-copy-session-link"))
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
                .rounded(12.0)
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
                ui.text(detail).text_size(10.5).muted();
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
                meta_bubble(ui, "package", &self.l10n.text("message-item"), bg, border);
                return;
            }
            _ => match parse_record(&message.body) {
                Some(parsed) => {
                    fallback = crate::state::ObjectPayload::from_record(parsed);
                    &fallback
                }
                None => {
                    meta_bubble(ui, "package", &self.l10n.text("message-item"), bg, border);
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
                .rounded(12.0)
                .bg(bg)
                .border(1, border)
                .max_h(1024.0)
                .overflow_hidden(),
        )
        .children(|ui| {
            if let Some(image) = image {
                ui.container(
                    Style::column()
                        .w(display_w)
                        .h(display_h)
                        .bg(ui.theme().muted),
                )
                .children(|ui| {
                    ui.image(&image).size(display_w, display_h);
                });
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
                    ui.text(self.l10n.text("message-item")).font_medium();
                } else {
                    rtf_label(
                        ui,
                        title,
                        RtfOptions::new(theme::FS_SMALL, 18.0, theme::TEXT).message(),
                    );
                }
                ui.row().w_fill().items_center().gap(6).children(|ui| {
                    ui.text(meta).text_size(10.5).muted().truncate();
                    ui.spacer();
                    if let Some(url) = url {
                        let copy_label = self.l10n.text("common-copy-id");
                        if ui
                            .button(copy_label.clone())
                            .ghost()
                            .small()
                            .icon(crate::ui::widgets::map_icon("copy"))
                            .icon_only()
                            .tooltip(copy_label)
                            .clicked()
                        {
                            self.copy_to_clipboard(url.to_string());
                        }
                    }
                });
            });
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
        let mut input_theme = t.clone();
        input_theme.surface = t.surface;
        input_theme.border = t.surface;
        input_theme.border_strong = t.surface;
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
                .children(|ui| {
                    if let Some(progress) = progress {
                        ui.row()
                            .w_fill()
                            .px(4)
                            .items_center()
                            .gap(6)
                            .children(|ui| {
                                ui.text(progress).text_size(10.5).text_color(t.accent);
                                ui.spacer();
                            });
                    }
                    let composer_label = self.l10n.text("placeholder-composer");
                    let mut input_changed = false;
                    let mut input_submitted = false;
                    ui.with_theme(input_theme, |ui| {
                        let input = ui
                            .text_input(&mut self.composer)
                            .placeholder(composer_label.as_str())
                            .aria_label(composer_label.as_str())
                            .w_fill()
                            .response();
                        input_changed = input.changed();
                        input_submitted = input.submitted();
                    });
                    if input_changed {
                        self.sync_composer_draft();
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
                                ui.text(time).text_color(red).font_medium().text_size(11.0);
                                if ui
                                    .button(self.l10n.text("common-cancel"))
                                    .small()
                                    .ghost()
                                    .clicked()
                                {
                                    self.cancel_voice();
                                }
                                if ui
                                    .button(self.l10n.text("common-stop"))
                                    .small()
                                    .danger()
                                    .clicked()
                                {
                                    self.toggle_voice();
                                }
                            } else {
                                let attach_label = self.l10n.text("message-item");
                                if ui
                                    .button(attach_label.clone())
                                    .ghost()
                                    .small()
                                    .icon(crate::ui::widgets::map_icon("paperclip"))
                                    .icon_only()
                                    .tooltip(attach_label)
                                    .clicked()
                                {
                                    self.start_media_picker();
                                }
                                let voice_label = self.l10n.text("message-voice");
                                if ui
                                    .button(voice_label.clone())
                                    .ghost()
                                    .small()
                                    .icon(crate::ui::widgets::map_icon("mic"))
                                    .icon_only()
                                    .tooltip(voice_label)
                                    .clicked()
                                {
                                    self.toggle_voice();
                                }
                            }
                            ui.spacer();
                            let send_label = self.l10n.text("message-send");
                            if ui
                                .button(send_label.clone())
                                .primary()
                                .icon(crate::ui::widgets::map_icon("send"))
                                .icon_only()
                                .disabled(!can_send)
                                .tooltip(send_label)
                                .clicked()
                            {
                                self.send_current();
                            }
                        });
                });
            });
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
            ui.text(label).text_size(10.5).muted();
            ui.container(Style::default().w_fill().min_w(16).h(1).bg(t.border));
        });
}

fn meta_bubble(
    ui: &mut Ui<'_>,
    icon_name: &str,
    title: &str,
    bg: cpui::Color,
    border: cpui::Color,
) {
    ui.container(
        Style::row()
            .gap(8)
            .p(10)
            .items_center()
            .rounded(12.0)
            .bg(bg)
            .border(1, border),
    )
    .children(|ui| {
        crate::ui::widgets::icon(ui, icon_name, 14.0, ui.theme().muted_foreground);
        ui.text(title.to_string())
            .text_size(theme::FS_SMALL)
            .font_medium();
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
