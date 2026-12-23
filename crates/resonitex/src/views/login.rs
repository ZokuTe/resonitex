use cpui::{Style, Ui};

use crate::state::Root;
use crate::theme;

impl Root {
    pub(crate) fn render_login(&mut self, ui: &mut Ui<'_>) {
        let busy = self.login_busy;
        let error = self.login_error.clone();
        let show_totp = self.show_totp;
        let show_password = self.show_password;
        let app_name = self.l10n.text("app-name");
        let tagline = self.l10n.text("app-tagline");
        let footer = self
            .l10n
            .text_with("app-footer", &[("version", env!("CARGO_PKG_VERSION"))]);

        let t = ui.theme();
        let (_, window_h) = ui.window_size();
        ui.column().fill().p(12).children(|ui| {
            ui.container(
                Style::column()
                    .fill()
                    .rounded(12.0)
                    .bg(theme::panel_bg(&t))
                    .overflow_hidden(),
            )
            .children(|ui| {
                ui.scroll().fill().children(|ui| {
                    ui.column()
                        .w_fill()
                        .min_h((window_h - 90.0).max(0.0))
                        .justify_center()
                        .items_center()
                        .children(|ui| {
                            ui.column()
                                .w(380)
                                .p(28)
                                .gap(16)
                                .rounded(12.0)
                                .bg(t.surface)
                                .border(1, t.border)
                                .children(|ui| {
                                    ui.column().gap(6).items_center().children(|ui| {
                                        ui.container(
                                            Style::row()
                                                .w(48)
                                                .h(48)
                                                .rounded(14.0)
                                                .bg(t.accent)
                                                .justify_center()
                                                .items_center(),
                                        )
                                        .children(|ui| {
                                            ui.text("R")
                                                .font_bold()
                                                .text_color(t.accent_foreground)
                                                .text_size(21.0);
                                        });
                                        ui.text(app_name.clone()).text_size(23.0).font_semibold();
                                        ui.text(tagline.clone()).text_size(12.5).muted();
                                    });

                                    ui.column().w_fill().gap(14).children(|ui| {
                                        ui.column().w_fill().gap(6).children(|ui| {
                                            let username_label = self.l10n.text("login-username");
                                            ui.text(username_label.clone()).text_size(12.5).muted();
                                            let submitted = ui
                                                .text_input(&mut self.username_input)
                                                .placeholder("name@example.com")
                                                .aria_label(username_label)
                                                .autofocus()
                                                .submitted();
                                            if submitted {
                                                self.login_error = None;
                                            }
                                        });
                                        ui.column().w_fill().gap(6).children(|ui| {
                                            let password_label = self.l10n.text("login-password");
                                            ui.text(password_label.clone()).text_size(12.5).muted();
                                            let mut submitted_pw = false;
                                            ui.row().w_fill().gap(6).items_center().children(
                                                |ui| {
                                                    let mut field = ui
                                                        .text_input(&mut self.password_input)
                                                        .placeholder("••••••••")
                                                        .aria_label(password_label.as_str());
                                                    if !show_password {
                                                        field = field.password();
                                                    }
                                                    let response = field.response();
                                                    if response.submitted() {
                                                        submitted_pw = true;
                                                    }
                                                    let (eye, tip) = if show_password {
                                                        (
                                                            "eye",
                                                            self.l10n.text("login-hide-password"),
                                                        )
                                                    } else {
                                                        (
                                                            "eye",
                                                            self.l10n.text("login-show-password"),
                                                        )
                                                    };
                                                    let _ = eye;
                                                    if crate::ui::widgets::icon_button(
                                                        ui, "eye", tip,
                                                    ) {
                                                        self.show_password = !show_password;
                                                    }
                                                },
                                            );
                                            if submitted_pw {
                                                if self.username_input.trim().is_empty() {
                                                    self.login_error = Some(
                                                        self.l10n
                                                            .text("login-error-username-first"),
                                                    );
                                                } else {
                                                    self.submit_login();
                                                }
                                            }
                                        });
                                    });

                                    if show_totp {
                                        ui.column().w_fill().gap(6).children(|ui| {
                                            let totp_label = self.l10n.text("login-totp");
                                            ui.text(totp_label.clone()).text_size(12.5).muted();
                                            if ui
                                                .text_input(&mut self.totp_input)
                                                .placeholder("123456")
                                                .aria_label(totp_label)
                                                .submitted()
                                            {
                                                self.submit_login_direct();
                                            }
                                            ui.text(self.l10n.text("login-totp-hint"))
                                                .text_size(11.5)
                                                .muted();
                                        });
                                    } else if ui
                                        .button(self.l10n.text("login-use-totp"))
                                        .ghost()
                                        .small()
                                        .clicked()
                                    {
                                        self.show_totp = true;
                                    }

                                    if let Some(error) = error {
                                        ui.alert(error).danger();
                                    }

                                    let label = if busy {
                                        self.l10n.text("login-submitting")
                                    } else {
                                        self.l10n.text("login-submit")
                                    };
                                    if ui.button(label).primary().w_fill().loading(busy).clicked() {
                                        self.submit_login();
                                    }
                                    ui.text(self.l10n.text("app-disclaimer"))
                                        .text_size(11.5)
                                        .muted();
                                });
                            ui.row().w_fill().justify_center().pb(18).children(|ui| {
                                ui.text(footer).text_size(11.0).muted();
                            });
                        });
                });
            });
        });
    }
}
