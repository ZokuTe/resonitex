use cpui::{Style, Ui};

use crate::game::GamePathField;
use crate::i18n::Language;
use crate::prefs::{CloseAction, FriendOnlineThreshold, NotificationSetting, WindowFrame};
use crate::state::{Dialog, Root, SettingsTab};
use crate::theme::{self, Accent};
use crate::ui::widgets::{
    divider_h, dot_bitmap, icon_button, pane_frame_style, pane_style, section_label,
    surface_card_style,
};

#[derive(Clone, Copy)]
enum GamePathValue {
    Data,
    Cache,
    Logs,
    Device,
    Join,
    Open,
    CloudProfile,
}

impl GamePathValue {
    fn field_mut<'a>(self, root: &'a mut Root) -> &'a mut String {
        match self {
            Self::Data => &mut root.game_data_path,
            Self::Cache => &mut root.game_cache_path,
            Self::Logs => &mut root.game_logs_path,
            Self::Device => &mut root.game_device,
            Self::Join => &mut root.game_join,
            Self::Open => &mut root.game_open,
            Self::CloudProfile => &mut root.game_cloud_profile,
        }
    }

    fn dir<'a>(self, game: &'a crate::game::GameInfo) -> Option<&'a std::path::PathBuf> {
        match self {
            Self::Data => game.data_dir.as_ref(),
            Self::Cache => game.cache_dir.as_ref(),
            Self::Logs => game.logs_dir.as_ref(),
            _ => None,
        }
    }

    fn dir_clone(self, game: &crate::game::GameInfo) -> Option<std::path::PathBuf> {
        self.dir(game).cloned()
    }
}

#[derive(Clone, Copy)]
struct GamePathRow {
    label_key: &'static str,
    description_key: &'static str,
    placeholder_key: &'static str,
    field: Option<GamePathField>,
    value: GamePathValue,
}

const GAME_PATH_ROWS: [GamePathRow; 7] = [
    GamePathRow {
        label_key: "game-data-path",
        description_key: "game-data-path-desc",
        placeholder_key: "game-path-placeholder",
        field: Some(GamePathField::Data),
        value: GamePathValue::Data,
    },
    GamePathRow {
        label_key: "game-cache-path",
        description_key: "game-cache-path-desc",
        placeholder_key: "game-path-placeholder",
        field: Some(GamePathField::Cache),
        value: GamePathValue::Cache,
    },
    GamePathRow {
        label_key: "game-logs-path",
        description_key: "game-logs-path-desc",
        placeholder_key: "game-path-placeholder",
        field: Some(GamePathField::Logs),
        value: GamePathValue::Logs,
    },
    GamePathRow {
        label_key: "game-device",
        description_key: "game-device-desc",
        placeholder_key: "game-device-placeholder",
        field: None,
        value: GamePathValue::Device,
    },
    GamePathRow {
        label_key: "game-join",
        description_key: "game-join-desc",
        placeholder_key: "game-join-placeholder",
        field: None,
        value: GamePathValue::Join,
    },
    GamePathRow {
        label_key: "game-open",
        description_key: "game-open-desc",
        placeholder_key: "game-open-placeholder",
        field: None,
        value: GamePathValue::Open,
    },
    GamePathRow {
        label_key: "game-cloud-profile",
        description_key: "game-cloud-desc",
        placeholder_key: "game-cloud-placeholder",
        field: None,
        value: GamePathValue::CloudProfile,
    },
];

fn game_path_input(
    ui: &mut Ui<'_>,
    root: &mut Root,
    row: GamePathRow,
    label: &str,
    placeholder: &str,
    fill: bool,
) -> bool {
    let value = row.value.field_mut(root);
    let input = ui
        .text_input(value)
        .placeholder(placeholder)
        .aria_label(label)
        .reject_multiline_paste();
    if fill {
        input.w_fill().changed()
    } else {
        input.changed()
    }
}

fn game_path_actions(
    ui: &mut Ui<'_>,
    has_kind: bool,
    has_dir: bool,
    narrow: bool,
    choose_label: &str,
    open_label: &str,
) -> (bool, bool) {
    let mut pick = false;
    let mut open = false;
    let mut row = ui.row().gap(2).items_center();
    if narrow {
        row = row.w(68).justify_end();
    }
    row.children(|ui| {
        if has_kind && icon_button(ui, "folder", choose_label) {
            pick = true;
        }
        if has_dir && icon_button(ui, "external", open_label) {
            open = true;
        }
    });
    (pick, open)
}

