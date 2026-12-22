use cpui::{Style, Ui};
use resonite_api::http::OnlineStats;
use resonite_api::status::{StatusFeed, StatusIncident, SteamNewsItem};

use crate::format;
use crate::state::Root;
use crate::theme;
use crate::ui::rtf::plain_text;
use crate::ui::widgets::{icon_button, section_label};

impl Root {
    pub(crate) fn render_status(&mut self, ui: &mut Ui<'_>) {
        let loading = self.status_loading;
        let error = self.status_error.clone();
        let has_data = self.status_data.is_some();
        let title = self.l10n.text("nav-status");
        let subtitle = self.l10n.text("status-description");
        let t = ui.theme();
        ui.column().fill().bg(t.background).children(|ui| {
            ui.row().w_fill().justify_center().children(|ui| {
                ui.row()
                    .w_fill()
                    .max_w(1140)
                    .px(18)
                    .pt(14)
                    .pb(10)
                    .gap(8)
                    .items_center()
                    .children(|ui| {
                        ui.column().gap(1).children(|ui| {
                            ui.text(title.clone()).text_size(20.0).font_semibold();
                            ui.text(subtitle.clone()).text_size(12.2).muted();
                        });
                        ui.spacer();
                        if loading {
                            ui.spinner();
                        }
                        if icon_button(ui, "refresh", self.l10n.text("common-refresh")) {
                            self.load_server_status();
                        }
                    });
            });
            if loading && !has_data {
                ui.column()
                    .fill()
                    .justify_center()
                    .items_center()
                    .gap(6)
                    .children(|ui| {
                        ui.heading(self.l10n.text("status-loading"));
                        ui.text(self.l10n.text("status-loading-body")).muted();
                    });
            } else if let Some(error) = error.filter(|_| !has_data) {
                ui.column()
                    .fill()
                    .justify_center()
                    .items_center()
                    .gap(8)
                    .children(|ui| {
                        ui.text(error).muted();
                        if ui.button(self.l10n.text("common-retry")).clicked() {
                            self.load_server_status();
                        }
                    });
            } else if let Some(data) = self.status_data.clone() {
                ui.scroll().fill().children(|ui| {
                    ui.row().w_fill().justify_center().children(|ui| {
                        ui.column()
                            .w_fill()
                            .max_w(1140)
                            .px(18)
                            .py(14)
                            .gap(14)
                            .children(|ui| {
                                let feed = data.feed.as_ref();
                                let overall = feed.map(StatusFeed::overall_status).unwrap_or(4);
                                let color = status_color(overall);
                                let label = self.status_label(overall);
                                let platform_name = data
                                    .platform
                                    .as_ref()
                                    .and_then(|info| info.name.clone())
                                    .unwrap_or_else(|| "Resonite".to_string());
                                let steam_id = data
                                    .platform
                                    .as_ref()
                                    .and_then(|info| info.steam_app_id.clone())
                                    .unwrap_or_else(|| "2519830".to_string());
                                let captured = data
                                    .stats
                                    .as_ref()
                                    .and_then(|stats| stats.captured_at)
                                    .map(format::clock)
                                    .unwrap_or_else(|| format::clock(data.fetched_at));
                                let tt = ui.theme();
                                ui.container(
                                    Style::row()
                                        .w_fill()
                                        .p(16)
                                        .gap(14)
                                        .items_center()
                                        .rounded(10.0)
                                        .bg(tt.surface)
                                        .border(1, tt.border),
                                )
                                .children(|ui| {
                                    ui.container(
                                        Style::row()
                                            .w(44)
                                            .h(44)
                                            .rounded(999.0)
                                            .bg(color.alpha(0.16))
                                            .justify_center()
                                            .items_center(),
                                    )
                                    .children(|ui| {
                                        crate::ui::widgets::icon(
                                            ui,
                                            match overall {
                                                0 => "alert",
                                                1 => "check",
                                                2 | 3 => "activity",
                                                _ => "server",
                                            },
                                            20.0,
                                            color,
                                        );
                                    });
                                    ui.column().gap(2).children(|ui| {
                                        ui.text(label.clone())
                                            .text_size(18.0)
                                            .font_semibold()
                                            .text_color(color);
                                        ui.text(format!(
                                            "{platform_name} · Steam {steam_id} · {captured}"
                                        ))
                                        .text_sm()
                                        .muted();
                                    });
                                });

                                if let Some(stats) = data.stats.as_ref() {
                                    render_stats(ui, &self.l10n, stats);
                                }

                                let compact = ui.available_width() < 900.0;
                                if compact {
                                    self.render_services(ui, feed);
                                    self.render_incidents(ui, feed);
                                    self.render_news(ui, &data.news);
                                } else {
                                    ui.row().w_fill().gap(14).items_start().children(|ui| {
                                        ui.column().w(cpui::Sizing::Grow(3.0)).gap(14).children(
                                            |ui| {
                                                self.render_services(ui, feed);
                                            },
                                        );
                                        ui.column().w(cpui::Sizing::Grow(2.0)).gap(14).children(
                                            |ui| {
                                                self.render_incidents(ui, feed);
                                                self.render_news(ui, &data.news);
                                            },
                                        );
                                    });
                                }
                            });
                    });
                });
            } else {
                ui.column()
                    .fill()
                    .justify_center()
                    .items_center()
                    .gap(6)
                    .children(|ui| {
                        ui.heading(self.l10n.text("status-empty"));
                        ui.text(self.l10n.text("status-empty-body")).muted();
                    });
            }
        });
    }

