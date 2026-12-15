use gpui::{AnyElement, ClipboardItem, Context, Window, div, prelude::*, px};

use crate::format;
use crate::state::{ContactFilter, Page, Person, Root};
use crate::theme;
use crate::ui::rtf::{RtfOptions, plain_text, rtf_label};
use crate::ui::widgets::{
    avatar_with_dot, danger_button, divider, icon, icon_button, initials_avatar, primary_button,
    secondary_button, section_label, tag, text_button,
};
use resonite_api::models::SessionType;

impl Root {
    pub(crate) fn render_contact_list(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let viewport_width: f32 = window.viewport_size().width.into();
        let list_width = if viewport_width < 900.0 { 264.0 } else { 304.0 };
        let query = self.contact_search.read(cx).text().trim().to_lowercase();
        let filter = self.contact_filter;
        let active = self.page_contact.clone();
        let unread: std::collections::HashMap<String, u32> = self
            .threads
            .iter()
            .map(|t| (t.peer_id.clone(), t.unread))
            .collect();
        let requests = self
            .people
            .values()
            .filter(|p| p.is_incoming() || p.is_outgoing())
            .count();
        let online = self.online_contacts();

        let mut people: Vec<Person> = self
            .people
            .values()
            .filter(|p| {
                p.contact.as_ref().is_some_and(|c| {
                    c.is_friend()
                        || c.is_incoming_request()
                        || c.is_outgoing_request()
                        || c.contact_status == resonite_api::models::ContactStatus::Blocked
                })
            })
            .filter(|p| {
                query.is_empty()
                    || plain_text(&p.display_name).to_lowercase().contains(&query)
                    || p.username.to_lowercase().contains(&query)
            })
            .filter(|p| match filter {
                ContactFilter::All => true,
                ContactFilter::Online => p.online() && !p.is_incoming() && !p.is_outgoing(),
                ContactFilter::Requests => p.is_incoming() || p.is_outgoing(),
                ContactFilter::Blocked => p.is_blocked(),
            })
            .cloned()
            .collect();
        people.sort_by(|a, b| {
            section_of(a)
                .cmp(&section_of(b))
                .then_with(|| request_rank(a).cmp(&request_rank(b)))
                .then_with(|| b.meta.pinned.cmp(&a.meta.pinned))
                .then_with(|| {
                    plain_text(&a.display_name)
                        .to_lowercase()
                        .cmp(&plain_text(&b.display_name).to_lowercase())
                })
        });

        let mut rows: Vec<AnyElement> = Vec::new();
        let mut current_group = String::new();
        let mut empty = true;
        for person in people {
            empty = false;
            let group = match section_of(&person) {
                0 => self.l10n.text("contacts-group-requests"),
                1 => self.l10n.text("contacts-group-online"),
                3 => self.l10n.text("contacts-group-blocked"),
                _ => self.l10n.text("contacts-group-offline"),
            };
            if group != current_group {
                current_group = group.clone();
                rows.push(
                    div()
                        .px(px(16.0))
                        .pt(px(12.0))
                        .pb(px(4.0))
                        .child(section_label(group))
                        .into_any_element(),
                );
            }
            let peer = person.id.clone();
            let active_row = active.as_deref() == Some(person.id.as_str());
            let count = unread.get(&person.id).copied().unwrap_or(0);
            let row = self.render_people_row(
                &person,
                count,
                active_row,
                theme::PANEL,
                cx.listener(move |this, _, _, cx| {
                    this.page_contact = Some(peer.clone());
                    this.note_editing = false;
                    this.set_page(Page::Contacts, cx);
                }),
            );
            rows.push(row);
        }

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
                    .h(px(theme::HEADER_HEIGHT))
                    .px(px(16.0))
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
                                    .child(self.l10n.text("contacts-list-title")),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(theme::FS_PAGE_SUBTITLE))
                                    .line_height(px(15.0))
                                    .text_color(theme::c(theme::TEXT_MUTED))
                                    .child({
                                        let online = online.to_string();
                                        let contacts = self
                                            .people
                                            .values()
                                            .filter(|p| {
                                                p.contact.as_ref().is_some_and(|c| {
                                                    c.is_friend()
                                                        || c.is_incoming_request()
                                                        || c.is_outgoing_request()
                                                })
                                            })
                                            .count()
                                            .to_string();
                                        let requests = requests.to_string();
                                        self.l10n.text_with(
                                            "contacts-summary",
                                            &[
                                                ("online", online.as_str()),
                                                ("contacts", contacts.as_str()),
                                                ("requests", requests.as_str()),
                                            ],
                                        )
                                    }),
                            ),
                    )
                    .child(icon_button(
                        "contacts-add",
                        "user-plus",
                        16.0,
                        theme::c(theme::TEXT_DIM),
                        cx.listener(|this, _, window, cx| this.open_add_contact(window, cx)),
                    )),
            )
            .child(
                div()
                    .px(px(16.0))
                    .pb(px(12.0))
                    .child(self.contact_search.clone()),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(6.0))
                    .px(px(16.0))
                    .pb(px(12.0))
                    .child(crate::ui::widgets::filter_pill(
                        "contacts-filter-all",
                        self.l10n.text("contacts-filter-all"),
                        filter == ContactFilter::All,
                        cx.listener(|this, _, _, cx| {
                            this.contact_filter = ContactFilter::All;
                            cx.notify();
                        }),
                    ))
                    .child(crate::ui::widgets::filter_pill(
                        "contacts-filter-online",
                        self.l10n.text_with(
                            "contacts-filter-online",
                            &[("count", online.to_string().as_str())],
                        ),
                        filter == ContactFilter::Online,
                        cx.listener(|this, _, _, cx| {
                            this.contact_filter = ContactFilter::Online;
                            cx.notify();
                        }),
                    ))
                    .child(crate::ui::widgets::filter_pill(
                        "contacts-filter-requests",
                        self.l10n.text_with(
                            "contacts-filter-requests",
                            &[("count", requests.to_string().as_str())],
                        ),
                        filter == ContactFilter::Requests,
                        cx.listener(|this, _, _, cx| {
                            this.contact_filter = ContactFilter::Requests;
                            cx.notify();
                        }),
                    ))
                    .child(crate::ui::widgets::filter_pill(
                        "contacts-filter-blocked",
                        self.l10n.text("contacts-filter-blocked"),
                        filter == ContactFilter::Blocked,
                        cx.listener(|this, _, _, cx| {
                            this.contact_filter = ContactFilter::Blocked;
                            cx.notify();
                        }),
                    )),
            )
            .child(
                div()
                    .id("contact-list-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .children(rows)
                    .when(empty, |el| {
                        el.child(
                            div()
                                .p(px(20.0))
                                .text_size(px(theme::FS_SMALL))
                                .line_height(px(18.0))
                                .text_color(theme::c(theme::TEXT_MUTED))
                                .child(self.l10n.text("contacts-empty")),
                        )
                    }),
            )
            .into_any_element()
    }

    pub(crate) fn render_contacts_page(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(person) = self
            .page_contact
            .as_ref()
            .and_then(|id| self.people.get(id))
            .cloned()
        else {
            return div()
                .flex_1()
                .min_w_0()
                .h_full()
                .bg(theme::c(theme::BG))
                .child(crate::ui::widgets::empty_state(
                    "users",
                    self.l10n.text("contacts-none-selected"),
                    self.l10n.text("contacts-none-selected-body"),
                ))
                .into_any_element();
        };
        self.maybe_fetch_profile(&person.id);
        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .bg(theme::c(theme::BG))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .id("contact-detail-scroll")
                    .overflow_y_scroll()
                    .child(
                        div().w_full().flex().justify_center().child(
                            div()
                                .w_full()
                                .max_w(px(620.0))
                                .child(self.render_person_panel(&person, window, cx, true)),
                        ),
                    ),
            )
            .into_any_element()
    }

    pub(crate) fn render_person_panel(
        &mut self,
        person: &Person,
        _window: &mut Window,
        cx: &mut Context<Self>,
        show_message: bool,
    ) -> AnyElement {
        let peer = person.id.clone();
        self.ensure_profile_worlds(&peer, cx);
        let peer_for_remove = peer.clone();
        let copy_id = peer.clone();
        let profile = person
            .contact
            .as_ref()
            .and_then(|c| c.profile.clone())
            .unwrap_or_default();
        let description = profile.description.clone().filter(|d| !d.trim().is_empty());
        let presence = person.presence.clone();
        let is_incoming = person.is_incoming();
        let is_outgoing = person.is_outgoing();
        let is_friend = person.is_friend();
        let pinned = person.meta.pinned;
        let note_editing = self.note_editing;
        let note = person.meta.note.clone();
        let tags = person.meta.tags.clone();
        let username = person.username.clone();
        let display = person.display_name.clone();
        let status_label = if is_friend {
            self.l10n.text("contact-status-friend")
        } else if is_incoming {
            self.l10n.text("contact-status-incoming")
        } else if is_outgoing {
            self.l10n.text("contact-status-outgoing")
        } else {
            self.l10n.text("contact-status-none")
        };
        let is_contact = person.contact.is_some();
        let avatars = &self.avatars;

        let mut panel = div()
            .w_full()
            .flex()
            .flex_col()
            .px(px(20.0))
            .py(px(22.0))
            .gap(px(14.0));

        panel = panel.child(
            div()
                .flex()
                .items_start()
                .gap(px(14.0))
                .child(avatar_with_dot(avatars, person, 62.0, theme::BG, true))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(3.0))
                        .child(rtf_label(
                            &display,
                            RtfOptions::new(22.0, 28.0, theme::TEXT)
                                .weight(gpui::FontWeight::SEMIBOLD),
                        ))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .min_w_0()
                                .child(
                                    div()
                                        .min_w_0()
                                        .truncate()
                                        .text_size(px(theme::FS_SMALL))
                                        .text_color(theme::c(theme::TEXT_MUTED))
                                        .child(format!("@{username}")),
                                )
                                .child(
                                    div()
                                        .h(px(3.0))
                                        .w(px(3.0))
                                        .rounded_full()
                                        .bg(theme::c(theme::TEXT_FAINT)),
                                )
                                .child(
                                    div()
                                        .min_w_0()
                                        .truncate()
                                        .text_size(px(theme::FS_SMALL))
                                        .text_color(theme::c(if is_friend {
                                            theme::TEXT_DIM
                                        } else {
                                            theme::TEXT_MUTED
                                        }))
                                        .child(status_label),
                                ),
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
                                        .bg(theme::presence_color(presence.as_ref())),
                                )
                                .child(rtf_label(
                                    &person.status_line(&self.l10n),
                                    RtfOptions::new(theme::FS_SMALL - 0.5, 16.0, theme::TEXT_MUTED)
                                        .truncate(true),
                                )),
                        ),
                ),
        );

        if is_incoming {
            let accept_peer = peer.clone();
            let ignore_peer = peer.clone();
            panel = panel.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .p(px(10.0))
                    .rounded(px(theme::RADIUS_MD))
                    .bg(theme::c(theme::CARD))
                    .border_1()
                    .border_color(theme::c(theme::BORDER))
                    .child(
                        div()
                            .flex_1()
                            .text_size(px(theme::FS_SMALL))
                            .line_height(px(17.0))
                            .text_color(theme::c(theme::TEXT_DIM))
                            .child(rtf_label(
                                &self.l10n.text_with(
                                    "contacts-request-banner",
                                    &[("name", display.as_str())],
                                ),
                                RtfOptions::new(theme::FS_SMALL, 17.0, theme::TEXT_DIM),
                            )),
                    )
                    .child(secondary_button(
                        "detail-ignore",
                        self.l10n.text("common-ignore"),
                        cx.listener(move |this, _, _, cx| {
                            this.contact_action(
                                &ignore_peer,
                                crate::net::ContactAction::Ignore,
                                cx,
                            );
                        }),
                    ))
                    .child(primary_button(
                        "detail-accept",
                        self.l10n.text("common-accept"),
                        cx.listener(move |this, _, _, cx| {
                            this.contact_action(
                                &accept_peer,
                                crate::net::ContactAction::Accept,
                                cx,
                            );
                        }),
                    )),
            );
        }

        let mut actions = div().flex().items_center().gap(px(8.0)).flex_wrap();
        if show_message {
            let peer = peer.clone();
            actions = actions.child(primary_button(
                "detail-message",
                self.l10n.text("common-message"),
                cx.listener(move |this, _, window, cx| {
                    this.open_thread(peer.clone(), window, cx);
                }),
            ));
        }
        let pin_peer = peer.clone();
        actions = actions
            .child(secondary_button(
                "detail-pin",
                if pinned {
                    self.l10n.text("common-unpin")
                } else {
                    self.l10n.text("common-pin")
                },
                cx.listener(move |this, _, _, cx| this.toggle_pin(&pin_peer, cx)),
            ))
            .child(secondary_button(
                "detail-copy-id",
                self.l10n.text("common-copy-id"),
                move |_, _, app| {
                    app.write_to_clipboard(ClipboardItem::new_string(copy_id.clone()));
                },
            ));
        if person.is_blocked() {
            let unblock_peer = peer.clone();
            actions = actions.child(secondary_button(
                "detail-unblock",
                self.l10n.text("common-unblock"),
                cx.listener(move |this, _, _, cx| {
                    this.contact_action(&unblock_peer, crate::net::ContactAction::Add, cx);
                }),
            ));
        } else if is_friend || is_outgoing {
            let block_peer = peer.clone();
            actions = actions.child(danger_button(
                "detail-block",
                self.l10n.text("common-block"),
                cx.listener(move |this, _, _, cx| {
                    this.contact_action(&block_peer, crate::net::ContactAction::Block, cx);
                }),
            ));
        }
        if !is_friend && !is_incoming && !is_outgoing {
            let add_peer = peer.clone();
            actions = actions.child(secondary_button(
                "detail-add-contact",
                self.l10n.text("common-add-contact"),
                cx.listener(move |this, _, _, cx| {
                    this.contact_action(&add_peer, crate::net::ContactAction::Add, cx);
                }),
            ));
        }
        if is_outgoing {
            let cancel_peer = person.id.clone();
            actions = actions.child(danger_button(
                "detail-cancel-request",
                self.l10n.text("common-cancel-request"),
                cx.listener(move |this, _, _, cx| {
                    this.contact_action(&cancel_peer, crate::net::ContactAction::Ignore, cx);
                }),
            ));
        }
        panel = panel.child(actions);

        panel = panel.child(divider());

        panel = panel.child(
            div()
                .flex()
                .flex_col()
                .gap(px(5.0))
                .child(section_label(self.l10n.text("contacts-about")))
                .child(match description {
                    Some(description) => rtf_label(
                        &description,
                        RtfOptions::new(12.5, 19.0, theme::TEXT_DIM).emphasis(),
                    ),
                    None => div()
                        .text_size(px(12.5))
                        .text_color(theme::c(theme::TEXT_FAINT))
                        .child(self.l10n.text("contacts-no-description"))
                        .into_any_element(),
                }),
        );

        if self.profile_worlds_for.as_deref() == Some(peer.as_str()) {
            let mut worlds = div().flex().flex_col().gap(px(3.0));
            if self.profile_worlds_loading {
                worlds = worlds.child(
                    div()
                        .text_size(px(12.5))
                        .text_color(theme::c(theme::TEXT_FAINT))
                        .child(self.l10n.text("profile-worlds-loading")),
                );
            } else if self.profile_worlds_error.is_some() {
                worlds = worlds.child(
                    div()
                        .text_size(px(12.5))
                        .text_color(theme::c(theme::RED))
                        .child(self.l10n.text("profile-worlds-error")),
                );
            } else if self.profile_worlds.is_empty() {
                worlds = worlds.child(
                    div()
                        .text_size(px(12.5))
                        .text_color(theme::c(theme::TEXT_FAINT))
                        .child(self.l10n.text("profile-worlds-empty")),
                );
            } else {
                for world in &self.profile_worlds {
                    let owner = world.owner_id.clone().unwrap_or_default();
                    let id = world.id.clone();
                    let name = plain_text(&world.name);
                    let url = format!("https://go.resonite.com/world/{owner}/{id}");
                    worlds = worlds.child(
                        div()
                            .id(gpui::SharedString::from(format!("profile-world-{id}")))
                            .flex()
                            .items_center()
                            .gap(px(7.0))
                            .h(px(32.0))
                            .px(px(8.0))
                            .rounded_full()
                            .cursor_pointer()
                            .hover(|s| s.bg(theme::c(theme::HOVER)))
                            .on_click(cx.listener(move |_, _, _, cx| cx.open_url(&url)))
                            .child(icon("world", 12.0, theme::c(theme::TEXT_MUTED)))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(px(12.0))
                                    .text_color(theme::c(theme::TEXT_DIM))
                                    .child(name),
                            ),
                    );
                }
            }
            panel = panel.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(5.0))
                    .child(section_label(self.l10n.text("profile-worlds")))
                    .child(worlds),
            );
        }

        if let Some(presence) = &presence {
            let mut details = div().flex().flex_col().gap(px(7.0));
            if let Some(session) = &presence.session {
                details = details.child(detail_row(
                    self.l10n.text("contacts-session").as_str(),
                    session
                        .name
                        .clone()
                        .unwrap_or_else(|| self.l10n.text("contacts-unnamed-session")),
                ));
                details = details.child(detail_row(
                    self.l10n.text("contacts-population").as_str(),
                    format!("{} / {}", session.active_users, session.max_users),
                ));
            }
            if let Some(app) = &presence.app_version {
                details = details.child(detail_row(
                    self.l10n.text("contacts-client").as_str(),
                    app.clone(),
                ));
            }
            if presence.online
                && presence.session_type != resonite_api::models::SessionType::GraphicalClient
            {
                details = details.child(detail_row(
                    self.l10n.text("contacts-mode").as_str(),
                    self.session_type_label(presence.session_type),
                ));
            }
            if !presence.online {
                if let Some(last) = person.meta.last_seen_online {
                    let ago = format::ago(last, &self.l10n);
                    let date = format::full_date(last, &self.l10n);
                    details = details.child(detail_row(
                        self.l10n.text("contacts-last-seen").as_str(),
                        self.l10n.text_with(
                            "contacts-last-seen-value",
                            &[("ago", ago.as_str()), ("date", date.as_str())],
                        ),
                    ));
                }
            }
            panel = panel.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(section_label(self.l10n.text("contacts-presence")))
                    .child(details),
            );
        }

        panel = panel.child(divider());

        let peer_for_tags = peer.clone();
        let mut tag_row = div().flex().items_center().gap(px(5.0)).flex_wrap();
        for item in &tags {
            let tag_peer = peer_for_tags.clone();
            let item_owned = item.clone();
            let item_clone = item.clone();
            tag_row = tag_row.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .child(tag(item_clone))
                    .child(
                        div()
                            .id(gpui::SharedString::from(format!(
                                "remove-tag-{}-{item_owned}",
                                peer_for_tags
                            )))
                            .flex()
                            .items_center()
                            .justify_center()
                            .size(px(18.0))
                            .rounded_full()
                            .cursor_pointer()
                            .hover(|s| s.bg(theme::c(theme::HOVER)))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.remove_tag(&tag_peer, &item_owned, cx);
                            }))
                            .child(icon("x", 11.0, theme::c(theme::TEXT_MUTED))),
                    ),
            );
        }
        panel = panel.child(
            div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(section_label(self.l10n.text("contacts-tags")))
                .child(tag_row)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .child(div().flex_1().child(self.tag_input.clone()))
                        .child(secondary_button(
                            "detail-add-tag",
                            self.l10n.text("common-add"),
                            cx.listener(|this, _, _, cx| this.add_tag(cx)),
                        )),
                ),
        );

        panel = panel.child(divider());

        let peer_for_note = peer.clone();
        let mut note_block = div().flex().flex_col().gap(px(8.0)).child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(section_label(self.l10n.text("contacts-private-note")))
                .when(!note_editing, |el| {
                    el.child(text_button(
                        "detail-edit-note",
                        if note.is_empty() {
                            self.l10n.text("contacts-add-note")
                        } else {
                            self.l10n.text("contacts-edit-note")
                        },
                        cx.listener(|this, _, window, cx| this.start_note_edit(window, cx)),
                    ))
                }),
        );
        if note_editing {
            let peer_cancel = peer_for_note.clone();
            note_block = note_block.child(self.note_input.clone()).child(
                div()
                    .flex()
                    .gap(px(8.0))
                    .justify_end()
                    .child(text_button(
                        "detail-note-cancel",
                        self.l10n.text("common-cancel"),
                        cx.listener(move |this, _, _, cx| {
                            let _ = &peer_cancel;
                            this.note_editing = false;
                            cx.notify();
                        }),
                    ))
                    .child(primary_button(
                        "detail-note-save",
                        self.l10n.text("contacts-save-note"),
                        cx.listener(|this, _, _, cx| this.save_note(cx)),
                    )),
            );
        } else if note.is_empty() {
            note_block = note_block.child(
                div()
                    .text_size(px(12.5))
                    .text_color(theme::c(theme::TEXT_FAINT))
                    .child(self.l10n.text("contacts-note-empty")),
            );
        } else {
            note_block = note_block.child(
                div()
                    .text_size(px(12.5))
                    .line_height(px(19.0))
                    .text_color(theme::c(theme::TEXT_DIM))
                    .child(note),
            );
        }
        panel = panel.child(note_block);

        panel = panel.child(divider());

        let mut facts = div().flex().flex_col().gap(px(7.0));
        facts = facts.child(detail_row(
            self.l10n.text("contacts-username").as_str(),
            username.clone(),
        ));
        facts = facts.child(detail_row(
            self.l10n.text("contacts-user-id").as_str(),
            peer.clone(),
        ));
        if let Some(registered) = person.registered_at {
            facts = facts.child(detail_row(
                self.l10n.text("contacts-registered").as_str(),
                format::full_date(registered, &self.l10n),
            ));
        }
        if let Some(thread) = self.threads.iter().find(|t| t.peer_id == peer) {
            facts = facts.child(detail_row(
                self.l10n.text("contacts-last-message").as_str(),
                format::list_time(thread.at, &self.l10n),
            ));
        }
        panel = panel.child(
            div()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(section_label(self.l10n.text("contacts-details")))
                .child(facts),
        );

        if is_contact && (is_friend || is_outgoing) {
            panel = panel.child(
                div()
                    .flex()
                    .child(danger_button(
                        "detail-remove",
                        self.l10n.text("common-remove-contact"),
                        cx.listener(move |this, _, _, cx| {
                            this.dialog = crate::state::Dialog::RemoveContact {
                                peer_id: peer_for_remove.clone(),
                            };
                            cx.notify();
                        }),
                    ))
                    .into_any_element(),
            );
        }

        panel.into_any_element()
    }

    pub(crate) fn render_add_dialog(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let results = self.add_results.clone();
        let busy = self.add_busy;
        let query = self.add_search.read(cx).text().trim().to_string();
        let mut list = div().flex().flex_col().gap(px(2.0));
        if results.is_empty() {
            let message = if query.is_empty() {
                self.l10n.text("contacts-search-prompt")
            } else if busy {
                self.l10n.text("contacts-searching")
            } else {
                self.l10n.text("contacts-no-users")
            };
            list = list.child(
                div()
                    .py(px(18.0))
                    .text_size(px(12.0))
                    .text_color(theme::c(theme::TEXT_MUTED))
                    .child(message),
            );
        }
        for user in results.iter().take(6) {
            let id = user.id.clone();
            let display = user.display_name().to_string();
            let username = user.username.clone();
            let existing = self.contacts.iter().find(|c| c.id == id);
            let relation = existing.map(|c| {
                if c.is_friend() {
                    "contact"
                } else if c.is_incoming_request() {
                    "accept"
                } else if c.is_outgoing_request() {
                    "requested"
                } else {
                    "add"
                }
            });
            let is_me = id == self.me_id;
            let mut button = None;
            if !is_me {
                match relation {
                    Some("contact") => {
                        button = Some(
                            div()
                                .text_size(px(theme::FS_SMALL))
                                .text_color(theme::c(theme::TEXT_MUTED))
                                .child(self.l10n.text("contacts-relation-friend"))
                                .into_any_element(),
                        );
                    }
                    Some("requested") => {
                        button = Some(
                            div()
                                .text_size(px(theme::FS_SMALL))
                                .text_color(theme::c(theme::TEXT_MUTED))
                                .child(self.l10n.text("contacts-relation-requested"))
                                .into_any_element(),
                        );
                    }
                    Some("accept") => {
                        let target = id.clone();
                        let name = username.clone();
                        button = Some(
                            primary_button(
                                gpui::SharedString::from(format!("add-accept-{id}")),
                                self.l10n.text("contacts-relation-accept"),
                                cx.listener(move |this, _, _, cx| {
                                    this.contact_action(
                                        &target,
                                        crate::net::ContactAction::Accept,
                                        cx,
                                    );
                                    let _ = &name;
                                }),
                            )
                            .into_any_element(),
                        );
                    }
                    _ => {
                        let target = id.clone();
                        let name = username.clone();
                        button = Some(
                            secondary_button(
                                gpui::SharedString::from(format!("add-contact-{id}")),
                                self.l10n.text("contacts-relation-add"),
                                cx.listener(move |this, _, _, cx| {
                                    this.contact_action(
                                        &target,
                                        crate::net::ContactAction::Add,
                                        cx,
                                    );
                                    let _ = &name;
                                }),
                            )
                            .into_any_element(),
                        );
                    }
                }
            }
            let verified = user.is_verified;
            list = list.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .h(px(52.0))
                    .px(px(8.0))
                    .rounded_full()
                    .hover(|s| s.bg(theme::c(theme::HOVER)))
                    .child(initials_avatar(&id, &display, 30.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(4.0))
                                    .child(
                                        div().truncate().child(rtf_label(
                                            &display,
                                            RtfOptions::new(theme::FS_BODY, 18.0, theme::TEXT)
                                                .weight(gpui::FontWeight::MEDIUM)
                                                .truncate(true),
                                        )),
                                    )
                                    .when(verified, |el| {
                                        el.child(icon("check", 11.0, theme::c(theme::BLUE)))
                                    }),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(theme::FS_SMALL - 0.5))
                                    .text_color(theme::c(theme::TEXT_MUTED))
                                    .child(format!("@{username}")),
                            ),
                    )
                    .when_some(button, |el, button| el.child(button)),
            );
        }

        crate::views::dialog_panel(
            self.l10n.text("contacts-add-dialog"),
            div()
                .flex()
                .flex_col()
                .gap(px(10.0))
                .child(self.add_search.clone())
                .child(
                    div()
                        .text_size(px(11.0))
                        .text_color(theme::c(theme::TEXT_MUTED))
                        .child(self.l10n.text("contacts-add-hint")),
                )
                .child(
                    div()
                        .id("add-results")
                        .max_h(px(310.0))
                        .overflow_y_scroll()
                        .child(list),
                )
                .into_any_element(),
            div().into_any_element(),
            cx,
        )
    }
    fn session_type_label(&self, kind: SessionType) -> String {
        let key = match kind {
            SessionType::GraphicalClient => "session-type-in-game",
            SessionType::ChatClient => "session-type-chat",
            SessionType::Headless => "session-type-headless",
            SessionType::Bot => "session-type-bot",
            SessionType::Unknown => "session-type-unknown",
        };
        self.l10n.text(key)
    }
}

fn request_rank(person: &Person) -> u8 {
    if person.is_incoming() {
        0
    } else if person.is_outgoing() {
        1
    } else if person.is_blocked() {
        3
    } else {
        2
    }
}

fn section_of(person: &Person) -> u8 {
    if person.is_incoming() || person.is_outgoing() {
        0
    } else if person.is_blocked() {
        3
    } else if person.online() {
        1
    } else {
        2
    }
}

fn detail_row(label: &str, value: String) -> AnyElement {
    div()
        .flex()
        .items_start()
        .gap(px(10.0))
        .w_full()
        .child(
            div()
                .w(px(104.0))
                .flex_shrink_0()
                .text_size(px(theme::FS_SMALL - 0.5))
                .text_color(theme::c(theme::TEXT_MUTED))
                .child(label.to_string()),
        )
        .child(div().flex_1().min_w_0().child(rtf_label(
            &value,
            RtfOptions::new(theme::FS_SMALL, 16.0, theme::TEXT_DIM),
        )))
        .into_any_element()
}
