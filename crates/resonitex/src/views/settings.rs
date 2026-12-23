use cpui::{Style, Ui};

use crate::game::GamePathField;
use crate::i18n::Language;
use crate::prefs::{CloseAction, FriendOnlineThreshold, NotificationSetting, WindowFrame};
use crate::state::{Dialog, Root, SettingsTab};
use crate::theme::{self, Accent};
use crate::ui::widgets::{
    avatar, divider_h, dot_bitmap, icon_button, pane_frame_style, pane_style, section_label,
    surface_card_style,
};

impl Root {
    pub(crate) fn render_settings(&mut self, ui: &mut Ui<'_>) {
        let tab = self.settings_tab;
        let title = self.l10n.text(tab.title_key());
        let description = self.l10n.text(tab.description_key());
        let t = ui.theme();
        let nav_title = self.l10n.text("settings-title");
        ui.container(pane_frame_style(&t)).children(|ui| {
            ui.container(pane_style(&t).w(188)).children(|ui| {
                ui.column().w_fill().p(14).gap(3).children(|ui| {
                    ui.container(Style::default().px(8).pb(8)).children(|ui| {
                        ui.text(nav_title).text_size(18.0).font_semibold();
                    });
                    let mut selected_tab = self.settings_tab;
                    for item in SettingsTab::ALL {
                        let label = self.l10n.text(item.label_key());
                        ui.sidebar_item(&mut selected_tab, item, label)
                            .icon(crate::ui::widgets::map_icon(item.icon()));
                    }
                    if selected_tab != self.settings_tab {
                        self.set_settings_tab(selected_tab);
                    }
                });
            });
            ui.container(pane_style(&t).w_fill().min_w(0))
                .children(|ui| {
                    ui.scroll().fill().children(|ui| {
                        ui.row().w_fill().justify_center().children(|ui| {
                            ui.column()
                                .w_fill()
                                .max_w(880)
                                .px(30)
                                .pt(24)
                                .pb(40)
                                .gap(16)
                                .children(|ui| {
                                    ui.column().gap(4).children(|ui| {
                                        ui.text(title.clone()).text_size(23.0).font_semibold();
                                        ui.text(description.clone()).text_size(12.5).muted();
                                    });
                                    match tab {
                                        SettingsTab::Account => self.settings_account(ui),
                                        SettingsTab::Appearance => self.settings_appearance(ui),
                                        SettingsTab::Notifications => {
                                            self.settings_notifications(ui)
                                        }
                                        SettingsTab::Game => self.settings_game(ui),
                                        SettingsTab::Data => self.settings_data(ui),
                                        SettingsTab::About => self.settings_about(ui),
                                    }
                                });
                        });
                    });
                });
        });
    }

    fn settings_account(&mut self, ui: &mut Ui<'_>) {
        let me = self.me_person();
        if let Some(person) = &me {
            self.ensure_person_avatar(person);
        }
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
        let demo = self.demo;
        let t = ui.theme();
        ui.container(surface_card_style(&t, 14.0, 10.0))
            .children(|ui| {
                ui.row().w_fill().gap(12).items_center().children(|ui| {
                    if let Some(person) = &me {
                        avatar(ui, &self.avatars, person, 44.0, true);
                    }
                    ui.column().w_fill().min_w(0).gap(2).children(|ui| {
                        ui.row()
                            .w_fill()
                            .min_w(0)
                            .gap(6)
                            .items_center()
                            .children(|ui| {
                                ui.text(crate::ui::rtf::plain_text(&name))
                                    .font_semibold()
                                    .truncate();
                                if demo {
                                    ui.badge(self.l10n.text("status-demo"));
                                }
                            });
                        ui.text(username.clone()).text_sm().muted().truncate();
                        ui.text(me_id.clone()).text_size(10.5).muted().truncate();
                    });
                    if ui
                        .button(self.l10n.text("common-copy-id"))
                        .small()
                        .icon(crate::ui::widgets::map_icon("copy"))
                        .outline()
                        .clicked()
                    {
                        self.copy_to_clipboard(me_id.clone());
                    }
                });
                divider_h(ui);
                ui.text(self.l10n.text("settings-profile")).font_medium();
                ui.column().w_fill().gap(4).children(|ui| {
                    let tagline_label = self.l10n.text("profile-tagline");
                    ui.text(tagline_label.clone()).text_sm().muted();
                    ui.text_input(&mut self.profile_tagline)
                        .placeholder(self.l10n.text("profile-tagline-placeholder"))
                        .aria_label(tagline_label);
                    let bio_label = self.l10n.text("profile-bio");
                    ui.text(bio_label.clone()).text_sm().muted();
                    ui.text_input(&mut self.profile_bio)
                        .placeholder(self.l10n.text("profile-bio-placeholder"))
                        .aria_label(bio_label)
                        .multiline(3);
                    let saving = self.profile_saving;
                    let save_label = if saving {
                        self.l10n.text("profile-saving")
                    } else {
                        self.l10n.text("profile-save")
                    };
                    if ui
                        .button(save_label)
                        .primary()
                        .small()
                        .loading(saving)
                        .clicked()
                    {
                        self.save_profile();
                    }
                });
                divider_h(ui);
                ui.row().w_fill().gap(8).children(|ui| {
                    if ui
                        .button(self.l10n.text("common-sign-out"))
                        .small()
                        .danger()
                        .clicked()
                    {
                        self.logout_stored();
                    }
                });
            });
    }

