use std::path::Path;

use gpui::{AnyElement, ClickEvent, ClipboardItem, Context, Entity, Window, div, prelude::*, px};

use crate::format;
use crate::game::GamePathField;
use crate::i18n::Language;
use crate::prefs::{CloseAction, NotificationSetting};
use crate::state::{Dialog, Root, SettingsTab};
use crate::theme::{self, Accent};
use crate::ui::input::Input;
use crate::ui::widgets::{
    PillTone, danger_button, danger_button_disabled, filter_pill, icon, icon_button, pill_button,
    primary_button, secondary_button, section_label,
};

impl Root {
    pub(crate) fn render_settings(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let tab = self.settings_tab;
        let tabs = SettingsTab::ALL
            .iter()
            .map(|tab| {
                let tab = *tab;
                settings_tab_pill(
                    tab,
                    self.l10n.text(tab.label_key()),
                    self.settings_tab == tab,
                    cx.listener(move |this, _, _, cx| this.set_settings_tab(tab, cx)),
                )
            })
            .collect::<Vec<_>>();
        let content = match tab {
            SettingsTab::Account => self.settings_account(cx),
            SettingsTab::Appearance => self.settings_appearance(cx),
            SettingsTab::Notifications => self.settings_notifications(cx),
            SettingsTab::Game => self.settings_game(cx),
            SettingsTab::Data => self.settings_data(cx),
            SettingsTab::About => self.settings_about(cx),
        };

        let scroll = div()
            .id("settings-scroll")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .child(
                div()
                    .w_full()
                    .max_w(px(740.0))
                    .mx_auto()
                    .px(px(28.0))
                    .pt(px(34.0))
                    .pb(px(28.0))
                    .flex()
                    .flex_col()
                    .gap(px(26.0))
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .justify_start()
                            .gap(px(6.0))
                            .children(tabs),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(4.0))
                            .child(
                                div()
                                    .text_size(px(theme::FS_PAGE_TITLE + 1.0))
                                    .line_height(px(theme::PAGE_TITLE_LINE + 2.0))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .child(self.l10n.text(tab.title_key())),
                            )
                            .child(
                                div()
                                    .max_w(px(640.0))
                                    .text_size(px(theme::FS_SMALL))
                                    .line_height(px(18.0))
                                    .text_color(theme::c(theme::TEXT_MUTED))
                                    .child(self.l10n.text(tab.description_key())),
                            ),
                    )
                    .children(content),
            );

        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .rounded_tl(px(theme::WINDOW_RADIUS))
            .bg(theme::c(theme::BG))
            .child(scroll)
            .into_any_element()
    }

    fn settings_account(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let me = self.me_person();
        let name = self
            .me
            .as_ref()
            .map(|u| u.display_name().to_string())
            .unwrap_or_else(|| self.l10n.text("common-signed-in"));
        let username = self
            .me
            .as_ref()
            .map(|u| format!("@{}", u.username))
            .unwrap_or_default();
        let me_id = self.me_id.clone();
        let copy_id = me_id.clone();
        let demo = self.demo;
        let avatars = &self.avatars;
        let account = div()
            .flex()
            .items_center()
            .gap(px(14.0))
            .p(px(14.0))
            .rounded(px(theme::RADIUS_MD))
            .border_1()
            .border_color(theme::c(theme::BORDER))
            .bg(theme::c(theme::PANEL))
            .child(
                me.as_ref()
                    .map(|person| {
                        crate::ui::widgets::avatar_with_dot(avatars, person, 44.0, theme::BG, true)
                            .into_any_element()
                    })
                    .unwrap_or_else(|| div().into_any_element()),
            )
            .child(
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
                            .gap(px(6.0))
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(px(15.0))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .child(crate::ui::rtf::plain_text(&name)),
                            )
                            .when(demo, |el| {
                                el.child(crate::ui::widgets::badge(
                                    self.l10n.text("status-demo"),
                                    theme::accent_dim(),
                                    theme::accent(),
                                ))
                            }),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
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
                                    .text_size(px(10.5))
                                    .text_color(theme::c(theme::TEXT_FAINT))
                                    .child(me_id),
                            )
                            .child(icon_button(
                                "settings-copy-id",
                                "copy",
                                12.0,
                                theme::c(theme::TEXT_FAINT),
                                move |_, _, app| {
                                    app.write_to_clipboard(ClipboardItem::new_string(
                                        copy_id.clone(),
                                    ));
                                },
                            )),
                    ),
            )
            .child(danger_button(
                "settings-signout",
                self.l10n.text("common-sign-out"),
                cx.listener(|this, _, _, cx| this.logout_stored(cx)),
            ));

        let conn = self.conn.clone();
        let telemetry = self.telemetry;
        let connection = div()
            .flex()
            .flex_col()
            .gap(px(9.0))
            .px(px(14.0))
            .py(px(12.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(7.0))
                    .child(div().size(px(6.0)).rounded_full().bg(conn.color()))
                    .child(
                        div()
                            .text_size(px(12.5))
                            .text_color(theme::c(theme::TEXT_DIM))
                            .child(conn.label(&self.l10n)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .text_size(px(11.0))
                            .text_color(theme::c(theme::TEXT_FAINT))
                            .child("api.resonite.com"),
                    )
                    .child(secondary_button(
                        "settings-refresh",
                        self.l10n.text("common-refresh"),
                        cx.listener(|this, _, _, cx| {
                            this.refresh_contacts(cx);
                            this.net.send(crate::net::Command::Ping);
                            this.net.send(crate::net::Command::RefreshStats);
                        }),
                    )),
            )
            .when_some(telemetry, |el, (users, sessions)| {
                el.child(
                    div()
                        .text_size(px(11.5))
                        .text_color(theme::c(theme::TEXT_MUTED))
                        .child(self.l10n.text_with(
                            "settings-players",
                            &[
                                ("users", format::number(users).as_str()),
                                ("sessions", format::number(sessions).as_str()),
                            ],
                        )),
                )
            })
            .child(
                div()
                    .text_size(px(11.0))
                    .line_height(px(16.0))
                    .text_color(theme::c(theme::TEXT_FAINT))
                    .child(self.l10n.text("settings-api-description")),
            );

        let profile = div()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .p(px(14.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .child(
                        div()
                            .w(px(86.0))
                            .flex_shrink_0()
                            .text_size(px(12.0))
                            .text_color(theme::c(theme::TEXT_MUTED))
                            .child(self.l10n.text("profile-tagline")),
                    )
                    .child(div().flex_1().child(self.profile_tagline.clone())),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .child(
                        div()
                            .w(px(86.0))
                            .flex_shrink_0()
                            .text_size(px(12.0))
                            .text_color(theme::c(theme::TEXT_MUTED))
                            .child(self.l10n.text("profile-bio")),
                    )
                    .child(div().flex_1().child(self.profile_bio.clone())),
            )
            .child(div().flex().justify_end().child(primary_button(
                "settings-profile-save",
                if self.profile_saving {
                    self.l10n.text("profile-saving")
                } else {
                    self.l10n.text("profile-save")
                },
                cx.listener(|this, _, _, cx| this.save_profile(cx)),
            )));

        vec![
            account.into_any_element(),
            settings_group(
                self.l10n.text("settings-profile"),
                vec![profile.into_any_element()],
            ),
            settings_group(
                self.l10n.text("settings-connection"),
                vec![connection.into_any_element()],
            ),
        ]
    }

    fn settings_appearance(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let current = self
            .prefs
            .accent
            .as_deref()
            .map(Accent::from_code)
            .unwrap_or(Accent::Orange);
        let mut accents = div().flex().flex_wrap().gap(px(6.0)).w_full();
        for accent in Accent::ALL {
            let selected = current == accent;
            accents = accents.child(
                div()
                    .id(gpui::ElementId::Name(
                        format!("appearance-accent-{}", accent.code()).into(),
                    ))
                    .flex()
                    .items_center()
                    .gap(px(7.0))
                    .h(px(32.0))
                    .px(px(9.0))
                    .rounded_full()
                    .border_1()
                    .border_color(if selected {
                        theme::accent_line()
                    } else {
                        theme::c(theme::BORDER)
                    })
                    .bg(theme::c(if selected {
                        theme::accent_dim()
                    } else {
                        theme::PANEL
                    }))
                    .cursor_pointer()
                    .when(!selected, |el| el.hover(|s| s.bg(theme::c(theme::HOVER))))
                    .on_click(cx.listener(move |this, _, _, cx| this.set_accent(accent, cx)))
                    .child(
                        div()
                            .size(px(13.0))
                            .rounded_full()
                            .bg(theme::c(accent.color())),
                    )
                    .child(
                        div()
                            .text_size(px(theme::FS_SMALL))
                            .text_color(theme::c(if selected {
                                theme::accent()
                            } else {
                                theme::TEXT_DIM
                            }))
                            .child(self.l10n.text(accent.label_key())),
                    ),
            );
        }

        let accent = setting_row(
            "appearance-accent",
            self.l10n.text("appearance-accent"),
            self.l10n.text("appearance-accent-description"),
            accents.into_any_element(),
        );

        let language_choice = self.prefs.language.as_deref().and_then(Language::from_code);
        let mut language_pills = div().flex().flex_wrap().gap(px(6.0)).child(filter_pill(
            "settings-lang-system",
            self.l10n.text("settings-language-system"),
            self.prefs.language.is_none(),
            cx.listener(|this, _, _, cx| this.set_language(None, cx)),
        ));
        for language in Language::ALL {
            let id = match language {
                Language::En => "settings-lang-en",
                Language::Zh => "settings-lang-zh",
                Language::Ja => "settings-lang-ja",
            };
            language_pills = language_pills.child(filter_pill(
                id,
                language.native_name(),
                language_choice == Some(language),
                cx.listener(move |this, _, _, cx| this.set_language(Some(language), cx)),
            ));
        }
        let language = setting_row(
            "appearance-language",
            self.l10n.text("settings-language"),
            self.l10n.text("settings-language-description"),
            language_pills.into_any_element(),
        );

        let sidebar = setting_row(
            "appearance-sidebar",
            self.l10n.text("appearance-sidebar"),
            self.l10n.text("appearance-sidebar-description"),
            switch_toggle(
                self.sidebar_expanded,
                cx.listener(|this, _, _, cx| this.toggle_sidebar(cx)),
            ),
        );

        let close_action = self.prefs.close_action;
        let mut close_pills = div().flex().flex_wrap().gap(px(6.0));
        for action in CloseAction::ALL {
            let id = gpui::ElementId::Name(format!("appearance-close-{}", action.code()).into());
            close_pills = close_pills.child(filter_pill(
                id,
                self.l10n.text(action.label_key()),
                close_action == action,
                cx.listener(move |this, _, _, cx| this.set_close_action(action, cx)),
            ));
        }
        let close = setting_row(
            "appearance-close-action",
            self.l10n.text("appearance-close-action"),
            self.l10n.text("appearance-close-action-description"),
            close_pills.into_any_element(),
        );

        vec![
            settings_group(self.l10n.text("settings-language"), vec![language]),
            settings_group(
                self.l10n.text("appearance-accent-group"),
                vec![accent, sidebar],
            ),
            settings_group(self.l10n.text("appearance-window-group"), vec![close]),
        ]
    }

    fn settings_notifications(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let prefs = &self.prefs.notifications;
        let master = prefs.enabled;
        let mut general = Vec::new();
        for setting in [
            NotificationSetting::Enabled,
            NotificationSetting::OnlyUnfocused,
        ] {
            general.push(notification_toggle(
                setting,
                self.l10n.text(setting.label_key()),
                self.l10n.text(setting.description_key()),
                setting.get(prefs),
                false,
                cx.listener(move |this, _, _, cx| this.toggle_notification(setting, cx)),
            ));
        }

        let groups: [(&str, &[NotificationSetting]); 4] = [
            (
                "notifications-group-messages",
                &[
                    NotificationSetting::DirectMessages,
                    NotificationSetting::SessionInvites,
                    NotificationSetting::JoinRequests,
                ],
            ),
            (
                "notifications-group-social",
                &[
                    NotificationSetting::ContactRequests,
                    NotificationSetting::ContactAccepted,
                    NotificationSetting::FriendOnline,
                    NotificationSetting::FriendOffline,
                    NotificationSetting::FriendSessions,
                ],
            ),
            (
                "notifications-group-transfers",
                &[
                    NotificationSetting::InventoryUploads,
                    NotificationSetting::InventoryDownloads,
                ],
            ),
            (
                "notifications-group-system",
                &[
                    NotificationSetting::Connection,
                    NotificationSetting::MessageFailed,
                    NotificationSetting::StatusIncidents,
                ],
            ),
        ];

        let mut result = vec![settings_group(
            self.l10n.text("notifications-group-general"),
            general,
        )];
        for (title, settings) in groups {
            let rows = settings
                .iter()
                .map(|setting| {
                    notification_toggle(
                        *setting,
                        self.l10n.text(setting.label_key()),
                        self.l10n.text(setting.description_key()),
                        setting.get(prefs),
                        !master,
                        cx.listener(move |this, _, _, cx| this.toggle_notification(*setting, cx)),
                    )
                })
                .collect();
            result.push(settings_group(self.l10n.text(title), rows));
        }
        result.push(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(12.0))
                .child(
                    div()
                        .flex_1()
                        .text_size(px(11.0))
                        .line_height(px(16.0))
                        .text_color(theme::c(theme::TEXT_FAINT))
                        .child(self.l10n.text("notifications-test-note")),
                )
                .child(secondary_button(
                    "notifications-test",
                    self.l10n.text("notifications-test"),
                    cx.listener(|this, _, _, cx| this.test_notification(cx)),
                ))
                .into_any_element(),
        );
        result
    }

    fn settings_game(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let steam_url = self.game.steam_url();
        let paths = vec![
            game_path_row(
                "game-path-install",
                self.l10n.text("game-install-dir"),
                self.game.game_dir.as_deref(),
                self.l10n.text("game-not-detected"),
            ),
            game_path_row(
                "game-path-data",
                self.l10n.text("game-data-dir"),
                self.game.data_dir.as_deref(),
                self.l10n.text("game-not-detected"),
            ),
            game_path_row(
                "game-path-cache",
                self.l10n.text("game-cache-dir"),
                self.game.cache_dir.as_deref(),
                self.l10n.text("game-not-detected"),
            ),
            game_path_row(
                "game-path-logs",
                self.l10n.text("game-logs-dir"),
                self.game.logs_dir.as_deref(),
                self.l10n.text("game-not-detected"),
            ),
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(px(10.0))
                .px(px(14.0))
                .py(px(10.0))
                .child(
                    div()
                        .flex_1()
                        .min_w(px(200.0))
                        .text_size(px(11.0))
                        .line_height(px(16.0))
                        .text_color(theme::c(theme::TEXT_FAINT))
                        .child(self.l10n.text("game-paths-note")),
                )
                .child(secondary_button(
                    "game-open",
                    self.l10n.text("game-open"),
                    move |_, _, _| {
                        let _ = open::that(steam_url.clone());
                    },
                ))
                .child(secondary_button(
                    "game-refresh",
                    self.l10n.text("common-refresh"),
                    cx.listener(|this, _, _, cx| this.refresh_game_info(cx)),
                ))
                .into_any_element(),
        ];

        let log = if let Some(path) = self.game.latest_log.as_ref() {
            let modified = self
                .game
                .latest_log_modified
                .map(|at| format::full_date(at, &self.l10n))
                .unwrap_or_default();
            let tail = self.game.log_tail.clone();
            settings_group(
                self.l10n.text("game-latest-log"),
                vec![
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(8.0))
                        .px(px(14.0))
                        .py(px(12.0))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.0))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .truncate()
                                        .font_family(theme::MONO)
                                        .text_size(px(10.5))
                                        .text_color(theme::c(theme::TEXT_MUTED))
                                        .child(path.display().to_string()),
                                )
                                .child(
                                    div()
                                        .text_size(px(10.5))
                                        .text_color(theme::c(theme::TEXT_FAINT))
                                        .child(modified),
                                ),
                        )
                        .child(
                            div()
                                .id("game-log")
                                .h(px(240.0))
                                .overflow_y_scroll()
                                .rounded(px(theme::RADIUS_SM))
                                .border_1()
                                .border_color(theme::c(theme::BORDER))
                                .bg(theme::c(theme::INCOMING))
                                .p(px(10.0))
                                .font_family(theme::MONO)
                                .text_size(px(10.5))
                                .line_height(px(15.0))
                                .text_color(theme::c(theme::TEXT_DIM))
                                .child(if tail.is_empty() {
                                    self.l10n.text("game-log-empty")
                                } else {
                                    tail
                                }),
                        )
                        .into_any_element(),
                ],
            )
        } else {
            settings_group(
                self.l10n.text("game-latest-log"),
                vec![
                    div()
                        .px(px(14.0))
                        .py(px(14.0))
                        .text_size(px(11.5))
                        .text_color(theme::c(theme::TEXT_FAINT))
                        .child(self.l10n.text("game-log-missing"))
                        .into_any_element(),
                ],
            )
        };

        let launch = self.game_launch.clone();
        let mut args = div().flex().flex_wrap().gap(px(6.0));
        for (key, active) in [
            ("game-arg-screen", launch.screen),
            ("game-arg-invisible", launch.invisible),
            ("game-arg-verbose", launch.verbose),
            ("game-arg-skip-intro", launch.skip_intro),
            ("game-arg-no-ui", launch.no_ui),
            ("game-arg-kiosk", launch.kiosk),
            ("game-arg-no-voice", launch.force_no_voice),
            ("game-arg-force-lan", launch.force_lan_only),
            (
                "game-arg-disable-platform",
                launch.disable_platform_interfaces,
            ),
            ("game-arg-no-auto-home", launch.no_auto_load_home),
        ] {
            args = args.child(filter_pill(
                gpui::ElementId::Name(format!("launch-{key}").into()),
                self.l10n.text(key),
                active,
                cx.listener(move |this, _, _, cx| {
                    let flag = &mut this.game_launch;
                    match key {
                        "game-arg-screen" => flag.screen = !flag.screen,
                        "game-arg-invisible" => flag.invisible = !flag.invisible,
                        "game-arg-verbose" => flag.verbose = !flag.verbose,
                        "game-arg-skip-intro" => flag.skip_intro = !flag.skip_intro,
                        "game-arg-no-ui" => flag.no_ui = !flag.no_ui,
                        "game-arg-kiosk" => flag.kiosk = !flag.kiosk,
                        "game-arg-no-voice" => flag.force_no_voice = !flag.force_no_voice,
                        "game-arg-force-lan" => flag.force_lan_only = !flag.force_lan_only,
                        "game-arg-disable-platform" => {
                            flag.disable_platform_interfaces = !flag.disable_platform_interfaces
                        }
                        "game-arg-no-auto-home" => flag.no_auto_load_home = !flag.no_auto_load_home,
                        _ => {}
                    }
                    this.save_game_options(cx);
                    cx.notify();
                }),
            ));
        }

        let path_rows = vec![
            game_field_row(
                "game-data-path-row",
                self.l10n.text("game-data-path"),
                self.l10n.text("game-data-path-desc"),
                self.game_data_path.clone(),
                Some(game_pick_button(
                    "game-data-path-pick",
                    GamePathField::Data,
                    cx,
                )),
            ),
            game_field_row(
                "game-cache-path-row",
                self.l10n.text("game-cache-path"),
                self.l10n.text("game-cache-path-desc"),
                self.game_cache_path.clone(),
                Some(game_pick_button(
                    "game-cache-path-pick",
                    GamePathField::Cache,
                    cx,
                )),
            ),
            game_field_row(
                "game-logs-path-row",
                self.l10n.text("game-logs-path"),
                self.l10n.text("game-logs-path-desc"),
                self.game_logs_path.clone(),
                Some(game_pick_button(
                    "game-logs-path-pick",
                    GamePathField::Logs,
                    cx,
                )),
            ),
        ];
        let value_rows = vec![
            game_field_row(
                "game-device-row",
                self.l10n.text("game-device"),
                self.l10n.text("game-device-desc"),
                self.game_device.clone(),
                None,
            ),
            game_field_row(
                "game-join-row",
                self.l10n.text("game-join"),
                self.l10n.text("game-join-desc"),
                self.game_join.clone(),
                None,
            ),
            game_field_row(
                "game-open-row",
                self.l10n.text("game-open-arg"),
                self.l10n.text("game-open-desc"),
                self.game_open.clone(),
                None,
            ),
            game_field_row(
                "game-cloud-profile-row",
                self.l10n.text("game-cloud-profile"),
                self.l10n.text("game-cloud-desc"),
                self.game_cloud_profile.clone(),
                None,
            ),
        ];

        let data_missing = self.game.data_dir.is_none();
        let cache_missing = self.game.cache_dir.is_none();
        let migration_error = self.game_migration.error.clone();
        let migration_running = self.game_migration.running;
        let migration_confirm = self.game_migration_confirm;
        let migration_copied = self.game_migration.copied;
        let migration_total = self.game_migration.total;
        let migration_label = self.game_migration.label.clone();
        let migration_fraction = if migration_total == 0 {
            0.0
        } else {
            (migration_copied as f64 / migration_total as f64).clamp(0.0, 1.0) as f32
        };
        let mut migration_content = div()
            .flex()
            .flex_col()
            .gap(px(9.0))
            .px(px(14.0))
            .py(px(11.0))
            .child(
                div()
                    .text_size(px(11.5))
                    .line_height(px(17.0))
                    .text_color(theme::c(theme::TEXT_MUTED))
                    .child(self.l10n.text("game-migration-description")),
            )
            .child(
                div()
                    .text_size(px(10.5))
                    .line_height(px(15.0))
                    .text_color(theme::c(theme::TEXT_FAINT))
                    .child(self.l10n.text("game-migration-warning")),
            )
            .child(text_link(
                "game-migration-wiki",
                self.l10n.text("game-migration-wiki"),
                "https://wiki.resonite.com/Tutorial:Relocating_and_deleting_cache_and_data",
            ))
            .child(
                div()
                    .text_size(px(10.5))
                    .text_color(theme::c(if data_missing || cache_missing {
                        theme::YELLOW
                    } else {
                        theme::TEXT_FAINT
                    }))
                    .child(if data_missing || cache_missing {
                        self.l10n.text("game-migration-needs-source")
                    } else {
                        self.l10n.text("game-migration-source-ready")
                    }),
            )
            .child(div().flex().items_center().child(filter_pill(
                "game-migration-confirm",
                self.l10n.text("game-migration-confirm"),
                migration_confirm,
                cx.listener(|this, _, _, cx| {
                    this.game_migration_confirm = !this.game_migration_confirm;
                    cx.notify();
                }),
            )));
        if migration_running {
            migration_content = migration_content
                .child(
                    div()
                        .text_size(px(10.5))
                        .text_color(theme::c(theme::TEXT_MUTED))
                        .child(if migration_label.is_empty() {
                            self.l10n.text("game-migration-running")
                        } else {
                            format!(
                                "{} · {}",
                                self.l10n.text("game-migration-running"),
                                self.l10n.text_with(
                                    "game-migration-progress",
                                    &[
                                        ("done", format::bytes(migration_copied).as_str()),
                                        ("total", format::bytes(migration_total).as_str()),
                                    ],
                                )
                            )
                        }),
                )
                .child(
                    div()
                        .h(px(4.0))
                        .w_full()
                        .rounded_full()
                        .bg(theme::c(theme::CARD))
                        .overflow_hidden()
                        .child(
                            div()
                                .h_full()
                                .w(px(620.0 * migration_fraction))
                                .rounded_full()
                                .bg(theme::c(theme::accent())),
                        ),
                );
        }
        if let Some(error) = migration_error.as_ref() {
            migration_content = migration_content.child(
                div()
                    .text_size(px(10.5))
                    .line_height(px(15.0))
                    .text_color(theme::c(theme::RED))
                    .child(
                        self.l10n
                            .text_with("game-migration-failed", &[("error", error.as_str())]),
                    ),
            );
        }
        if !migration_running && migration_confirm {
            migration_content =
                migration_content.child(div().flex().items_center().child(secondary_button(
                    "game-migration-start",
                    self.l10n.text("game-migration-start"),
                    cx.listener(|this, _, window, cx| this.open_game_migration_dialog(window, cx)),
                )));
        }
        let migration = settings_group(
            self.l10n.text("game-migration-title"),
            vec![migration_content.into_any_element()],
        );

        let command = self.game_command(cx);
        let copy_command = command.clone();
        let rml_installed = self.rml_installed();
        let rml_enabled = self.rml_launch_enabled();
        let builder_body = div()
            .flex()
            .flex_col()
            .gap(px(10.0))
            .py(px(12.0))
            .child(div().px(px(14.0)).child(text_link(
                "game-arguments-wiki",
                self.l10n.text("game-arguments-wiki"),
                "https://wiki.resonite.com/Command_line_arguments",
            )))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .px(px(14.0))
                    .py(px(10.0))
                    .border_t_1()
                    .border_b_1()
                    .border_color(theme::c(theme::BORDER))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_center()
                            .size(px(34.0))
                            .flex_shrink_0()
                            .rounded_full()
                            .bg(theme::alpha(theme::accent(), 0.12))
                            .child(icon("package", 16.0, theme::c(theme::accent()))),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .text_color(theme::c(theme::TEXT_DIM))
                                    .child(self.l10n.text("game-rml-launch")),
                            )
                            .child(
                                div()
                                    .text_size(px(10.5))
                                    .line_height(px(14.0))
                                    .text_color(theme::c(if rml_installed {
                                        theme::TEXT_FAINT
                                    } else {
                                        theme::YELLOW
                                    }))
                                    .child(self.l10n.text(if rml_installed {
                                        "game-rml-launch-desc"
                                    } else {
                                        "game-rml-launch-missing"
                                    })),
                            ),
                    )
                    .child(switch_toggle(
                        rml_enabled,
                        cx.listener(|this, _, _, cx| {
                            let next = !this.rml_launch_enabled();
                            this.set_rml_launch(next, cx);
                        }),
                    )),
            )
            .child(
                div()
                    .px(px(14.0))
                    .child(section_label(self.l10n.text("game-section-paths"))),
            )
            .children(path_rows)
            .child(
                div()
                    .px(px(14.0))
                    .child(section_label(self.l10n.text("game-section-flags"))),
            )
            .child(div().px(px(14.0)).child(args))
            .child(
                div()
                    .px(px(14.0))
                    .child(section_label(self.l10n.text("game-section-values"))),
            )
            .children(value_rows)
            .child(
                div()
                    .px(px(14.0))
                    .flex()
                    .flex_col()
                    .gap(px(5.0))
                    .child(
                        div()
                            .text_size(px(10.5))
                            .text_color(theme::c(theme::TEXT_FAINT))
                            .child(self.l10n.text("game-extra-args")),
                    )
                    .child(self.game_extra_args.clone()),
            )
            .child(
                div()
                    .px(px(14.0))
                    .flex()
                    .items_start()
                    .gap(px(8.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .p(px(10.0))
                            .rounded(px(theme::RADIUS_SM))
                            .border_1()
                            .border_color(theme::c(theme::BORDER))
                            .bg(theme::c(theme::INCOMING))
                            .font_family(theme::MONO)
                            .text_size(px(10.5))
                            .line_height(px(15.0))
                            .text_color(theme::c(theme::TEXT_DIM))
                            .child(command),
                    )
                    .child(secondary_button(
                        "game-copy-command",
                        self.l10n.text("game-copy-command"),
                        move |_, _, app| {
                            app.write_to_clipboard(ClipboardItem::new_string(copy_command.clone()));
                        },
                    )),
            )
            .child(
                div()
                    .px(px(14.0))
                    .text_size(px(10.5))
                    .line_height(px(15.0))
                    .text_color(theme::c(theme::TEXT_FAINT))
                    .child(self.l10n.text("game-command-note")),
            );
        let builder = settings_group(
            self.l10n.text("game-launch-title"),
            vec![builder_body.into_any_element()],
        );

        let mods_path = self.mods_effective_path();
        let mods_path_ok = mods_path.as_ref().is_some_and(|path| path.is_dir());
        let mods_path_text = mods_path
            .as_ref()
            .map(|path| path.display().to_string())
            .unwrap_or_else(|| self.l10n.text("mods-path-missing"));
        let mods_path_row = div()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .px(px(14.0))
            .py(px(11.0))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(theme::c(theme::TEXT_DIM))
                            .child(self.l10n.text("mods-path-label")),
                    )
                    .child(
                        div()
                            .text_size(px(10.5))
                            .line_height(px(14.0))
                            .text_color(theme::c(theme::TEXT_FAINT))
                            .child(self.l10n.text("mods-path-settings-desc")),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .h(px(38.0))
                    .px(px(12.0))
                    .rounded(px(12.0))
                    .bg(theme::c(theme::INCOMING))
                    .border_1()
                    .border_color(theme::alpha(
                        if mods_path_ok {
                            theme::BORDER
                        } else {
                            theme::YELLOW
                        },
                        0.6,
                    ))
                    .child(icon(
                        "folder",
                        14.0,
                        theme::c(if mods_path_ok {
                            theme::TEXT_MUTED
                        } else {
                            theme::YELLOW
                        }),
                    ))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .font_family(theme::MONO)
                            .text_size(px(10.5))
                            .text_color(theme::c(if mods_path_ok {
                                theme::TEXT_DIM
                            } else {
                                theme::YELLOW
                            }))
                            .child(mods_path_text),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(6.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .h(px(36.0))
                            .p(px(3.0))
                            .rounded_full()
                            .bg(theme::c(theme::PANEL_SOFT))
                            .border_1()
                            .border_color(theme::c(theme::BORDER))
                            .child(settings_group_button(
                                "settings-mods-detect",
                                self.l10n.text("mods-path-detect"),
                                cx.listener(|this, _, _, cx| this.detect_mods_path(cx)),
                            ))
                            .child(settings_group_divider())
                            .child(settings_group_button(
                                "settings-mods-choose",
                                self.l10n.text("mods-path-choose"),
                                cx.listener(|this, _, _, cx| this.pick_mods_folder(cx)),
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .h(px(36.0))
                            .p(px(3.0))
                            .rounded_full()
                            .bg(theme::c(theme::PANEL_SOFT))
                            .border_1()
                            .border_color(theme::c(theme::BORDER))
                            .child(settings_group_button(
                                "settings-mods-open",
                                self.l10n.text("mods-open-folder"),
                                cx.listener(|this, _, _, cx| {
                                    this.open_mods_folder(Some("rml_mods"), cx)
                                }),
                            ))
                            .child(settings_group_divider())
                            .child(settings_group_button(
                                "settings-mods-libraries",
                                self.l10n.text("mods-open-libraries"),
                                cx.listener(|this, _, _, cx| {
                                    this.open_mods_folder(Some("Libraries"), cx)
                                }),
                            )),
                    ),
            )
            .into_any_element();
        let manifest_row = game_field_row(
            "settings-mods-manifest",
            self.l10n.text("mods-manifest-label"),
            self.l10n.text("mods-manifest-desc"),
            self.mods_manifest_input.clone(),
            Some(
                pill_button(
                    "settings-mods-manifest-save",
                    Some("check"),
                    self.l10n.text("mods-manifest-save"),
                    PillTone::Tonal,
                    cx.listener(|this, _, _, cx| this.save_mods_manifest(cx)),
                )
                .into_any_element(),
            ),
        );
        let mods_group = settings_group(
            self.l10n.text("settings-mods-title"),
            vec![mods_path_row, manifest_row],
        );

        vec![
            settings_group(self.l10n.text("game-paths"), paths),
            mods_group,
            builder,
            migration,
            log,
        ]
    }

    pub(crate) fn render_game_migration_dialog(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let phrase = self.l10n.text("game-migration-confirm-phrase");
        let typed = self
            .game_migration_phrase
            .read(cx)
            .text()
            .trim()
            .to_string();
        let valid = typed == phrase;
        let options = self.game_options(cx);
        let data = options.data_path.clone();
        let cache = options.cache_path.clone();
        let body_text = self.l10n.text_with(
            "game-migration-dialog-body",
            &[("data", data.as_str()), ("cache", cache.as_str())],
        );
        let hint = self
            .l10n
            .text_with("game-migration-dialog-hint", &[("phrase", phrase.as_str())]);
        let body = div()
            .flex()
            .flex_col()
            .gap(px(9.0))
            .child(
                div()
                    .text_size(px(12.5))
                    .line_height(px(18.0))
                    .text_color(theme::c(theme::TEXT_DIM))
                    .child(body_text),
            )
            .child(
                div()
                    .text_size(px(11.0))
                    .line_height(px(16.0))
                    .text_color(theme::c(theme::TEXT_FAINT))
                    .child(hint),
            )
            .child(self.game_migration_phrase.clone())
            .into_any_element();
        let confirm: AnyElement = if valid {
            danger_button(
                "dialog-confirm-game-migration",
                self.l10n.text("game-migration-start"),
                cx.listener(|this, _, _, cx| this.confirm_game_migration(cx)),
            )
            .into_any_element()
        } else {
            danger_button_disabled(
                "dialog-confirm-game-migration",
                self.l10n.text("game-migration-start"),
            )
            .into_any_element()
        };
        crate::views::dialog_panel(
            self.l10n.text("game-migration-dialog-title"),
            body,
            div()
                .flex()
                .justify_end()
                .gap(px(8.0))
                .child(secondary_button(
                    "dialog-cancel-game-migration",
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

    fn settings_data(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let db_path = self.store_path_label();
        let copy_path = db_path.clone();
        let messages = self.store.as_ref().map(|s| s.message_count()).unwrap_or(0);
        let path = setting_row(
            "settings-database",
            self.l10n.text("settings-database"),
            self.l10n.text("settings-database-description"),
            div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .child(
                    div()
                        .max_w(px(260.0))
                        .truncate()
                        .font_family(theme::MONO)
                        .text_size(px(10.5))
                        .text_color(theme::c(theme::TEXT_MUTED))
                        .child(db_path),
                )
                .child(icon_button(
                    "settings-copy-path",
                    "copy",
                    13.0,
                    theme::c(theme::TEXT_MUTED),
                    move |_, _, app| {
                        app.write_to_clipboard(ClipboardItem::new_string(copy_path.clone()));
                    },
                ))
                .into_any_element(),
        );
        let cached = setting_row(
            "settings-cached",
            self.l10n.text("settings-cached-label"),
            self.l10n.text("settings-cached-description"),
            div()
                .text_size(px(11.5))
                .text_color(theme::c(theme::TEXT_MUTED))
                .child(self.l10n.text_count("settings-cached", messages as u64))
                .into_any_element(),
        );
        let clear = setting_row(
            "settings-clear",
            self.l10n.text("settings-clear-label"),
            self.l10n.text("settings-clear-description"),
            danger_button(
                "settings-clear-button",
                self.l10n.text("common-clear-history"),
                cx.listener(|this, _, _, cx| {
                    this.dialog = Dialog::ClearHistory;
                    cx.notify();
                }),
            )
            .into_any_element(),
        );
        vec![settings_group(
            self.l10n.text("settings-local-data"),
            vec![path, cached, clear],
        )]
    }

    fn settings_about(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let about = div()
            .flex()
            .flex_col()
            .gap(px(10.0))
            .px(px(14.0))
            .py(px(14.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .text_size(px(12.5))
                    .text_color(theme::c(theme::TEXT_DIM))
                    .child(format!("Resonitex {}", env!("CARGO_PKG_VERSION")))
                    .child(
                        div()
                            .size(px(3.0))
                            .rounded_full()
                            .bg(theme::c(theme::TEXT_FAINT)),
                    )
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(theme::c(theme::TEXT_FAINT))
                            .child(self.l10n.text("settings-unofficial")),
                    ),
            )
            .child(
                div()
                    .text_size(px(11.5))
                    .line_height(px(17.0))
                    .text_color(theme::c(theme::TEXT_MUTED))
                    .child(self.l10n.text("settings-disclaimer")),
            )
            .child(div().flex().items_center().gap(px(14.0)).child(text_link(
                "settings-api-link",
                self.l10n.text("settings-api-docs"),
                "https://wiki.resonite.com/API",
            )))
            .into_any_element();

        let updates = self.settings_updates(cx);
        let credits = self.settings_credits();

        vec![
            settings_group(self.l10n.text("settings-about"), vec![about]),
            settings_group(self.l10n.text("settings-updates"), updates),
            settings_group(self.l10n.text("settings-credits"), vec![credits]),
        ]
    }

    fn settings_updates(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let checking = self.update.checking;
        let available = self.update.available.clone();
        let status = if checking {
            self.l10n.text("settings-update-checking")
        } else if self.update.error.is_some() {
            self.l10n.text("settings-update-error")
        } else if let Some(update) = available.as_ref() {
            self.l10n.text_with(
                "settings-update-available",
                &[("version", update.version.as_str())],
            )
        } else if self.update.checked {
            self.l10n.text("settings-update-current")
        } else {
            self.l10n.text("settings-update-not-checked")
        };

        let check_label = if checking {
            self.l10n.text("settings-update-checking")
        } else {
            self.l10n.text("settings-update-check")
        };
        let mut actions = div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .child(secondary_button(
                "settings-update-check",
                check_label,
                cx.listener(|this, _, _, cx| this.check_updates(cx)),
            ));
        if let Some(update) = available.as_ref() {
            let url = update.url.clone();
            actions = actions.child(secondary_button(
                "settings-update-open",
                self.l10n.text("settings-update-open"),
                move |_, _, _| {
                    let _ = open::that(url.clone());
                },
            ));
        }

        let status_row = div()
            .flex()
            .items_center()
            .gap(px(16.0))
            .px(px(14.0))
            .py(px(12.0))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(
                        div()
                            .text_size(px(12.5))
                            .text_color(theme::c(theme::TEXT))
                            .child(self.l10n.text("settings-update-label")),
                    )
                    .child(
                        div()
                            .text_size(px(11.0))
                            .line_height(px(15.0))
                            .text_color(theme::c(theme::TEXT_MUTED))
                            .child(status),
                    ),
            )
            .child(actions)
            .into_any_element();

        let auto = setting_row(
            "settings-update-auto",
            self.l10n.text("settings-update-auto"),
            self.l10n.text("settings-update-auto-description"),
            switch_toggle(
                self.prefs.auto_check_updates(),
                cx.listener(|this, _, _, cx| {
                    let enabled = !this.prefs.auto_check_updates();
                    this.set_auto_check_updates(enabled, cx);
                }),
            ),
        );

        vec![status_row, auto]
    }

    fn settings_credits(&self) -> AnyElement {
        div()
            .flex()
            .flex_col()
            .gap(px(10.0))
            .px(px(14.0))
            .py(px(12.0))
            .child(credit_text(self.l10n.text("settings-credit-resonite")))
            .child(credit_link_row(
                self.l10n.text("settings-credit-protocol"),
                vec![
                    text_link(
                        "credit-resonitepy",
                        "resonitepy",
                        "https://github.com/brodokk/resonitepy",
                    ),
                    text_link("credit-recon", "ReCon", "https://github.com/Nutcake/ReCon"),
                    text_link(
                        "credit-resonet-lib",
                        "ResoNet-Lib",
                        "https://github.com/Reso-Net/ResoNet-Lib",
                    ),
                ],
            ))
            .child(credit_link_row(
                self.l10n.text("settings-credit-cyberia"),
                vec![text_link(
                    "credit-cyberia",
                    "Cyberia (MIT)",
                    "https://git.gay/zutyosh/Cyberia",
                )],
            ))
            .child(credit_link_row(
                self.l10n.text("settings-credit-oss"),
                vec![
                    text_link("credit-lucide", "Lucide", "https://lucide.dev"),
                    text_link(
                        "credit-gpui",
                        "GPUI",
                        "https://github.com/zed-industries/zed",
                    ),
                    text_link(
                        "credit-sarasa",
                        "Sarasa Gothic",
                        "https://github.com/be5invis/Sarasa-Gothic",
                    ),
                ],
            ))
            .child(div().flex().items_center().child(text_link(
                "credit-third-party",
                self.l10n.text("settings-third-party"),
                "https://github.com/ZokuTe/resonitex/blob/main/THIRD_PARTY.md",
            )))
            .into_any_element()
    }
}

fn settings_tab_pill(
    tab: SettingsTab,
    label: impl Into<gpui::SharedString>,
    active: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut gpui::App) + 'static,
) -> AnyElement {
    let label: gpui::SharedString = label.into();
    div()
        .id(gpui::ElementId::Name(
            format!("settings-tab-{}", tab.code()).into(),
        ))
        .flex()
        .items_center()
        .gap(px(6.0))
        .h(px(34.0))
        .px(px(13.0))
        .rounded_full()
        .border_1()
        .border_color(if active {
            theme::accent_line()
        } else {
            theme::c(theme::BORDER)
        })
        .bg(theme::c(if active {
            theme::accent_dim()
        } else {
            theme::PANEL
        }))
        .cursor_pointer()
        .when(!active, |el| el.hover(|s| s.bg(theme::c(theme::HOVER))))
        .on_click(on_click)
        .child(icon(
            tab.icon(),
            13.0,
            if active {
                theme::c(theme::accent())
            } else {
                theme::c(theme::TEXT_MUTED)
            },
        ))
        .child(
            div()
                .text_size(px(theme::FS_SMALL + 0.2))
                .font_weight(if active {
                    gpui::FontWeight::MEDIUM
                } else {
                    gpui::FontWeight::NORMAL
                })
                .text_color(if active {
                    theme::c(theme::accent())
                } else {
                    theme::c(theme::TEXT_DIM)
                })
                .child(label),
        )
        .into_any_element()
}

fn settings_group_button(
    id: impl Into<gpui::ElementId>,
    label: impl Into<gpui::SharedString>,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut gpui::App) + 'static,
) -> AnyElement {
    let label: gpui::SharedString = label.into();
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .h(px(30.0))
        .px(px(12.0))
        .rounded_full()
        .cursor_pointer()
        .text_size(px(11.2))
        .font_weight(gpui::FontWeight::MEDIUM)
        .text_color(theme::c(theme::TEXT_DIM))
        .hover(|s| {
            s.bg(theme::alpha(theme::TEXT, 0.07))
                .text_color(theme::c(theme::TEXT))
        })
        .on_click(on_click)
        .child(label)
        .into_any_element()
}

fn settings_group_divider() -> AnyElement {
    div()
        .w(px(1.0))
        .h(px(16.0))
        .flex_shrink_0()
        .bg(theme::c(theme::BORDER))
        .into_any_element()
}

fn settings_group(title: impl Into<gpui::SharedString>, rows: Vec<AnyElement>) -> AnyElement {
    let mut list = div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w(px(0.0))
        .rounded(px(theme::RADIUS_MD))
        .border_1()
        .border_color(theme::c(theme::BORDER))
        .bg(theme::c(theme::PANEL))
        .overflow_hidden();
    for (index, row) in rows.into_iter().enumerate() {
        if index > 0 {
            list = list.child(div().mx(px(14.0)).h(px(1.0)).bg(theme::c(theme::BORDER)));
        }
        list = list.child(row);
    }
    div()
        .flex()
        .gap(px(24.0))
        .py(px(4.0))
        .child(
            div()
                .w(px(126.0))
                .flex_shrink_0()
                .pt(px(12.0))
                .child(section_label(title)),
        )
        .child(list)
        .into_any_element()
}

fn setting_row(
    id: &'static str,
    label: impl Into<gpui::SharedString>,
    description: impl Into<gpui::SharedString>,
    control: AnyElement,
) -> AnyElement {
    let label: gpui::SharedString = label.into();
    let description: gpui::SharedString = description.into();
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(16.0))
        .px(px(14.0))
        .py(px(12.0))
        .child(
            div()
                .w(px(176.0))
                .flex_shrink_0()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(
                    div()
                        .text_size(px(12.5))
                        .text_color(theme::c(theme::TEXT))
                        .child(label),
                )
                .child(
                    div()
                        .text_size(px(11.0))
                        .line_height(px(15.0))
                        .text_color(theme::c(theme::TEXT_FAINT))
                        .child(description),
                ),
        )
        .child(div().flex_1().min_w_0().flex().justify_end().child(control))
        .into_any_element()
}

