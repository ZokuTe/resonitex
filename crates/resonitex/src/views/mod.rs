use gpui::{AnyElement, ClipboardItem, Context, MouseButton, Rgba, Window, div, prelude::*, px};
use resonite_api::models::OnlineStatus;

use crate::state::{BannerTone, ConnState, Dialog, Page, Person, Root};
use crate::theme;
use crate::ui::rtf::{RtfOptions, rtf_label};
use crate::ui::widgets::{avatar, icon, icon_button, section_label};

mod activity;
mod chats;
mod contacts;
mod discover;
pub(crate) mod inventory;
mod login;
mod mods;
mod settings;
mod status;
mod worlds;

impl Root {
    pub(crate) fn render_root(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if self.screen == crate::state::Screen::Login {
            return self.render_login(window, cx);
        }
        self.render_shell(window, cx)
    }

    fn render_shell(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let page = self.page;
        let rail = self.render_rail(window, cx);
        let list = match page {
            Page::Chats | Page::Contacts => Some(self.render_list(window, cx)),
            _ => None,
        };
        let content = match page {
            Page::Chats => self.render_chats(window, cx),
            Page::Worlds => self.render_worlds(window, cx),
            Page::Discover => self.render_discover(window, cx),
            Page::Mods => self.render_mods(window, cx),
            Page::Status => self.render_status(window, cx),
            Page::Inventory => self.render_inventory(window, cx),
            Page::Contacts => self.render_contacts_page(window, cx),
            Page::Activity => self.render_activity(window, cx),
            Page::Settings => self.render_settings(window, cx),
        };

        let titlebar = self.render_titlebar(cx);
        let mut sheet = div()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .flex()
            .rounded_tl(px(theme::WINDOW_RADIUS))
            .overflow_hidden()
            .bg(theme::c(theme::RAIL));
        if let Some(list) = list {
            sheet = sheet.child(
                div()
                    .h_full()
                    .flex_shrink_0()
                    .rounded_tl(px(theme::WINDOW_RADIUS))
                    .overflow_hidden()
                    .child(list),
            );
            sheet = sheet.child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .overflow_hidden()
                    .child(content),
            );
        } else {
            sheet = sheet.child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .rounded_tl(px(theme::WINDOW_RADIUS))
                    .overflow_hidden()
                    .child(content),
            );
        }
        let body = div().flex_1().min_h_0().flex().child(rail).child(sheet);

        let mut root = div()
            .flex()
            .flex_col()
            .size_full()
            .rounded(px(theme::WINDOW_RADIUS))
            .overflow_hidden()
            .bg(theme::c(theme::RAIL))
            .font_family(theme::FONT)
            .text_size(px(theme::FS_BODY))
            .text_color(theme::c(theme::TEXT))
            .child(titlebar)
            .child(body);

        let overlays = self.render_overlays(window, cx);
        root = root.child(overlays);
        root.into_any_element()
    }

    fn render_titlebar(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let me = self.me_person();
        let settings_active = self.page == Page::Settings;
        let conn = self.conn.clone();
        let status_dot = if matches!(conn, ConnState::Connected | ConnState::Demo) {
            online_status_color(self.online_status)
        } else {
            conn.color()
        };
        let menu_open = self.user_menu_open;
        let avatar = me
            .as_ref()
            .map(|person| avatar(&self.avatars, person, 26.0).into_any_element())
            .unwrap_or_else(|| {
                div()
                    .size(px(26.0))
                    .rounded_full()
                    .bg(theme::c(theme::CARD))
                    .into_any_element()
            });

        div()
            .h(px(theme::TITLEBAR_HEIGHT))
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_between()
            .px(px(10.0))
            .bg(theme::c(theme::RAIL))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .child(icon_button(
                        "titlebar-sidebar",
                        "panel",
                        15.0,
                        theme::c(theme::TEXT_MUTED),
                        cx.listener(|this, _, _, cx| this.toggle_sidebar(cx)),
                    ))
                    .child(icon_button(
                        "titlebar-refresh",
                        "refresh",
                        15.0,
                        theme::c(theme::TEXT_MUTED),
                        cx.listener(|this, _, _, cx| this.refresh_current_page(cx)),
                    ))
                    .child(div().w(px(10.0)))
                    .child(
                        div()
                            .max_w(px(220.0))
                            .truncate()
                            .text_size(px(theme::FS_SMALL))
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(theme::c(theme::TEXT_DIM))
                            .child(self.page_label(self.page)),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .h_full()
                    .on_mouse_down(MouseButton::Left, |_, window, _| window.start_window_move()),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .child(
                        div()
                            .id("titlebar-me")
                            .relative()
                            .flex()
                            .items_center()
                            .justify_center()
                            .size(px(32.0))
                            .rounded_full()
                            .cursor_pointer()
                            .when(menu_open, |el| el.bg(theme::c(theme::HOVER)))
                            .hover(|s| s.bg(theme::c(theme::HOVER)))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.user_menu_open = !this.user_menu_open;
                                cx.notify();
                            }))
                            .child(avatar)
                            .child(
                                div()
                                    .absolute()
                                    .right(px(2.0))
                                    .bottom(px(2.0))
                                    .size(px(7.0))
                                    .rounded_full()
                                    .bg(status_dot)
                                    .border_1()
                                    .border_color(theme::c(theme::RAIL)),
                            ),
                    )
                    .child(icon_button(
                        "titlebar-settings",
                        "settings",
                        16.0,
                        if settings_active {
                            theme::c(theme::accent())
                        } else {
                            theme::c(theme::TEXT_MUTED)
                        },
                        cx.listener(|this, _, _, cx| this.set_page(Page::Settings, cx)),
                    )),
            )
            .into_any_element()
    }

    fn render_rail(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let expanded = self.sidebar_expanded;
        let width = self.sidebar_width();
        let mut items = Vec::new();
        for page in [
            Page::Chats,
            Page::Worlds,
            Page::Discover,
            Page::Mods,
            Page::Status,
            Page::Inventory,
            Page::Contacts,
            Page::Activity,
        ] {
            let active = self.page == page;
            let id = match page {
                Page::Chats => "rail-chats",
                Page::Worlds => "rail-worlds",
                Page::Discover => "rail-discover",
                Page::Status => "rail-status",
                Page::Inventory => "rail-inventory",
                Page::Contacts => "rail-contacts",
                Page::Mods => "rail-mods",
                Page::Activity => "rail-activity",
                Page::Settings => "rail-settings",
            };
            let label = self.page_label(page);
            let badge = if page == Page::Chats {
                self.unread_total()
            } else if page == Page::Mods {
                self.mods_prereq_alert_count()
            } else {
                0
            };
            let mut item = div()
                .id(id)
                .flex()
                .items_center()
                .gap(px(10.0))
                .h(px(40.0))
                .rounded(px(9.0))
                .cursor_pointer()
                .when(expanded, |el| el.w_full().px(px(9.0)))
                .when(!expanded, |el| el.w(px(40.0)).justify_center())
                .when(active, |el| el.bg(theme::c(theme::accent_wash())))
                .when(!active, |el| el.hover(|s| s.bg(theme::c(theme::HOVER))))
                .on_click(cx.listener(move |this, _, _, cx| this.set_page(page, cx)))
                .child(icon(
                    page.icon(),
                    18.0,
                    if active {
                        theme::c(theme::accent())
                    } else {
                        theme::c(theme::TEXT_MUTED)
                    },
                ));
            if expanded {
                item = item
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(px(theme::FS_SMALL))
                            .text_color(if active {
                                theme::c(theme::TEXT)
                            } else {
                                theme::c(theme::TEXT_DIM)
                            })
                            .child(label),
                    )
                    .when(badge > 0, |el| {
                        el.child(crate::ui::widgets::badge(
                            badge.min(99).to_string(),
                            theme::accent(),
                            theme::on_accent(),
                        ))
                    });
            }
            if !expanded && badge > 0 {
                item = item.child(
                    div()
                        .absolute()
                        .top(px(7.0))
                        .right(px(7.0))
                        .size(px(6.0))
                        .rounded_full()
                        .bg(theme::c(theme::accent())),
                );
            }
            items.push(item.into_any_element());
        }

        div()
            .w(px(width))
            .h_full()
            .flex_shrink_0()
            .flex()
            .flex_col()
            .px(px(8.0))
            .pt(px(0.0))
            .pb(px(8.0))
            .gap(px(3.0))
            .bg(theme::c(theme::RAIL))
            .children(items)
            .into_any_element()
    }

    fn online_status_text(&self, status: OnlineStatus) -> String {
        self.l10n.text(match status {
            OnlineStatus::Invisible => "presence-invisible",
            OnlineStatus::Away => "presence-away",
            OnlineStatus::Busy => "presence-busy",
            OnlineStatus::Online => "presence-online",
            OnlineStatus::Sociable => "presence-sociable",
            OnlineStatus::Offline => "presence-offline",
        })
    }

    fn page_label(&self, page: Page) -> String {
        self.l10n.text(match page {
            Page::Chats => "chats-title",
            Page::Worlds => "nav-worlds",
            Page::Discover => "discover-title",
            Page::Mods => "mods-title",
            Page::Status => "nav-status",
            Page::Inventory => "nav-inventory",
            Page::Contacts => "contacts-title",
            Page::Activity => "activity-title",
            Page::Settings => "settings-title",
        })
    }

    fn render_list(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        match self.page {
            Page::Chats => self.render_thread_list(window, cx),
            Page::Contacts => self.render_contact_list(window, cx),
            _ => div().into_any_element(),
        }
    }

    fn render_overlays(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let mut layer = div().absolute().top_0().left_0().size_full().child(div());

        if self.user_menu_open {
            let backdrop = div()
                .id("menu-backdrop")
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .on_click(cx.listener(|this, _, _, cx| {
                    this.user_menu_open = false;
                    cx.notify();
                }));
            layer = layer
                .child(backdrop)
                .child(self.render_user_menu(window, cx));
        }

        if !matches!(self.dialog, Dialog::None) {
            let dialog = match self.dialog.clone() {
                Dialog::AddContact => self.render_add_dialog(window, cx),
                Dialog::RemoveContact { peer_id } => self.render_remove_dialog(&peer_id, cx),
                Dialog::ClearHistory => self.render_clear_history_dialog(cx),
                Dialog::NewFolder => self.render_new_folder_dialog(window, cx),
                Dialog::DeleteRecord { id } => self.render_delete_record_dialog(&id, cx),
                Dialog::GameMigration => self.render_game_migration_dialog(window, cx),
                Dialog::UninstallMod { mod_id } => self.render_uninstall_mod_dialog(&mod_id, cx),
                Dialog::None => div().into_any_element(),
            };
            layer = layer.child(dialog);
        }

        if let Some(banner) = self.banner.clone() {
            let (bg, border, fg, icon_name) = match banner.tone {
                BannerTone::Info => (theme::CARD, theme::BORDER_STRONG, theme::TEXT, "check"),
                BannerTone::Error => (theme::DARK_RED, theme::SUB_RED, theme::RED, "alert"),
            };
            layer = layer.child(
                div()
                    .absolute()
                    .top(px(theme::TITLEBAR_HEIGHT + 8.0))
                    .left_0()
                    .right_0()
                    .flex()
                    .justify_center()
                    .child(
                        div()
                            .id("banner")
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .h(px(32.0))
                            .px(px(12.0))
                            .rounded(px(8.0))
                            .bg(theme::c(bg))
                            .border_1()
                            .border_color(theme::c(border))
                            .text_size(px(theme::FS_SMALL))
                            .text_color(theme::c(fg))
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _, _, cx| this.dismiss_banner(cx)))
                            .child(icon(icon_name, 13.0, theme::c(fg)))
                            .child(rtf_label(
                                &banner.text,
                                RtfOptions::new(theme::FS_SMALL, 16.0, fg),
                            )),
                    ),
            );
        }

        layer.into_any_element()
    }

    fn render_user_menu(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let me = self.me.clone();
        let name = me
            .as_ref()
            .map(|u| u.display_name().to_string())
            .unwrap_or_else(|| self.l10n.text("common-signed-in"));
        let username = me
            .as_ref()
            .map(|u| format!("@{}", u.username))
            .unwrap_or_default();
        let user_id = self.me_id.clone();
        let copy_id = user_id.clone();

        div()
            .absolute()
            .right(px(12.0))
            .top(px(theme::TITLEBAR_HEIGHT + 8.0))
            .w(px(236.0))
            .flex()
            .flex_col()
            .p(px(6.0))
            .rounded(px(theme::RADIUS_LG))
            .bg(theme::c(theme::PANEL))
            .border_1()
            .border_color(theme::c(theme::BORDER_STRONG))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .px(px(10.0))
                    .py(px(8.0))
                    .child(
                        div().w_full().min_w_0().child(rtf_label(
                            &name,
                            RtfOptions::new(theme::FS_BODY, 18.0, theme::TEXT)
                                .weight(gpui::FontWeight::SEMIBOLD)
                                .truncate(true),
                        )),
                    )
                    .child(
                        div()
                            .text_size(px(theme::FS_SMALL))
                            .text_color(theme::c(theme::TEXT_MUTED))
                            .child(username),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(5.0))
                            .child(
                                div()
                                    .size(px(6.0))
                                    .rounded_full()
                                    .bg(online_status_color(self.online_status)),
                            )
                            .child(
                                div()
                                    .text_size(px(theme::FS_MICRO))
                                    .text_color(theme::c(theme::TEXT_FAINT))
                                    .child(self.online_status_text(self.online_status)),
                            ),
                    ),
            )
            .child(div().h(px(1.0)).bg(theme::c(theme::BORDER)).mx(px(6.0)))
            .child(
                div()
                    .px(px(10.0))
                    .pt(px(7.0))
                    .pb(px(2.0))
                    .child(section_label(self.l10n.text("menu-status"))),
            )
            .children(
                [
                    OnlineStatus::Sociable,
                    OnlineStatus::Online,
                    OnlineStatus::Away,
                    OnlineStatus::Busy,
                    OnlineStatus::Invisible,
                ]
                .into_iter()
                .map(|status| {
                    let active = self.online_status == status;
                    status_menu_row(
                        status,
                        self.online_status_text(status),
                        active,
                        cx.listener(move |this, _, _, cx| this.set_online_status(status, cx)),
                    )
                }),
            )
            .child(div().h(px(1.0)).bg(theme::c(theme::BORDER)).mx(px(6.0)))
            .child(menu_row(
                "menu-copy-id",
                "copy",
                self.l10n.text("menu-copy-id"),
                move |_, _, app| {
                    app.write_to_clipboard(ClipboardItem::new_string(copy_id.clone()));
                },
            ))
            .child(menu_row(
                "menu-signout",
                "logout",
                self.l10n.text("common-sign-out"),
                cx.listener(|this, _, _, cx| this.logout_stored(cx)),
            ))
            .into_any_element()
    }

    fn render_clear_history_dialog(&mut self, cx: &mut Context<Self>) -> AnyElement {
        dialog_panel(
            self.l10n.text("dialog-clear-history-title"),
            div()
                .text_size(px(12.5))
                .line_height(px(19.0))
                .text_color(theme::c(theme::TEXT_DIM))
                .child(self.l10n.text("dialog-clear-history-body"))
                .into_any_element(),
            div()
                .flex()
                .justify_end()
                .gap(px(8.0))
                .child(crate::ui::widgets::secondary_button(
                    "dialog-cancel-clear",
                    self.l10n.text("common-cancel"),
                    cx.listener(|this, _, _, cx| {
                        this.dialog = Dialog::None;
                        cx.notify();
                    }),
                ))
                .child(crate::ui::widgets::danger_button(
                    "dialog-confirm-clear",
                    self.l10n.text("dialog-clear-history-confirm"),
                    cx.listener(|this, _, _, cx| {
                        this.clear_history(cx);
                        this.dialog = Dialog::None;
                        cx.notify();
                    }),
                ))
                .into_any_element(),
            cx,
        )
    }

    fn render_remove_dialog(&mut self, peer_id: &str, cx: &mut Context<Self>) -> AnyElement {
        let person = self.people.get(peer_id);
        let name = person
            .map(|p| p.display_name.clone())
            .unwrap_or_else(|| peer_id.to_string());
        let peer = peer_id.to_string();
        dialog_panel(
            self.l10n.text("dialog-remove-title"),
            div()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(
                    div()
                        .text_size(px(13.0))
                        .text_color(theme::c(theme::TEXT_DIM))
                        .child(
                            self.l10n
                                .text_with("dialog-remove-body", &[("name", name.as_str())]),
                        ),
                )
                .child(
                    div()
                        .text_size(px(12.0))
                        .line_height(px(18.0))
                        .text_color(theme::c(theme::TEXT_MUTED))
                        .child(self.l10n.text("dialog-remove-note")),
                )
                .into_any_element(),
            div()
                .flex()
                .justify_end()
                .gap(px(8.0))
                .child(crate::ui::widgets::secondary_button(
                    "dialog-cancel-remove",
                    self.l10n.text("common-cancel"),
                    cx.listener(|this, _, _, cx| {
                        this.dialog = Dialog::None;
                        cx.notify();
                    }),
                ))
                .child(crate::ui::widgets::danger_button(
                    "dialog-confirm-remove",
                    self.l10n.text("common-remove"),
                    cx.listener(move |this, _, _, cx| {
                        this.contact_action(&peer, crate::net::ContactAction::Remove, cx);
                    }),
                ))
                .into_any_element(),
            cx,
        )
    }

    pub(crate) fn me_person(&self) -> Option<Person> {
        self.me.as_ref().map(|user| Person {
            id: user.id.clone(),
            username: user.username.clone(),
            display_name: user.display_name().to_string(),
            icon_url: user.profile.as_ref().and_then(|p| p.icon_asset_url()),
            registered_at: user.registration_date,
            contact: None,
            meta: Default::default(),
            presence: None,
        })
    }
}