    fn render_services(&self, ui: &mut Ui<'_>, feed: Option<&StatusFeed>) {
        let t = ui.theme();
        ui.column().w_fill().gap(6).children(|ui| {
            section_label(ui, &self.l10n.text("status-services"));
            let Some(feed) = feed else {
                ui.text(self.l10n.text("status-unavailable")).muted();
                return;
            };
            ui.container(
                Style::column()
                    .w_fill()
                    .rounded(10.0)
                    .bg(t.surface)
                    .border(1, t.border),
            )
            .children(|ui| {
                ui.row()
                    .w_fill()
                    .h(28)
                    .px(10)
                    .gap(8)
                    .items_center()
                    .text_size(11.0)
                    .muted()
                    .children(|ui| {
                        ui.container(Style::default().w(6).h(1));
                        ui.text(self.l10n.text("status-service")).w(150);
                        ui.spacer();
                        ui.text(self.l10n.text("status-uptime")).w(52);
                        ui.text(self.l10n.text("status-latency")).w(56);
                    });
                for group in &feed.page.public_group_list {
                    ui.row()
                        .w_fill()
                        .h(32)
                        .px(10)
                        .gap(6)
                        .items_center()
                        .children(|ui| {
                            crate::ui::widgets::icon(ui, "activity", 12.0, t.muted_foreground);
                            ui.text(group.name.clone()).text_sm().font_medium();
                        });
                    for monitor in &group.monitor_list {
                        let status = feed.monitor_status(monitor.id).unwrap_or(4);
                        let color = status_color(status);
                        let uptime = feed
                            .uptime(monitor.id)
                            .map(|value| format!("{:.1}%", value * 100.0))
                            .unwrap_or_else(|| "—".into());
                        let ping = feed
                            .heartbeat(monitor.id)
                            .and_then(|beat| beat.ping)
                            .map(|ping| {
                                self.l10n
                                    .text_with("status-ms", &[("ms", ping.to_string().as_str())])
                            })
                            .unwrap_or_else(|| "—".into());
                        let bars: Vec<cpui::Color> = feed
                            .heartbeat_list
                            .get(&monitor.id.to_string())
                            .map(|beats| {
                                beats
                                    .iter()
                                    .rev()
                                    .take(24)
                                    .rev()
                                    .map(|beat| {
                                        theme::c(if beat.status == 1 {
                                            theme::GREEN
                                        } else if beat.status == 0 {
                                            theme::RED
                                        } else if beat.status == 3 {
                                            theme::BLUE
                                        } else {
                                            theme::YELLOW
                                        })
                                    })
                                    .collect()
                            })
                            .unwrap_or_default();
                        ui.row()
                            .w_fill()
                            .h(34)
                            .px(10)
                            .gap(8)
                            .items_center()
                            .children(|ui| {
                                ui.container(Style::default().w(6).h(6).rounded(999.0).bg(color));
                                ui.text(monitor.name.clone())
                                    .text_size(12.2)
                                    .w(150)
                                    .truncate();
                                let track = ui.theme().muted;
                                ui.row()
                                    .gap(1)
                                    .items_center()
                                    .w_fill()
                                    .h(12)
                                    .rounded(3.0)
                                    .bg(track)
                                    .children(|ui| {
                                        for bar in &bars {
                                            ui.container(
                                                Style::default()
                                                    .w(cpui::Sizing::FILL)
                                                    .h(8)
                                                    .rounded(1.0)
                                                    .bg(*bar),
                                            );
                                        }
                                    });
                                ui.text(uptime).text_size(11.0).muted().w(52);
                                ui.text(ping).text_size(11.0).muted().w(56);
                            });
                    }
                }
            });
        });
    }

