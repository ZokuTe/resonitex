use cpui::{CursorIcon, Ui};

use crate::state::{LoginField, Root};
use crate::theme;
use crate::ui::widgets::{icon, map_icon, pane_style};

impl Root {
    pub(crate) fn render_login(&mut self, ui: &mut Ui<'_>) {
        let busy = self.login_busy;
        let error = self.login_error.clone();
        let error_field = self.login_error_field;
        let show_totp = self.show_totp;
        let show_password = self.show_password;
        let adding_account = self.adding_account;
        let mut cancel_add = false;
        let mut continue_account: Option<String> = None;
        let saved_accounts: Vec<(String, String)> = if adding_account {
            Vec::new()
        } else {
            self.prefs
                .accounts
                .iter()
                .filter(|account| !account.token.is_empty())
                .map(|account| (account.user_id.clone(), account.username.clone()))
                .collect()
        };
        let username_error = error
            .clone()
            .filter(|_| error_field == Some(LoginField::Username));
        let password_error = error
            .clone()
            .filter(|_| error_field == Some(LoginField::Password));
        let totp_error = error
            .clone()
            .filter(|_| error_field == Some(LoginField::Totp));
        let general_error = error.filter(|_| error_field.is_none());

        let t = ui.theme();
        let secondary = theme::readable_secondary(&t);
        let (_, window_h) = ui.window_size();
        let chrome = if self.prefs.uses_system_decorations() {
            36.0
        } else {
            78.0
        };
        let body_h = (window_h - chrome).max(0.0);
        let top_pad = ((body_h - 420.0) * 0.5).clamp(16.0, 160.0);
        let compact = ui.available_width() < 860.0;

        ui.row().fill().min_h(0).gap(6).children(|ui| {
            if !compact {
                let features = [
                    ("chat", "login-feature-messages"),
                    ("users", "login-feature-contacts"),
                    ("inbox", "login-feature-inventory"),
                    ("package", "login-feature-mods"),
                ];
                ui.container(pane_style(&t).w(360)).children(|ui| {
                    ui.scroll().fill().children(|ui| {
                        ui.column()
                            .w_fill()
                            .px(28)
                            .pt(top_pad)
                            .pb(16)
                            .gap(16)
                            .children(|ui| {
                                ui.column().w_fill().gap(4).children(|ui| {
                                    ui.text(self.l10n.display("app-name"))
                                        .text_size(21.0)
                                        .font_semibold();
                                    ui.text(self.l10n.display("app-tagline"))
                                        .text_size(12.5)
                                        .text_color(secondary);
                                });
                                ui.separator();
                                ui.text(self.l10n.display("login-intro"))
                                    .text_size(12.5)
                                    .text_color(secondary);
                                ui.column().w_fill().gap(9).children(|ui| {
                                    for (icon_name, label_key) in features {
                                        ui.row().items_center().gap(8).children(|ui| {
                                            icon(ui, icon_name, 14.0, t.accent);
                                            ui.text(self.l10n.display(label_key))
                                                .text_size(12.2)
                                                .text_color(t.foreground);
                                        });
                                    }
                                });
                            });
                    });
                });
            }

            ui.container(pane_style(&t).w_fill().min_w(0))
                .children(|ui| {
                    ui.scroll().fill().children(|ui| {
                        ui.row().w_fill().justify_center().children(|ui| {
                            ui.column()
                                .w_fill()
                                .max_w(460)
                                .px(30)
                                .pt(top_pad)
                                .pb(28)
                                .gap(18)
                                .children(|ui| {
                                    ui.column().w_fill().gap(4).children(|ui| {
                                        ui.text(self.l10n.display(if adding_account {
                                            "login-add-account-title"
                                        } else {
                                            "login-heading"
                                        }))
                                        .text_size(24.0)
                                        .font_semibold();
                                        ui.text(self.l10n.display(if adding_account {
                                            "login-add-account-subtitle"
                                        } else {
                                            "login-subtitle"
                                        }))
                                        .text_size(12.5)
                                        .text_color(secondary);
                                    });
                                    if !saved_accounts.is_empty() {
                                        ui.column().w_fill().gap(6).children(|ui| {
                                            crate::ui::widgets::section_label(
                                                ui,
                                                &self.l10n.text("login-saved-title"),
                                            );
                                            for (user_id, username) in &saved_accounts {
                                                let name = if username.trim().is_empty() {
                                                    user_id.as_str()
                                                } else {
                                                    username.as_str()
                                                };
                                                if ui
                                                    .button(self.l10n.display_with(
                                                        "login-continue-as",
                                                        &[("name", name)],
                                                    ))
                                                    .outline()
                                                    .w_fill()
                                                    .icon(map_icon("user"))
                                                    .disabled(busy)
                                                    .clicked()
                                                {
                                                    continue_account = Some(user_id.clone());
                                                }
                                            }
                                        });
                                    }
                                    if adding_account {
                                        if ui
                                            .button(self.l10n.display("login-add-account-cancel"))
                                            .ghost()
                                            .small()
                                            .icon(map_icon("chevron-left"))
                                            .disabled(busy)
                                            .clicked()
                                        {
                                            cancel_add = true;
                                        }
                                    }

                                    let mut focus_password = false;
                                    let mut submit_from_username = false;
                                    let mut username_response = None;
                                    let mut password_response = None;
                                    ui.column().w_fill().gap(14).children(|ui| {
                                        let autofocus_username =
                                            self.username_input.trim().is_empty();
                                        let response = ui
                                            .field(self.l10n.display("login-username"))
                                            .when_some(username_error.as_deref(), |field, err| {
                                                field.error(err)
                                            })
                                            .children(|ui| {
                                                let mut input = ui
                                                    .text_input(&mut self.username_input)
                                                    .reject_multiline_paste()
                                                    .disabled(busy);
                                                if autofocus_username {
                                                    input = input.autofocus();
                                                }
                                                input.response()
                                            });
                                        username_response = Some(response);
                                        if response.changed() {
                                            self.clear_login_error();
                                        }
                                        if response.submitted() {
                                            if self.password_input.is_empty() {
                                                focus_password = true;
                                            } else {
                                                submit_from_username = true;
                                            }
                                        }

                                        let password_invalid = password_error.is_some();
                                        let password_border =
                                            if password_invalid { t.danger } else { t.border };
                                        let hover_border = if password_invalid {
                                            t.danger
                                        } else {
                                            t.border.mix(t.border_strong, 1.0)
                                        };
                                        let focus_border =
                                            if password_invalid { t.danger } else { t.accent };
                                        let focus_ring = if password_invalid {
                                            t.danger.alpha(t.ring.a)
                                        } else {
                                            t.ring
                                        };
                                        let eye_tip = if show_password {
                                            "login-hide-password"
                                        } else {
                                            "login-show-password"
                                        };
                                        let eye_icon =
                                            if show_password { "eye-off" } else { "eye" };
                                        let mut toggle_password = false;
                                        let response = ui
                                            .field(self.l10n.display("login-password"))
                                            .when_some(password_error.as_deref(), |field, err| {
                                                field.error(err)
                                            })
                                            .children(|ui| {
                                                let mut eye_hovered = false;
                                                let (input_response, field_box) = ui
                                                    .row()
                                                    .w_fill()
                                                    .h(t.control_height)
                                                    .px(8)
                                                    .gap(4)
                                                    .items_center()
                                                    .rounded(t.radius)
                                                    .bg(t.surface)
                                                    .border(1, password_border)
                                                    .hover(move |style| {
                                                        style.border(1, hover_border)
                                                    })
                                                    .focus_within(move |style| {
                                                        style
                                                            .border(1, focus_border)
                                                            .ring(3, focus_ring)
                                                    })
                                                    .children_with_response(|ui| {
                                                        let mut input = ui
                                                            .text_input(&mut self.password_input)
                                                            .placeholder(self.l10n.display(
                                                                "login-password-placeholder",
                                                            ))
                                                            .reject_multiline_paste()
                                                            .unframed()
                                                            .disabled(busy);
                                                        if !show_password {
                                                            input = input.password();
                                                        }
                                                        let input_response = input.response();
                                                        let eye = ui
                                                            .button(self.l10n.display(eye_tip))
                                                            .ghost()
                                                            .small()
                                                            .icon(map_icon(eye_icon))
                                                            .icon_only()
                                                            .tooltip(self.l10n.display(eye_tip))
                                                            .disabled(busy)
                                                            .response();
                                                        eye_hovered = eye.hovered();
                                                        if eye.clicked() {
                                                            toggle_password = true;
                                                        }
                                                        input_response
                                                    });
                                                if field_box.clicked() {
                                                    ui.focus(&input_response);
                                                }
                                                if field_box.hovered() && !eye_hovered {
                                                    ui.set_cursor(CursorIcon::Text);
                                                }
                                                input_response
                                            });
                                        password_response = Some(response);
                                        if focus_password {
                                            ui.focus(&response);
                                        }
                                        if submit_from_username {
                                            self.submit_login();
                                        }
                                        if toggle_password {
                                            self.show_password = !show_password;
                                        }
                                        if response.changed() {
                                            self.clear_login_error();
                                        }
                                        if response.submitted() {
                                            if self.username_input.trim().is_empty() {
                                                self.login_field_error(
                                                    "login-error-username-first",
                                                    LoginField::Username,
                                                );
                                            } else {
                                                self.submit_login();
                                            }
                                        }
                                    });

                                    let mut totp_response = None;
                                    if show_totp {
                                        let response = ui
                                            .field(self.l10n.display("login-totp"))
                                            .description(self.l10n.display("login-totp-hint"))
                                            .when_some(totp_error.as_deref(), |field, err| {
                                                field.error(err)
                                            })
                                            .children(|ui| {
                                                ui.text_input(&mut self.totp_input)
                                                    .max_length(6)
                                                    .autofocus()
                                                    .reject_multiline_paste()
                                                    .disabled(busy)
                                                    .response()
                                            });
                                        if response.changed() {
                                            self.clear_login_error();
                                        }
                                        if response.submitted() {
                                            self.submit_login();
                                        }
                                        totp_response = Some(response);
                                        if ui
                                            .button(self.l10n.display("login-use-password"))
                                            .link()
                                            .small()
                                            .disabled(busy)
                                            .clicked()
                                        {
                                            self.show_totp = false;
                                            self.totp_input.clear();
                                            self.clear_login_error();
                                            self.login_focus = Some(LoginField::Password);
                                        }
                                    } else if ui
                                        .button(self.l10n.display("login-use-totp"))
                                        .link()
                                        .small()
                                        .disabled(busy)
                                        .clicked()
                                    {
                                        self.show_totp = true;
                                        self.clear_login_error();
                                        self.login_focus = Some(LoginField::Totp);
                                    }

                                    if let Some(error) = general_error {
                                        ui.alert(error).danger();
                                    }

                                    let label_key = if busy {
                                        "login-submitting"
                                    } else {
                                        "login-submit"
                                    };
                                    if ui
                                        .button(self.l10n.display(label_key))
                                        .primary()
                                        .w_fill()
                                        .loading(busy)
                                        .clicked()
                                    {
                                        self.submit_login();
                                    }
                                    ui.text(self.l10n.display("app-disclaimer"))
                                        .text_size(11.5)
                                        .text_color(secondary);

                                    if let Some(target) = self.login_focus {
                                        match target {
                                            LoginField::Username => {
                                                if let Some(response) = &username_response {
                                                    ui.focus(response);
                                                    self.login_focus = None;
                                                }
                                            }
                                            LoginField::Password => {
                                                if let Some(response) = &password_response {
                                                    ui.focus(response);
                                                    self.login_focus = None;
                                                }
                                            }
                                            LoginField::Totp => {
                                                if let Some(response) = &totp_response {
                                                    ui.focus(response);
                                                    self.login_focus = None;
                                                }
                                            }
                                        }
                                    }
                                });
                        });
                    });
                });
        });
        if cancel_add {
            self.cancel_add_account();
        }
        if let Some(user_id) = continue_account {
            self.continue_saved_account(&user_id);
        }
    }
}