fn online_status_color(status: OnlineStatus) -> Rgba {
    theme::c(match status {
        OnlineStatus::Away => theme::YELLOW,
        OnlineStatus::Busy => theme::RED,
        OnlineStatus::Online => theme::GREEN,
        OnlineStatus::Sociable => theme::BLUE,
        OnlineStatus::Invisible | OnlineStatus::Offline => theme::TEXT_FAINT,
    })
}

fn status_menu_row(
    status: OnlineStatus,
    label: impl Into<gpui::SharedString>,
    active: bool,
    on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + 'static,
) -> AnyElement {
    let label: gpui::SharedString = label.into();
    div()
        .id(gpui::ElementId::Name(
            format!("menu-status-{}", status.code()).into(),
        ))
        .flex()
        .items_center()
        .gap(px(8.0))
        .h(px(32.0))
        .px(px(10.0))
        .rounded(px(theme::RADIUS_SM))
        .cursor_pointer()
        .when(active, |el| el.bg(theme::c(theme::accent_wash())))
        .when(!active, |el| el.hover(|s| s.bg(theme::c(theme::HOVER))))
        .on_click(on_click)
        .child(
            div()
                .size(px(7.0))
                .rounded_full()
                .bg(online_status_color(status)),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_size(px(theme::FS_SMALL))
                .text_color(if active {
                    theme::c(theme::TEXT)
                } else {
                    theme::c(theme::TEXT_DIM)
                })
                .child(label),
        )
        .when(active, |el| {
            el.child(icon("check", 11.0, theme::c(theme::accent())))
        })
        .into_any_element()
}