    fn render_incidents(&self, ui: &mut Ui<'_>, feed: Option<&StatusFeed>) {
        let t = ui.theme();
        ui.column().w_fill().gap(6).children(|ui| {
            section_label(ui, &self.l10n.text("status-incidents"));
            let Some(feed) = feed else {
                ui.text(self.l10n.text("status-unavailable")).muted();
                return;
            };
            let mut incidents: Vec<&StatusIncident> = if feed.incident_history.is_empty() {
                feed.page
                    .incidents
                    .iter()
                    .chain(feed.page.maintenance_list.iter())
                    .collect()
            } else {
                feed.incident_history.iter().collect()
            };
            incidents.truncate(12);
            ui.container(
                Style::column()
                    .w_fill()
                    .p(10)
                    .gap(8)
                    .rounded(10.0)
                    .bg(t.surface)
                    .border(1, t.border),
            )
            .children(|ui| {
                if incidents.is_empty() {
                    ui.text(self.l10n.text("status-no-incidents"))
                        .text_sm()
                        .muted();
                }
                for incident in incidents {
                    let accent = incident_color(incident);
                    let content = clean_external(incident.content.as_deref().unwrap_or(""));
                    let created = incident
                        .created_date
                        .as_deref()
                        .map(incident_time)
                        .unwrap_or_default();
                    let updated = incident
                        .last_updated_date
                        .as_deref()
                        .map(incident_time)
                        .unwrap_or_default();
                    let mut meta = self
                        .l10n
                        .text_with("status-incident-created", &[("time", created.as_str())]);
                    if !updated.is_empty() {
                        meta = format!(
                            "{meta} · {}",
                            self.l10n.text_with(
                                "status-incident-updated",
                                &[("time", updated.as_str())]
                            )
                        );
                    }
                    ui.container(
                        Style::column()
                            .w_fill()
                            .p(10)
                            .gap(4)
                            .rounded(8.0)
                            .bg(t.background)
                            .border(1, accent.alpha(0.4)),
                    )
                    .children(|ui| {
                        ui.text(plain_text(&incident.title)).font_medium();
                        if !content.is_empty() {
                            ui.text(content).text_sm().muted();
                        }
                        ui.text(meta).text_size(10.5).muted();
                    });
                }
            });
        });
    }

    fn render_news(&self, ui: &mut Ui<'_>, news: &[SteamNewsItem]) {
        let t = ui.theme();
        ui.column().w_fill().gap(6).children(|ui| {
            section_label(ui, &self.l10n.text("status-steam"));
            ui.container(
                Style::column()
                    .w_fill()
                    .p(10)
                    .gap(8)
                    .rounded(10.0)
                    .bg(t.surface)
                    .border(1, t.border),
            )
            .children(|ui| {
                if news.is_empty() {
                    ui.text(self.l10n.text("status-no-steam")).text_sm().muted();
                }
                for item in news.iter().take(8) {
                    let date = item
                        .published_at()
                        .map(|at| format::full_date(at, &self.l10n))
                        .unwrap_or_default();
                    let url = item.url.clone();
                    let (_, card) = ui
                        .column()
                        .w_fill()
                        .gap(3)
                        .p(8)
                        .rounded(8.0)
                        .bg(t.background)
                        .hover(|s| s.bg(t.muted))
                        .children_with_response(|ui| {
                            ui.text(plain_text(&item.title)).text_sm().font_medium();
                            ui.text(format!("{date} · Steam")).text_size(10.5).muted();
                            let preview = short_text(&clean_external(&item.contents), 190);
                            if !preview.is_empty() {
                                ui.text(preview).text_size(10.5).muted().line_clamp(3);
                            }
                        });
                    if card.clicked() && !url.is_empty() {
                        let _ = open::that(url);
                    }
                }
            });
        });
    }

    fn status_label(&self, status: u8) -> String {
        match status {
            0 => self.l10n.text("status-outage"),
            2 => self.l10n.text("status-degraded"),
            3 => self.l10n.text("status-maintenance"),
            4 => self.l10n.text("status-unknown"),
            _ => self.l10n.text("status-operational"),
        }
    }
}

