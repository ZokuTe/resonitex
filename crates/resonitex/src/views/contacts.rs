use cpui::{FontWeight, Style, Ui};
use resonite_api::models::{ContactStatus, SessionType};
use std::sync::Arc;

use crate::format;
use crate::state::{Dialog, Person, Root};
use crate::theme;
use crate::ui::rtf::{RtfOptions, plain_text, rtf_label};
use crate::ui::widgets::{divider_h, icon_button, pane_style, section_label};

impl Root {
    pub(crate) fn cached_contact_rows(
        &mut self,
    ) -> (
        Arc<Vec<ContactListRow>>,
        Arc<std::collections::HashMap<String, u32>>,
    ) {
        let people_revision = self.people_revision;
        let threads_revision = self.threads_revision;
        if let Some((search, cached_people, cached_threads)) = &self.contact_view_key
            && *cached_people == people_revision
            && *cached_threads == threads_revision
            && search == self.contact_search.as_str()
        {
            return (
                self.contact_view_rows.clone(),
                self.contact_view_unread.clone(),
            );
        }
        let key = (
            self.contact_search.clone(),
            people_revision,
            threads_revision,
        );
        let query = self.contact_search.trim().to_lowercase();
        let mut people: Vec<Arc<Person>> = self
            .people
            .values()
            .filter(|p| {
                p.contact.as_ref().is_some_and(|c| {
                    c.is_friend()
                        || c.is_incoming_request()
                        || c.is_outgoing_request()
                        || c.contact_status == ContactStatus::Blocked
                })
            })
            .filter(|p| {
                query.is_empty()
                    || plain_text(&p.display_name).to_lowercase().contains(&query)
                    || p.username.to_lowercase().contains(&query)
            })
            .cloned()
            .collect();
        people.sort_by_cached_key(|person| {
            (
                section_of(person),
                request_rank(person),
                !person.meta.pinned,
                plain_text(&person.display_name).to_lowercase(),
            )
        });
        let mut rows: Vec<ContactListRow> = Vec::new();
        if people.is_empty() {
            rows.push(ContactListRow::Empty);
        } else {
            let groups = [
                (0u8, "contacts-group-requests"),
                (1, "contacts-group-online"),
                (2, "contacts-group-offline"),
                (3, "contacts-group-blocked"),
            ];
            for (group, label_key) in groups {
                let members: Vec<&Arc<Person>> =
                    people.iter().filter(|p| section_of(p) == group).collect();
                if members.is_empty() {
                    continue;
                }
                rows.push(ContactListRow::Header(label_key));
                for person in members {
                    rows.push(ContactListRow::Person(Arc::clone(person)));
                }
            }
        }
        let unread = self
            .threads
            .iter()
            .map(|t| (t.peer_id.clone(), t.unread))
            .collect();
        self.contact_view_rows = Arc::new(rows);
        self.contact_view_unread = Arc::new(unread);
        self.contact_view_key = Some(key);
        (
            self.contact_view_rows.clone(),
            self.contact_view_unread.clone(),
        )
    }

