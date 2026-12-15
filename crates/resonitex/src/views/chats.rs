use gpui::{AnyElement, ClipboardItem, Context, Window, div, prelude::*, px};

use resonite_api::models::SessionInvite;

use crate::format;
use crate::i18n::Localizer;
use crate::state::AudioState;
use crate::state::{Person, Root};
use crate::store::Delivery;
use crate::theme;
use crate::ui::rtf::{RtfOptions, plain_text, rtf_label};
use crate::ui::widgets::{avatar_with_dot, badge, icon, icon_button};

impl Root {
    pub(crate) fn render_thread_list(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let viewport_width: f32 = window.viewport_size().width.into();
        let list_width = if viewport_width < 900.0 { 264.0 } else { 304.0 };
        let query = self.chat_search.read(cx).text().trim().to_lowercase();
        let threads: Vec<_> = self
            .threads
            .iter()
            .filter(|t| {
                query.is_empty()
                    || plain_text(&t.name).to_lowercase().contains(&query)
                    || plain_text(&t.preview).to_lowercase().contains(&query)
            })
            .cloned()
            .collect();
        let active = self.selected_peer.clone();
        let unread = self.unread_total();
        let avatars = &self.avatars;
        let people = &self.people;
        let l10n = &self.l10n;

        let rows: Vec<AnyElement> = threads
            .iter()
            .map(|thread| {
                let person = people.get(&thread.peer_id);
                let is_active = active.as_deref() == Some(thread.peer_id.as_str());
                let unread_count = thread.unread;
                let peer = thread.peer_id.clone();
                let mut row = div()
                    .id(gpui::SharedString::from(format!("thread-row-{}", peer)))
                    .mx(px(6.0))
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .h(px(64.0))
                    .px(px(10.0))
                    .rounded(px(theme::RADIUS_MD))
                    .cursor_pointer()
                    .when(is_active, |el| el.bg(theme::c(theme::accent_wash())))
                    .when(!is_active, |el| el.hover(|s| s.bg(theme::c(theme::HOVER))))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.open_thread(peer.clone(), window, cx);
                    }));
                if let Some(person) = person {
                    row = row.child(avatar_with_dot(
                        avatars,
                        person,
                        34.0,
                        if is_active {
                            theme::accent_wash()
                        } else {
                            theme::PANEL
                        },
                        true,
                    ));
                }
                let name_color = if unread_count > 0 || is_active {
                    theme::TEXT
                } else {
                    theme::TEXT_DIM
                };
                row = row.child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(5.0))
                                .child(
                                    div().flex_1().min_w_0().child(rtf_label(
                                        &thread.name,
                                        RtfOptions::new(theme::FS_BODY, 18.0, name_color)
                                            .weight(gpui::FontWeight::SEMIBOLD)
                                            .truncate(true),
                                    )),
                                )
                                .when(thread.pinned, |el| {
                                    el.child(icon("pin", 10.0, theme::c(theme::TEXT_FAINT)))
                                })
                                .child(
                                    div()
                                        .text_size(px(theme::FS_MICRO))
                                        .text_color(theme::c(theme::TEXT_FAINT))
                                        .child(format::list_time(thread.at, l10n)),
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .child(
                                    div().flex_1().min_w_0().child(rtf_label(
                                        &thread.preview,
                                        RtfOptions::new(theme::FS_SMALL, 16.0, theme::TEXT_MUTED)
                                            .truncate(true),
                                    )),
                                )
                                .when(unread_count > 0, |el| {
                                    el.child(badge(
                                        unread_count.min(99).to_string(),
                                        theme::accent(),
                                        theme::on_accent(),
                                    ))
                                }),
                        ),
                );
                row.into_any_element()
            })
            .collect();

        div()
            .w(px(list_width))
            .h_full()
            .flex_shrink_0()
            .rounded_tl(px(theme::WINDOW_RADIUS))
            .overflow_hidden()
            .flex()
            .flex_col()
            .bg(theme::c(theme::PANEL))
            .border_r_1()
            .border_color(theme::c(theme::BORDER))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .h(px(theme::CHAT_HEADER_HEIGHT))
                    .px(px(14.0))
                    .flex_shrink_0()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .justify_center()
                            .gap(px(1.0))
                            .child(
                                div()
                                    .text_size(px(theme::FS_PAGE_TITLE))
                                    .line_height(px(theme::PAGE_TITLE_LINE))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .child(self.l10n.text("chats-list-title")),
                            )
                            .child(
                                div()
                                    .text_size(px(theme::FS_PAGE_SUBTITLE))
                                    .line_height(px(15.0))
                                    .text_color(theme::c(theme::TEXT_MUTED))
                                    .child(if unread > 0 {
                                        self.l10n.text_count("chats-unread", u64::from(unread))
                                    } else {
                                        self.l10n.text_count(
                                            "chats-conversations",
                                            self.threads.len() as u64,
                                        )
                                    }),
                            ),
                    ),
            )
            .child(
                div()
                    .px(px(16.0))
                    .pb(px(12.0))
                    .child(self.chat_search.clone()),
            )
            .child(
                div()
                    .id("thread-list-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .children(rows)
                    .when(threads.is_empty(), |el| {
                        el.child(
                            div()
                                .p(px(20.0))
                                .text_size(px(theme::FS_SMALL))
                                .line_height(px(18.0))
                                .text_color(theme::c(theme::TEXT_MUTED))
                                .child(if query.is_empty() {
                                    self.l10n.text("chats-empty")
                                } else {
                                    self.l10n.text("chats-no-match")
                                }),
                        )
                    }),
            )
            .into_any_element()
    }

    pub(crate) fn render_chats(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(person) = self.selected_person().cloned() else {
            return div()
                .flex_1()
                .min_w_0()
                .h_full()
                .bg(theme::c(theme::BG))
                .child(crate::ui::widgets::empty_state(
                    "chat",
                    self.l10n.text("chats-none-selected"),
                    self.l10n.text("chats-none-selected-body"),
                ))
                .into_any_element();
        };

        let viewport_width: f32 = window.viewport_size().width.into();
        let detail_available = viewport_width >= 1100.0;
        let show_detail = self.detail_open && detail_available;
        let header = self.render_chat_header(&person, detail_available, window, cx);
        let messages = self.render_messages(&person, cx);
        let composer = self.render_composer(cx);

        let main = div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .bg(theme::c(theme::BG))
            .child(header)
            .child(
                div()
                    .id("chat-scroll")
                    .track_scroll(&self.chat_scroll)
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(messages),
            )
            .child(composer);

        let mut row = div().flex_1().min_w_0().h_full().flex().child(main);
        if show_detail {
            row = row.child(
                div()
                    .w(px(292.0))
                    .h_full()
                    .flex_shrink_0()
                    .bg(theme::c(theme::PANEL))
                    .border_l_1()
                    .border_color(theme::c(theme::BORDER))
                    .child(
                        div()
                            .id("chat-details")
                            .size_full()
                            .overflow_y_scroll()
                            .child(self.render_person_panel(&person, window, cx, false)),
                    ),
            );
        }
        row.into_any_element()
    }

    fn render_chat_header(
        &mut self,
        person: &Person,
        detail_available: bool,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let status = plain_text(&person.status_line(&self.l10n));
        let online = person.online();
        let pinned = person.meta.pinned;
        let peer = person.id.clone();
        let detail_open = self.detail_open;
        let demo = self.demo;

        div()
            .h(px(theme::CHAT_HEADER_HEIGHT))
            .flex_shrink_0()
            .flex()
            .items_center()
            .border_b_1()
            .border_color(theme::c(theme::BORDER))
            .child(
                div()
                    .w_full()
                    .max_w(px(900.0))
                    .mx_auto()
                    .px(px(18.0))
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .child(avatar_with_dot(
                        &self.avatars,
                        person,
                        34.0,
                        theme::BG,
                        true,
                    ))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(1.0))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.0))
                                    .w_full()
                                    .min_w_0()
                                    .child(
                                        div()
                                            .truncate()
                                            .text_size(px(theme::FS_PAGE_TITLE))
                                            .line_height(px(theme::PAGE_TITLE_LINE))
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .child(plain_text(&person.display_name)),
                                    )
                                    .when(demo, |el| {
                                        el.child(badge(
                                            self.l10n.text("status-demo"),
                                            theme::accent_dim(),
                                            theme::accent(),
                                        ))
                                    }),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(5.0))
                                    .child(
                                        div()
                                            .size(px(5.0))
                                            .rounded_full()
                                            .bg(theme::presence_color(person.presence.as_ref())),
                                    )
                                    .child(
                                        div().flex_1().min_w_0().child(rtf_label(
                                            &status,
                                            RtfOptions::new(
                                                theme::FS_SMALL - 0.5,
                                                16.0,
                                                if online {
                                                    theme::TEXT_DIM
                                                } else {
                                                    theme::TEXT_MUTED
                                                },
                                            )
                                            .truncate(true),
                                        )),
                                    ),
                            ),
                    )
                    .child(icon_button(
                        "chat-pin",
                        "pin",
                        15.0,
                        if pinned {
                            theme::c(theme::accent())
                        } else {
                            theme::c(theme::TEXT_MUTED)
                        },
                        cx.listener(move |this, _, _, cx| this.toggle_pin(&peer, cx)),
                    ))
                    .when(detail_available, |el| {
                        el.child(icon_button(
                            "chat-details-toggle",
                            "panel",
                            16.0,
                            if detail_open {
                                theme::c(theme::TEXT)
                            } else {
                                theme::c(theme::TEXT_MUTED)
                            },
                            cx.listener(|this, _, _, cx| {
                                this.detail_open = !this.detail_open;
                                cx.notify();
                            }),
                        ))
                    }),
            )
            .into_any_element()
    }

    fn render_messages(&mut self, person: &Person, cx: &mut Context<Self>) -> AnyElement {
        let messages = self.thread_messages.clone();
        let me = self.me_id.clone();
        let avatars = self.avatars.clone();
        let mut children: Vec<AnyElement> = Vec::new();

        if messages.is_empty() {
            children.push(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(px(6.0))
                    .py(px(64.0))
                    .child(
                        div()
                            .text_size(px(theme::FS_BODY))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(theme::c(theme::TEXT_DIM))
                            .child(rtf_label(
                                &self.l10n.text_with(
                                    "chats-no-messages",
                                    &[("name", person.display_name.as_str())],
                                ),
                                RtfOptions::new(theme::FS_BODY, 18.0, theme::TEXT_DIM)
                                    .weight(gpui::FontWeight::SEMIBOLD),
                            )),
                    )
                    .child(
                        div()
                            .text_size(px(theme::FS_SMALL))
                            .text_color(theme::c(theme::TEXT_MUTED))
                            .child(self.l10n.text("chats-send-first")),
                    )
                    .into_any_element(),
            );
        }

        let mut last_day: Option<(i32, u32, u32)> = None;
        let mut previous: Option<(String, chrono::DateTime<chrono::Utc>)> = None;
        let last_outgoing = messages.iter().rposition(|m| m.is_outgoing(&me));

        for (index, message) in messages.iter().enumerate() {
            let day = format::day_key(message.sent_at);
            if last_day != Some(day) {
                children.push(day_divider(&format::day_label(message.sent_at, &self.l10n)));
                last_day = Some(day);
                previous = None;
            }
            let grouped = previous
                .as_ref()
                .map(|(sender, at)| {
                    sender == &message.sender_id
                        && (message.sent_at - *at).num_seconds().abs() < 300
                })
                .unwrap_or(false);
            let outgoing = message.is_outgoing(&me);
            let next = messages.get(index + 1);
            let end_of_group = next
                .map(|next| {
                    next.sender_id != message.sender_id
                        || (next.sent_at - message.sent_at).num_seconds().abs() > 300
                        || format::day_key(next.sent_at) != day
                })
                .unwrap_or(true);

            let _ = end_of_group;
            if matches!(
                message.kind(),
                crate::store::MessageKind::Object | crate::store::MessageKind::Sound
            ) {
                if let Some(record) = crate::state::parse_record(&message.body) {
                    if let Some(url) = record.image_url().or_else(|| record.thumbnail_url()) {
                        self.ensure_asset_image(&url);
                    }
                }
            }
            children.push(render_message(
                message,
                person,
                &avatars,
                outgoing,
                grouped,
                Some(index) == last_outgoing,
                &self.l10n,
                &self.asset_images,
                &self.asset_image_dims,
                &self.audio,
                cx,
            ));
            previous = Some((message.sender_id.clone(), message.sent_at));
        }

        div()
            .w_full()
            .flex()
            .justify_center()
            .child(
                div()
                    .w_full()
                    .max_w(px(900.0))
                    .flex()
                    .flex_col()
                    .px(px(18.0))
                    .pt(px(16.0))
                    .pb(px(18.0))
                    .children(children),
            )
            .into_any_element()
    }

    fn render_composer(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let has_text = !self.composer.read(cx).text().trim().is_empty();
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

        let action = if let Some(time) = recording.clone() {
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .h(px(42.0))
                .pl(px(12.0))
                .pr(px(4.0))
                .rounded_full()
                .bg(theme::alpha(theme::RED, 0.12))
                .border_1()
                .border_color(theme::alpha(theme::RED, 0.34))
                .child(
                    div()
                        .size(px(7.0))
                        .flex_shrink_0()
                        .rounded_full()
                        .bg(theme::c(theme::RED)),
                )
                .child(
                    div()
                        .min_w(px(38.0))
                        .text_size(px(theme::FS_SMALL))
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(theme::c(theme::RED))
                        .child(time),
                )
                .child(
                    div()
                        .id("voice-cancel")
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(28.0))
                        .rounded_full()
                        .cursor_pointer()
                        .text_color(theme::c(theme::TEXT_MUTED))
                        .hover(|s| s.bg(theme::alpha(theme::RED, 0.16)))
                        .on_click(cx.listener(|this, _, _, cx| this.cancel_voice(cx)))
                        .child(icon("x", 12.0, theme::c(theme::TEXT_MUTED))),
                )
                .child(
                    div()
                        .id("voice-stop")
                        .flex()
                        .items_center()
                        .justify_center()
                        .size(px(34.0))
                        .rounded_full()
                        .bg(theme::c(theme::RED))
                        .cursor_pointer()
                        .hover(|s| s.bg(theme::c(theme::HERO_RED)))
                        .on_click(cx.listener(|this, _, _, cx| this.toggle_voice(cx)))
                        .child(icon("stop", 12.0, theme::c(theme::BG))),
                )
                .into_any_element()
        } else {
            div()
                .flex()
                .items_center()
                .gap(px(1.0))
                .h(px(42.0))
                .p(px(3.0))
                .rounded_full()
                .bg(theme::c(theme::PANEL_SOFT))
                .border_1()
                .border_color(theme::c(theme::BORDER))
                .child(composer_action(
                    "composer-attach",
                    "paperclip",
                    cx.listener(|this, _, _, cx| this.start_media_picker(cx)),
                ))
                .child(
                    div()
                        .h(px(18.0))
                        .w(px(1.0))
                        .flex_shrink_0()
                        .bg(theme::c(theme::BORDER)),
                )
                .child(composer_action(
                    "composer-voice",
                    "mic",
                    cx.listener(|this, _, _, cx| this.toggle_voice(cx)),
                ))
                .into_any_element()
        };

        let mut inner = div()
            .w_full()
            .max_w(px(900.0))
            .mx_auto()
            .px(px(18.0))
            .flex()
            .flex_col()
            .gap(px(6.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(action)
                    .child(div().flex_1().min_w_0().child(self.composer.clone()))
                    .child(
                        div()
                            .id("send-button")
                            .flex()
                            .items_center()
                            .justify_center()
                            .size(px(42.0))
                            .flex_shrink_0()
                            .rounded_full()
                            .bg(if can_send {
                                theme::c(theme::accent())
                            } else {
                                theme::c(theme::PANEL_SOFT)
                            })
                            .border_1()
                            .border_color(if can_send {
                                theme::c(theme::accent())
                            } else {
                                theme::c(theme::BORDER)
                            })
                            .cursor_pointer()
                            .when(can_send, |el| {
                                el.hover(|s| s.bg(theme::c(theme::accent_hover())))
                            })
                            .on_click(cx.listener(|this, _, _, cx| this.send_current(cx)))
                            .child(icon(
                                "send",
                                17.0,
                                if can_send {
                                    theme::c(theme::on_accent())
                                } else {
                                    theme::c(theme::TEXT_FAINT)
                                },
                            )),
                    ),
            );
        if let Some(progress) = progress {
            inner = inner.child(
                div()
                    .px(px(4.0))
                    .text_size(px(theme::FS_MICRO))
                    .text_color(theme::c(theme::TEXT_MUTED))
                    .child(progress),
            );
        }

        div()
            .flex()
            .items_center()
            .flex_shrink_0()
            .py(px(11.0))
            .border_t_1()
            .border_color(theme::c(theme::BORDER))
            .bg(theme::c(theme::BG))
            .child(inner)
            .into_any_element()
    }

    pub(crate) fn render_people_row(
        &self,
        person: &Person,
        unread: u32,
        active: bool,
        ring: u32,
        on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + 'static,
    ) -> AnyElement {
        let peer = person.id.clone();
        let status = plain_text(&person.status_line(&self.l10n));
        let name_color = if active || unread > 0 {
            theme::TEXT
        } else {
            theme::TEXT_DIM
        };
        div()
            .id(gpui::SharedString::from(format!("person-row-{}", peer)))
            .mx(px(6.0))
            .flex()
            .items_center()
            .gap(px(10.0))
            .h(px(60.0))
            .px(px(10.0))
            .rounded(px(theme::RADIUS_MD))
            .cursor_pointer()
            .when(active, |el| el.bg(theme::c(theme::accent_wash())))
            .when(!active, |el| el.hover(|s| s.bg(theme::c(theme::HOVER))))
            .on_click(on_click)
            .child(avatar_with_dot(
                &self.avatars,
                person,
                32.0,
                if active { theme::accent_wash() } else { ring },
                true,
            ))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(1.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(5.0))
                            .child(
                                div().flex_1().min_w_0().child(rtf_label(
                                    &person.display_name,
                                    RtfOptions::new(theme::FS_BODY, 18.0, name_color)
                                        .weight(if unread > 0 {
                                            gpui::FontWeight::SEMIBOLD
                                        } else {
                                            gpui::FontWeight::MEDIUM
                                        })
                                        .truncate(true),
                                )),
                            )
                            .when(person.is_incoming(), |el| {
                                el.child(badge(
                                    self.l10n.text("status-request"),
                                    theme::accent_dim(),
                                    theme::accent(),
                                ))
                            })
                            .when(person.is_outgoing(), |el| {
                                el.child(badge(
                                    self.l10n.text("status-pending"),
                                    theme::CARD,
                                    theme::TEXT_MUTED,
                                ))
                            })
                            .when(person.meta.pinned, |el| {
                                el.child(icon("pin", 10.0, theme::c(theme::TEXT_FAINT)))
                            }),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_size(px(theme::FS_SMALL - 0.5))
                            .text_color(theme::c(if person.online() {
                                theme::TEXT_MUTED
                            } else {
                                theme::TEXT_FAINT
                            }))
                            .child(status),
                    ),
            )
            .when(unread > 0, |el| {
                el.child(badge(
                    unread.min(99).to_string(),
                    theme::accent(),
                    theme::on_accent(),
                ))
            })
            .into_any_element()
    }
}

