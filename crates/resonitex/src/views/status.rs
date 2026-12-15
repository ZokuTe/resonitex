use chrono::{NaiveDate, TimeZone, Utc};
use gpui::{AnyElement, Context, Window, div, prelude::*, px};

use resonite_api::http::OnlineStats;
use resonite_api::status::{StatusFeed, StatusIncident, SteamNewsItem};

use crate::format;
use crate::state::Root;
use crate::theme;
use crate::ui::rtf::plain_text;
use crate::ui::widgets::{empty_state, icon, page_title, secondary_button, section_label};

impl Root {
    pub(crate) fn render_status(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let viewport_width: f32 = window.viewport_size().width.into();
        let compact = viewport_width < 1120.0;
        let data = self.status_data.as_ref();

        let body: AnyElement = if self.status_loading && data.is_none() {
            empty_state(
                "server",
                self.l10n.text("status-loading"),
                self.l10n.text("status-loading-body"),
            )
            .into_any_element()
        } else if let Some(error) = self.status_error.as_ref().filter(|_| data.is_none()) {
            div()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(12.0))
                .size_full()
                .child(
                    div()
                        .max_w(px(460.0))
                        .text_center()
                        .text_size(px(theme::FS_SMALL))
                        .line_height(px(18.0))
                        .text_color(theme::c(theme::TEXT_MUTED))
                        .child(error.clone()),
                )
                .child(secondary_button(
                    "status-retry",
                    self.l10n.text("common-retry"),
                    cx.listener(|this, _, _, cx| this.load_server_status(cx)),
                ))
                .into_any_element()
        } else if let Some(data) = data {
            let platform = data.platform.as_ref();
            let stats = data.stats.as_ref();
            let overall = data
                .feed
                .as_ref()
                .map(StatusFeed::overall_status)
                .unwrap_or(4);
            let status = self.status_label(overall);
            let color = status_color(overall);
            let status_icon = match overall {
                0 => "alert",
                1 => "check",
                2 | 3 => "activity",
                _ => "server",
            };
            // The status page's own description is a Markdown paragraph in
            // English; the localized one reads better in the shell and keeps
            // the actual measurements in the cards below.
            let description = self.l10n.text("status-description");
            let platform_name = platform
                .and_then(|info| info.name.as_deref())
                .unwrap_or("Resonite");
            let steam_id = platform
                .and_then(|info| info.steam_app_id.as_deref())
                .unwrap_or("2519830");
            let captured = stats
                .and_then(|stats| stats.captured_at)
                .map(|at| format::clock(at))
                .unwrap_or_else(|| format::clock(data.fetched_at));

            let mut content = div()
                .id("server-status-scroll")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .px(px(20.0))
                .pt(px(28.0))
                .pb(px(20.0))
                .flex()
                .flex_col()
                .gap(px(16.0));

            content = content.child(page_title(
                self.l10n.text("nav-status"),
                description.clone(),
            ));
            content = content.child(self.render_status_hero(
                &status,
                color,
                overall,
                status_icon,
                platform_name,
                steam_id,
                &captured,
            ));

            if let Some(stats) = stats {
                content = content.child(self.render_stats(stats));
            }

            let mut left = div()
                .flex_1()
                .flex()
                .flex_col()
                .gap(px(16.0))
                .child(self.render_services(data.feed.as_ref()));
            let mut right = div()
                .flex()
                .flex_col()
                .gap(px(16.0))
                .child(self.render_incidents(data.feed.as_ref()))
                .child(self.render_news(&data.news, cx));
            let columns = if compact {
                left = left.min_w(px(0.0));
                right = right.w_full();
                div().flex().flex_col().gap(px(16.0))
            } else {
                left = left.min_w(px(560.0));
                right = right.w(px(430.0)).flex_shrink_0();
                div().flex().gap(px(16.0)).items_start().flex_wrap()
            };
            content = content.child(if compact {
                columns.child(right).child(left)
            } else {
                columns.child(left).child(right)
            });

            content.into_any_element()
        } else {
            empty_state(
                "server",
                self.l10n.text("status-empty"),
                self.l10n.text("status-empty-body"),
            )
            .into_any_element()
        };

        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .rounded_tl(px(theme::WINDOW_RADIUS))
            .bg(theme::c(theme::BG))
            .child(body)
            .into_any_element()
    }

    fn render_status_hero(
        &self,
        status: &str,
        color: gpui::Rgba,
        overall: u8,
        status_icon: &'static str,
        platform_name: &str,
        steam_id: &str,
        captured: &str,
    ) -> AnyElement {
        div()
            .flex()
            .items_center()
            .gap(px(14.0))
            .p(px(18.0))
            .rounded(px(theme::RADIUS_MD))
            .border_1()
            .border_color(theme::c(theme::BORDER))
            .bg(theme::c(theme::PANEL))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(46.0))
                    .flex_shrink_0()
                    .rounded_full()
                    .bg(theme::alpha(status_color_hex(overall), 0.14))
                    .child(icon(status_icon, 20.0, color)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .flex()
                    .flex_col()
                    .gap(px(3.0))
                    .child(
                        div()
                            .truncate()
                            .text_size(px(18.0))
                            .line_height(px(23.0))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(color)
                            .child(status.to_string()),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_size(px(theme::FS_SMALL))
                            .text_color(theme::c(theme::TEXT_MUTED))
                            .child(format!("{platform_name} · Steam {steam_id} · {captured}")),
                    ),
            )
            .into_any_element()
    }

    fn render_stats(&self, stats: &OnlineStats) -> AnyElement {
        let cards = [
            ("status-users", compact(stats.users), "users", theme::GREEN),
            (
                "status-sessions",
                compact(stats.sessions),
                "activity",
                theme::accent(),
            ),
            (
                "status-active",
                compact(stats.active_sessions),
                "world",
                theme::BLUE,
            ),
            (
                "status-instances",
                compact(stats.instance_count),
                "server",
                theme::TEXT_DIM,
            ),
            (
                "status-vr",
                compact(stats.users_in_vr),
                "panel",
                theme::YELLOW,
            ),
        ];

        div()
            .flex()
            .flex_wrap()
            .gap(px(12.0))
            .children(cards.into_iter().map(|(label, value, icon_name, color)| {
                div()
                    .flex_1()
                    .min_w(px(138.0))
                    .p(px(16.0))
                    .rounded(px(theme::RADIUS_MD))
                    .border_1()
                    .border_color(theme::c(theme::BORDER))
                    .bg(theme::c(theme::PANEL))
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .size(px(32.0))
                                    .rounded_full()
                                    .bg(theme::alpha(color, 0.14))
                                    .child(icon(icon_name, 15.0, theme::c(color))),
                            )
                            .child(
                                div()
                                    .min_w(px(0.0))
                                    .truncate()
                                    .text_size(px(theme::FS_MICRO))
                                    .text_color(theme::c(theme::TEXT_MUTED))
                                    .child(self.l10n.text(label)),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(24.0))
                            .line_height(px(28.0))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(theme::c(theme::TEXT))
                            .child(value),
                    )
                    .into_any_element()
            }))
            .into_any_element()
    }

    fn render_services(&self, feed: Option<&StatusFeed>) -> AnyElement {
        let Some(feed) = feed else {
            return section(
                self.l10n.text("status-services"),
                empty_state(
                    "server",
                    self.l10n.text("status-unavailable"),
                    self.l10n.text("status-unavailable-body"),
                )
                .into_any_element(),
            );
        };

        let groups = feed.page.public_group_list.iter().map(|group| {
            let rows = group.monitor_list.iter().map(|monitor| {
                let heartbeat = feed.heartbeat(monitor.id);
                let status = heartbeat.map(|beat| beat.status).unwrap_or(4);
                let color = status_color(status);
                let uptime = feed
                    .uptime(monitor.id)
                    .map(|value| format!("{:.1}%", value * 100.0))
                    .unwrap_or_else(|| "—".into());
                let ping = heartbeat
                    .and_then(|beat| beat.ping)
                    .map(|ping| {
                        self.l10n
                            .text_with("status-ms", &[("ms", ping.to_string().as_str())])
                    })
                    .unwrap_or_else(|| "—".into());
                let bars: Vec<AnyElement> = feed
                    .heartbeat_list
                    .get(&monitor.id.to_string())
                    .map(|beats| {
                        beats
                            .iter()
                            .rev()
                            .take(24)
                            .rev()
                            .map(|beat| {
                                div()
                                    .w(px(3.0))
                                    .h(px(12.0))
                                    .rounded(px(1.0))
                                    .bg(if beat.status == 1 {
                                        theme::c(theme::GREEN)
                                    } else if beat.status == 0 {
                                        theme::c(theme::RED)
                                    } else if beat.status == 3 {
                                        theme::c(theme::BLUE)
                                    } else {
                                        theme::c(theme::YELLOW)
                                    })
                                    .into_any_element()
                            })
                            .collect()
                    })
                    .unwrap_or_default();

                div()
                    .flex()
                    .items_center()
                    .gap(px(9.0))
                    .h(px(38.0))
                    .px(px(12.0))
                    .border_b_1()
                    .border_color(theme::c(theme::BORDER))
                    .child(div().size(px(6.0)).rounded_full().bg(color))
                    .child(
                        div()
                            .w(px(160.0))
                            .flex_shrink_0()
                            .truncate()
                            .text_size(px(theme::FS_SMALL))
                            .child(monitor.name.clone()),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(2.0))
                            .flex_1()
                            .min_w(px(70.0))
                            .children(bars),
                    )
                    .child(
                        div()
                            .w(px(58.0))
                            .text_right()
                            .text_size(px(theme::FS_MICRO))
                            .text_color(theme::c(theme::TEXT_MUTED))
                            .child(uptime),
                    )
                    .child(
                        div()
                            .w(px(66.0))
                            .text_right()
                            .text_size(px(theme::FS_MICRO))
                            .text_color(theme::c(theme::TEXT_FAINT))
                            .child(ping),
                    )
                    .into_any_element()
            });

            div()
                .flex()
                .flex_col()
                .child(
                    div()
                        .h(px(34.0))
                        .px(px(12.0))
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .border_b_1()
                        .border_color(theme::c(theme::BORDER))
                        .child(icon("activity", 12.0, theme::c(theme::TEXT_MUTED)))
                        .child(
                            div()
                                .text_size(px(theme::FS_SMALL))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .child(group.name.clone()),
                        ),
                )
                .children(rows)
                .into_any_element()
        });

        section(
            self.l10n.text("status-services"),
            div()
                .rounded(px(theme::RADIUS_MD))
                .border_1()
                .border_color(theme::c(theme::BORDER))
                .bg(theme::c(theme::PANEL))
                .overflow_hidden()
                .children(groups)
                .into_any_element(),
        )
    }

    fn render_incidents(&self, feed: Option<&StatusFeed>) -> AnyElement {
        let Some(feed) = feed else {
            return section(
                self.l10n.text("status-incidents"),
                empty_state(
                    "activity",
                    self.l10n.text("status-unavailable"),
                    self.l10n.text("status-unavailable-body"),
                )
                .into_any_element(),
            );
        };

        // The status page endpoint only includes active incidents. Uptime Kuma
        // keeps the full incident history at a separate, paginated endpoint.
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

        let mut groups: Vec<(String, Vec<&StatusIncident>)> = Vec::new();
        for incident in incidents {
            let key = incident
                .created_date
                .as_deref()
                .and_then(|date| date.get(0..10))
                .unwrap_or("")
                .to_string();
            if let Some((_, group)) = groups.iter_mut().find(|(seen, _)| *seen == key) {
                group.push(incident);
            } else {
                groups.push((key, vec![incident]));
            }
        }

        let mut rows: Vec<AnyElement> = Vec::new();
        for (date, incidents) in groups {
            rows.push(
                div()
                    .px(px(14.0))
                    .pt(px(14.0))
                    .pb(px(4.0))
                    .text_size(px(theme::FS_MICRO))
                    .text_color(theme::c(theme::TEXT_MUTED))
                    .child(self.incident_date(&date))
                    .into_any_element(),
            );
            for incident in incidents {
                let accent = incident_color(incident);
                let content = incident
                    .content
                    .as_deref()
                    .map(clean_external)
                    .map(|content| wrap_long_words(&content, 34))
                    .unwrap_or_default();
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
                        self.l10n
                            .text_with("status-incident-updated", &[("time", updated.as_str())],)
                    );
                }
                rows.push(
                    div()
                        .mx(px(14.0))
                        .mb(px(10.0))
                        .pl(px(14.0))
                        .pr(px(12.0))
                        .py(px(10.0))
                        .rounded(px(theme::RADIUS_SM))
                        .border_1()
                        .border_color(theme::c(theme::BORDER))
                        .bg(theme::c(theme::CARD))
                        .relative()
                        .overflow_hidden()
                        .flex()
                        .flex_col()
                        .gap(px(6.0))
                        .child(
                            div()
                                .absolute()
                                .left(px(5.0))
                                .top(px(10.0))
                                .bottom(px(10.0))
                                .w(px(2.0))
                                .rounded_full()
                                .bg(accent),
                        )
                        .child(
                            div()
                                .text_size(px(theme::FS_BODY))
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .child(plain_text(&incident.title)),
                        )
                        .child(
                            div()
                                .line_clamp(6)
                                .line_height(px(18.0))
                                .text_size(px(theme::FS_SMALL))
                                .text_color(theme::c(theme::TEXT_DIM))
                                .child(content),
                        )
                        .child(
                            div()
                                .text_size(px(theme::FS_MICRO))
                                .text_color(theme::c(theme::TEXT_FAINT))
                                .child(meta),
                        )
                        .into_any_element(),
                );
            }
        }

        let body = if rows.is_empty() {
            div()
                .p(px(16.0))
                .text_size(px(theme::FS_SMALL))
                .text_color(theme::c(theme::TEXT_FAINT))
                .child(self.l10n.text("status-no-incidents"))
                .into_any_element()
        } else {
            div().flex().flex_col().children(rows).into_any_element()
        };

        section(
            self.l10n.text("status-incidents"),
            div()
                .rounded(px(theme::RADIUS_MD))
                .border_1()
                .border_color(theme::c(theme::BORDER))
                .bg(theme::c(theme::PANEL))
                .overflow_hidden()
                .pb(px(4.0))
                .child(body)
                .into_any_element(),
        )
    }

    fn incident_date(&self, raw: &str) -> String {
        let Ok(date) = NaiveDate::parse_from_str(raw, "%Y-%m-%d") else {
            return raw.to_string();
        };
        let Some(datetime) = date.and_hms_opt(0, 0, 0) else {
            return raw.to_string();
        };
        format::full_date(Utc.from_utc_datetime(&datetime), &self.l10n)
    }

    fn render_news(&self, news: &[SteamNewsItem], cx: &mut Context<Self>) -> AnyElement {
        let rows: Vec<AnyElement> = news
            .iter()
            .take(8)
            .map(|item| {
                let url = item.url.clone();
                let date = item
                    .published_at()
                    .map(|at| format::full_date(at, &self.l10n))
                    .unwrap_or_default();
                div()
                    .id(gpui::SharedString::from(format!("steam-news-{}", item.gid)))
                    .flex()
                    .flex_col()
                    .gap(px(5.0))
                    .p(px(13.0))
                    .border_b_1()
                    .border_color(theme::c(theme::BORDER))
                    .cursor_pointer()
                    .hover(|s| s.bg(theme::c(theme::HOVER)))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if !url.is_empty() {
                            cx.open_url(&url);
                        }
                        let _ = this;
                    }))
                    .child(
                        div()
                            .flex()
                            .items_start()
                            .gap(px(7.0))
                            .child(
                                div().flex_1().min_w(px(0.0)).child(
                                    div()
                                        .line_clamp(2)
                                        .line_height(px(18.0))
                                        .text_size(px(theme::FS_SMALL))
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                        .child(plain_text(&item.title)),
                                ),
                            )
                            .child(icon("external", 11.0, theme::c(theme::TEXT_FAINT))),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .text_size(px(theme::FS_MICRO))
                            .text_color(theme::c(theme::TEXT_FAINT))
                            .child(date)
                            .child("·")
                            .child("Steam"),
                    )
                    .child(
                        div()
                            .line_clamp(3)
                            .line_height(px(16.0))
                            .text_size(px(theme::FS_MICRO))
                            .text_color(theme::c(theme::TEXT_MUTED))
                            .child(short_text(&clean_external(&item.contents), 190)),
                    )
                    .into_any_element()
            })
            .collect();

        let body = if rows.is_empty() {
            div()
                .p(px(16.0))
                .text_size(px(theme::FS_SMALL))
                .text_color(theme::c(theme::TEXT_FAINT))
                .child(self.l10n.text("status-no-steam"))
                .into_any_element()
        } else {
            div().flex().flex_col().children(rows).into_any_element()
        };

        section(
            self.l10n.text("status-steam"),
            div()
                .rounded(px(theme::RADIUS_MD))
                .border_1()
                .border_color(theme::c(theme::BORDER))
                .bg(theme::c(theme::PANEL))
                .overflow_hidden()
                .child(body)
                .into_any_element(),
        )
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

fn section(title: String, body: AnyElement) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap(px(7.0))
        .child(section_label(title))
        .child(body)
        .into_any_element()
}

/// GPUI's text layout has `whitespace_nowrap` and normal wrapping, but no
/// CSS `overflow-wrap: anywhere`. Incident bodies often contain one long URL,
/// which would otherwise push the whole line out of the card.
fn wrap_long_words(text: &str, limit: usize) -> String {
    let mut output = String::with_capacity(text.len());
    for (index, word) in text.split_whitespace().enumerate() {
        if index > 0 {
            output.push(' ');
        }
        let mut count = 0;
        for ch in word.chars() {
            if count == limit {
                // A zero-width space gives the line breaker an opportunity
                // without changing the visible URL.
                output.push('\u{200B}');
                count = 0;
            }
            output.push(ch);
            count += 1;
        }
    }
    output
}

fn incident_color(incident: &StatusIncident) -> gpui::Rgba {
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

fn status_color(status: u8) -> gpui::Rgba {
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

/// Steam contents are HTML; status descriptions can use Markdown. Keep the
/// plain sentence structure and drop the markup instead of showing raw tags.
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