    fn settings_appearance(&mut self, ui: &mut Ui<'_>) {
        let card = ui.theme();
        ui.column()
            .w_fill()
            .p(14)
            .gap(12)
            .rounded(10.0)
            .bg(card.surface)
            .border(1, card.border)
            .children(|ui| {
                section_label(ui, &self.l10n.text("appearance-theme"));
                ui.text(self.l10n.text("appearance-theme-description"))
                    .text_sm()
                    .muted();
                let mut current_appearance = self.prefs.appearance.clone();
                let appearance_options: [(Option<String>, String); 3] = [
                    (None, self.l10n.text("appearance-theme-system")),
                    (
                        Some("light".into()),
                        self.l10n.text("appearance-theme-light"),
                    ),
                    (Some("dark".into()), self.l10n.text("appearance-theme-dark")),
                ];
                let appearance_label = self.l10n.text("appearance-theme");
                if ui
                    .segmented(&mut current_appearance)
                    .small()
                    .aria_label(appearance_label)
                    .children(|group| {
                        for (code, label) in &appearance_options {
                            group.item(code.clone(), label.as_str());
                        }
                    })
                {
                    self.set_appearance(current_appearance.as_deref());
                }
                divider_h(ui);
                section_label(ui, &self.l10n.text("appearance-palette-group"));
                ui.text(self.l10n.text("appearance-palette-description"))
                    .text_sm()
                    .muted();
                let mut current_theme = theme::active_theme_id();
                let theme_options: Vec<(String, String)> = self
                    .theme_choices
                    .iter()
                    .map(|choice| (choice.id.clone(), choice.name.clone()))
                    .collect();
                let theme_label = self.l10n.text("appearance-palette-group");
                if ui
                    .select(&mut current_theme, &theme_options)
                    .w(240)
                    .aria_label(theme_label)
                    .changed()
                {
                    self.set_theme(&current_theme);
                    let (light, dark) = theme::cpui_themes();
                    ui.set_themes(light, dark);
                    theme::set_dark(ui.theme().is_dark());
                }
                let custom_dir = theme::themes_dir();
                let custom_path = custom_dir.display().to_string();
                ui.text(self.l10n.text_with(
                    "appearance-palette-custom-hint",
                    &[("path", custom_path.as_str())],
                ))
                .text_size(10.5)
                .muted();
                ui.row().gap(6).flex_wrap().children(|ui| {
                    if ui
                        .button(self.l10n.text("appearance-palette-open-folder"))
                        .small()
                        .outline()
                        .clicked()
                    {
                        let _ = std::fs::create_dir_all(&custom_dir);
                        crate::state::open_external(custom_dir.clone());
                    }
                    if ui
                        .button(self.l10n.text("appearance-palette-reload"))
                        .small()
                        .outline()
                        .clicked()
                    {
                        self.refresh_theme_choices();
                    }
                });
                divider_h(ui);
                section_label(ui, &self.l10n.text("appearance-accent-group"));
                let desc = self.l10n.text("appearance-accent-description");
                ui.text(desc).text_sm().muted();
                let current_accent = Accent::from_code(&self.current_accent_code());
                let accent_labels: Vec<String> = Accent::ALL
                    .iter()
                    .map(|accent| self.l10n.text(accent.label_key()))
                    .collect();
                let dark = ui.theme().is_dark();
                let accent_dots: Vec<cpui::Bitmap> = Accent::ALL
                    .iter()
                    .map(|accent| dot_bitmap(cpui::Color::hex(accent.color_for(dark))))
                    .collect();
                let mut chosen_accent = None;
                ui.flow().w_fill().gap(4).children(|ui| {
                    for (index, accent) in Accent::ALL.into_iter().enumerate() {
                        let selected = accent == current_accent;
                        if ui
                            .button(accent_labels[index].as_str())
                            .small()
                            .icon(&accent_dots[index])
                            .when(selected, |b| b.primary())
                            .when(!selected, |b| b.outline())
                            .clicked()
                        {
                            chosen_accent = Some(accent);
                        }
                    }
                });
                if let Some(accent) = chosen_accent {
                    self.set_accent(accent);
                    let (light, dark) = theme::cpui_themes();
                    ui.set_themes(light, dark);
                }
                divider_h(ui);
                section_label(ui, &self.l10n.text("settings-language"));
                ui.text(self.l10n.text("settings-language-description"))
                    .text_sm()
                    .muted();
                let mut current_language =
                    self.prefs.language.as_deref().and_then(Language::from_code);
                let mut language_options: Vec<(Option<Language>, String)> =
                    vec![(None, self.l10n.text("settings-language-system"))];
                for language in Language::ALL {
                    language_options.push((Some(language), language.native_name().to_string()));
                }
                let language_label = self.l10n.text("settings-language");
                if ui
                    .segmented(&mut current_language)
                    .small()
                    .aria_label(language_label)
                    .children(|group| {
                        for (language, label) in &language_options {
                            group.item(*language, label.as_str());
                        }
                    })
                {
                    self.set_language(current_language);
                }
                ui.text(self.l10n.text("settings-language-note"))
                    .text_size(10.5)
                    .muted();
                divider_h(ui);
                section_label(ui, &self.l10n.text("appearance-window-group"));
                ui.text(self.l10n.text("appearance-sidebar-description"))
                    .text_sm()
                    .muted();
                let mut expanded = self.sidebar_expanded;
                if crate::ui::widgets::switch_row(
                    ui,
                    self.l10n.text("appearance-sidebar"),
                    &mut expanded,
                ) && expanded != self.sidebar_expanded
                {
                    self.toggle_sidebar();
                }
                ui.text(self.l10n.text("appearance-close-action-description"))
                    .text_sm()
                    .muted();
                let mut current_close = self.prefs.close_action;
                let close_options: Vec<(CloseAction, String)> = CloseAction::ALL
                    .iter()
                    .map(|action| (*action, self.l10n.text(action.label_key())))
                    .collect();
                let close_label = self.l10n.text("appearance-close-action");
                if ui
                    .segmented(&mut current_close)
                    .small()
                    .aria_label(close_label)
                    .children(|group| {
                        for (action, label) in &close_options {
                            group.item(*action, label.as_str());
                        }
                    })
                {
                    self.set_close_action(current_close);
                }
                divider_h(ui);
                ui.text(self.l10n.text("appearance-window-frame-description"))
                    .text_sm()
                    .muted();
                let mut current_frame = self.prefs.window_frame();
                let frame_options: Vec<(WindowFrame, String)> = WindowFrame::ALL
                    .iter()
                    .map(|frame| (*frame, self.l10n.text(frame.label_key())))
                    .collect();
                let frame_label = self.l10n.text("appearance-window-group");
                if ui
                    .segmented(&mut current_frame)
                    .small()
                    .aria_label(frame_label)
                    .children(|group| {
                        for (frame, label) in &frame_options {
                            group.item(*frame, label.as_str());
                        }
                    })
                {
                    self.set_window_frame(current_frame);
                }
                divider_h(ui);
                ui.text(self.l10n.text("appearance-window-opacity-description"))
                    .text_sm()
                    .muted();
                let opacity_label = self.l10n.text("appearance-window-opacity");
                let mut transparency = 1.0 - self.prefs.window_opacity();
                ui.row().w_fill().gap(10).items_center().children(|ui| {
                    ui.text(opacity_label.clone()).text_sm();
                    let changed = ui
                        .slider(&mut transparency, 0.0..=1.0)
                        .step(0.01)
                        .aria_label(opacity_label)
                        .changed();
                    ui.text(format!("{:.0}%", (transparency * 100.0).round()))
                        .text_sm()
                        .muted()
                        .w(40);
                    if changed {
                        self.set_window_opacity(1.0 - transparency);
                    }
                });
                divider_h(ui);
                ui.text(self.l10n.text("appearance-panel-opacity-description"))
                    .text_sm()
                    .muted();
                let panel_label = self.l10n.text("appearance-panel-opacity");
                let mut panel_transparency = 1.0 - self.prefs.panel_opacity();
                ui.row().w_fill().gap(10).items_center().children(|ui| {
                    ui.text(panel_label.clone()).text_sm();
                    let changed = ui
                        .slider(&mut panel_transparency, 0.0..=1.0)
                        .step(0.01)
                        .aria_label(panel_label)
                        .changed();
                    ui.text(format!("{:.0}%", (panel_transparency * 100.0).round()))
                        .text_sm()
                        .muted()
                        .w(40);
                    if changed {
                        self.set_panel_opacity(1.0 - panel_transparency);
                    }
                });
                divider_h(ui);
                section_label(ui, &self.l10n.text("appearance-statusbar-group"));
                ui.text(
                    self.l10n
                        .text("appearance-friend-online-threshold-description"),
                )
                .text_sm()
                .muted();
                let mut current_threshold = self.prefs.friend_online_threshold();
                let threshold_options: Vec<(FriendOnlineThreshold, String)> =
                    FriendOnlineThreshold::ALL
                        .iter()
                        .map(|threshold| (*threshold, self.l10n.text(threshold.label_key())))
                        .collect();
                let threshold_label = self.l10n.text("appearance-friend-online-threshold");
                if ui
                    .segmented(&mut current_threshold)
                    .small()
                    .aria_label(threshold_label)
                    .children(|group| {
                        for (threshold, label) in &threshold_options {
                            group.item(*threshold, label.as_str());
                        }
                    })
                {
                    self.set_friend_online_threshold(current_threshold);
                }
            });
    }