fn render_stats(ui: &mut Ui<'_>, l10n: &crate::i18n::Localizer, stats: &OnlineStats) {
    let accent = ui.theme().accent;
    let cards = [
        (
            "status-users",
            compact(stats.users),
            "users",
            theme::c(theme::GREEN),
        ),
        (
            "status-sessions",
            compact(stats.sessions),
            "activity",
            accent,
        ),
        (
            "status-active",
            compact(stats.active_sessions),
            "world",
            theme::c(theme::BLUE),
        ),
        (
            "status-instances",
            compact(stats.instance_count),
            "server",
            theme::c(theme::TEXT_DIM),
        ),
        (
            "status-vr",
            compact(stats.users_in_vr),
            "panel",
            theme::c(theme::YELLOW),
        ),
    ];
    ui.row().w_fill().flex_wrap().gap(10).children(|ui| {
        let t = ui.theme();
        for (label_key, value, icon_name, color) in cards {
            ui.container(
                Style::column()
                    .w(cpui::Sizing::Grow(1.0))
                    .min_w(120)
                    .p(12)
                    .gap(8)
                    .rounded(10.0)
                    .bg(t.surface)
                    .border(1, t.border),
            )
            .children(|ui| {
                ui.row().gap(6).items_center().children(|ui| {
                    crate::ui::widgets::icon(ui, icon_name, 14.0, color);
                    ui.text(l10n.text(label_key)).text_size(10.5).muted();
                });
                ui.text(value).text_size(25.0).font_bold();
            });
        }
    });
}

fn incident_color(incident: &StatusIncident) -> cpui::Color {
    match incident.style.as_deref() {
        Some("danger") => theme::c(theme::RED),
        Some("warning") => theme::c(theme::YELLOW),
        Some("success") => theme::c(theme::GREEN),
        _ => theme::c(theme::BLUE),
    }
}

fn incident_time(raw: &str) -> String {
    raw.get(11..16).unwrap_or(raw).to_string()
}

fn status_color_hex(status: u8) -> u32 {
    match status {
        0 => theme::RED,
        2 => theme::YELLOW,
        3 => theme::BLUE,
        4 => theme::TEXT_FAINT,
        _ => theme::GREEN,
    }
}

fn status_color(status: u8) -> cpui::Color {
    theme::c(status_color_hex(status))
}

fn compact(value: u64) -> String {
    if value >= 1_000_000 {
        format!("{:.1}M", value as f64 / 1_000_000.0)
    } else if value >= 10_000 {
        format!("{:.1}k", value as f64 / 1_000.0)
    } else {
        value.to_string()
    }
}

fn short_text(text: &str, max: usize) -> String {
    let text = text.trim();
    if text.chars().count() <= max {
        return text.to_string();
    }
    let mut output: String = text.chars().take(max.saturating_sub(1)).collect();
    output.push('…');
    output
}

fn strip_markdown_links(input: &str) -> String {
    let mut output = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch != '[' {
            output.push(ch);
            continue;
        }
        let mut label = String::new();
        let mut closed = false;
        while let Some(next) = chars.next() {
            if next == ']' {
                closed = true;
                break;
            }
            label.push(next);
        }
        if closed && chars.peek() == Some(&'(') {
            chars.next();
            let mut depth = 1;
            while let Some(next) = chars.next() {
                if next == '(' {
                    depth += 1;
                } else if next == ')' {
                    depth -= 1;
                    if depth == 0 {
                        break;
                    }
                }
            }
            output.push_str(&label);
        } else {
            output.push('[');
            output.push_str(&label);
            if closed {
                output.push(']');
            }
        }
    }
    output
}

fn clean_external(text: &str) -> String {
    let text = strip_markdown_links(text);
    let mut output = String::with_capacity(text.len());
    let mut in_tag = false;
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            _ if in_tag => {}
            '&' => {
                let mut entity = String::new();
                while let Some(next) = chars.peek().copied() {
                    if next == ';' {
                        chars.next();
                        break;
                    }
                    if entity.len() > 8 || next.is_whitespace() {
                        break;
                    }
                    entity.push(next);
                    chars.next();
                }
                output.push(match entity.as_str() {
                    "amp" => '&',
                    "lt" => '<',
                    "gt" => '>',
                    "quot" => '"',
                    "apos" => '\'',
                    "nbsp" => ' ',
                    _ => ' ',
                });
            }
            '\n' | '\r' | '\t' => output.push(' '),
            other => output.push(other),
        }
    }
    output.split_whitespace().collect::<Vec<_>>().join(" ")
}