fn render_message(
    message: &crate::store::StoredMessage,
    person: &Person,
    avatars: &std::collections::HashMap<String, std::sync::Arc<gpui::Image>>,
    outgoing: bool,
    grouped: bool,
    show_receipt: bool,
    l10n: &Localizer,
    images: &std::collections::HashMap<String, std::sync::Arc<gpui::Image>>,
    image_dims: &std::collections::HashMap<String, (u32, u32)>,
    audio: &AudioState,
    cx: &mut Context<Root>,
) -> AnyElement {
    let mut row = div()
        .flex()
        .flex_row()
        .w_full()
        .gap(px(8.0))
        .when(grouped, |el| el.mt(px(6.0)))
        .when(!grouped, |el| el.mt(px(10.0)));

    if outgoing {
        row = row.justify_end();
    } else if grouped {
        row = row.child(div().w(px(26.0)).flex_shrink_0());
    } else {
        row = row.child(div().flex_shrink_0().child(avatar_with_dot(
            avatars,
            person,
            26.0,
            theme::BG,
            false,
        )));
    }

    let mut column = div().flex().flex_col().max_w(px(500.0));
    if outgoing {
        column = column.items_end();
    }

    if !grouped {
        let mut meta = div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .mb(px(3.0))
            .text_size(px(theme::FS_MICRO))
            .text_color(theme::c(theme::TEXT_MUTED));
        if !outgoing {
            meta = meta.child(rtf_label(
                &person.display_name,
                RtfOptions::new(theme::FS_MICRO, 14.0, theme::TEXT_DIM)
                    .weight(gpui::FontWeight::MEDIUM),
            ));
        }
        meta = meta.child(format::clock(message.sent_at));
        column = column.child(meta);
    }

    let body: AnyElement = match message.kind() {
        crate::store::MessageKind::Text => text_bubble(&message.body, outgoing),
        crate::store::MessageKind::Invite => {
            invite_bubble(&message.body, outgoing, l10n).into_any_element()
        }
        crate::store::MessageKind::Sound => sound_bubble(message, outgoing, l10n, audio, cx),
        crate::store::MessageKind::Object => {
            object_bubble(message, outgoing, l10n, images, image_dims)
        }
        crate::store::MessageKind::InviteRequest => {
            meta_bubble("user-plus", &l10n.text("message-join"), "", outgoing)
        }
        crate::store::MessageKind::Credit => {
            meta_bubble("check", &l10n.text("message-credit"), "", outgoing)
        }
        crate::store::MessageKind::Other => {
            meta_bubble("alert", &l10n.text("message-unsupported"), "", outgoing)
        }
    };
    column = column.child(body);

    let show_delivery = outgoing && (show_receipt || message.delivery != Delivery::Sent);
    if show_delivery {
        let read = message.delivery == Delivery::Sent && message.read_at.is_some();
        let (icon_name, color, label) = match message.delivery {
            Delivery::Pending => (None, theme::TEXT_MUTED, l10n.text("message-sending")),
            Delivery::Failed => (Some("alert"), theme::RED, l10n.text("message-failed")),
            Delivery::Sent => (
                Some("check"),
                if read {
                    theme::accent()
                } else {
                    theme::TEXT_FAINT
                },
                if read {
                    l10n.text("message-read")
                } else {
                    l10n.text("message-sent")
                },
            ),
        };
        let mut receipt = div()
            .mt(px(3.0))
            .flex()
            .items_center()
            .gap(px(3.0))
            .text_size(px(theme::FS_MICRO))
            .text_color(theme::c(color));
        if let Some(icon_name) = icon_name {
            receipt = receipt.child(icon(icon_name, 10.0, theme::c(color)));
        }
        receipt = receipt.child(label);
        if message.delivery == Delivery::Failed {
            let id = message.id.clone();
            receipt = receipt.child(
                div()
                    .id(gpui::SharedString::from(format!("retry-{id}")))
                    .ml(px(3.0))
                    .cursor_pointer()
                    .text_color(theme::c(theme::accent()))
                    .hover(|s| s.text_color(theme::c(theme::accent())))
                    .on_click(cx.listener(move |this, _, _, cx| this.retry_message(&id, cx)))
                    .child(l10n.text("common-retry")),
            );
        }
        column = column.child(receipt);
    }

    row.child(column).into_any_element()
}

