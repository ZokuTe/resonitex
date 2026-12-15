use gpui::{
    AnyElement, Context, ImageSource, MouseButton, ObjectFit, Window, div, img, prelude::*, px,
};

use resonite_api::models::{Record, Session};

use crate::format;
use crate::state::{Root, WorldCategory};
use crate::theme;
use crate::ui::rtf::{RtfOptions, plain_text, rtf_label};
use crate::ui::widgets::{
    badge, card_grid, empty_state, filter_pill, icon, icon_button, pill_group, pill_group_divider,
    primary_button, secondary_button, section_label, tag,
};

const CATEGORY_WIDTH: f32 = 198.0;
const PREVIEW_WIDTH: f32 = 390.0;
const CARD_WIDTH: f32 = 196.0;
const PANORAMA_HEIGHT: f32 = 210.0;

impl Root {
    pub(crate) fn render_worlds(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let viewport_width: f32 = window.viewport_size().width.into();
        // Below this width the preview becomes a master-detail page instead of
        // taking a permanent third column away from the grid.
        let compact_preview = viewport_width < 1180.0;
        let category_width = if viewport_width < 900.0 {
            160.0
        } else {
            CATEGORY_WIDTH
        };
        let sidebar_width = self.sidebar_width();
        let preview_column =
            !compact_preview && (self.selected_world.is_some() || self.selected_session.is_some());
        let content_width = (viewport_width
            - sidebar_width
            - category_width
            - 40.0
            - if preview_column { PREVIEW_WIDTH } else { 0.0 })
        .max(CARD_WIDTH);
        let detail_panorama_height = if compact_preview {
            ((viewport_width - sidebar_width).max(320.0) * 0.5).clamp(210.0, 460.0)
        } else {
            PANORAMA_HEIGHT
        };
        let (_, card_width) = card_grid(content_width, 10.0, CARD_WIDTH);
        let category = self.world_category;
        let sessions_mode = category.is_sessions();
        let mut sessions = if sessions_mode {
            self.visible_sessions(cx)
        } else {
            Vec::new()
        };
        let mut worlds = if sessions_mode {
            Vec::new()
        } else {
            self.worlds.clone()
        };

        if sessions_mode {
            let thumbnails: Vec<String> = sessions
                .iter()
                .filter_map(|session| session.thumbnail())
                .collect();
            for url in thumbnails {
                self.ensure_asset_image(&url);
            }
        } else {
            let thumbnails: Vec<String> = worlds
                .iter()
                .filter_map(|record| record.thumbnail_url())
                .collect();
            for url in thumbnails {
                self.ensure_asset_image(&url);
            }
        }

        let selected_world = self.selected_world.clone();
        let selected_session = self.selected_session.clone();
        let preview_open = self.world_preview_open;
        let loading = self.worlds_loading || self.sessions_loading;
        let error = self
            .worlds_error
            .clone()
            .or_else(|| self.sessions_error.clone());

        let content: AnyElement = if loading && worlds.is_empty() && sessions.is_empty() {
            empty_state(
                "world",
                self.l10n.text("worlds-loading"),
                self.l10n.text("worlds-loading-body"),
            )
            .into_any_element()
        } else if let Some(error) = error {
            div()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(12.0))
                .size_full()
                .child(
                    div()
                        .max_w(px(430.0))
                        .text_center()
                        .text_size(px(theme::FS_SMALL))
                        .line_height(px(18.0))
                        .text_color(theme::c(theme::TEXT_MUTED))
                        .child(error),
                )
                .child(secondary_button(
                    "worlds-retry",
                    self.l10n.text("common-retry"),
                    cx.listener(|this, _, _, cx| this.reload_worlds(cx)),
                ))
                .into_any_element()
        } else if sessions_mode && sessions.is_empty() {
            empty_state(
                "activity",
                self.l10n.text("worlds-no-sessions"),
                self.l10n.text("worlds-no-sessions-body"),
            )
            .into_any_element()
        } else if !sessions_mode && worlds.is_empty() {
            empty_state(
                "world",
                self.l10n.text("worlds-empty"),
                self.l10n.text("worlds-empty-body"),
            )
            .into_any_element()
        } else if sessions_mode {
            self.render_session_grid(&sessions, card_width, cx)
        } else {
            self.render_world_grid(&worlds, card_width, cx)
        };

        let narrow = compact_preview;
        let detail: Option<AnyElement> = if !narrow || preview_open {
            let panel_width = if narrow { None } else { Some(PREVIEW_WIDTH) };
            selected_world
                .map(|record| {
                    self.render_world_panel(&record, panel_width, detail_panorama_height, cx)
                })
                .or_else(|| {
                    selected_session.as_ref().map(|session| {
                        self.render_session_panel(session, panel_width, detail_panorama_height, cx)
                    })
                })
        } else {
            None
        };

