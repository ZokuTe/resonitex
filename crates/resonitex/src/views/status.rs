use std::sync::Arc;

use cpui::{Style, Ui};
use resonite_api::http::OnlineStats;
use resonite_api::status::StatusIncident;

use crate::format;
use crate::i18n::Localizer;
use crate::net::ServerStatusData;
use crate::state::{
    Root, STATUS_INCIDENT_LIMIT, STATUS_NEWS_LIMIT, StatusViewHandle, status_view_cache_lookup,
    status_view_cache_store,
};
use crate::theme;
use crate::ui::rtf::plain_text;
use crate::ui::widgets::{icon_button, pane_style, section_label};

#[derive(Debug, Clone)]
struct ServiceRowView {
    name: String,
    status: u8,
    beats: Vec<u8>,
    uptime: String,
    ping: String,
}

#[derive(Debug, Clone)]
struct ServiceGroupView {
    name: String,
    monitors: Vec<ServiceRowView>,
}

#[derive(Debug, Clone)]
struct IncidentView {
    title: String,
    content: String,
    meta: String,
    style: Option<String>,
}

#[derive(Debug, Clone)]
struct NewsView {
    title: String,
    #[allow(dead_code)]
    date: String,
    meta: String,
    preview: String,
    url: String,
}

#[derive(Debug, Clone)]
struct StatusView {
    has_feed: bool,
    overall: u8,
    overall_label: String,
    #[allow(dead_code)]
    platform_line: String,
    #[allow(dead_code)]
    version: String,
    #[allow(dead_code)]
    captured: String,
    header: String,
    groups: Vec<ServiceGroupView>,
    incidents: Vec<IncidentView>,
    news: Vec<NewsView>,
}

impl StatusView {
    fn build(data: &ServerStatusData, l10n: &Localizer) -> Self {
        let feed = data.feed.as_ref();
        let has_feed = feed.is_some();
        let mut overall = if has_feed { 1 } else { 4 };
        let mut groups = Vec::new();
        let mut incidents = Vec::new();
        if let Some(feed) = feed {
            for group in &feed.page.public_group_list {
                let mut monitors = Vec::with_capacity(group.monitor_list.len());
                for monitor in &group.monitor_list {
                    let beats = feed.heartbeat_list.get(&monitor.id);
                    let last = beats.and_then(|beats| beats.last());
                    let status = last.map(|beat| beat.status).unwrap_or(4);
                    overall = match status {
                        0 => 0,
                        2 if overall != 0 => 2,
                        3 if overall == 1 => 3,
                        _ => overall,
                    };
                    let ping = last
                        .and_then(|beat| beat.ping)
                        .map(|ping| {
                            let ping = ping.to_string();
                            l10n.text_with("status-ms", &[("ms", ping.as_str())])
                        })
                        .unwrap_or_else(|| "—".to_string());
                    let uptime = feed
                        .uptime(monitor.id)
                        .map(|value| format!("{:.1}%", value * 100.0))
                        .unwrap_or_else(|| "—".to_string());
                    let beats = beats
                        .map(|beats| {
                            let start = beats.len().saturating_sub(24);
                            beats[start..].iter().map(|beat| beat.status).collect()
                        })
                        .unwrap_or_default();
                    monitors.push(ServiceRowView {
                        name: monitor.name.clone(),
                        status,
                        beats,
                        uptime,
                        ping,
                    });
                }
                groups.push(ServiceGroupView {
                    name: group.name.clone(),
                    monitors,
                });
            }

            let mut selected: Vec<&StatusIncident> = if feed.incident_history.is_empty() {
                feed.page
                    .incidents
                    .iter()
                    .chain(feed.page.maintenance_list.iter())
                    .collect()
            } else {
                feed.incident_history.iter().collect()
            };
            selected.truncate(STATUS_INCIDENT_LIMIT);
            incidents = selected
                .into_iter()
                .map(|incident| {
                    let content = clean_external(incident.content.as_deref().unwrap_or(""));
                    let title = plain_text(&incident.title);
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
                    let mut meta =
                        l10n.text_with("status-incident-created", &[("time", created.as_str())]);
                    if !updated.is_empty() {
                        meta = format!(
                            "{meta} · {}",
                            l10n.text_with(
                                "status-incident-updated",
                                &[("time", updated.as_str())]
                            )
                        );
                    }
                    IncidentView {
                        title,
                        content,
                        meta,
                        style: incident.style.clone(),
                    }
                })
                .collect();
        }

        let news = data
            .news
            .iter()
            .take(STATUS_NEWS_LIMIT)
            .map(|item| {
                let title = plain_text(&item.title);
                let date = item
                    .published_at()
                    .map(|at| format::full_date(at, l10n))
                    .unwrap_or_default();
                let meta = format!("{date} · Steam");
                let preview = short_text(&clean_external(&item.contents), 190);
                NewsView {
                    title,
                    date,
                    meta,
                    preview,
                    url: item.url.clone(),
                }
            })
            .collect();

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
        let version = data
            .platform
            .as_ref()
            .and_then(|info| info.app_version.clone())
            .unwrap_or_default();
        let captured = data
            .stats
            .as_ref()
            .and_then(|stats| stats.captured_at)
            .map(format::clock)
            .unwrap_or_else(|| format::clock(data.fetched_at));
        let platform_line = format!("{platform_name} · Steam {steam_id}");
        let header = format!("{platform_line} · {captured}");
        let overall_label = status_label(l10n, overall);
        Self {
            has_feed,
            overall,
            overall_label,
            platform_line,
            version,
            captured,
            header,
            groups,
            incidents,
            news,
        }
    }
}