fn game_pick_button(id: &'static str, field: GamePathField, cx: &mut Context<Root>) -> AnyElement {
    icon_button(
        id,
        "folder",
        14.0,
        theme::c(theme::TEXT_MUTED),
        cx.listener(move |this, _, _, cx| this.pick_game_folder(field, cx)),
    )
    .into_any_element()
}

fn game_field_row(
    id: &'static str,
    label: impl Into<gpui::SharedString>,
    description: impl Into<gpui::SharedString>,
    input: Entity<Input>,
    action: Option<AnyElement>,
) -> AnyElement {
    let label: gpui::SharedString = label.into();
    let description: gpui::SharedString = description.into();
    div()
        .id(id)
        .flex()
        .items_start()
        .gap(px(12.0))
        .px(px(14.0))
        .py(px(9.0))
        .border_b_1()
        .border_color(theme::c(theme::BORDER))
        .child(
            div()
                .w(px(180.0))
                .flex_shrink_0()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(
                    div()
                        .text_size(px(11.5))
                        .text_color(theme::c(theme::TEXT_DIM))
                        .child(label),
                )
                .child(
                    div()
                        .text_size(px(10.5))
                        .line_height(px(14.0))
                        .text_color(theme::c(theme::TEXT_FAINT))
                        .child(description),
                ),
        )
        .child(div().flex_1().min_w_0().child(input))
        .when_some(action, |el, action| el.child(action))
        .into_any_element()
}