        let main = div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .bg(theme::c(theme::BG))
            .child(self.render_worlds_header(window, cx))
            .child(content);

        let _ = &mut worlds;

        let mut root = div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .child(self.render_world_categories(window, cx))
            .child(main);
        if let Some(detail) = detail {
            if narrow {
                // Compact master-detail: the selected world replaces the grid
                // instead of squeezing a permanent preview column beside it.
                return div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .rounded_tl(px(theme::WINDOW_RADIUS))
                    .child(detail)
                    .into_any_element();
            }
            root = root.child(detail);
        }
        let _ = &mut sessions;
        root.into_any_element()
    }

    fn render_world_categories(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let viewport_width: f32 = window.viewport_size().width.into();
        let category_width = if viewport_width < 900.0 {
            160.0
        } else {
            CATEGORY_WIDTH
        };
        let active = self.world_category;
        let sections: [(&str, &[WorldCategory]); 4] = [
            (
                "worlds-section-worlds",
                &[
                    WorldCategory::All,
                    WorldCategory::Featured,
                    WorldCategory::Mmc26,
                    WorldCategory::Published,
                ],
            ),
            (
                "worlds-section-sessions",
                &[
                    WorldCategory::ActiveSessions,
                    WorldCategory::FriendSessions,
                    WorldCategory::HeadlessSessions,
                ],
            ),
            (
                "worlds-section-tags",
                &[
                    WorldCategory::Social,
                    WorldCategory::Avatars,
                    WorldCategory::Games,
                    WorldCategory::Art,
                    WorldCategory::Tutorial,
                    WorldCategory::Education,
                ],
            ),
            (
                "worlds-section-more",
                &[
                    WorldCategory::Random,
                    WorldCategory::Mine,
                    WorldCategory::Groups,
                ],
            ),
        ];

        let mut rows: Vec<AnyElement> = Vec::new();
        for (section, categories) in sections {
            rows.push(
                div()
                    .px(px(14.0))
                    .pt(px(15.0))
                    .pb(px(5.0))
                    .child(section_label(self.l10n.text(section)))
                    .into_any_element(),
            );
            for category in categories {
                let selected = active == *category;
                let icon_name = world_category_icon(*category);
                rows.push(
                    div()
                        .id(gpui::SharedString::from(format!(
                            "world-category-{:?}",
                            category
                        )))
                        .flex()
                        .items_center()
                        .gap(px(9.0))
                        .h(px(36.0))
                        .mx(px(8.0))
                        .px(px(10.0))
                        .rounded_full()
                        .cursor_pointer()
                        .when(selected, |el| el.bg(theme::c(theme::accent_wash())))
                        .when(!selected, |el| el.hover(|s| s.bg(theme::c(theme::HOVER))))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.set_world_category(*category, cx);
                        }))
                        .child(icon(
                            icon_name,
                            14.0,
                            if selected {
                                theme::c(theme::accent())
                            } else {
                                theme::c(theme::TEXT_MUTED)
                            },
                        ))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_size(px(theme::FS_SMALL))
                                .text_color(if selected {
                                    theme::c(theme::TEXT)
                                } else {
                                    theme::c(theme::TEXT_DIM)
                                })
                                .child(self.l10n.text(category.label_key())),
                        )
                        .into_any_element(),
                );
            }
        }

        div()
            .w(px(category_width))
            .h_full()
            .flex_shrink_0()
            .rounded_tl(px(theme::WINDOW_RADIUS))
            .overflow_hidden()
            .flex()
            .flex_col()
            .bg(theme::c(theme::PANEL))
            .border_r_1()
            .border_color(theme::c(theme::BORDER))
            .child(
                div()
                    .id("world-categories-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .pt(px(18.0))
                    .pb(px(12.0))
                    .children(rows),
            )
            .into_any_element()
    }

    fn render_worlds_header(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let viewport_width: f32 = window.viewport_size().width.into();
        let category_width = if viewport_width < 900.0 {
            160.0
        } else {
            CATEGORY_WIDTH
        };
        let preview_column = viewport_width >= 1180.0
            && (self.selected_world.is_some() || self.selected_session.is_some());
        let content_width = (viewport_width
            - self.sidebar_width()
            - category_width
            - 40.0
            - if preview_column { PREVIEW_WIDTH } else { 0.0 })
        .max(320.0);
        let narrow = content_width < 860.0;
        let search_width = if content_width < 500.0 {
            180.0
        } else if content_width < 760.0 {
            210.0
        } else {
            250.0
        };
        let category = self.world_category;
        let sessions_mode = category.is_sessions();
        let title = self.l10n.text(category.label_key());
        let count = if sessions_mode {
            self.visible_sessions(cx).len()
        } else {
            self.worlds.len()
        };
        let range = if sessions_mode {
            self.l10n.text_with(
                "worlds-range-sessions",
                &[("count", count.to_string().as_str())],
            )
        } else if self.worlds.is_empty() {
            "0 – 0".to_string()
        } else {
            format!(
                "{} – {}",
                self.worlds_offset + 1,
                self.worlds_offset + self.worlds.len() as u32
            )
        };
        let can_prev = !sessions_mode && self.worlds_offset > 0;
        let can_next = !sessions_mode && self.worlds_has_more;
        let range_pager = range.clone();

        let mut controls = div()
            .flex()
            .items_center()
            .flex_shrink_0()
            .gap(px(8.0))
            .child(
                div()
                    .w(px(search_width))
                    .flex_shrink_0()
                    .child(self.world_search.clone()),
            );
        if sessions_mode {
            controls = controls
                .child(filter_pill(
                    "worlds-filter-ended",
                    self.l10n.text("worlds-filter-ended"),
                    self.session_filters.include_ended,
                    cx.listener(|this, _, _, cx| this.toggle_include_ended(cx)),
                ))
                .child(filter_pill(
                    "worlds-filter-empty",
                    self.l10n.text("worlds-filter-empty"),
                    self.session_filters.include_empty_headless,
                    cx.listener(|this, _, _, cx| this.toggle_empty_headless(cx)),
                ))
                .child(filter_pill(
                    "worlds-filter-users",
                    self.l10n.text_with(
                        "worlds-filter-users",
                        &[(
                            "count",
                            self.session_filters.min_active_users.to_string().as_str(),
                        )],
                    ),
                    self.session_filters.min_active_users > 0,
                    cx.listener(|this, _, _, cx| this.cycle_min_active_users(cx)),
                ))
                .child(pill_group(vec![
                    icon_button(
                        "worlds-refresh",
                        "refresh",
                        14.0,
                        theme::c(theme::TEXT_MUTED),
                        cx.listener(|this, _, _, cx| this.reload_worlds(cx)),
                    )
                    .into_any_element(),
                ]));
        } else {
            controls = controls.child(pill_group(vec![
                icon_button(
                    "worlds-refresh",
                    "refresh",
                    14.0,
                    theme::c(theme::TEXT_MUTED),
                    cx.listener(|this, _, _, cx| this.reload_worlds(cx)),
                )
                .into_any_element(),
                pill_group_divider(),
                icon_button(
                    "worlds-prev",
                    "chevron-left",
                    14.0,
                    if can_prev {
                        theme::c(theme::TEXT_DIM)
                    } else {
                        theme::c(theme::TEXT_FAINT)
                    },
                    cx.listener(|this, _, _, cx| this.previous_worlds_page(cx)),
                )
                .into_any_element(),
                div()
                    .px(px(4.0))
                    .text_size(px(theme::FS_MICRO + 0.4))
                    .text_color(theme::c(theme::TEXT_MUTED))
                    .child(range_pager.clone())
                    .into_any_element(),
                icon_button(
                    "worlds-next",
                    "chevron-right",
                    14.0,
                    if can_next {
                        theme::c(theme::TEXT_DIM)
                    } else {
                        theme::c(theme::TEXT_FAINT)
                    },
                    cx.listener(|this, _, _, cx| this.load_more_worlds(cx)),
                )
                .into_any_element(),
            ]));
        }

        let subtitle = match if sessions_mode {
            self.sessions_error.is_some()
        } else {
            self.worlds_error.is_some()
        } {
            true => self.l10n.text("worlds-error"),
            false => range,
        };

        if narrow {
            // The title and the search/filter row cannot share 500 px without
            // both becoming unreadable. Stack them and keep the header fixed.
            div()
                .w_full()
                .h(px(theme::HEADER_HEIGHT + 34.0))
                .flex_shrink_0()
                .border_b_1()
                .border_color(theme::c(theme::BORDER))
                .flex()
                .flex_col()
                .items_start()
                .justify_center()
                .gap(px(6.0))
                .px(px(20.0))
                .child(worlds_title_block(title.clone(), subtitle.clone()))
                .child(controls)
                .into_any_element()
        } else {
            div()
                .h(px(theme::HEADER_HEIGHT))
                .flex_shrink_0()
                .border_b_1()
                .border_color(theme::c(theme::BORDER))
                .flex()
                .items_center()
                .gap(px(12.0))
                .px(px(20.0))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(worlds_title_block(title, subtitle)),
                )
                .child(controls)
                .into_any_element()
        }
    }

    fn render_world_grid(
        &mut self,
        worlds: &[Record],
        card_width: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let selected = self.selected_world.as_ref().map(|w| w.id.clone());
        let cards: Vec<AnyElement> = worlds
            .iter()
            .map(|world| {
                let id = world.id.clone();
                let active = selected.as_deref() == Some(id.as_str());
                let record = world.clone();
                let owner = world
                    .owner_name
                    .as_deref()
                    .or(world.owner_id.as_deref())
                    .unwrap_or("");
                let visits = compact_number(world.visits);
                let sessions = self.sessions_for_world(world).len();
                let thumb_url = world.thumbnail_url();
                let thumb = record_thumbnail(
                    &self.asset_images,
                    thumb_url.as_deref(),
                    card_width,
                    104.0,
                    thumb_url
                        .as_deref()
                        .is_some_and(|url| self.asset_image_failed.contains(url)),
                    true,
                );
                div()
                    .id(gpui::SharedString::from(format!("world-card-{id}")))
                    .w(px(card_width))
                    .flex_shrink_0()
                    .flex()
                    .flex_col()
                    .overflow_hidden()
                    .rounded(px(theme::RADIUS_MD))
                    .border_1()
                    .border_color(if active {
                        theme::accent_line()
                    } else {
                        theme::c(theme::BORDER)
                    })
                    .bg(theme::c(theme::PANEL))
                    .cursor_pointer()
                    .when(!active, |el| el.hover(|s| s.bg(theme::c(theme::HOVER))))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.open_world(record.clone(), cx);
                    }))
                    .child(div().h(px(104.0)).w_full().overflow_hidden().child(thumb))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(4.0))
                            .p(px(10.0))
                            .child(
                                div()
                                    .w_full()
                                    .truncate()
                                    .text_size(px(theme::FS_SMALL + 0.5))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(theme::c(theme::TEXT))
                                    .child(short_label(&plain_text(&world.name), 26)),
                            )
                            .child(
                                div()
                                    .w_full()
                                    .truncate()
                                    .text_size(px(theme::FS_MICRO))
                                    .text_color(theme::c(theme::TEXT_MUTED))
                                    .child(short_label(owner, 28)),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.0))
                                    .text_size(px(theme::FS_MICRO))
                                    .text_color(theme::c(theme::TEXT_FAINT))
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(3.0))
                                            .child(icon("users", 10.0, theme::c(theme::TEXT_FAINT)))
                                            .child(format!("{sessions}")),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(3.0))
                                            .child(icon("eye", 10.0, theme::c(theme::TEXT_FAINT)))
                                            .child(visits),
                                    ),
                            ),
                    )
                    .into_any_element()
            })
            .collect();

        div()
            .id("worlds-grid-scroll")
            .w_full()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .p(px(20.0))
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_wrap()
                    .gap(px(10.0))
                    .children(cards),
            )
            .into_any_element()
    }

    fn render_session_grid(
        &mut self,
        sessions: &[Session],
        card_width: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let selected = self
            .selected_session
            .as_ref()
            .and_then(|session| session.session_id.clone());
        let cards: Vec<AnyElement> = sessions
            .iter()
            .map(|session| {
                let id = session.session_id.clone().unwrap_or_default();
                let active = selected.as_deref() == Some(id.as_str());
                let current = session.clone();
                let thumb_url = session.thumbnail();
                let thumb = record_thumbnail(
                    &self.asset_images,
                    thumb_url.as_deref(),
                    card_width,
                    100.0,
                    thumb_url
                        .as_deref()
                        .is_some_and(|url| self.asset_image_failed.contains(url)),
                    true,
                );
                let users = session.user_count();
                let mut badges = div().flex().items_center().gap(px(4.0));
                if session.headless_host {
                    badges = badges.child(badge(
                        self.l10n.text("worlds-headless"),
                        theme::DARK_CYAN,
                        theme::BLUE,
                    ));
                }
                if session.is_public() {
                    badges = badges.child(badge(
                        self.l10n.text("worlds-public"),
                        theme::DARK_GREEN,
                        theme::GREEN,
                    ));
                }
                div()
                    .id(gpui::SharedString::from(format!("session-card-{id}")))
                    .w(px(card_width))
                    .flex_shrink_0()
                    .flex()
                    .flex_col()
                    .overflow_hidden()
                    .rounded(px(theme::RADIUS_MD))
                    .border_1()
                    .border_color(if active {
                        theme::accent_line()
                    } else {
                        theme::c(theme::BORDER)
                    })
                    .bg(theme::c(theme::PANEL))
                    .cursor_pointer()
                    .when(!active, |el| el.hover(|s| s.bg(theme::c(theme::HOVER))))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.open_session(current.clone(), cx);
                    }))
                    .child(div().h(px(100.0)).w_full().overflow_hidden().child(thumb))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(4.0))
                            .p(px(10.0))
                            .child(
                                div()
                                    .w_full()
                                    .truncate()
                                    .text_size(px(theme::FS_SMALL + 0.5))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(theme::c(theme::TEXT))
                                    .child(short_label(&plain_text(session.name()), 26)),
                            )
                            .child(
                                div()
                                    .w_full()
                                    .truncate()
                                    .text_size(px(theme::FS_MICRO))
                                    .text_color(theme::c(theme::TEXT_MUTED))
                                    .child(short_label(session.host(), 28)),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(3.0))
                                            .text_size(px(theme::FS_MICRO))
                                            .text_color(theme::c(theme::TEXT_FAINT))
                                            .child(icon("users", 10.0, theme::c(theme::TEXT_FAINT)))
                                            .child(format!("{users} / {}", session.max_users)),
                                    )
                                    .child(badges),
                            ),
                    )
                    .into_any_element()
            })
            .collect();

        div()
            .id("sessions-grid-scroll")
            .w_full()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .p(px(20.0))
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_wrap()
                    .gap(px(10.0))
                    .children(cards),
            )
            .into_any_element()
    }

    fn render_world_panel(
        &mut self,
        world: &Record,
        width: Option<f32>,
        panorama_height: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let url = world.thumbnail_url();
        let panorama = self.render_panorama(url.as_deref(), cx, panorama_height);
        let owner = world
            .owner_name
            .as_deref()
            .or(world.owner_id.as_deref())
            .unwrap_or("");
        let description = world.description.as_deref().unwrap_or_default();
        let created = world
            .creation_time
            .map(|time| format::full_date(time, &self.l10n))
            .unwrap_or_default();
        let modified = world
            .last_modification_time
            .map(|time| format::full_date(time, &self.l10n))
            .unwrap_or_default();
        let sessions = self.sessions_for_world(world);
        let can_launch = world.resrec_url().is_some();
        let world_copy = world.clone();
        let world_join = world.clone();
        let world_web = world.clone();

        let mut body = div()
            .id("world-detail-scroll")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .p(px(16.0))
            .flex()
            .flex_col()
            .gap(px(14.0))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .child(
                        div().w_full().child(rtf_label(
                            &world.name,
                            RtfOptions::new(20.0, 26.0, theme::TEXT)
                                .weight(gpui::FontWeight::SEMIBOLD)
                                .message(),
                        )),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_size(px(theme::FS_SMALL))
                            .text_color(theme::c(theme::TEXT_MUTED))
                            .child(owner.to_string()),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(5.0))
                    .flex_wrap()
                    .child(tag(if world.is_public {
                        self.l10n.text("worlds-public")
                    } else {
                        self.l10n.text("worlds-private")
                    }))
                    .child(tag(if world.is_listed {
                        self.l10n.text("worlds-listed")
                    } else {
                        self.l10n.text("worlds-unlisted")
                    }))
                    .child(tag(format!(
                        "{} {}",
                        self.l10n.text("worlds-visits"),
                        compact_number(world.visits)
                    ))),
            );

        if !description.is_empty() {
            body = body
                .child(section_label(self.l10n.text("worlds-description")))
                .child(div().w_full().min_w_0().child(rtf_label(
                    description,
                    RtfOptions::new(theme::FS_SMALL, 18.0, theme::TEXT_DIM).message(),
                )));
        }

        let mut tags = div().flex().items_center().gap(px(4.0)).flex_wrap();
        for value in world
            .tags
            .iter()
            .filter(|value| !value.contains(':') && value.as_str() != "world")
            .take(10)
        {
            tags = tags.child(tag(value.clone()));
        }
        if !world.tags.is_empty() {
            body = body
                .child(section_label(self.l10n.text("worlds-tags")))
                .child(tags);
        }

        body = body
            .child(section_label(self.l10n.text("worlds-details")))
            .child(detail_row(self.l10n.text("worlds-created"), created))
            .child(detail_row(self.l10n.text("worlds-modified"), modified))
            .child(detail_row(
                self.l10n.text("worlds-record-id"),
                world.id.clone(),
            ));

        body = body.child(section_label(self.l10n.text("worlds-sessions")));
        if sessions.is_empty() {
            body = body.child(
                div()
                    .text_size(px(theme::FS_SMALL))
                    .text_color(theme::c(theme::TEXT_FAINT))
                    .child(self.l10n.text("worlds-no-active-sessions")),
            );
        } else {
            for session in sessions {
                let current = session.clone();
                body = body.child(
                    div()
                        .id(gpui::SharedString::from(format!(
                            "world-session-{}",
                            session.session_id.clone().unwrap_or_default()
                        )))
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .h(px(34.0))
                        .px(px(7.0))
                        .rounded(px(theme::RADIUS_SM))
                        .cursor_pointer()
                        .hover(|s| s.bg(theme::c(theme::HOVER)))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.open_session(current.clone(), cx);
                        }))
                        .child(icon("activity", 12.0, theme::c(theme::GREEN)))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_size(px(theme::FS_SMALL))
                                .child(session.name().to_string()),
                        )
                        .child(
                            div()
                                .text_size(px(theme::FS_MICRO))
                                .text_color(theme::c(theme::TEXT_MUTED))
                                .child(format!("{} / {}", session.user_count(), session.max_users)),
                        ),
                );
            }
        }

        let actions = div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .flex_wrap()
            .child(primary_button(
                "world-join",
                self.l10n.text("worlds-join"),
                cx.listener(move |this, _, _, cx| {
                    if can_launch {
                        this.launch_world(&world_join, cx);
                    }
                }),
            ))
            .child(secondary_button(
                "world-copy",
                self.l10n.text("worlds-copy-link"),
                cx.listener(move |this, _, _, cx| this.copy_world_link(&world_copy, cx)),
            ))
            .child(secondary_button(
                "world-web",
                self.l10n.text("worlds-open-web"),
                cx.listener(move |this, _, _, cx| this.open_world_web(&world_web, cx)),
            ));

        self.preview_shell(
            "world",
            panorama,
            body.into_any_element(),
            actions.into_any_element(),
            width,
            cx,
        )
    }

    fn render_session_panel(
        &mut self,
        session: &Session,
        width: Option<f32>,
        panorama_height: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let url = session.thumbnail();
        let panorama = self.render_panorama(url.as_deref(), cx, panorama_height);
        let users = session.user_count();
        let current = session.clone();
        let copy = session.clone();
        let web = session.clone();
        let mut body =
            div()
                .id("session-detail-scroll")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .p(px(16.0))
                .flex()
                .flex_col()
                .gap(px(12.0))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .child(
                            div().w_full().child(rtf_label(
                                session.name(),
                                RtfOptions::new(20.0, 26.0, theme::TEXT)
                                    .weight(gpui::FontWeight::SEMIBOLD)
                                    .message(),
                            )),
                        )
                        .child(
                            div()
                                .truncate()
                                .text_size(px(theme::FS_SMALL))
                                .text_color(theme::c(theme::TEXT_MUTED))
                                .child(session.host().to_string()),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(5.0))
                        .flex_wrap()
                        .child(tag(session.access_label().to_string()))
                        .when(session.headless_host, |el| {
                            el.child(tag(self.l10n.text("worlds-headless")))
                        })
                        .child(tag(format!(
                            "{} {} / {}",
                            self.l10n.text("worlds-users"),
                            users,
                            session.max_users
                        ))),
                )
                .child(section_label(self.l10n.text("worlds-users")))
                .child(div().flex().flex_col().gap(px(2.0)).children(
                    session.session_users.iter().map(|user| {
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .h(px(26.0))
                            .text_size(px(theme::FS_SMALL))
                            .text_color(if user.is_present {
                                theme::c(theme::TEXT_DIM)
                            } else {
                                theme::c(theme::TEXT_FAINT)
                            })
                            .child(icon(
                                "users",
                                11.0,
                                if user.is_present {
                                    theme::c(theme::GREEN)
                                } else {
                                    theme::c(theme::TEXT_FAINT)
                                },
                            ))
                            .child(
                                user.username
                                    .clone()
                                    .unwrap_or_else(|| user.user_id.clone().unwrap_or_default()),
                            )
                            .into_any_element()
                    }),
                ))
                .child(section_label(self.l10n.text("worlds-details")))
                .child(detail_row(
                    self.l10n.text("worlds-begin"),
                    session
                        .session_begin_time
                        .map(|time| format::full_date(time, &self.l10n))
                        .unwrap_or_default(),
                ))
                .child(detail_row(
                    self.l10n.text("worlds-updated"),
                    session
                        .last_update
                        .map(|time| format::full_date(time, &self.l10n))
                        .unwrap_or_default(),
                ))
                .child(detail_row(
                    self.l10n.text("worlds-session-id"),
                    session.session_id.clone().unwrap_or_default(),
                ));

        let mut tags = div().flex().items_center().gap(px(4.0)).flex_wrap();
        for value in session.tags.iter().take(10) {
            tags = tags.child(tag(value.clone()));
        }
        if !session.tags.is_empty() {
            body = body
                .child(section_label(self.l10n.text("worlds-tags")))
                .child(tags);
        }

        let actions = div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .flex_wrap()
            .child(primary_button(
                "session-join",
                self.l10n.text("worlds-join"),
                cx.listener(move |this, _, _, cx| {
                    this.launch_session(&current, cx);
                }),
            ))
            .child(secondary_button(
                "session-copy",
                self.l10n.text("worlds-copy-link"),
                cx.listener(move |this, _, _, cx| this.copy_session_link(&copy, cx)),
            ))
            .child(secondary_button(
                "session-web",
                self.l10n.text("worlds-open-web"),
                cx.listener(move |this, _, _, cx| this.open_session_web(&web, cx)),
            ));

        self.preview_shell(
            "activity",
            panorama,
            body.into_any_element(),
            actions.into_any_element(),
            width,
            cx,
        )
    }

    fn preview_shell(
        &mut self,
        icon_name: &'static str,
        panorama: AnyElement,
        body: AnyElement,
        actions: AnyElement,
        width: Option<f32>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut shell = div()
            .h_full()
            .flex_shrink_0()
            .flex()
            .flex_col()
            .when(width.is_none(), |el| {
                el.rounded_tl(px(theme::WINDOW_RADIUS))
            })
            .bg(theme::c(theme::PANEL))
            .when(width.is_some(), |el| {
                el.border_l_1().border_color(theme::c(theme::BORDER))
            })
            .child(
                div()
                    .h(px(48.0))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .px(px(12.0))
                    .border_b_1()
                    .border_color(theme::c(theme::BORDER))
                    .child(icon(icon_name, 14.0, theme::c(theme::TEXT_MUTED)))
                    .child(
                        div()
                            .flex_1()
                            .text_size(px(theme::FS_MICRO))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(theme::c(theme::TEXT_MUTED))
                            .child("360°"),
                    )
                    .child(icon_button(
                        "world-preview-close",
                        "x",
                        15.0,
                        theme::c(theme::TEXT),
                        cx.listener(|this, _, _, cx| this.close_world_preview(cx)),
                    )),
            )
            .child(panorama)
            .child(div().h(px(1.0)).w_full().bg(theme::c(theme::BORDER)))
            .child(body)
            .child(
                div()
                    .flex_shrink_0()
                    .p(px(14.0))
                    .border_t_1()
                    .border_color(theme::c(theme::BORDER))
                    .child(actions),
            );
        shell = match width {
            Some(width) => shell.w(px(width)),
            None => shell.w_full(),
        };
        shell.into_any_element()
    }

    fn render_panorama(
        &mut self,
        _url: Option<&str>,
        cx: &mut Context<Self>,
        height: f32,
    ) -> AnyElement {
        self.prepare_panorama(cx);
        let frame_image = self.panorama_frame.clone();

        let mut frame = div()
            .id("world-panorama")
            .relative()
            .w_full()
            .h(px(height))
            .overflow_hidden()
            .bg(theme::c(theme::CARD))
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &gpui::MouseDownEvent, _, _| {
                    this.panorama_drag_start(event.position);
                }),
            )
            .on_mouse_move(cx.listener(|this, event: &gpui::MouseMoveEvent, _, cx| {
                if event.dragging() {
                    this.panorama_drag_move(event.position, cx);
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _: &gpui::MouseUpEvent, _, cx| this.finish_panorama_drag(cx)),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _: &gpui::MouseUpEvent, _, cx| this.finish_panorama_drag(cx)),
            );

        if let Some(image) = frame_image {
            frame = frame.child(
                img(ImageSource::Render(image))
                    .absolute()
                    .top_0()
                    .left_0()
                    .w_full()
                    .h_full()
                    .object_fit(ObjectFit::Fill),
            );
        } else {
            frame = frame.child(
                div()
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(icon("world", 24.0, theme::c(theme::TEXT_FAINT))),
            );
        }

        frame
            .child(
                div()
                    .absolute()
                    .left(px(10.0))
                    .bottom(px(8.0))
                    .px(px(7.0))
                    .py(px(3.0))
                    .rounded_full()
                    .bg(theme::alpha(theme::BG, 0.72))
                    .text_size(px(theme::FS_MICRO))
                    .text_color(theme::c(theme::TEXT_DIM))
                    .child(self.l10n.text("worlds-panorama-hint")),
            )
            .child(
                div()
                    .absolute()
                    .right(px(8.0))
                    .bottom(px(8.0))
                    .child(icon_button(
                        "world-panorama-reset",
                        "refresh",
                        12.0,
                        theme::c(theme::TEXT_DIM),
                        cx.listener(|this, _, _, cx| this.reset_panorama(cx)),
                    )),
            )
            .into_any_element()
    }
}