impl Root {
    pub(crate) fn render_settings(&mut self, ui: &mut Ui<'_>) {
        let tab = self.settings_tab;
        let t = ui.theme();
        ui.container(pane_frame_style(&t)).children(|ui| {
            ui.container(pane_style(&t).w(188)).children(|ui| {
                ui.column().w_fill().p(14).gap(3).children(|ui| {
                    ui.container(Style::default().px(8).pb(8)).children(|ui| {
                        ui.text(self.l10n.display("settings-title"))
                            .text_size(18.0)
                            .font_semibold();
                    });
                    let mut selected_tab = self.settings_tab;
                    for item in SettingsTab::ALL {
                        ui.sidebar_item(
                            &mut selected_tab,
                            item,
                            self.l10n.display(item.label_key()),
                        )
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
                                        ui.text(self.l10n.display(tab.title_key()))
                                            .text_size(23.0)
                                            .font_semibold();
                                        ui.text(self.l10n.display(tab.description_key()))
                                            .text_size(12.5)
                                            .muted();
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
                        crate::ui::widgets::avatar_cache(ui, &self.avatars, person, 44.0, true);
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
                                    ui.badge(self.l10n.display("status-demo"));
                                }
                            });
                        ui.text(username.clone()).text_sm().muted().truncate();
                        ui.text(me_id.clone()).text_size(10.5).muted().truncate();
                    });
                    if ui
                        .button(self.l10n.display("common-copy-id"))
                        .small()
                        .icon(crate::ui::widgets::map_icon("copy"))
                        .outline()
                        .clicked()
                    {
                        self.copy_to_clipboard(me_id.clone());
                    }
                });
                divider_h(ui);
                ui.text(self.l10n.display("settings-profile")).font_medium();
                ui.column().w_fill().gap(4).children(|ui| {
                    ui.text(self.l10n.display("profile-tagline"))
                        .text_sm()
                        .muted();
                    ui.text_input(&mut self.profile_tagline)
                        .placeholder(self.l10n.display("profile-tagline-placeholder"))
                        .aria_label(self.l10n.display("profile-tagline"))
                        .reject_multiline_paste();
                    ui.text(self.l10n.display("profile-bio")).text_sm().muted();
                    ui.text_input(&mut self.profile_bio)
                        .placeholder(self.l10n.display("profile-bio-placeholder"))
                        .aria_label(self.l10n.display("profile-bio"))
                        .multiline(3);
                    let saving = self.profile_saving;
                    let save_key = if saving {
                        "profile-saving"
                    } else {
                        "profile-save"
                    };
                    if ui
                        .button(self.l10n.display(save_key))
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
                        .button(self.l10n.display("common-sign-out"))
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
        if !self.theme_choices_loaded {
            self.refresh_theme_choices();
        }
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
                ui.text(self.l10n.display("appearance-theme-description"))
                    .text_sm()
                    .muted();
                let mut current_appearance: Option<&'static str> =
                    match self.prefs.appearance.as_deref() {
                        Some("light") => Some("light"),
                        Some("dark") => Some("dark"),
                        _ => None,
                    };
                let appearance_labels = [
                    self.l10n.text("appearance-theme-system"),
                    self.l10n.text("appearance-theme-light"),
                    self.l10n.text("appearance-theme-dark"),
                ];
                let appearance_values: [Option<&'static str>; 3] =
                    [None, Some("light"), Some("dark")];
                if ui
                    .segmented(&mut current_appearance)
                    .small()
                    .aria_label(self.l10n.display("appearance-theme"))
                    .children(|group| {
                        for (code, label) in
                            appearance_values.into_iter().zip(appearance_labels.iter())
                        {
                            group.item(code, label.as_str());
                        }
                    })
                {
                    self.set_appearance(current_appearance);
                }
                divider_h(ui);
                section_label(ui, &self.l10n.text("appearance-palette-group"));
                ui.text(self.l10n.display("appearance-palette-description"))
                    .text_sm()
                    .muted();
                let mut current_theme = theme::active_theme_id();
                if ui
                    .select(&mut current_theme, &self.theme_options)
                    .w(240)
                    .aria_label(self.l10n.display("appearance-palette-group"))
                    .changed()
                {
                    self.set_theme(&current_theme);
                    let (light, dark) = theme::cpui_themes();
                    ui.set_themes(light, dark);
                    theme::set_dark(ui.theme().is_dark());
                }
                let custom_dir = theme::themes_dir();
                let custom_path = custom_dir.display().to_string();
                ui.text(self.l10n.display_with(
                    "appearance-palette-custom-hint",
                    &[("path", custom_path.as_str())],
                ))
                .text_size(10.5)
                .muted();
                ui.row().gap(6).flex_wrap().children(|ui| {
                    if ui
                        .button(self.l10n.display("appearance-palette-open-folder"))
                        .small()
                        .outline()
                        .clicked()
                    {
                        match std::fs::create_dir_all(&custom_dir) {
                            Ok(()) => crate::state::open_external(custom_dir.clone()),
                            Err(error) => {
                                let error = error.to_string();
                                let text = self.l10n.text_with(
                                    "appearance-palette-open-folder-failed",
                                    &[("error", error.as_str())],
                                );
                                self.notify_error(text);
                            }
                        }
                    }
                    if ui
                        .button(self.l10n.display("appearance-palette-reload"))
                        .small()
                        .outline()
                        .clicked()
                    {
                        self.refresh_theme_choices();
                    }
                });
                divider_h(ui);
                section_label(ui, &self.l10n.text("appearance-accent-group"));
                ui.text(self.l10n.display("appearance-accent-description"))
                    .text_sm()
                    .muted();
                let current_accent =
                    Accent::from_code(self.prefs.accent.as_deref().unwrap_or("purple"));
                let dark = ui.theme().is_dark();
                let accent_dots: [cpui::Bitmap; 6] =
                    Accent::ALL.map(|accent| dot_bitmap(cpui::Color::hex(accent.color_for(dark))));
                let mut chosen_accent = None;
                ui.flow().w_fill().gap(4).children(|ui| {
                    for (index, accent) in Accent::ALL.into_iter().enumerate() {
                        let selected = accent == current_accent;
                        if ui
                            .button(self.l10n.display(accent.label_key()))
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
                ui.text(self.l10n.display("settings-language-description"))
                    .text_sm()
                    .muted();
                let mut current_language =
                    self.prefs.language.as_deref().and_then(Language::from_code);
                let system_language_label = self.l10n.text("settings-language-system");
                if ui
                    .segmented(&mut current_language)
                    .small()
                    .aria_label(self.l10n.display("settings-language"))
                    .children(|group| {
                        let languages = [
                            None,
                            Some(Language::En),
                            Some(Language::Zh),
                            Some(Language::Ja),
                        ];
                        for language in languages {
                            let label: &str = match language {
                                Some(language) => language.native_name(),
                                None => system_language_label.as_str(),
                            };
                            group.item(language, label);
                        }
                    })
                {
                    self.set_language(current_language);
                }
                ui.text(self.l10n.display("settings-language-note"))
                    .text_size(10.5)
                    .muted();
                divider_h(ui);
                section_label(ui, &self.l10n.text("appearance-window-group"));
                ui.text(self.l10n.display("appearance-sidebar-description"))
                    .text_sm()
                    .muted();
                let mut expanded = self.sidebar_expanded;
                if crate::ui::widgets::switch_row(
                    ui,
                    self.l10n.display("appearance-sidebar"),
                    &mut expanded,
                ) && expanded != self.sidebar_expanded
                {
                    self.toggle_sidebar();
                }
                ui.text(self.l10n.display("appearance-close-action-description"))
                    .text_sm()
                    .muted();
                let mut current_close = self.prefs.close_action;
                let close_labels: [String; 2] =
                    CloseAction::ALL.map(|action| self.l10n.text(action.label_key()));
                if ui
                    .segmented(&mut current_close)
                    .small()
                    .aria_label(self.l10n.display("appearance-close-action"))
                    .children(|group| {
                        for (action, label) in CloseAction::ALL.iter().zip(close_labels.iter()) {
                            group.item(*action, label.as_str());
                        }
                    })
                {
                    self.set_close_action(current_close);
                }
                divider_h(ui);
                ui.text(self.l10n.display("appearance-window-frame-description"))
                    .text_sm()
                    .muted();
                let mut current_frame = self.prefs.window_frame();
                let frame_labels: [String; 3] =
                    WindowFrame::ALL.map(|frame| self.l10n.text(frame.label_key()));
                if ui
                    .segmented(&mut current_frame)
                    .small()
                    .aria_label(self.l10n.display("appearance-window-group"))
                    .children(|group| {
                        for (frame, label) in WindowFrame::ALL.iter().zip(frame_labels.iter()) {
                            group.item(*frame, label.as_str());
                        }
                    })
                {
                    self.set_window_frame(current_frame);
                }
                divider_h(ui);
                ui.text(self.l10n.display("appearance-window-opacity-description"))
                    .text_sm()
                    .muted();
                let mut transparency = 1.0 - self.prefs.window_opacity();
                ui.row().w_fill().gap(10).items_center().children(|ui| {
                    ui.text(self.l10n.display("appearance-window-opacity"))
                        .text_sm();
                    let changed = ui
                        .slider(&mut transparency, 0.0..=1.0)
                        .step(0.01)
                        .aria_label(self.l10n.display("appearance-window-opacity"))
                        .changed();
                    ui.text(format_args!("{:.0}%", (transparency * 100.0).round()))
                        .text_sm()
                        .muted()
                        .w(40);
                    if changed {
                        self.set_window_opacity(1.0 - transparency);
                    }
                });
                divider_h(ui);
                ui.text(self.l10n.display("appearance-panel-opacity-description"))
                    .text_sm()
                    .muted();
                let mut panel_transparency = 1.0 - self.prefs.panel_opacity();
                ui.row().w_fill().gap(10).items_center().children(|ui| {
                    ui.text(self.l10n.display("appearance-panel-opacity"))
                        .text_sm();
                    let changed = ui
                        .slider(&mut panel_transparency, 0.0..=1.0)
                        .step(0.01)
                        .aria_label(self.l10n.display("appearance-panel-opacity"))
                        .changed();
                    ui.text(format_args!("{:.0}%", (panel_transparency * 100.0).round()))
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
                        .display("appearance-friend-online-threshold-description"),
                )
                .text_sm()
                .muted();
                let mut current_threshold = self.prefs.friend_online_threshold();
                let threshold_labels: [String; 4] = FriendOnlineThreshold::ALL
                    .map(|threshold| self.l10n.text(threshold.label_key()));
                if ui
                    .segmented(&mut current_threshold)
                    .small()
                    .aria_label(self.l10n.display("appearance-friend-online-threshold"))
                    .children(|group| {
                        for (threshold, label) in FriendOnlineThreshold::ALL
                            .iter()
                            .zip(threshold_labels.iter())
                        {
                            group.item(*threshold, label.as_str());
                        }
                    })
                {
                    self.set_friend_online_threshold(current_threshold);
                }
            });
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
                            ui.row().w_fill().gap(10).items_center().children(|ui| {
                                ui.column().w_fill().gap(1).children(|ui| {
                                    ui.text(self.l10n.display(setting.label_key())).text_sm();
                                    ui.text(self.l10n.display(setting.description_key()))
                                        .text_size(10.5)
                                        .muted();
                                });
                                let mut value = current;
                                if ui
                                    .switch(&mut value, "")
                                    .aria_label(self.l10n.display(setting.label_key()))
                                    .aria_description(self.l10n.display(setting.description_key()))
                                    .changed()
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
                    .button(self.l10n.display("notifications-test"))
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
                    .truncate_middle();
                ui.spacer();
                if ui
                    .button(self.l10n.display("common-refresh"))
                    .small()
                    .outline()
                    .clicked()
                {
                    self.refresh_game_info();
                }
            });
            let card_theme = ui.theme();
            let row_fg = card_theme.foreground;
            // Below this width the label, input, and path actions no longer fit
            // on one line, so each row stacks its input under the description.
            let stacked = ui.available_width() < 500.0;
            let mut changed = false;
            let mut pick = None;
            let mut open_dir = None;
            ui.column()
                .w_fill()
                .rounded(10.0)
                .bg(card_theme.surface)
                .border(1, card_theme.border)
                .children(|ui| {
                    for (index, row) in GAME_PATH_ROWS.iter().enumerate() {
                        if index > 0 {
                            ui.separator();
                        }
                        let label = self.l10n.text(row.label_key);
                        let description = self.l10n.text(row.description_key);
                        let placeholder = self.l10n.text(row.placeholder_key);
                        let has_kind = row.field.is_some();
                        let has_dir = row.value.dir(&self.game).is_some();
                        let choose_label = if has_kind {
                            self.l10n.text("game-path-choose")
                        } else {
                            String::new()
                        };
                        let open_label = if has_dir {
                            self.l10n.text("game-open")
                        } else {
                            String::new()
                        };
                        let mut row_pick = false;
                        let mut row_open = false;
                        if stacked {
                            ui.column().w_fill().min_w(0).p(12).gap(6).children(|ui| {
                                ui.column().w_fill().gap(3).children(|ui| {
                                    ui.text(label.as_str()).text_size(12.5).text_color(row_fg);
                                    ui.text(description.as_str()).text_size(11.0).muted();
                                });
                                ui.row().w_fill().gap(6).items_center().children(|ui| {
                                    ui.column().w_fill().min_w(0).children(|ui| {
                                        if game_path_input(
                                            ui,
                                            self,
                                            *row,
                                            label.as_str(),
                                            placeholder.as_str(),
                                            true,
                                        ) {
                                            changed = true;
                                        }
                                    });
                                    if has_kind || has_dir {
                                        let (picked, opened) = game_path_actions(
                                            ui,
                                            has_kind,
                                            has_dir,
                                            false,
                                            choose_label.as_str(),
                                            open_label.as_str(),
                                        );
                                        row_pick |= picked;
                                        row_open |= opened;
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
                                        ui.text(label.as_str()).text_size(12.5).text_color(row_fg);
                                        ui.text(description.as_str()).text_size(11.0).muted();
                                    });
                                    ui.column().w_fill().min_w(0).children(|ui| {
                                        if game_path_input(
                                            ui,
                                            self,
                                            *row,
                                            label.as_str(),
                                            placeholder.as_str(),
                                            true,
                                        ) {
                                            changed = true;
                                        }
                                    });
                                    if has_kind || has_dir {
                                        let (picked, opened) = game_path_actions(
                                            ui,
                                            has_kind,
                                            has_dir,
                                            true,
                                            choose_label.as_str(),
                                            open_label.as_str(),
                                        );
                                        row_pick |= picked;
                                        row_open |= opened;
                                    }
                                });
                        }
                        if row_pick {
                            pick = Some(index);
                        }
                        if row_open {
                            open_dir = Some(index);
                        }
                    }
                });
            if changed {
                self.mark_game_options_changed();
            }
            if let Some(index) = pick {
                if let Some(field) = GAME_PATH_ROWS[index].field {
                    self.pick_game_folder(field);
                }
            }
            if let Some(index) = open_dir {
                if let Some(dir) = GAME_PATH_ROWS[index].value.dir_clone(&self.game) {
                    crate::state::open_external(dir);
                }
            }

            #[cfg(target_os = "linux")]
            {
                divider_h(ui);
                section_label(ui, &self.l10n.text("game-url-handler-title"));
                let card = ui.theme();
                ui.column()
                    .w_fill()
                    .p(12)
                    .gap(8)
                    .rounded(10.0)
                    .bg(card.surface)
                    .border(1, card.border)
                    .children(|ui| {
                        ui.text(self.l10n.display("game-url-handler-desc"))
                            .text_size(11.5)
                            .muted();
                        let status = match (&self.url_handler.handler, self.url_handler.checked) {
                            (Some(handler), _) => self.l10n.text_with(
                                "game-url-handler-status-registered",
                                &[("handler", handler.as_str())],
                            ),
                            (None, true) => self.l10n.text("game-url-handler-status-missing"),
                            (None, false) => "…".to_string(),
                        };
                        let registering = self.url_handler.registering;
                        let can_register =
                            self.game.game_dir.is_some() && !registering && !self.demo;
                        ui.row().w_fill().gap(8).items_center().children(|ui| {
                            ui.text(status).text_sm().muted();
                            ui.spacer();
                            let label_key = if registering {
                                "game-url-handler-registering"
                            } else {
                                "game-url-handler-register"
                            };
                            if ui
                                .button(self.l10n.display(label_key))
                                .small()
                                .primary()
                                .loading(registering)
                                .disabled(!can_register)
                                .clicked()
                            {
                                self.register_url_handler();
                            }
                        });
                    });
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
                    ui.text(self.l10n.display("mods-manifest-desc"))
                        .text_size(11.5)
                        .muted();
                    ui.row().w_fill().gap(8).items_center().children(|ui| {
                        ui.text_input(&mut self.mods_manifest_input)
                            .placeholder(self.l10n.display("mods-manifest-placeholder"))
                            .aria_label(self.l10n.display("mods-manifest-label"))
                            .reject_multiline_paste()
                            .w_fill();
                        if ui
                            .button(self.l10n.display("mods-manifest-save"))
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
                    ui.text(self.l10n.display("game-rml-launch-desc"))
                        .text_size(11.5)
                        .muted();
                    let mut rml = self.rml_launch_enabled();
                    if crate::ui::widgets::switch_row(
                        ui,
                        self.l10n.display("game-rml-launch"),
                        &mut rml,
                    ) {
                        self.set_rml_launch(rml);
                    }
                    if !self.rml_installed() {
                        ui.text(self.l10n.display("game-rml-launch-missing"))
                            .text_size(11.5)
                            .muted();
                    }
                });

            divider_h(ui);
            section_label(ui, &self.l10n.text("game-launch-title"));
            let mut flags = self.game_launch.flags();
            let before = flags;
            ui.column()
                .w_fill()
                .p(12)
                .gap(9)
                .rounded(10.0)
                .bg(t.surface)
                .border(1, t.border)
                .children(|ui| {
                    for (index, label_key) in [
                        "game-arg-screen",
                        "game-arg-invisible",
                        "game-arg-verbose",
                        "game-arg-skip-intro",
                        "game-arg-no-ui",
                        "game-arg-kiosk",
                        "game-arg-no-voice",
                        "game-arg-force-lan",
                        "game-arg-disable-platform",
                        "game-arg-no-auto-home",
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        crate::ui::widgets::switch_row(
                            ui,
                            self.l10n.display(label_key),
                            &mut flags[index],
                        );
                    }
                });
            if flags != before {
                self.game_launch.set_flags(flags);
                self.mark_game_options_changed();
            }
            ui.column().w_fill().gap(4).children(|ui| {
                ui.text(self.l10n.display("game-extra-args"))
                    .text_sm()
                    .muted();
                if ui
                    .text_input(&mut self.game_extra_args)
                    .placeholder(self.l10n.display("placeholder-game-args"))
                    .aria_label(self.l10n.display("game-extra-args"))
                    .reject_multiline_paste()
                    .changed()
                {
                    self.mark_game_options_changed();
                }
            });
            let command = self.game_command();
            ui.text(command.as_str()).mono().text_size(11.0).muted();
            ui.row().gap(8).children(|ui| {
                if ui
                    .button(self.l10n.display("game-copy-command"))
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
                let log_path = log.display().to_string();
                ui.row().gap(6).items_center().children(|ui| {
                    ui.text(log_path.as_str()).text_size(10.5).muted();
                    ui.spacer();
                    if icon_button(ui, "external", self.l10n.display("game-open")) {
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
                        ui.text(self.game.log_tail.as_str())
                            .mono()
                            .text_size(10.0)
                            .muted();
                    });
            } else {
                ui.text(self.l10n.display("game-log-missing"))
                    .text_sm()
                    .muted();
            }

            divider_h(ui);
            section_label(ui, &self.l10n.text("game-migration-title"));
            ui.text(self.l10n.display("game-migration-description"))
                .text_sm()
                .muted();
            let mut confirm = self.game_migration_confirm;
            if ui
                .switch(&mut confirm, self.l10n.display("game-migration-confirm"))
                .changed()
            {
                self.game_migration_confirm = confirm;
            }
            let running = self.game_migration.running;
            let mut start = false;
            ui.row().gap(8).items_center().children(|ui| {
                if ui
                    .button(self.l10n.display("game-migration-start"))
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
                ui.text(self.l10n.display("settings-database"))
                    .font_medium();
                ui.text(self.l10n.display("settings-database-description"))
                    .text_sm()
                    .muted();
                ui.row().w_fill().gap(6).items_center().children(|ui| {
                    ui.text(db_path.as_str())
                        .mono()
                        .text_size(11.0)
                        .muted()
                        .truncate_middle();
                    ui.spacer();
                    if ui
                        .button(self.l10n.display("common-copy-path"))
                        .small()
                        .icon(crate::ui::widgets::map_icon("copy"))
                        .outline()
                        .clicked()
                    {
                        self.copy_to_clipboard(db_path.clone());
                    }
                });
                divider_h(ui);
                ui.text(self.l10n.display("settings-cached-label"))
                    .font_medium();
                ui.text(self.l10n.display("settings-cached-description"))
                    .text_sm()
                    .muted();
                ui.text(self.l10n.display_count("settings-cached", messages))
                    .text_sm();
                divider_h(ui);
                ui.text(self.l10n.display("settings-clear-label"))
                    .font_medium();
                ui.text(self.l10n.display("settings-clear-description"))
                    .text_sm()
                    .muted();
                if ui
                    .button(self.l10n.display("common-clear-history"))
                    .small()
                    .outline()
                    .clicked()
                {
                    self.dialog = Dialog::ClearHistory;
                }
            });
        let default_dir = crate::prefs::default_image_save_dir().display().to_string();
        ui.container(surface_card_style(&t, 12.0, 10.0))
            .children(|ui| {
                ui.text(self.l10n.display("settings-image-save-path"))
                    .font_medium();
                ui.text(self.l10n.display_with(
                    "settings-image-save-path-description",
                    &[("path", default_dir.as_str())],
                ))
                .text_sm()
                .muted();
                ui.row().w_fill().gap(6).items_center().children(|ui| {
                    let changed = ui
                        .text_input(&mut self.image_save_path)
                        .placeholder(default_dir.as_str())
                        .aria_label(self.l10n.display("settings-image-save-path"))
                        .reject_multiline_paste()
                        .w_fill()
                        .changed();
                    if changed {
                        let path = self.image_save_path.trim().to_string();
                        self.prefs.image_save_dir = (!path.is_empty()).then_some(path);
                        self.prefs.save();
                    }
                    if icon_button(ui, "folder", self.l10n.display("game-path-choose")) {
                        self.pick_image_save_folder();
                    }
                    if icon_button(
                        ui,
                        "external",
                        self.l10n.display("settings-image-open-folder"),
                    ) {
                        let dir = self.prefs.image_save_dir();
                        match std::fs::create_dir_all(&dir) {
                            Ok(()) => crate::state::open_external(dir),
                            Err(error) => {
                                let error = error.to_string();
                                let text = self
                                    .l10n
                                    .text_with("image-save-failed", &[("error", error.as_str())]);
                                self.notify_error(text);
                            }
                        }
                    }
                });
            });
    }

    fn settings_about(&mut self, ui: &mut Ui<'_>) {
        let t = ui.theme();
        ui.container(surface_card_style(&t, 12.0, 8.0))
            .children(|ui| {
                ui.row().gap(6).items_center().children(|ui| {
                    ui.text(format_args!("Resonitex {}", env!("CARGO_PKG_VERSION")))
                        .font_medium();
                    ui.badge(self.l10n.display("settings-unofficial"));
                });
                ui.text(self.l10n.display("settings-disclaimer"))
                    .text_sm()
                    .muted();
                if ui
                    .button(self.l10n.display("settings-api-docs"))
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
                    let label_key = if checking {
                        "settings-update-checking"
                    } else {
                        "settings-update-check"
                    };
                    if ui
                        .button(self.l10n.display(label_key))
                        .small()
                        .loading(checking)
                        .clicked()
                    {
                        self.check_updates();
                    }
                    if let Some(update) = available.as_ref() {
                        if ui
                            .button(self.l10n.display("settings-update-open"))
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
                    self.l10n.display("settings-update-auto"),
                    &mut auto,
                ) {
                    self.set_auto_check_updates(auto);
                }
                ui.text(self.l10n.display("settings-update-auto-description"))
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
                ui.text(self.l10n.display("settings-credit-resonite"))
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
                    .button(self.l10n.display("settings-third-party"))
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