fn sound_bubble(
    message: &crate::store::StoredMessage,
    outgoing: bool,
    l10n: &Localizer,
    audio: &AudioState,
    cx: &mut Context<Root>,
) -> AnyElement {
    let record = crate::state::parse_record(&message.body);
    let title = record
        .as_ref()
        .map(|record| record.name.clone())
        .filter(|name| !name.trim().is_empty())
        .unwrap_or_else(|| l10n.text("message-voice"));
    let playing = audio.playing.as_deref() == Some(message.id.as_str());
    let loading = audio.loading.as_deref() == Some(message.id.as_str());
    let paused = playing && audio.paused;
    let id = message.id.clone();
    let body = message.body.clone();
    let duration = playing.then_some(audio.duration).flatten();
    let mut card = div()
        .flex()
        .items_center()
        .gap(px(10.0))
        .px(px(11.0))
        .py(px(8.0))
        .rounded(px(theme::RADIUS_MD))
        .bg(if outgoing {
            theme::outgoing()
        } else {
            theme::c(theme::INCOMING)
        })
        .border_1()
        .border_color(if outgoing {
            theme::outgoing_border()
        } else {
            theme::c(theme::BORDER)
        })
        .child(
            div()
                .id(gpui::SharedString::from(format!("audio-{}", message.id)))
                .flex()
                .items_center()
                .justify_center()
                .size(px(30.0))
                .flex_shrink_0()
                .rounded_full()
                .bg(theme::c(if playing {
                    theme::accent()
                } else {
                    theme::CARD
                }))
                .cursor_pointer()
                .hover(|s| s.bg(theme::c(theme::HOVER)))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.toggle_audio_message(&id, &body, cx);
                }))
                .child(icon(
                    if loading {
                        "refresh"
                    } else if playing && !paused {
                        "pause"
                    } else {
                        "play"
                    },
                    13.0,
                    if playing {
                        theme::c(theme::on_accent())
                    } else {
                        theme::c(theme::TEXT_DIM)
                    },
                )),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(
                    div()
                        .text_size(px(theme::FS_SMALL))
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .child(title),
                )
                .child(
                    div()
                        .text_size(px(theme::FS_MICRO))
                        .text_color(theme::c(theme::TEXT_MUTED))
                        .child(match duration {
                            Some(duration) => format_audio_duration(duration),
                            None if loading => l10n.text("message-audio-loading"),
                            None => l10n.text("message-voice"),
                        }),
                ),
        );
    if let Some(error) = audio.error.as_ref().filter(|_| playing) {
        card = card.child(
            div()
                .max_w(px(150.0))
                .text_size(px(theme::FS_MICRO))
                .text_color(theme::c(theme::RED))
                .child(error.clone()),
        );
    }
    card.into_any_element()
}

