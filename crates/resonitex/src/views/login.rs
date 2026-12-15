use gpui::{AnyElement, Context, Entity, Window, div, prelude::*, px};

use crate::state::Root;
use crate::theme;
use crate::ui::input::{Input, focus};
use crate::ui::widgets::icon;

impl Root {
    pub(crate) fn render_login(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let busy = self.login_busy;
        let error = self.login_error.clone();
        let show_totp = self.show_totp;

        let mut form = div()
            .w(px(392.0))
            .p(px(26.0))
            .rounded(px(theme::RADIUS_XL))
            .border_1()
            .border_color(theme::c(theme::BORDER))
            .bg(theme::c(theme::PANEL))
            .flex()
            .flex_col()
            .gap(px(18.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_center()
                            .size(px(42.0))
                            .rounded(px(theme::RADIUS_LG))
                            .bg(theme::c(theme::accent()))
                            .child(
                                div()
                                    .text_size(px(17.0))
                                    .font_weight(gpui::FontWeight::BOLD)
                                    .text_color(theme::c(theme::on_accent()))
                                    .child("R"),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .child(
                                div()
                                    .text_size(px(21.0))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .line_height(px(26.0))
                                    .child(self.l10n.text("app-name")),
                            )
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .text_color(theme::c(theme::TEXT_MUTED))
                                    .child(self.l10n.text("app-tagline")),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(field(
                        &self.l10n.text("login-username"),
                        self.username_input.clone(),
                    ))
                    .child(field(
                        &self.l10n.text("login-password"),
                        self.password_input.clone(),
                    )),
            );

        if show_totp {
            form = form.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(field(
                        &self.l10n.text("login-totp"),
                        self.totp_input.clone(),
                    ))
                    .child(
                        div()
                            .text_size(px(11.0))
                            .text_color(theme::c(theme::TEXT_MUTED))
                            .child(self.l10n.text("login-totp-hint")),
                    ),
            );
        } else {
            form = form.child(
                div()
                    .id("login-show-totp")
                    .w_full()
                    .cursor_pointer()
                    .text_size(px(11.5))
                    .text_color(theme::c(theme::TEXT_DIM))
                    .hover(|s| s.text_color(theme::c(theme::accent())))
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.show_totp = true;
                        let input = this.totp_input.clone();
                        focus(&input, window, cx);
                        cx.notify();
                    }))
                    .child(self.l10n.text("login-use-totp")),
            );
        }

        if let Some(error) = error {
            form = form.child(
                div()
                    .flex()
                    .items_start()
                    .gap(px(7.0))
                    .child(
                        div()
                            .mt(px(1.0))
                            .child(icon("alert", 13.0, theme::c(theme::RED))),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .line_height(px(17.0))
                            .text_color(theme::c(theme::RED))
                            .child(error),
                    ),
            );
        }

        form = form
            .child(
                div()
                    .id("login-submit")
                    .flex()
                    .items_center()
                    .justify_center()
                    .h(px(44.0))
                    .w_full()
                    .rounded_full()
                    .bg(if busy {
                        theme::c(theme::ACTIVE)
                    } else {
                        theme::c(theme::accent())
                    })
                    .text_size(px(13.0))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(theme::c(if busy {
                        theme::TEXT_MUTED
                    } else {
                        theme::on_accent()
                    }))
                    .cursor_pointer()
                    .when(!busy, |el| {
                        el.hover(|s| s.bg(theme::c(theme::accent_hover())))
                    })
                    .on_click(cx.listener(|this, _, window, cx| {
                        if !this.login_busy {
                            this.submit_login(window, cx);
                        }
                    }))
                    .child(if busy {
                        self.l10n.text("login-submitting")
                    } else {
                        self.l10n.text("login-submit")
                    }),
            )
            .child(
                div()
                    .text_size(px(10.5))
                    .line_height(px(16.0))
                    .text_color(theme::c(theme::TEXT_FAINT))
                    .child(self.l10n.text("app-disclaimer")),
            );

        div()
            .relative()
            .flex()
            .size_full()
            .rounded(px(theme::WINDOW_RADIUS))
            .overflow_hidden()
            .items_center()
            .justify_center()
            .bg(theme::c(theme::BG))
            .font_family(theme::FONT)
            .text_size(px(theme::FS_BODY))
            .text_color(theme::c(theme::TEXT))
            .child(form)
            .child(
                div()
                    .absolute()
                    .bottom(px(16.0))
                    .left_0()
                    .right_0()
                    .flex()
                    .justify_center()
                    .text_size(px(10.5))
                    .text_color(theme::c(theme::TEXT_FAINT))
                    .child(
                        self.l10n
                            .text_with("app-footer", &[("version", env!("CARGO_PKG_VERSION"))]),
                    ),
            )
            .into_any_element()
    }
}

fn field(label: &str, input: Entity<Input>) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap(px(5.0))
        .child(
            div()
                .text_size(px(11.0))
                .font_weight(gpui::FontWeight::MEDIUM)
                .text_color(theme::c(theme::TEXT_DIM))
                .child(label.to_string()),
        )
        .child(input)
        .into_any_element()
}