fn game_path_row(
    id: &'static str,
    label: impl Into<gpui::SharedString>,
    path: Option<&Path>,
    missing: impl Into<gpui::SharedString>,
) -> AnyElement {
    let label: gpui::SharedString = label.into();
    let missing: gpui::SharedString = missing.into();
    let detail = path
        .map(|path| path.display().to_string())
        .unwrap_or_else(|| missing.to_string());
    let control = path
        .map(|path| {
            let path = path.to_path_buf();
            icon_button(
                gpui::ElementId::Name(format!("{id}-open").into()),
                "folder",
                14.0,
                theme::c(theme::TEXT_MUTED),
                move |_, _, _| {
                    let _ = open::that(&path);
                },
            )
            .into_any_element()
        })
        .unwrap_or_else(|| div().into_any_element());
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(12.0))
        .px(px(14.0))
        .py(px(10.0))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(
                    div()
                        .text_size(px(12.0))
                        .text_color(theme::c(theme::TEXT_DIM))
                        .child(label),
                )
                .child(
                    div()
                        .truncate()
                        .font_family(theme::MONO)
                        .text_size(px(10.5))
                        .text_color(theme::c(if path.is_some() {
                            theme::TEXT_MUTED
                        } else {
                            theme::TEXT_FAINT
                        }))
                        .child(detail),
                ),
        )
        .child(control)
        .into_any_element()
}