fn menu_row(
    id: &'static str,
    icon_name: &'static str,
    label: impl Into<gpui::SharedString>,
    on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + 'static,
) -> AnyElement {
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(9.0))
        .h(px(32.0))
        .px(px(10.0))
        .rounded(px(6.0))
        .cursor_pointer()
        .text_size(px(theme::FS_SMALL))
        .text_color(theme::c(theme::TEXT_DIM))
        .hover(|s| s.bg(theme::c(theme::HOVER)))
        .on_click(on_click)
        .child(icon(icon_name, 14.0, theme::c(theme::TEXT_MUTED)))
        .child(label.into())
        .into_any_element()
}

pub(crate) fn dialog_panel(
    title: impl Into<gpui::SharedString>,
    body: AnyElement,
    actions: AnyElement,
    cx: &mut Context<Root>,
) -> AnyElement {
    div()
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .bg(theme::alpha(theme::OVERLAY, 0.55))
        .child(
            div()
                .w(px(460.0))
                .max_h(px(560.0))
                .flex()
                .flex_col()
                .gap(px(14.0))
                .p(px(18.0))
                .rounded(px(theme::RADIUS_LG))
                .bg(theme::c(theme::PANEL))
                .border_1()
                .border_color(theme::c(theme::BORDER_STRONG))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_size(px(theme::FS_TITLE))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .child(title.into()),
                        )
                        .child(icon_button(
                            "dialog-close",
                            "x",
                            14.0,
                            theme::c(theme::TEXT_MUTED),
                            cx.listener(|this, _, _, cx| {
                                this.dialog = Dialog::None;
                                cx.notify();
                            }),
                        )),
                )
                .child(body)
                .child(actions),
        )
        .into_any_element()
}