    pub(crate) fn render_contact_list(&mut self, ui: &mut Ui<'_>) {
        let active = self.page_contact.clone();
        let (rows, unread) = self.cached_contact_rows();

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
                        ui.text(self.l10n.display("contacts-list-title"))
                            .text_size(18.0)
                            .font_semibold();
                        ui.text(self.l10n.display("contacts-subtitle"))
                            .text_size(11.0)
                            .muted();
                    });
                    ui.spacer();
                    if icon_button(ui, "user-plus", self.l10n.display("common-add-contact")) {
                        self.open_add_contact();
                    }
                });
            ui.column().w_fill().px(16).pb(10).children(|ui| {
                ui.text_input(&mut self.contact_search)
                    .placeholder(self.l10n.display("placeholder-contact-search"))
                    .aria_label(self.l10n.display("placeholder-contact-search"))
                    .reject_multiline_paste()
                    .w_fill();
            });
            let len = rows.len();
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
                        .scrollbar(cpui::Scrollbar::Auto)
                        .scrollbar_gutter()
                        .row_key(|index| match &rows[index] {
                            ContactListRow::Empty => "empty".to_string(),
                            ContactListRow::Header(key) => format!("h:{key}"),
                            ContactListRow::Person(person) => format!("p:{}", person.id),
                        })
                        .show(|ui, index| match &rows[index] {
                            ContactListRow::Empty => {
                                ui.column().p(8).children(|ui| {
                                    ui.text(self.l10n.display("contacts-empty"))
                                        .text_sm()
                                        .muted();
                                });
                            }
                            ContactListRow::Header(label_key) => {
                                ui.container(Style::default().w_fill().px(8).pt(8).pb(4))
                                    .children(|ui| {
                                        section_label(ui, &self.l10n.text(*label_key));
                                    });
                            }
                            ContactListRow::Person(person) => {
                                let is_active = active.as_deref() == Some(person.id.as_str());
                                let count = unread.get(&person.id).copied().unwrap_or(0);
                                let t = ui.theme();
                                let selected_bg = t.accent.alpha(0.13);
                                let hover_bg = if is_active {
                                    t.accent.alpha(0.19)
                                } else {
                                    t.muted
                                };
                                let active_bg = if is_active {
                                    t.accent.alpha(0.25)
                                } else {
                                    t.secondary
                                };
                                ui.container(Style::default().w_fill().pb(4))
                                    .children(|ui| {
                                        let (_, row) = ui
                                            .row()
                                            .w_fill()
                                            .min_h(60)
                                            .px(8)
                                            .gap(10)
                                            .items_center()
                                            .rounded(10.0)
                                            .when(is_active, move |c| c.bg(selected_bg))
                                            .hover(move |s| s.bg(hover_bg))
                                            .active(move |s| s.bg(active_bg))
                                            .children_with_response(|ui| {
                                                self.ensure_person_avatar(person.as_ref());
                                                let avatar = crate::ui::widgets::avatar_cache(
                                                    ui,
                                                    &self.avatars,
                                                    person.as_ref(),
                                                    36.0,
                                                    true,
                                                );
                                                let display_name = person.display_name.clone();
                                                let username = person.username.clone();
                                                let status_line = person.status_line(&self.l10n);
                                                let presence_color =
                                                    theme::presence_color(person.presence.as_ref());
                                                ui.hover_card(&avatar).w(240).children(|ui| {
                                                    rtf_label(
                                                        ui,
                                                        &display_name,
                                                        RtfOptions::new(
                                                            theme::FS_BODY,
                                                            18.0,
                                                            theme::TEXT,
                                                        )
                                                        .weight(FontWeight::MEDIUM),
                                                    );
                                                    ui.text(format_args!("@{username}"))
                                                        .text_sm()
                                                        .muted();
                                                    ui.row().gap(5).items_center().children(|ui| {
                                                        ui.container(
                                                            Style::default()
                                                                .w(6)
                                                                .h(6)
                                                                .rounded(999.0)
                                                                .bg(presence_color),
                                                        );
                                                        ui.text(status_line.as_str())
                                                            .text_sm()
                                                            .muted()
                                                            .tabular_nums(true);
                                                    });
                                                });
                                                ui.column().w_fill().gap(1).children(|ui| {
                                                    ui.row()
                                                        .w_fill()
                                                        .gap(4)
                                                        .items_center()
                                                        .children(|ui| {
                                                            rtf_label(
                                                                ui,
                                                                &person.display_name,
                                                                RtfOptions::new(
                                                                    theme::FS_BODY,
                                                                    18.0,
                                                                    theme::TEXT,
                                                                )
                                                                .weight(FontWeight::MEDIUM)
                                                                .truncate(true),
                                                            );
                                                            if person.meta.pinned {
                                                                crate::ui::widgets::icon(
                                                                    ui,
                                                                    "pin",
                                                                    11.0,
                                                                    ui.theme().accent,
                                                                );
                                                            }
                                                            ui.spacer();
                                                            if count > 0 {
                                                                ui.badge(count.min(99)).warning();
                                                            }
                                                        });
                                                    rtf_label(
                                                        ui,
                                                        &person.status_line(&self.l10n),
                                                        RtfOptions::new(
                                                            theme::FS_SMALL,
                                                            16.0,
                                                            theme::TEXT_MUTED,
                                                        )
                                                        .truncate(true),
                                                    );
                                                });
                                            });
                                        if row.clicked() {
                                            self.open_contact(person.id.clone());
                                        }
                                    });
                            }
                        });
                });
        });
    }

    pub(crate) fn render_contacts_page(&mut self, ui: &mut Ui<'_>) {
        let Some(person) = self
            .page_contact
            .as_ref()
            .and_then(|id| self.people.get(id))
            .cloned()
        else {
            let t = ui.theme();
            ui.container(pane_style(&t).w_fill()).children(|ui| {
                ui.empty(self.l10n.display("contacts-none-selected"))
                    .icon(cpui::IconName::Users)
                    .description(self.l10n.display("contacts-none-selected-body"));
            });
            return;
        };
        self.maybe_fetch_profile(&person.id);
        let t = ui.theme();
        ui.container(pane_style(&t).w_fill()).children(|ui| {
            ui.scroll().fill().children(|ui| {
                ui.row().w_fill().justify_center().children(|ui| {
                    ui.column().w_fill().max_w(720).children(|ui| {
                        self.render_person_panel(ui, person.as_ref(), true);
                    });
                });
            });
        });
    }

    pub(crate) fn render_person_panel(
        &mut self,
        ui: &mut Ui<'_>,
        person: &Person,
        show_message: bool,
    ) {
        let peer = person.id.as_str();
        self.ensure_person_avatar(person);
        self.ensure_profile_worlds(peer);
        let description = person
            .contact
            .as_ref()
            .and_then(|c| c.profile.as_ref())
            .and_then(|p| p.description.as_deref())
            .filter(|d| !d.trim().is_empty());
        let presence = person.presence.as_ref();
        let is_incoming = person.is_incoming();
        let is_outgoing = person.is_outgoing();
        let is_friend = person.is_friend();
        let pinned = person.meta.pinned;
        let note_editing = self.note_editing && self.note_edit_peer.as_deref() == Some(peer);
        let note = person.meta.note.as_str();
        let tags = &person.meta.tags;
        let username = person.username.as_str();
        let display = person.display_name.as_str();
        let status_line = person.status_line(&self.l10n);
        let status_key = if is_friend {
            "contact-status-friend"
        } else if is_incoming {
            "contact-status-incoming"
        } else if is_outgoing {
            "contact-status-outgoing"
        } else {
            "contact-status-none"
        };
        let is_contact = person.contact.is_some();
        let t = ui.theme();

        ui.column().w_fill().p(16).gap(12).children(|ui| {
            ui.row().w_fill().items_start().gap(14).children(|ui| {
                self.ensure_person_avatar(person);
                let avatar =
                    crate::ui::widgets::avatar_cache(ui, &self.avatars, person, 62.0, true);
                let panel_presence_color = theme::presence_color(presence);
                ui.hover_card(&avatar).w(260).children(|ui| {
                    rtf_label(
                        ui,
                        display,
                        RtfOptions::new(theme::FS_BODY, 18.0, theme::TEXT)
                            .weight(FontWeight::MEDIUM),
                    );
                    ui.text(format_args!("@{username}")).text_sm().muted();
                    ui.row().gap(5).items_center().children(|ui| {
                        ui.container(
                            Style::default()
                                .w(6)
                                .h(6)
                                .rounded(999.0)
                                .bg(panel_presence_color),
                        );
                        ui.text(status_line.as_str())
                            .text_sm()
                            .muted()
                            .tabular_nums(true);
                    });
                });
                ui.column().w_fill().gap(3).children(|ui| {
                    rtf_label(
                        ui,
                        display,
                        RtfOptions::new(22.0, 28.0, theme::TEXT).weight(FontWeight::SEMIBOLD),
                    );
                    ui.row().gap(6).items_center().children(|ui| {
                        ui.text(format_args!("@{username}")).text_sm().muted();
                        ui.text(self.l10n.display(status_key)).text_sm().muted();
                    });
                    ui.row().gap(5).items_center().children(|ui| {
                        let color = theme::presence_color(presence);
                        ui.container(Style::default().w(6).h(6).rounded(999.0).bg(color));
                        rtf_label(
                            ui,
                            &status_line,
                            RtfOptions::new(theme::FS_SMALL, 16.0, theme::TEXT_MUTED)
                                .truncate(true),
                        );
                    });
                });
            });

            if is_incoming {
                ui.container(
                    Style::row()
                        .w_fill()
                        .p(10)
                        .gap(8)
                        .items_center()
                        .rounded(8.0)
                        .bg(t.surface)
                        .border(1, t.border),
                )
                .children(|ui| {
                    ui.text(
                        self.l10n
                            .display_with("contacts-request-banner", &[("name", display)]),
                    )
                    .text_sm()
                    .w_fill();
                    if ui
                        .button(self.l10n.display("common-ignore"))
                        .small()
                        .clicked()
                    {
                        self.contact_action(peer, crate::net::ContactAction::Ignore);
                    }
                    if ui
                        .button(self.l10n.display("common-accept"))
                        .small()
                        .primary()
                        .clicked()
                    {
                        self.contact_action(peer, crate::net::ContactAction::Accept);
                    }
                });
            }

            ui.row()
                .w_fill()
                .flex_wrap()
                .gap(8)
                .items_center()
                .children(|ui| {
                    if show_message
                        && ui
                            .button(self.l10n.display("common-message"))
                            .primary()
                            .small()
                            .clicked()
                    {
                        self.open_thread(peer.to_string());
                    }
                    if ui
                        .button(self.l10n.display(if pinned {
                            "common-unpin"
                        } else {
                            "common-pin"
                        }))
                        .small()
                        .clicked()
                    {
                        self.toggle_pin(peer);
                    }
                    if ui
                        .button(self.l10n.display("common-copy-id"))
                        .small()
                        .clicked()
                    {
                        self.copy_to_clipboard(peer.to_string());
                    }
                    if person.is_blocked() {
                        if ui
                            .button(self.l10n.display("common-unblock"))
                            .small()
                            .outline()
                            .clicked()
                        {
                            self.contact_action(peer, crate::net::ContactAction::Add);
                        }
                    } else if is_friend || is_outgoing {
                        if ui
                            .button(self.l10n.display("common-block"))
                            .small()
                            .outline()
                            .clicked()
                        {
                            self.contact_action(peer, crate::net::ContactAction::Block);
                        }
                    }
                    if !is_friend && !is_incoming && !is_outgoing {
                        if ui
                            .button(self.l10n.display("common-add-contact"))
                            .small()
                            .outline()
                            .clicked()
                        {
                            self.contact_action(peer, crate::net::ContactAction::Add);
                        }
                    }
                    if is_outgoing {
                        if ui
                            .button(self.l10n.display("common-cancel-request"))
                            .small()
                            .outline()
                            .clicked()
                        {
                            self.contact_action(peer, crate::net::ContactAction::Ignore);
                        }
                    }
                });

            divider_h(ui);

            ui.column().w_fill().gap(5).children(|ui| {
                section_label(ui, &self.l10n.text("contacts-about"));
                match description {
                    Some(description) => {
                        rtf_label(
                            ui,
                            description,
                            RtfOptions::new(12.5, 19.0, theme::TEXT_DIM)
                                .emphasis()
                                .selectable(true),
                        );
                    }
                    None => {
                        ui.text(self.l10n.display("contacts-no-description"))
                            .text_sm()
                            .muted();
                    }
                }
            });

            if self.profile_worlds_for.as_deref() == Some(peer) {
                ui.column().w_fill().gap(5).children(|ui| {
                    section_label(ui, &self.l10n.text("profile-worlds"));
                    if self.profile_worlds_loading {
                        ui.row().gap(6).items_center().children(|ui| {
                            ui.spinner().size(14);
                            ui.text(self.l10n.display("profile-worlds-loading"))
                                .text_sm()
                                .muted();
                        });
                    } else if self.profile_worlds_error.is_some() {
                        let red = ui.theme().danger;
                        ui.text(self.l10n.display("profile-worlds-error"))
                            .text_color(red)
                            .text_sm();
                    } else if self.profile_worlds.is_empty() {
                        ui.text(self.l10n.display("profile-worlds-empty"))
                            .text_sm()
                            .muted();
                    } else {
                        for world in &self.profile_worlds {
                            if ui
                                .button(plain_text(&world.name))
                                .small()
                                .ghost()
                                .w_fill()
                                .clicked()
                            {
                                let owner = world.owner_id.as_deref().unwrap_or("");
                                crate::state::open_external(format!(
                                    "https://go.resonite.com/world/{owner}/{}",
                                    world.id
                                ));
                            }
                        }
                    }
                });
            }

            if let Some(presence) = presence {
                ui.column().w_fill().gap(6).children(|ui| {
                    section_label(ui, &self.l10n.text("contacts-presence"));
                    ui.description_list().children(|list| {
                        if let Some(session) = &presence.session {
                            let session_name = session
                                .name
                                .as_deref()
                                .map(|name| plain_text(name).to_string())
                                .filter(|name| !name.trim().is_empty())
                                .unwrap_or_else(|| self.l10n.text("contacts-unnamed-session"));
                            list.item(self.l10n.display("contacts-session"))
                                .text(session_name);
                            list.item(self.l10n.display("contacts-population"))
                                .children(|ui| {
                                    ui.text(format_args!(
                                        "{} / {}",
                                        session.active_users, session.max_users
                                    ))
                                    .w_fill()
                                    .tabular_nums(true);
                                });
                        }
                        if let Some(app) = &presence.app_version {
                            list.item(self.l10n.display("contacts-client"))
                                .text(app.as_str());
                        }
                        if presence.online && presence.session_type != SessionType::GraphicalClient
                        {
                            list.item(self.l10n.display("contacts-mode"))
                                .text(session_type_label(presence.session_type, &self.l10n));
                        }
                        if !presence.online
                            && let Some(last) = person.meta.last_seen_online
                        {
                            let ago = format::ago(last, &self.l10n);
                            let date = format::full_date(last, &self.l10n);
                            list.item(self.l10n.display("contacts-last-seen"))
                                .children(|ui| {
                                    ui.text(self.l10n.display_with(
                                        "contacts-last-seen-value",
                                        &[("ago", ago.as_str()), ("date", date.as_str())],
                                    ))
                                    .w_fill()
                                    .tabular_nums(true);
                                });
                        }
                    });
                });
            }

            divider_h(ui);

            ui.column().w_fill().gap(8).children(|ui| {
                section_label(ui, &self.l10n.text("contacts-tags"));
                ui.row()
                    .w_fill()
                    .flex_wrap()
                    .gap(5)
                    .items_center()
                    .children(|ui| {
                        for item in tags {
                            let tag = item.as_str();
                            ui.row().gap(2).items_center().children(|ui| {
                                ui.badge(tag);
                                if ui
                                    .button(self.l10n.display("common-remove"))
                                    .ghost()
                                    .small()
                                    .icon(crate::ui::widgets::map_icon("x"))
                                    .icon_only()
                                    .tooltip(self.l10n.display("common-remove"))
                                    .clicked()
                                {
                                    self.remove_tag(peer, tag);
                                }
                            });
                        }
                    });
                ui.row().w_fill().gap(6).items_center().children(|ui| {
                    if ui
                        .text_input(&mut self.tag_input)
                        .placeholder(self.l10n.display("placeholder-tag"))
                        .aria_label(self.l10n.display("placeholder-tag"))
                        .reject_multiline_paste()
                        .submitted()
                    {
                        self.add_tag();
                    }
                    if ui.button(self.l10n.display("common-add")).clicked() {
                        self.add_tag();
                    }
                });
            });

            divider_h(ui);

            ui.column().w_fill().gap(8).children(|ui| {
                ui.row().w_fill().items_center().children(|ui| {
                    section_label(ui, &self.l10n.text("contacts-private-note"));
                    ui.spacer();
                    if !note_editing {
                        let label_key = if note.is_empty() {
                            "contacts-add-note"
                        } else {
                            "contacts-edit-note"
                        };
                        if ui
                            .button(self.l10n.display(label_key))
                            .link()
                            .small()
                            .clicked()
                        {
                            self.start_note_edit();
                        }
                    }
                });
                if note_editing {
                    ui.text_input(&mut self.note_input)
                        .placeholder(self.l10n.display("placeholder-note"))
                        .aria_label(self.l10n.display("placeholder-note"))
                        .reject_multiline_paste();
                    ui.row().w_fill().justify_end().gap(8).children(|ui| {
                        if ui
                            .button(self.l10n.display("common-cancel"))
                            .small()
                            .clicked()
                        {
                            self.cancel_note_edit();
                        }
                        if ui
                            .button(self.l10n.display("contacts-save-note"))
                            .small()
                            .primary()
                            .clicked()
                        {
                            self.save_note();
                        }
                    });
                } else if note.is_empty() {
                    ui.text(self.l10n.display("contacts-note-empty"))
                        .text_sm()
                        .muted();
                } else {
                    ui.text(note).text_sm().selectable();
                }
            });

            divider_h(ui);

            ui.column().w_fill().gap(7).children(|ui| {
                section_label(ui, &self.l10n.text("contacts-details"));
                ui.description_list().children(|list| {
                    list.item(self.l10n.display("contacts-username"))
                        .text(username);
                    list.item(self.l10n.display("contacts-user-id")).text(peer);
                    if let Some(registered) = person.registered_at {
                        list.item(self.l10n.display("contacts-registered"))
                            .children(|ui| {
                                ui.text(format::full_date(registered, &self.l10n))
                                    .w_fill()
                                    .tabular_nums(true);
                            });
                    }
                    if let Some(thread) = self.threads.iter().find(|t| t.peer_id.as_str() == peer) {
                        list.item(self.l10n.display("contacts-last-message"))
                            .children(|ui| {
                                ui.text(format::list_time(thread.at, &self.l10n))
                                    .w_fill()
                                    .tabular_nums(true);
                            });
                    }
                });
            });

            if is_contact && (is_friend || is_outgoing) {
                ui.separator();
                if ui
                    .button(self.l10n.display("common-remove-contact"))
                    .small()
                    .outline()
                    .clicked()
                {
                    self.dialog = Dialog::RemoveContact {
                        peer_id: peer.to_string(),
                    };
                }
            }
        });
    }
}

fn request_rank(person: &Person) -> u8 {
    if person.is_incoming() {
        0
    } else if person.is_outgoing() {
        1
    } else {
        2
    }
}

pub(crate) enum ContactListRow {
    Header(&'static str),
    Person(Arc<Person>),
    Empty,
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

fn session_type_label(kind: SessionType, l10n: &crate::i18n::Localizer) -> String {
    l10n.text(match kind {
        SessionType::GraphicalClient => "session-type-in-game",
        SessionType::Headless => "session-type-headless",
        SessionType::ChatClient => "session-type-chat",
        SessionType::Bot => "session-type-bot",
        _ => "session-type-unknown",
    })
}