fn object_bubble(
    message: &crate::store::StoredMessage,
    outgoing: bool,
    l10n: &Localizer,
    images: &std::collections::HashMap<String, std::sync::Arc<gpui::Image>>,
    image_dims: &std::collections::HashMap<String, (u32, u32)>,
) -> AnyElement {
    let Some(record) = crate::state::parse_record(&message.body) else {
        return meta_bubble("package", &l10n.text("message-item"), "", outgoing);
    };
    let title = record.name.clone();
    let kind = crate::views::inventory::record_type_label(l10n, record.kind());
    let size = crate::views::inventory::record_size(&record, l10n);
    let meta = if size == "—" {
        kind
    } else {
        format!("{kind} · {size}")
    };
    let thumbnail_url = record.image_url().or_else(|| record.thumbnail_url());
    let image = thumbnail_url
        .as_ref()
        .and_then(|url| images.get(url))
        .cloned();
    let dims = thumbnail_url
        .as_ref()
        .and_then(|url| image_dims.get(url))
        .copied();
    let (display_w, display_h) = image_size(dims);
    let mut card = div()
        .w(px(display_w))
        .flex()
        .flex_col()
        .rounded(px(theme::RADIUS_MD))
        .overflow_hidden()
        .bg(if outgoing {
            theme::outgoing()
        } else {
            theme::c(theme::INCOMING)
        })
        .border_1()
        .border_color(if outgoing {
            theme::outgoing_border()
        } else {
            theme::c(theme::BORDER)
        });

    if let Some(image) = image {
        card = card.child(
            div()
                .w_full()
                .h(px(display_h))
                .overflow_hidden()
                .bg(theme::c(theme::CARD))
                .child(
                    gpui::img(image)
                        .size_full()
                        .object_fit(gpui::ObjectFit::Contain),
                ),
        );
    } else {
        card = card.child(
            div()
                .w_full()
                .h(px(76.0))
                .flex()
                .items_center()
                .justify_center()
                .child(crate::views::inventory::record_bubble_visual(
                    images, &record, 44.0,
                )),
        );
    }

    let mut footer = div()
        .w_full()
        .p(px(10.0))
        .flex()
        .items_start()
        .gap(px(8.0))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(div().w_full().min_w_0().child(if title.trim().is_empty() {
                    div()
                        .text_size(px(theme::FS_SMALL))
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .child(l10n.text("message-item"))
                        .into_any_element()
                } else {
                    rtf_label(
                        &title,
                        RtfOptions::new(theme::FS_SMALL, 18.0, theme::TEXT)
                            .weight(gpui::FontWeight::MEDIUM)
                            .message(),
                    )
                }))
                .child(
                    div()
                        .w_full()
                        .truncate()
                        .text_size(px(theme::FS_MICRO))
                        .text_color(theme::c(theme::TEXT_MUTED))
                        .child(meta),
                ),
        );
    if let Some(url) = record.resrec_url() {
        footer = footer.child(
            div()
                .id(gpui::SharedString::from(format!(
                    "object-copy-{}",
                    message.id
                )))
                .flex_shrink_0()
                .cursor_pointer()
                .text_color(theme::c(theme::TEXT_FAINT))
                .hover(|s| s.text_color(theme::c(theme::TEXT)))
                .on_click(move |_, _, app| {
                    app.write_to_clipboard(ClipboardItem::new_string(url.clone()));
                })
                .child(icon("copy", 11.0, theme::c(theme::TEXT_FAINT))),
        );
    }
    card.child(footer).into_any_element()
}