    fn current_accent_code(&self) -> String {
        self.prefs
            .accent
            .clone()
            .unwrap_or_else(|| Accent::Purple.code().to_string())
    }

    fn settings_notifications(&mut self, ui: &mut Ui<'_>) {
        let groups: [(&str, &[NotificationSetting]); 4] = [
            (
                "notifications-group-general",
                &[
                    NotificationSetting::Enabled,
                    NotificationSetting::OnlyUnfocused,
                ],
            ),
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
                    NotificationSetting::Connection,
                    NotificationSetting::MessageFailed,
                    NotificationSetting::StatusIncidents,
                ],
            ),
        ];
        ui.column().w_fill().gap(10).children(|ui| {
            for (group_key, settings) in groups {
                section_label(ui, &self.l10n.text(group_key));
                let card_theme = ui.theme();
                ui.column()
                    .w_fill()
                    .p(8)
                    .gap(6)
                    .rounded(10.0)
                    .bg(card_theme.surface)
                    .border(1, card_theme.border)
                    .children(|ui| {
                        for (row_index, setting) in settings.iter().enumerate() {
                            if row_index > 0 {
                                ui.separator();
                            }
                            let setting = *setting;
                            let current = setting.get(&self.prefs.notifications);
                            let label = self.l10n.text(setting.label_key());
                            let description = self.l10n.text(setting.description_key());
                            ui.row().w_fill().gap(10).items_center().children(|ui| {
                                ui.column().w_fill().gap(1).children(|ui| {
                                    ui.text(label.clone()).text_sm();
                                    ui.text(description).text_size(10.5).muted();
                                });
                                let mut value = current;
                                if ui.switch(&mut value, "").aria_label(label).changed()
                                    && value != current
                                {
                                    let mut prefs = self.prefs.notifications.clone();
                                    setting.set(&mut prefs, value);
                                    self.prefs.notifications = prefs;
                                    self.prefs.save();
                                }
                            });
                        }
                    });
            }
            ui.row().gap(8).children(|ui| {
                if ui
                    .button(self.l10n.text("notifications-test"))
                    .small()
                    .clicked()
                {
                    self.test_notification();
                }
            });
        });
    }

    fn settings_game(&mut self, ui: &mut Ui<'_>) {
        let t = ui.theme();
        ui.column().w_fill().gap(12).children(|ui| {
            section_label(ui, &self.l10n.text("game-paths"));
            let detected_theme = ui.theme();
            ui.container(
                Style::row()
                    .w_fill()
                    .p(12)
                    .gap(8)
                    .items_center()
                    .rounded(10.0)
                    .bg(detected_theme.surface)
                    .border(1, detected_theme.border),
            )
            .children(|ui| {
                let detected = self.game.game_dir.as_ref().map(|p| p.display().to_string());
                ui.text(detected.unwrap_or_else(|| self.l10n.text("game-not-detected")))
                    .text_size(12.5)
                    .muted()
                    .truncate();
                ui.spacer();
                if ui
                    .button(self.l10n.text("common-refresh"))
                    .small()
                    .outline()
                    .clicked()
                {
                    self.refresh_game_info();
                }
            });
            let specs = [
                (
                    "game-data-path",
                    "game-data-path-desc",
                    "game-path-placeholder",
                    Some(GamePathField::Data),
                    self.game_data_path.clone(),
                    self.game.data_dir.clone(),
                ),
                (
                    "game-cache-path",
                    "game-cache-path-desc",
                    "game-path-placeholder",
                    Some(GamePathField::Cache),
                    self.game_cache_path.clone(),
                    self.game.cache_dir.clone(),
                ),
                (
                    "game-logs-path",
                    "game-logs-path-desc",
                    "game-path-placeholder",
                    Some(GamePathField::Logs),
                    self.game_logs_path.clone(),
                    self.game.logs_dir.clone(),
                ),
                (
                    "game-device",
                    "game-device-desc",
                    "game-device-placeholder",
                    None,
                    self.game_device.clone(),
                    None,
                ),
                (
                    "game-join",
                    "game-join-desc",
                    "game-join-placeholder",
                    None,
                    self.game_join.clone(),
                    None,
                ),
                (
                    "game-open",
                    "game-open-desc",
                    "game-open-placeholder",
                    None,
                    self.game_open.clone(),
                    None,
                ),
                (
                    "game-cloud-profile",
                    "game-cloud-desc",
                    "game-cloud-placeholder",
                    None,
                    self.game_cloud_profile.clone(),
                    None,
                ),
            ];
            let labels: Vec<String> = specs.iter().map(|s| self.l10n.text(s.0)).collect();
            let descriptions: Vec<String> = specs.iter().map(|s| self.l10n.text(s.1)).collect();
            let placeholders: Vec<String> = specs.iter().map(|s| self.l10n.text(s.2)).collect();
            let dirs: Vec<Option<std::path::PathBuf>> = specs.iter().map(|s| s.5.clone()).collect();
            let kinds: Vec<Option<GamePathField>> = specs.iter().map(|s| s.3).collect();
            let mut values: Vec<String> = specs.iter().map(|s| s.4.clone()).collect();
            let mut changed = None;
            let mut pick = None;
            let mut open_dir = None;
            let card_theme = ui.theme();
            let row_fg = card_theme.foreground;
            // Below this width the label, input, and path actions no longer fit
            // on one line, so each row stacks its input under the description.
            let stacked = ui.available_width() < 500.0;
            ui.column()
                .w_fill()
                .rounded(10.0)
                .bg(card_theme.surface)
                .border(1, card_theme.border)
                .children(|ui| {
                    for index in 0..values.len() {
                        if index > 0 {
                            ui.separator();
                        }
                        if stacked {
                            ui.column().w_fill().min_w(0).p(12).gap(6).children(|ui| {
                                ui.column().w_fill().gap(3).children(|ui| {
                                    ui.text(labels[index].clone())
                                        .text_size(12.5)
                                        .text_color(row_fg);
                                    ui.text(descriptions[index].clone()).text_size(11.0).muted();
                                });
                                ui.row().w_fill().gap(6).items_center().children(|ui| {
                                    ui.column().w_fill().min_w(0).children(|ui| {
                                        if ui
                                            .text_input(&mut values[index])
                                            .placeholder(placeholders[index].clone())
                                            .aria_label(labels[index].clone())
                                            .w_fill()
                                            .changed()
                                        {
                                            changed = Some(index);
                                        }
                                    });
                                    if kinds[index].is_some() || dirs[index].is_some() {
                                        ui.row().gap(2).items_center().children(|ui| {
                                            if kinds[index].is_some()
                                                && icon_button(
                                                    ui,
                                                    "folder",
                                                    self.l10n.text("game-path-choose"),
                                                )
                                            {
                                                pick = Some(index);
                                            }
                                            if dirs[index].is_some()
                                                && icon_button(
                                                    ui,
                                                    "external",
                                                    self.l10n.text("game-open"),
                                                )
                                            {
                                                open_dir = Some(index);
                                            }
                                        });
                                    }
                                });
                            });
                        } else {
                            ui.row()
                                .w_fill()
                                .p(12)
                                .gap(12)
                                .items_start()
                                .children(|ui| {
                                    ui.column().w(196).gap(3).children(|ui| {
                                        ui.text(labels[index].clone())
                                            .text_size(12.5)
                                            .text_color(row_fg);
                                        ui.text(descriptions[index].clone())
                                            .text_size(11.0)
                                            .muted();
                                    });
                                    ui.column().w_fill().min_w(0).children(|ui| {
                                        if ui
                                            .text_input(&mut values[index])
                                            .placeholder(placeholders[index].clone())
                                            .aria_label(labels[index].clone())
                                            .w_fill()
                                            .changed()
                                        {
                                            changed = Some(index);
                                        }
                                    });
                                    if kinds[index].is_some() || dirs[index].is_some() {
                                        ui.row()
                                            .w(68)
                                            .justify_end()
                                            .gap(2)
                                            .items_center()
                                            .children(|ui| {
                                                if kinds[index].is_some()
                                                    && icon_button(
                                                        ui,
                                                        "folder",
                                                        self.l10n.text("game-path-choose"),
                                                    )
                                                {
                                                    pick = Some(index);
                                                }
                                                if dirs[index].is_some()
                                                    && icon_button(
                                                        ui,
                                                        "external",
                                                        self.l10n.text("game-open"),
                                                    )
                                                {
                                                    open_dir = Some(index);
                                                }
                                            });
                                    }
                                });
                        }
                    }
                });
            if let Some(index) = changed {
                match index {
                    0 => self.game_data_path = values[index].clone(),
                    1 => self.game_cache_path = values[index].clone(),
                    2 => self.game_logs_path = values[index].clone(),
                    3 => self.game_device = values[index].clone(),
                    4 => self.game_join = values[index].clone(),
                    5 => self.game_open = values[index].clone(),
                    _ => self.game_cloud_profile = values[index].clone(),
                }
                self.save_game_options();
            }
            if let Some(index) = pick {
                if let Some(field) = kinds[index] {
                    self.pick_game_folder(field);
                }
            }
            if let Some(index) = open_dir {
                if let Some(dir) = dirs[index].clone() {
                    crate::state::open_external(dir);
                }
            }

            divider_h(ui);
            section_label(ui, &self.l10n.text("mods-manifest-label"));
            let card = ui.theme();
            ui.column()
                .w_fill()
                .p(12)
                .gap(8)
                .rounded(10.0)
                .bg(card.surface)
                .border(1, card.border)
                .children(|ui| {
                    ui.text(self.l10n.text("mods-manifest-desc"))
                        .text_size(11.5)
                        .muted();
                    ui.row().w_fill().gap(8).items_center().children(|ui| {
                        let manifest_label = self.l10n.text("mods-manifest-label");
                        ui.text_input(&mut self.mods_manifest_input)
                            .placeholder(self.l10n.text("mods-manifest-placeholder"))
                            .aria_label(manifest_label)
                            .w_fill();
                        if ui
                            .button(self.l10n.text("mods-manifest-save"))
                            .small()
                            .primary()
                            .clicked()
                        {
                            self.save_mods_manifest();
                        }
                    });
                });

            divider_h(ui);
            section_label(ui, &self.l10n.text("game-rml-launch"));
            let card = ui.theme();
            ui.column()
                .w_fill()
                .p(12)
                .gap(8)
                .rounded(10.0)
                .bg(card.surface)
                .border(1, card.border)
                .children(|ui| {
                    ui.text(self.l10n.text("game-rml-launch-desc"))
                        .text_size(11.5)
                        .muted();
                    let mut rml = self.rml_launch_enabled();
                    if crate::ui::widgets::switch_row(
                        ui,
                        self.l10n.text("game-rml-launch"),
                        &mut rml,
                    ) {
                        self.set_rml_launch(rml);
                    }
                    if !self.rml_installed() {
                        ui.text(self.l10n.text("game-rml-launch-missing"))
                            .text_size(11.5)
                            .muted();
                    }
                });

            divider_h(ui);
            section_label(ui, &self.l10n.text("game-launch-title"));
            let mut opts = self.game_launch.clone();
            let before = opts.clone();
            ui.column()
                .w_fill()
                .p(12)
                .gap(9)
                .rounded(10.0)
                .bg(t.surface)
                .border(1, t.border)
                .children(|ui| {
                    for (label_key, flag) in [
                        ("game-arg-screen", &mut opts.screen),
                        ("game-arg-invisible", &mut opts.invisible),
                        ("game-arg-verbose", &mut opts.verbose),
                        ("game-arg-skip-intro", &mut opts.skip_intro),
                        ("game-arg-no-ui", &mut opts.no_ui),
                        ("game-arg-kiosk", &mut opts.kiosk),
                        ("game-arg-no-voice", &mut opts.force_no_voice),
                        ("game-arg-force-lan", &mut opts.force_lan_only),
                        (
                            "game-arg-disable-platform",
                            &mut opts.disable_platform_interfaces,
                        ),
                        ("game-arg-no-auto-home", &mut opts.no_auto_load_home),
                    ] {
                        crate::ui::widgets::switch_row(ui, self.l10n.text(label_key), flag);
                    }
                });
            if before != opts {
                self.game_launch = opts;
                self.save_game_options();
            }
            ui.column().w_fill().gap(4).children(|ui| {
                let extra_label = self.l10n.text("game-extra-args");
                ui.text(extra_label.clone()).text_sm().muted();
                if ui
                    .text_input(&mut self.game_extra_args)
                    .placeholder(self.l10n.text("placeholder-game-args"))
                    .aria_label(extra_label)
                    .changed()
                {
                    self.save_game_options();
                }
            });
            let command = self.game_command();
            ui.text(command.clone()).mono().text_size(11.0).muted();
            ui.row().gap(8).children(|ui| {
                if ui
                    .button(self.l10n.text("game-copy-command"))
                    .small()
                    .primary()
                    .clicked()
                {
                    self.copy_to_clipboard(command.clone());
                }
            });

            divider_h(ui);
            section_label(ui, &self.l10n.text("game-latest-log"));
            if let Some(log) = &self.game.latest_log {
                ui.row().gap(6).items_center().children(|ui| {
                    ui.text(log.display().to_string()).text_size(10.5).muted();
                    ui.spacer();
                    if icon_button(ui, "external", self.l10n.text("game-open")) {
                        crate::state::open_external(log.clone());
                    }
                });
                let log_bg = ui.theme().background;
                ui.scroll()
                    .both_axes()
                    .w_fill()
                    .max_h(180)
                    .p(8)
                    .rounded(6.0)
                    .bg(log_bg)
                    .children(|ui| {
                        ui.text(self.game.log_tail.clone())
                            .mono()
                            .text_size(10.0)
                            .muted();
                    });
            } else {
                ui.text(self.l10n.text("game-log-missing"))
                    .text_sm()
                    .muted();
            }

            divider_h(ui);
            section_label(ui, &self.l10n.text("game-migration-title"));
            ui.text(self.l10n.text("game-migration-description"))
                .text_sm()
                .muted();
            let mut confirm = self.game_migration_confirm;
            if ui
                .switch(&mut confirm, self.l10n.text("game-migration-confirm"))
                .changed()
            {
                self.game_migration_confirm = confirm;
            }
            let running = self.game_migration.running;
            let mut start = false;
            ui.row().gap(8).items_center().children(|ui| {
                if ui
                    .button(self.l10n.text("game-migration-start"))
                    .small()
                    .primary()
                    .disabled(running)
                    .clicked()
                {
                    start = true;
                }
                if running {
                    let label = self.game_migration.label.clone();
                    ui.text(label).text_sm().muted();
                    let fraction = if self.game_migration.total == 0 {
                        None
                    } else {
                        Some(self.game_migration.copied as f64 / self.game_migration.total as f64)
                    };
                    ui.progress(fraction).w_fill();
                }
            });
            if start {
                self.open_game_migration_dialog();
            }
        });
    }

    fn settings_data(&mut self, ui: &mut Ui<'_>) {
        let db_path = self.store_path_label();
        let messages = match self.message_count {
            Some(count) => count,
            None => {
                let count = self.store.as_ref().map(|s| s.message_count()).unwrap_or(0);
                self.message_count = Some(count);
                count
            }
        };
        let t = ui.theme();
        ui.container(surface_card_style(&t, 12.0, 10.0))
            .children(|ui| {
                ui.text(self.l10n.text("settings-database")).font_medium();
                ui.text(self.l10n.text("settings-database-description"))
                    .text_sm()
                    .muted();
                ui.row().w_fill().gap(6).items_center().children(|ui| {
                    ui.text(db_path.clone())
                        .mono()
                        .text_size(11.0)
                        .muted()
                        .truncate();
                    ui.spacer();
                    if ui
                        .button(self.l10n.text("common-copy-path"))
                        .small()
                        .icon(crate::ui::widgets::map_icon("copy"))
                        .outline()
                        .clicked()
                    {
                        self.copy_to_clipboard(db_path.clone());
                    }
                });
                divider_h(ui);
                ui.text(self.l10n.text("settings-cached-label"))
                    .font_medium();
                ui.text(self.l10n.text("settings-cached-description"))
                    .text_sm()
                    .muted();
                ui.text(self.l10n.text_count("settings-cached", messages))
                    .text_sm();
                divider_h(ui);
                ui.text(self.l10n.text("settings-clear-label"))
                    .font_medium();
                ui.text(self.l10n.text("settings-clear-description"))
                    .text_sm()
                    .muted();
                if ui
                    .button(self.l10n.text("common-clear-history"))
                    .small()
                    .outline()
                    .clicked()
                {
                    self.dialog = Dialog::ClearHistory;
                }
            });
    }

    fn settings_about(&mut self, ui: &mut Ui<'_>) {
        let t = ui.theme();
        ui.container(surface_card_style(&t, 12.0, 8.0))
            .children(|ui| {
                ui.row().gap(6).items_center().children(|ui| {
                    ui.text(format!("Resonitex {}", env!("CARGO_PKG_VERSION")))
                        .font_medium();
                    ui.badge(self.l10n.text("settings-unofficial"));
                });
                ui.text(self.l10n.text("settings-disclaimer"))
                    .text_sm()
                    .muted();
                if ui
                    .button(self.l10n.text("settings-api-docs"))
                    .link()
                    .small()
                    .clicked()
                {
                    crate::state::open_external("https://wiki.resonite.com/API");
                }
            });
        ui.column()
            .w_fill()
            .p(12)
            .gap(8)
            .rounded(10.0)
            .bg(t.surface)
            .border(1, t.border)
            .children(|ui| {
                section_label(ui, &self.l10n.text("settings-updates"));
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
                ui.text(status).text_sm().muted();
                ui.row().gap(8).children(|ui| {
                    let label = if checking {
                        self.l10n.text("settings-update-checking")
                    } else {
                        self.l10n.text("settings-update-check")
                    };
                    if ui.button(label).small().loading(checking).clicked() {
                        self.check_updates();
                    }
                    if let Some(update) = available.as_ref() {
                        if ui
                            .button(self.l10n.text("settings-update-open"))
                            .small()
                            .clicked()
                        {
                            crate::state::open_external(update.url.clone());
                        }
                    }
                });
                let mut auto = self.prefs.auto_check_updates();
                if crate::ui::widgets::switch_row(
                    ui,
                    self.l10n.text("settings-update-auto"),
                    &mut auto,
                ) {
                    self.set_auto_check_updates(auto);
                }
                ui.text(self.l10n.text("settings-update-auto-description"))
                    .text_size(10.5)
                    .muted();
            });
        ui.column()
            .w_fill()
            .p(12)
            .gap(8)
            .rounded(10.0)
            .bg(t.surface)
            .border(1, t.border)
            .children(|ui| {
                section_label(ui, &self.l10n.text("settings-credits"));
                ui.text(self.l10n.text("settings-credit-resonite"))
                    .text_sm();
                ui.row().w_fill().flex_wrap().gap(4).children(|ui| {
                    for (label, url) in [
                        ("resonitepy", "https://github.com/brodokk/resonitepy"),
                        ("ReCon", "https://github.com/Nutcake/ReCon"),
                        ("ResoNet-Lib", "https://github.com/Reso-Net/ResoNet-Lib"),
                        ("Cyberia (MIT)", "https://git.gay/zutyosh/Cyberia"),
                        ("CPUI", "https://cpui.io"),
                        ("Sarasa Gothic", "https://github.com/be5invis/Sarasa-Gothic"),
                    ] {
                        if ui.button(label.to_string()).ghost().small().clicked() {
                            crate::state::open_external(url);
                        }
                    }
                });
                if ui
                    .button(self.l10n.text("settings-third-party"))
                    .ghost()
                    .small()
                    .clicked()
                {
                    crate::state::open_external(
                        "https://github.com/ZokuTe/resonitex/blob/main/THIRD_PARTY.md",
                    );
                }
            });
    }
}