fn status_view_for(data: &Arc<ServerStatusData>, l10n: &Localizer) -> Arc<StatusView> {
    let language = l10n.language();
    if let Some(view) = status_view_cache_lookup(data, language)
        && let Some(view) = view.downcast::<StatusView>()
    {
        return view;
    }
    let view = Arc::new(StatusView::build(data, l10n));
    status_view_cache_store(data, language, StatusViewHandle::new(view.clone()));
    view
}

impl Root {
    pub(crate) fn render_status(&mut self, ui: &mut Ui<'_>) {
        let t = ui.theme();
        ui.container(pane_style(&t).w_fill().min_w(0))
            .children(|ui| self.render_status_content(ui));
    }

    fn render_status_content(&mut self, ui: &mut Ui<'_>) {
        let loading = self.status_loading;
        let error = self.status_error.clone();
        let has_data = self.status_data.is_some();
        let title = self.l10n.text("nav-status");
        let subtitle = self.l10n.text("status-description");
        ui.column().fill().children(|ui| {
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
                            ui.text(title.as_str()).text_size(20.0).font_semibold();
                            ui.text(subtitle.as_str()).text_size(12.2).muted();
                        });
                        ui.spacer();
                        if loading {
                            ui.spinner().size(18);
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
                    .gap(8)
                    .children(|ui| {
                        crate::ui::loading::loading_logo(ui, 56.0);
                        ui.heading(self.l10n.text("status-loading"));
                        ui.text(self.l10n.text("status-loading-body")).muted();
                    });
            } else if let Some(error) = error.filter(|_| !has_data) {
                ui.empty(error).children(|ui| {
                    if ui.button(self.l10n.text("common-retry")).clicked() {
                        self.load_server_status();
                    }
                });
            } else if let Some(data) = self.status_data.clone() {
                let view = status_view_for(&data, &self.l10n);
                ui.scroll()
                    .fill()
                    .scrollbar(cpui::Scrollbar::Auto)
                    .children(|ui| {
                        ui.row().w_fill().justify_center().children(|ui| {
                            ui.column()
                                .w_fill()
                                .max_w(1140)
                                .px(18)
                                .py(14)
                                .gap(14)
                                .children(|ui| {
                                    let overall = view.overall;
                                    let color = status_color(overall);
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
                                            ui.text(view.overall_label.as_str())
                                                .text_size(18.0)
                                                .font_semibold()
                                                .text_color(color);
                                            ui.text(view.header.as_str())
                                                .text_sm()
                                                .muted()
                                                .tabular_nums(true);
                                        });
                                    });

                                    if let Some(stats) = data.stats.as_ref() {
                                        render_stats(ui, &self.l10n, stats);
                                    }

                                    let compact = ui.available_width() < 900.0;
                                    if compact {
                                        self.render_services(ui, view.as_ref());
                                        self.render_incidents(ui, view.as_ref());
                                        self.render_news(ui, view.as_ref());
                                    } else {
                                        ui.row().w_fill().gap(14).items_start().children(|ui| {
                                            ui.column()
                                                .w(cpui::Sizing::Grow(3.0))
                                                .gap(14)
                                                .children(|ui| {
                                                    self.render_services(ui, view.as_ref());
                                                });
                                            ui.column()
                                                .w(cpui::Sizing::Grow(2.0))
                                                .gap(14)
                                                .children(|ui| {
                                                    self.render_incidents(ui, view.as_ref());
                                                    self.render_news(ui, view.as_ref());
                                                });
                                        });
                                    }
                                });
                        });
                    });
            } else {
                ui.empty(self.l10n.text("status-empty"))
                    .icon(cpui::IconName::Server)
                    .description(self.l10n.text("status-empty-body"));
            }
        });
    }

    fn render_services(&self, ui: &mut Ui<'_>, view: &StatusView) {
        let t = ui.theme();
        ui.column().w_fill().gap(6).children(|ui| {
            section_label(ui, &self.l10n.text("status-services"));
            if !view.has_feed {
                ui.text(self.l10n.text("status-unavailable")).muted();
                return;
            }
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
                    .min_h(28)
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
                for group in &view.groups {
                    ui.row()
                        .w_fill()
                        .min_h(32)
                        .px(10)
                        .gap(6)
                        .items_center()
                        .children(|ui| {
                            crate::ui::widgets::icon(ui, "activity", 12.0, t.muted_foreground);
                            ui.text(group.name.as_str()).text_sm().font_medium();
                        });
                    for monitor in &group.monitors {
                        let color = status_color(monitor.status);
                        ui.row()
                            .w_fill()
                            .min_h(34)
                            .px(10)
                            .gap(8)
                            .items_center()
                            .children(|ui| {
                                ui.container(Style::default().w(6).h(6).rounded(999.0).bg(color));
                                ui.text(monitor.name.as_str())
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
                                        for &status in &monitor.beats {
                                            let color = theme::c(if status == 1 {
                                                theme::GREEN
                                            } else if status == 0 {
                                                theme::RED
                                            } else if status == 3 {
                                                theme::BLUE
                                            } else {
                                                theme::YELLOW
                                            });
                                            ui.container(
                                                Style::default()
                                                    .w(cpui::Sizing::FILL)
                                                    .h(8)
                                                    .rounded(1.0)
                                                    .bg(color),
                                            );
                                        }
                                    });
                                ui.text(monitor.uptime.as_str())
                                    .text_size(11.0)
                                    .muted()
                                    .tabular_nums(true)
                                    .w(52);
                                ui.text(monitor.ping.as_str())
                                    .text_size(11.0)
                                    .muted()
                                    .tabular_nums(true)
                                    .w(56);
                            });
                    }
                }
            });
        });
    }

    fn render_incidents(&self, ui: &mut Ui<'_>, view: &StatusView) {
        let t = ui.theme();
        ui.column().w_fill().gap(6).children(|ui| {
            section_label(ui, &self.l10n.text("status-incidents"));
            if !view.has_feed {
                ui.text(self.l10n.text("status-unavailable")).muted();
                return;
            }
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
                if view.incidents.is_empty() {
                    ui.text(self.l10n.text("status-no-incidents"))
                        .text_sm()
                        .muted();
                }
                for incident in &view.incidents {
                    let accent = incident_color(incident.style.as_deref());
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
                        ui.text(incident.title.as_str()).font_medium();
                        if !incident.content.is_empty() {
                            ui.text(incident.content.as_str()).text_sm().muted();
                        }
                        ui.text(incident.meta.as_str())
                            .text_size(10.5)
                            .muted()
                            .tabular_nums(true);
                    });
                }
            });
        });
    }

    fn render_news(&self, ui: &mut Ui<'_>, view: &StatusView) {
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
                if view.news.is_empty() {
                    ui.text(self.l10n.text("status-no-steam")).text_sm().muted();
                }
                for item in &view.news {
                    let (_, card) = ui
                        .column()
                        .w_fill()
                        .gap(3)
                        .p(8)
                        .rounded(8.0)
                        .bg(t.background)
                        .hover(move |s| s.bg(t.muted))
                        .active(move |s| s.bg(t.secondary))
                        .children_with_response(|ui| {
                            ui.text(item.title.as_str()).text_sm().font_medium();
                            ui.text(item.meta.as_str())
                                .text_size(10.5)
                                .muted()
                                .tabular_nums(true);
                            if !item.preview.is_empty() {
                                ui.text(item.preview.as_str())
                                    .text_size(10.5)
                                    .muted()
                                    .line_clamp(3);
                            }
                        });
                    if card.clicked() && !item.url.is_empty() {
                        crate::state::open_external(item.url.clone());
                    }
                }
            });
        });
    }
}