fn composer_action(
    id: &'static str,
    name: &'static str,
    on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + 'static,
) -> AnyElement {
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .size(px(36.0))
        .rounded_full()
        .cursor_pointer()
        .text_color(theme::c(theme::TEXT_MUTED))
        .hover(|s| {
            s.bg(theme::c(theme::HOVER))
                .text_color(theme::c(theme::TEXT_DIM))
        })
        .on_click(on_click)
        .child(icon(name, 16.0, theme::c(theme::TEXT_MUTED)))
        .into_any_element()
}

/// Fit an image thumbnail inside the message column without cropping it. The
/// card takes the image's display width; the footer wraps to the same width.
fn image_size(dims: Option<(u32, u32)>) -> (f32, f32) {
    let (width, height) = dims.unwrap_or((1, 1));
    let width = width.max(1) as f32;
    let height = height.max(1) as f32;
    let scale = (300.0 / width).min(360.0 / height);
    let display_w = (width * scale).clamp(220.0, 300.0);
    let display_h = (height * scale).clamp(80.0, 360.0);
    (display_w, display_h)
}

fn format_audio_duration(duration: std::time::Duration) -> String {
    let total = duration.as_secs();
    format!("{:02}:{:02}", total / 60, total % 60)
}

fn day_divider(label: &str) -> AnyElement {
    div()
        .flex()
        .items_center()
        .gap(px(8.0))
        .w_full()
        .mt(px(16.0))
        .mb(px(2.0))
        .child(div().h(px(1.0)).flex_1().bg(theme::c(theme::BORDER)))
        .child(
            div()
                .text_size(px(theme::FS_MICRO))
                .text_color(theme::c(theme::TEXT_FAINT))
                .child(label.to_string()),
        )
        .child(div().h(px(1.0)).flex_1().bg(theme::c(theme::BORDER)))
        .into_any_element()
}