fn short_label(text: &str, max_units: usize) -> String {
    let mut used = 0usize;
    let mut output = String::new();
    for ch in text.chars() {
        let width = if ch.is_ascii() { 1 } else { 2 };
        if used + width > max_units {
            output.push('…');
            return output;
        }
        used += width;
        output.push(ch);
    }
    output
}

fn detail_row(label: String, value: String) -> AnyElement {
    div()
        .flex()
        .items_start()
        .gap(px(10.0))
        .child(
            div()
                .w(px(94.0))
                .flex_shrink_0()
                .text_size(px(theme::FS_MICRO))
                .text_color(theme::c(theme::TEXT_MUTED))
                .child(label),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_size(px(theme::FS_SMALL))
                .text_color(theme::c(theme::TEXT_DIM))
                .child(value),
        )
        .into_any_element()
}

fn record_thumbnail(
    images: &std::collections::HashMap<String, std::sync::Arc<gpui::Image>>,
    url: Option<&str>,
    width: f32,
    height: f32,
    failed: bool,
    round_top: bool,
) -> AnyElement {
    if let Some(image) = url.and_then(|url| images.get(url).cloned()) {
        let mut image = img(image)
            .w(px(width))
            .h(px(height))
            .object_fit(ObjectFit::Cover);
        if round_top {
            image = image
                .rounded_tl(px(theme::RADIUS_MD))
                .rounded_tr(px(theme::RADIUS_MD));
        }
        return image.into_any_element();
    }
    let (name, color) = if failed {
        ("alert", theme::c(theme::RED))
    } else {
        ("world", theme::c(theme::TEXT_FAINT))
    };
    div()
        .w(px(width))
        .h(px(height))
        .flex()
        .items_center()
        .justify_center()
        .bg(theme::c(theme::CARD))
        .when(round_top, |el| {
            el.rounded_tl(px(theme::RADIUS_MD))
                .rounded_tr(px(theme::RADIUS_MD))
        })
        .child(icon(name, 22.0, color))
        .into_any_element()
}