fn switch_toggle(
    active: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut gpui::App) + 'static,
) -> AnyElement {
    div()
        .id("switch-toggle")
        .flex()
        .items_center()
        .h(px(22.0))
        .w(px(38.0))
        .rounded_full()
        .bg(theme::c(if active {
            theme::accent_dim()
        } else {
            theme::CARD
        }))
        .relative()
        .cursor_pointer()
        .on_click(on_click)
        .child(
            div()
                .absolute()
                .top(px(3.0))
                .left(px(if active { 19.0 } else { 3.0 }))
                .size(px(16.0))
                .rounded_full()
                .bg(theme::c(if active {
                    theme::accent()
                } else {
                    theme::TEXT_MUTED
                })),
        )
        .into_any_element()
}

fn notification_toggle(
    setting: NotificationSetting,
    label: impl Into<gpui::SharedString>,
    description: impl Into<gpui::SharedString>,
    active: bool,
    dimmed: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut gpui::App) + 'static,
) -> AnyElement {
    let label: gpui::SharedString = label.into();
    let description: gpui::SharedString = description.into();
    div()
        .id(gpui::ElementId::Name(
            format!("notifications-{}", setting.id()).into(),
        ))
        .flex()
        .items_center()
        .gap(px(14.0))
        .px(px(14.0))
        .py(px(10.0))
        .cursor_pointer()
        .when(dimmed, |el| el.opacity(0.45))
        .hover(|s| s.bg(theme::c(theme::HOVER)))
        .on_click(on_click)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(
                    div()
                        .text_size(px(12.5))
                        .text_color(theme::c(theme::TEXT))
                        .child(label),
                )
                .child(
                    div()
                        .text_size(px(11.0))
                        .line_height(px(15.0))
                        .text_color(theme::c(theme::TEXT_FAINT))
                        .child(description),
                ),
        )
        .child(
            div()
                .w(px(32.0))
                .h(px(18.0))
                .flex_shrink_0()
                .rounded_full()
                .bg(theme::c(if active {
                    theme::accent_dim()
                } else {
                    theme::CARD
                }))
                .relative()
                .child(
                    div()
                        .absolute()
                        .top(px(2.0))
                        .left(px(if active { 16.0 } else { 2.0 }))
                        .size(px(14.0))
                        .rounded_full()
                        .bg(theme::c(if active {
                            theme::accent()
                        } else {
                            theme::TEXT_MUTED
                        })),
                ),
        )
        .into_any_element()
}

fn credit_text(text: impl Into<gpui::SharedString>) -> AnyElement {
    div()
        .text_size(px(11.5))
        .line_height(px(17.0))
        .text_color(theme::c(theme::TEXT_MUTED))
        .child(text.into())
        .into_any_element()
}

fn credit_link_row(text: impl Into<gpui::SharedString>, links: Vec<AnyElement>) -> AnyElement {
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(px(6.0))
        .child(
            div()
                .text_size(px(11.5))
                .line_height(px(17.0))
                .text_color(theme::c(theme::TEXT_MUTED))
                .child(text.into()),
        )
        .children(links)
        .into_any_element()
}

fn text_link(
    id: &'static str,
    label: impl Into<gpui::SharedString>,
    url: &'static str,
) -> AnyElement {
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(4.0))
        .cursor_pointer()
        .text_size(px(11.0))
        .text_color(theme::c(theme::TEXT_MUTED))
        .hover(|s| s.text_color(theme::c(theme::accent())))
        .on_click(move |_, _, _| {
            let _ = open::that(url);
        })
        .child(label.into())
        .child(icon("external", 10.0, theme::c(theme::TEXT_FAINT)))
        .into_any_element()
}