fn text_bubble(body: &str, outgoing: bool) -> AnyElement {
    let text = rtf_label(body, RtfOptions::new(13.2, 19.5, theme::TEXT).message());
    div()
        .px(px(12.0))
        .py(px(8.0))
        .rounded(px(theme::RADIUS_MD))
        .bg(if outgoing {
            theme::outgoing()
        } else {
            theme::c(theme::INCOMING)
        })
        .border_1()
        .border_color(if outgoing {
            theme::outgoing_border()
        } else {
            theme::c(theme::BORDER)
        })
        .child(text)
        .into_any_element()
}

fn invite_bubble(body: &str, outgoing: bool, l10n: &Localizer) -> AnyElement {
    let invite: Option<SessionInvite> = serde_json::from_str(body).ok();
    let Some(invite) = invite else {
        return text_bubble(body, outgoing);
    };
    let name = invite
        .name
        .unwrap_or_else(|| l10n.text("message-session-invite"));
    let mut meta = String::new();
    if let Some(host) = &invite.host_username {
        meta.push_str(&format!("@{host}"));
    }
    if let Some(users) = invite.active_users {
        if !meta.is_empty() {
            meta.push_str(" · ");
        }
        meta.push_str(&format!("{}/{}", users, invite.max_users.unwrap_or(0)));
    }
    if let Some(level) = &invite.access_level {
        if !meta.is_empty() {
            meta.push_str(" · ");
        }
        meta.push_str(level);
    }
    let url = invite.session_urls.first().cloned().unwrap_or_default();

    div()
        .w(px(326.0))
        .flex()
        .flex_col()
        .gap(px(8.0))
        .p(px(12.0))
        .rounded(px(theme::RADIUS_MD))
        .bg(if outgoing {
            theme::outgoing()
        } else {
            theme::c(theme::INCOMING)
        })
        .border_1()
        .border_color(if outgoing {
            theme::outgoing_border()
        } else {
            theme::c(theme::BORDER)
        })
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .text_size(px(theme::FS_MICRO))
                .text_color(theme::c(theme::accent()))
                .child(icon("world", 12.0, theme::c(theme::accent())))
                .child(l10n.text("message-session-invite-label")),
        )
        .child(rtf_label(
            &name,
            RtfOptions::new(13.5, 19.0, theme::TEXT).weight(gpui::FontWeight::SEMIBOLD),
        ))
        .when(
            invite.description.as_ref().is_some_and(|d| !d.is_empty()),
            |el| {
                el.child(
                    div()
                        .text_size(px(theme::FS_SMALL))
                        .line_height(px(18.0))
                        .text_color(theme::c(theme::TEXT_DIM))
                        .child(rtf_label(
                            &invite.description.clone().unwrap_or_default(),
                            RtfOptions::new(theme::FS_SMALL, 18.0, theme::TEXT_DIM).emphasis(),
                        )),
                )
            },
        )
        .when(!meta.is_empty(), |el| {
            el.child(
                div()
                    .text_size(px(theme::FS_MICRO))
                    .text_color(theme::c(theme::TEXT_MUTED))
                    .child(meta),
            )
        })
        .when(!url.is_empty(), |el| {
            let copied = url.clone();
            el.child(
                div()
                    .id("invite-copy-link")
                    .flex()
                    .items_center()
                    .gap(px(5.0))
                    .text_size(px(theme::FS_SMALL))
                    .text_color(theme::c(theme::TEXT_DIM))
                    .cursor_pointer()
                    .hover(|s| s.text_color(theme::c(theme::TEXT)))
                    .on_click(move |_, _, app| {
                        app.write_to_clipboard(ClipboardItem::new_string(copied.clone()));
                    })
                    .child(icon("copy", 11.0, theme::c(theme::TEXT_MUTED)))
                    .child(l10n.text("message-copy-session-link")),
            )
        })
        .into_any_element()
}

fn meta_bubble(icon_name: &'static str, title: &str, detail: &str, outgoing: bool) -> AnyElement {
    div()
        .flex()
        .items_center()
        .gap(px(8.0))
        .px(px(12.0))
        .py(px(8.0))
        .rounded(px(theme::RADIUS_MD))
        .bg(if outgoing {
            theme::outgoing()
        } else {
            theme::c(theme::INCOMING)
        })
        .border_1()
        .border_color(if outgoing {
            theme::outgoing_border()
        } else {
            theme::c(theme::BORDER)
        })
        .child(icon(icon_name, 14.0, theme::c(theme::TEXT_MUTED)))
        .child(
            div()
                .flex()
                .flex_col()
                .child(
                    div()
                        .text_size(px(theme::FS_SMALL))
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .child(title.to_string()),
                )
                .when(!detail.is_empty(), |el| {
                    el.child(
                        div()
                            .text_size(px(theme::FS_MICRO))
                            .text_color(theme::c(theme::TEXT_MUTED))
                            .child(detail.to_string()),
                    )
                }),
        )
        .into_any_element()
}