fn worlds_title_block(title: String, subtitle: String) -> AnyElement {
    div()
        .w_full()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(px(2.0))
        .child(
            div()
                .w_full()
                .min_w_0()
                .whitespace_nowrap()
                .text_size(px(theme::FS_PAGE_TITLE))
                .line_height(px(theme::PAGE_TITLE_LINE))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .child(title),
        )
        .child(
            div()
                .w_full()
                .min_w_0()
                .whitespace_nowrap()
                .text_size(px(theme::FS_PAGE_SUBTITLE))
                .text_color(theme::c(theme::TEXT_MUTED))
                .child(subtitle),
        )
        .into_any_element()
}

fn world_category_icon(category: WorldCategory) -> &'static str {
    match category {
        WorldCategory::All => "grid",
        WorldCategory::Featured => "world",
        WorldCategory::Mmc26 => "package",
        WorldCategory::Published => "upload",
        WorldCategory::ActiveSessions => "activity",
        WorldCategory::FriendSessions => "users",
        WorldCategory::HeadlessSessions => "panel",
        WorldCategory::Social => "users",
        WorldCategory::Avatars => "user-plus",
        WorldCategory::Games => "play",
        WorldCategory::Art => "image",
        WorldCategory::Tutorial => "note",
        WorldCategory::Education => "file",
        WorldCategory::Random => "refresh",
        WorldCategory::Mine => "home",
        WorldCategory::Groups => "users",
    }
}

fn compact_number(value: u64) -> String {
    if value >= 1_000_000 {
        format!("{:.1}M", value as f64 / 1_000_000.0)
    } else if value >= 1_000 {
        format!("{:.1}k", value as f64 / 1_000.0)
    } else {
        value.to_string()
    }
}

impl Root {
    pub(crate) fn previous_worlds_page(&mut self, cx: &mut Context<Self>) {
        if self.worlds_offset == 0 {
            return;
        }
        self.worlds_offset = self.worlds_offset.saturating_sub(20);
        self.reload_worlds(cx);
    }
}