fn render_stats(ui: &mut Ui<'_>, l10n: &Localizer, stats: &OnlineStats) {
    let cards = [
        ("status-users", compact(stats.users)),
        ("status-sessions", compact(stats.sessions)),
        ("status-active", compact(stats.active_sessions)),
        ("status-instances", compact(stats.instance_count)),
        ("status-vr", compact(stats.users_in_vr)),
    ];
    ui.row().w_fill().flex_wrap().gap(10).children(|ui| {
        let t = ui.theme();
        for (label_key, value) in cards {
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
            .tabular_nums(true)
            .children(|ui| {
                ui.statistic(l10n.text(label_key), value);
            });
        }
    });
}

fn incident_color(style: Option<&str>) -> cpui::Color {
    match style {
        Some("danger") => theme::c(theme::RED),
        Some("warning") => theme::c(theme::YELLOW),
        Some("success") => theme::c(theme::GREEN),
        _ => theme::c(theme::BLUE),
    }
}

fn incident_time(raw: &str) -> String {
    raw.get(11..16).unwrap_or(raw).to_string()
}

fn status_label(l10n: &Localizer, status: u8) -> String {
    match status {
        0 => l10n.text("status-outage"),
        2 => l10n.text("status-degraded"),
        3 => l10n.text("status-maintenance"),
        4 => l10n.text("status-unknown"),
        _ => l10n.text("status-operational"),
    }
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::Language;
    use crate::state::clear_status_view_cache;
    use chrono::Utc;
    use resonite_api::status::{
        Heartbeat, StatusFeed, StatusGroup, StatusMonitor, StatusPage, SteamNewsItem,
    };

    fn incident(id: u64, title: &str, content: &str) -> StatusIncident {
        StatusIncident {
            id: Some(id),
            title: title.to_string(),
            content: Some(content.to_string()),
            style: Some("danger".into()),
            created_date: Some("2026-12-10 02:30:02".into()),
            last_updated_date: Some("2026-12-10 03:45:00".into()),
            ..Default::default()
        }
    }

    fn news(title: &str, contents: &str) -> SteamNewsItem {
        SteamNewsItem {
            gid: "g".into(),
            title: title.to_string(),
            url: "https://example.test/news".into(),
            contents: contents.to_string(),
            date: 1_796_081_033,
            ..Default::default()
        }
    }

    fn monitor(id: u64, name: &str) -> StatusMonitor {
        StatusMonitor {
            id,
            name: name.to_string(),
            ..Default::default()
        }
    }

    fn feed(groups: Vec<StatusGroup>) -> StatusFeed {
        StatusFeed {
            page: StatusPage {
                public_group_list: groups,
                ..Default::default()
            },
            ..Default::default()
        }
    }

    fn data(feed: Option<StatusFeed>, news: Vec<SteamNewsItem>) -> ServerStatusData {
        ServerStatusData {
            platform: None,
            stats: None,
            feed,
            news,
            fetched_at: Utc::now(),
        }
    }

    fn localized(language: Language) -> Localizer {
        Localizer::new(language)
    }

    #[test]
    fn markup_heavy_incidents_and_news_are_cleaned_once() {
        let raw_content =
            "Hello [world](https://example.test) &amp; <b>bold</b>\n  line\t&amp; more";
        let raw_title = "<b>Outage</b> &amp; [link](https://example.test)";
        let raw_news = "Update <i>notes</i> &amp; [details](https://example.test)";
        let mut feed = feed(vec![StatusGroup {
            id: 1,
            name: "Services".into(),
            monitor_list: vec![monitor(1, "API")],
            ..Default::default()
        }]);
        feed.page.incidents = vec![incident(1, raw_title, raw_content)];
        let raw_news_title = "<b>Patch</b> &amp; notes";
        let data = data(Some(feed), vec![news(raw_news_title, raw_news)]);
        let l10n = localized(Language::En);
        let view = status_view_for(&Arc::new(data), &l10n);

        assert_eq!(
            view.incidents[0].content,
            clean_external(raw_content),
            "incident content must be cleaned exactly once"
        );
        assert!(view.incidents[0].content.contains('&'));
        assert_eq!(
            view.incidents[0].title,
            plain_text(raw_title),
            "incident title is plain text"
        );
        assert_eq!(
            view.incidents[0].meta, "Created 02:30 · Updated 03:45",
            "localized meta is built once"
        );
        assert_eq!(view.news[0].title, plain_text(raw_news_title));
        assert_eq!(
            view.news[0].preview,
            short_text(&clean_external(raw_news), 190)
        );
        assert_eq!(view.news[0].url, "https://example.test/news");
    }

    #[test]
    fn news_preview_is_bounded_and_matches_short_text() {
        let raw = format!("<p>{}</p>", "word ".repeat(120));
        let data = data(None, vec![news("Long", &raw)]);
        let l10n = localized(Language::En);
        let view = status_view_for(&Arc::new(data), &l10n);
        let expected = short_text(&clean_external(&raw), 190);
        assert_eq!(view.news[0].preview, expected);
        assert!(view.news[0].preview.chars().count() <= 190);
        assert!(view.news[0].preview.ends_with('…'));
    }

    #[test]
    fn incidents_and_news_are_capped() {
        let mut feed = feed(Vec::new());
        feed.incident_history = (0..15)
            .map(|id| incident(id, &format!("Incident {id}"), "Body"))
            .collect();
        feed.page.incidents = vec![incident(99, "Page incident", "Body")];
        let news_items = (0..10)
            .map(|id| news(&format!("News {id}"), "Body"))
            .collect();
        let data = data(Some(feed), news_items);
        let l10n = localized(Language::En);
        let view = status_view_for(&Arc::new(data), &l10n);
        assert_eq!(view.incidents.len(), 12);
        assert_eq!(view.incidents[0].title, "Incident 0");
        assert_eq!(view.news.len(), 8);
        assert_eq!(view.news[0].title, "News 0");
    }

    #[test]
    fn beats_keep_the_last_24_in_chronological_order() {
        let mut feed = feed(vec![StatusGroup {
            id: 1,
            name: "Services".into(),
            monitor_list: vec![monitor(1, "API")],
            ..Default::default()
        }]);
        feed.heartbeat_list.insert(
            1,
            (0..30)
                .map(|status| Heartbeat {
                    status,
                    ..Default::default()
                })
                .collect(),
        );
        let data = data(Some(feed), Vec::new());
        let l10n = localized(Language::En);
        let view = status_view_for(&Arc::new(data), &l10n);
        let row = &view.groups[0].monitors[0];
        assert_eq!(row.beats, (6..30).collect::<Vec<u8>>());
        assert_eq!(row.status, 29);
    }

    #[test]
    fn missing_monitor_status_and_values_use_unknown_and_dashes() {
        let mut feed = feed(vec![StatusGroup {
            id: 1,
            name: "Services".into(),
            monitor_list: vec![monitor(1, "Missing"), monitor(2, "Present")],
            ..Default::default()
        }]);
        feed.heartbeat_list.insert(
            2,
            vec![Heartbeat {
                status: 1,
                ping: Some(42),
                ..Default::default()
            }],
        );
        feed.uptime_list.insert(2, 0.985);
        let data = data(Some(feed), Vec::new());
        let l10n = localized(Language::En);
        let view = status_view_for(&Arc::new(data), &l10n);
        let missing = &view.groups[0].monitors[0];
        assert_eq!(missing.status, 4);
        assert_eq!(missing.ping, "—");
        assert_eq!(missing.uptime, "—");
        assert!(missing.beats.is_empty());
        let present = &view.groups[0].monitors[1];
        assert_eq!(present.status, 1);
        assert_eq!(present.ping, "42 ms");
        assert_eq!(present.uptime, "98.5%");
    }

    #[test]
    fn overall_status_matches_feed_worst_status() {
        let cases: &[(&[(u64, Option<u8>)], u8)] = &[
            (&[(1, Some(1)), (2, Some(2))], 2),
            (&[(1, Some(2)), (2, Some(0))], 0),
            (&[(1, Some(1)), (2, Some(3))], 3),
            (&[(1, Some(3)), (2, Some(2))], 2),
            (&[(1, None), (2, Some(1))], 1),
        ];
        for (statuses, expected) in cases {
            let mut feed = feed(vec![StatusGroup {
                id: 1,
                name: "Services".into(),
                monitor_list: statuses
                    .iter()
                    .map(|(id, _)| monitor(*id, "Monitor"))
                    .collect(),
                ..Default::default()
            }]);
            for (id, status) in *statuses {
                if let Some(status) = status {
                    feed.heartbeat_list.insert(
                        *id,
                        vec![Heartbeat {
                            status: *status,
                            ..Default::default()
                        }],
                    );
                }
            }
            assert_eq!(feed.overall_status(), *expected);
            let data = data(Some(feed), Vec::new());
            let l10n = localized(Language::En);
            let view = status_view_for(&Arc::new(data), &l10n);
            assert_eq!(view.overall, *expected);
        }
    }

    #[test]
    fn view_cache_holds_only_a_weak_reference_and_clears_on_demand() {
        let payload = Arc::new(data(None, vec![news("Title", "Body")]));
        let en = localized(Language::En);
        let first = status_view_for(&payload, &en);
        assert_eq!(
            Arc::strong_count(&payload),
            1,
            "view cache must not retain the status payload"
        );
        let second = status_view_for(&payload, &en);
        assert!(Arc::ptr_eq(&first, &second));
        clear_status_view_cache();
        let rebuilt = status_view_for(&payload, &en);
        assert!(!Arc::ptr_eq(&first, &rebuilt));
        let dropped = Arc::new(data(None, Vec::new()));
        let dropped_view = status_view_for(&dropped, &en);
        let weak = Arc::downgrade(&dropped);
        drop(dropped);
        assert!(weak.upgrade().is_none());
        clear_status_view_cache();
        assert_eq!(Arc::strong_count(&dropped_view), 1);
        let replacement = Arc::new(data(None, Vec::new()));
        let replacement_view = status_view_for(&replacement, &en);
        assert!(!Arc::ptr_eq(&dropped_view, &replacement_view));
    }

    #[test]
    fn view_cache_reuses_same_data_and_language_and_rebuilds_on_change() {
        let data = Arc::new(data(None, vec![news("Title", "Body")]));
        let en = localized(Language::En);
        let zh = localized(Language::Zh);
        let first = status_view_for(&data, &en);
        let second = status_view_for(&data, &en);
        assert!(Arc::ptr_eq(&first, &second));

        let same_content_new_arc = Arc::new((*data).clone());
        let rebuilt = status_view_for(&same_content_new_arc, &en);
        assert!(!Arc::ptr_eq(&first, &rebuilt));

        let translated = status_view_for(&same_content_new_arc, &zh);
        assert!(!Arc::ptr_eq(&rebuilt, &translated));
        assert_ne!(rebuilt.overall_label, translated.overall_label);
        let cached = status_view_for(&same_content_new_arc, &zh);
        assert!(Arc::ptr_eq(&translated, &cached));
    }
}
