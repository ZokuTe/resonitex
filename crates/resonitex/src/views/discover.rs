use chrono::DateTime;
use gpui::{
    AnyElement, ClickEvent, Context, ElementId, ObjectFit, Window, div, img, prelude::*, px,
};

use crate::discover::{DiscoverCategory, DiscoverItem, DiscoverSource};
use crate::i18n::Localizer;
use crate::state::Root;
use crate::theme;
use crate::ui::rtf::{RtfOptions, plain_text, rtf_label};
use crate::ui::widgets::{
    badge, card_grid, empty_state, icon, icon_button, pill_group, pill_group_divider,
    primary_button, secondary_button, section_label,
};

const FILTER_WIDTH: f32 = 198.0;
const DETAIL_WIDTH: f32 = 350.0;
const CARD_WIDTH: f32 = 196.0;
const CARD_IMAGE_HEIGHT: f32 = 112.0;

impl Root {
    pub(crate) fn render_discover(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let viewport_width: f32 = window.viewport_size().width.into();
        let compact = viewport_width < 1240.0;
        let filter_width = if viewport_width < 900.0 {
            160.0
        } else {
            FILTER_WIDTH
        };
        let selected = self.discover_selected.as_ref().and_then(|key| {
            self.discover_items
                .iter()
                .find(|item| &item.key() == key)
                .cloned()
        });
        let detail_column = !compact && selected.is_some();
        let content_width = (viewport_width
            - self.sidebar_width()
            - filter_width
            - 40.0
            - if detail_column { DETAIL_WIDTH } else { 0.0 })
        .max(CARD_WIDTH);
        let (_, card_width) = card_grid(content_width, 10.0, CARD_WIDTH);

        let thumbnails: Vec<String> = self
            .discover_items
            .iter()
            .filter_map(|item| item.thumbnail.clone())
            .collect();
        for url in thumbnails {
            self.ensure_asset_image(&url);
        }

        let loading = self.discover_loading;
        let error = self.discover_error.is_some();
        let content: AnyElement = if loading && self.discover_items.is_empty() {
            empty_state(
                "compass",
                self.l10n.text("discover-loading"),
                self.l10n.text("discover-loading-body"),
            )
            .into_any_element()
        } else if error && self.discover_items.is_empty() {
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
                        .child(self.l10n.text("discover-error")),
                )
                .child(secondary_button(
                    "discover-retry",
                    self.l10n.text("common-retry"),
                    cx.listener(|this, _, _, cx| this.reload_discover(cx)),
                ))
                .into_any_element()
        } else if self.discover_items.is_empty() {
            empty_state(
                "search",
                self.l10n.text("discover-empty"),
                self.l10n.text("discover-empty-body"),
            )
            .into_any_element()
        } else {
            self.render_discover_grid(card_width, cx)
        };

        let header = self.render_discover_header(window, cx);
        let filters = self.render_discover_filters(filter_width, cx);
        let main = div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .bg(theme::c(theme::BG))
            .child(header)
            .child(content);

        if let Some(item) = selected {
            let detail_width = if compact {
                (viewport_width - self.sidebar_width() - filter_width).max(320.0)
            } else {
                DETAIL_WIDTH
            };
            let detail = self.render_discover_detail(
                &item,
                if compact { None } else { Some(DETAIL_WIDTH) },
                detail_width,
                cx,
            );
            if compact {
                return div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .rounded_tl(px(theme::WINDOW_RADIUS))
                    .child(filters)
                    .child(detail)
                    .into_any_element();
            }
            return div()
                .flex_1()
                .min_w_0()
                .h_full()
                .flex()
                .child(filters)
                .child(main)
                .child(detail)
                .into_any_element();
        }

        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .child(filters)
            .child(main)
            .into_any_element()
    }

    fn render_discover_filters(&mut self, width: f32, cx: &mut Context<Self>) -> AnyElement {
        let active_source = self.discover_source;
        let active_category = self.discover_category;
        let mut rows = vec![
            div()
                .px(px(14.0))
                .pt(px(16.0))
                .pb(px(4.0))
                .child(section_label(self.l10n.text("discover-sources")))
                .into_any_element(),
        ];
        for source in DiscoverSource::ALL {
            let selected = active_source == source;
            rows.push(filter_row(
                format!("discover-source-{source:?}"),
                source_icon(source),
                source_label(&self.l10n, source),
                selected,
                cx.listener(move |this, _, _, cx| this.set_discover_source(source, cx)),
            ));
        }
        rows.push(
            div()
                .px(px(14.0))
                .pt(px(16.0))
                .pb(px(4.0))
                .child(section_label(self.l10n.text("discover-categories")))
                .into_any_element(),
        );
        for category in DiscoverCategory::ALL {
            let selected = active_category == category;
            rows.push(filter_row(
                format!("discover-category-{category:?}"),
                category_icon(category),
                category_label(&self.l10n, category),
                selected,
                cx.listener(move |this, _, _, cx| this.set_discover_category(category, cx)),
            ));
        }

        div()
            .w(px(width))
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
                    .id("discover-filters-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .pb(px(12.0))
                    .children(rows),
            )
            .into_any_element()
    }

    fn render_discover_header(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let viewport_width: f32 = window.viewport_size().width.into();
        let filter_width = if viewport_width < 900.0 {
            160.0
        } else {
            FILTER_WIDTH
        };
        let compact = viewport_width < 1240.0;
        let detail_column = !compact && self.discover_selected.is_some();
        let content_width = (viewport_width
            - self.sidebar_width()
            - filter_width
            - 40.0
            - if detail_column { DETAIL_WIDTH } else { 0.0 })
        .max(320.0);
        let narrow = content_width < 760.0;
        let search_width = if content_width < 500.0 {
            126.0
        } else if content_width < 760.0 {
            210.0
        } else {
            238.0
        };
        let count = self.discover_items.len();
        let subtitle = if self.discover_loading {
            self.l10n.text("discover-subtitle-loading")
        } else if self.discover_error.is_some() && count == 0 {
            self.l10n.text("discover-subtitle-error")
        } else if self.discover_query.is_empty() {
            self.l10n.text("discover-subtitle-browse")
        } else {
            self.l10n.text_with(
                "discover-subtitle-results",
                &[("count", count.to_string().as_str())],
            )
        };

        let controls = div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .child(
                div()
                    .w(px(search_width))
                    .child(self.discover_search.clone()),
            )
            .child(pill_group(vec![
                icon_button(
                    "discover-search",
                    "search",
                    14.0,
                    theme::c(theme::TEXT_MUTED),
                    cx.listener(|this, _, _, cx| this.run_discover_search(cx)),
                )
                .into_any_element(),
                pill_group_divider(),
                icon_button(
                    "discover-refresh",
                    "refresh",
                    14.0,
                    theme::c(theme::TEXT_MUTED),
                    cx.listener(|this, _, _, cx| this.reload_discover(cx)),
                )
                .into_any_element(),
            ]));

        if narrow {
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
                .child(title_block(self.l10n.text("discover-title"), subtitle))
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
                        .child(title_block(self.l10n.text("discover-title"), subtitle)),
                )
                .child(controls)
                .into_any_element()
        }
    }

    fn render_discover_grid(&mut self, card_width: f32, cx: &mut Context<Self>) -> AnyElement {
        let selected = self.discover_selected.clone();
        let cards: Vec<AnyElement> = self
            .discover_items
            .iter()
            .map(|item| {
                let key = item.key();
                let active = selected.as_deref() == Some(key.as_str());
                let item = item.clone();
                let click_key = key.clone();
                let thumb_url = item.thumbnail.as_deref();
                let thumb = item_thumbnail(
                    &self.asset_images,
                    thumb_url,
                    card_width,
                    CARD_IMAGE_HEIGHT,
                    thumb_url.is_some_and(|url| self.asset_image_failed.contains(url)),
                    ObjectFit::Cover,
                    true,
                );
                let title = short_label(&plain_text(&item.title), 26);
                let owner = short_label(&plain_text(&item.owner_name), 28);
                let category = category_label(&self.l10n, item.category());

                div()
                    .id(gpui::SharedString::from(format!("discover-card-{key}")))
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
                        this.select_discover(click_key.clone(), cx);
                    }))
                    .child(
                        div()
                            .relative()
                            .h(px(CARD_IMAGE_HEIGHT))
                            .w_full()
                            .overflow_hidden()
                            .rounded_tl(px(theme::RADIUS_MD))
                            .rounded_tr(px(theme::RADIUS_MD))
                            .child(thumb)
                            .child(
                                div()
                                    .absolute()
                                    .left(px(7.0))
                                    .top(px(7.0))
                                    .child(source_badge(&self.l10n, &item)),
                            ),
                    )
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
                                    .child(title),
                            )
                            .child(
                                div()
                                    .w_full()
                                    .truncate()
                                    .text_size(px(theme::FS_MICRO))
                                    .text_color(theme::c(theme::TEXT_MUTED))
                                    .child(owner),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(3.0))
                                    .text_size(px(theme::FS_MICRO))
                                    .text_color(theme::c(theme::TEXT_FAINT))
                                    .child(icon("tag", 9.0, theme::c(theme::TEXT_FAINT)))
                                    .child(category),
                            ),
                    )
                    .into_any_element()
            })
            .collect();

        div()
            .id("discover-grid-scroll")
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

    fn render_discover_detail(
        &mut self,
        item: &DiscoverItem,
        width: Option<f32>,
        hero_width: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut panel = div()
            .h_full()
            .min_w_0()
            .flex()
            .flex_col()
            .bg(theme::c(theme::PANEL));
        if let Some(width) = width {
            panel = panel
                .w(px(width))
                .flex_shrink_0()
                .border_l_1()
                .border_color(theme::c(theme::BORDER));
        } else {
            panel = panel.flex_1();
        }

        let thumb_url = item.thumbnail.as_deref();
        let hero_width = hero_width.max(240.0);
        let hero_height = thumb_url
            .and_then(|url| self.asset_image_dims.get(url).copied())
            .map(|(width, height)| {
                let ratio = height.max(1) as f32 / width.max(1) as f32;
                (hero_width * ratio).clamp(180.0, (hero_width * 0.9).max(320.0))
            })
            .unwrap_or(220.0);
        let thumb = item_thumbnail(
            &self.asset_images,
            thumb_url,
            hero_width,
            hero_height,
            thumb_url.is_some_and(|url| self.asset_image_failed.contains(url)),
            ObjectFit::Contain,
            false,
        );
        let record = item.record_uri();
        let category = category_label(&self.l10n, item.category());
        let source = source_badge(&self.l10n, item);
        let tags = item.tags.iter().take(8).cloned().collect::<Vec<_>>();
        let has_page = item.item_id.is_some() && item.source_unipocket;
        let has_record = record.is_some();

        panel
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .h(px(52.0))
                    .px(px(12.0))
                    .border_b_1()
                    .border_color(theme::c(theme::BORDER))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(4.0))
                            .child(icon_button(
                                "discover-detail-close",
                                "x",
                                14.0,
                                theme::c(theme::TEXT_MUTED),
                                cx.listener(|this, _, _, cx| this.close_discover(cx)),
                            ))
                            .child(section_label(self.l10n.text("discover-details"))),
                    )
                    .child(source),
            )
            .child(
                div()
                    .id("discover-detail-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(
                        div()
                            .h(px(hero_height))
                            .w_full()
                            .overflow_hidden()
                            .child(thumb),
                    )
                    .child(
                        div()
                            .p(px(18.0))
                            .flex()
                            .flex_col()
                            .gap(px(14.0))
                            .child(rtf_label(
                                &item.title,
                                RtfOptions::new(20.0, 26.0, theme::TEXT)
                                    .weight(gpui::FontWeight::SEMIBOLD),
                            ))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(7.0))
                                    .child(icon("user-plus", 13.0, theme::c(theme::TEXT_MUTED)))
                                    .child(
                                        div()
                                            .text_size(px(theme::FS_SMALL))
                                            .text_color(theme::c(theme::TEXT_DIM))
                                            .child(plain_text(&item.owner_name)),
                                    ),
                            )
                            .child(detail_row(self.l10n.text("discover-category"), category))
                            .when_some(item.path.clone(), |el, path| {
                                el.child(detail_row(
                                    self.l10n.text("discover-path"),
                                    path.replace('\\', " / "),
                                ))
                            })
                            .when_some(record.clone(), |el, uri| {
                                el.child(detail_row(self.l10n.text("discover-record"), uri))
                            })
                            .when_some(
                                item.updated
                                    .as_deref()
                                    .and_then(|value| DateTime::parse_from_rfc3339(value).ok())
                                    .map(|value| {
                                        crate::format::full_date(
                                            value.with_timezone(&chrono::Utc),
                                            &self.l10n,
                                        )
                                    }),
                                |el, updated| {
                                    el.child(detail_row(
                                        self.l10n.text("discover-updated"),
                                        updated,
                                    ))
                                },
                            )
                            .when(!tags.is_empty(), |el| {
                                el.child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap(px(6.0))
                                        .child(section_label(self.l10n.text("discover-tags")))
                                        .child(div().flex().flex_wrap().gap(px(5.0)).children(
                                            tags.into_iter().map(|tag| {
                                                crate::ui::widgets::tag(plain_text(&tag))
                                            }),
                                        )),
                                )
                            })
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(6.0))
                                    .child(section_label(self.l10n.text("discover-description")))
                                    .child(if item.description.trim().is_empty() {
                                        div()
                                            .text_size(px(theme::FS_SMALL))
                                            .text_color(theme::c(theme::TEXT_MUTED))
                                            .child(self.l10n.text("discover-no-description"))
                                            .into_any_element()
                                    } else {
                                        rtf_label(
                                            &item.description,
                                            RtfOptions::new(theme::FS_SMALL, 18.0, theme::TEXT_DIM)
                                                .message(),
                                        )
                                    }),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_wrap()
                                    .gap(px(7.0))
                                    .pt(px(2.0))
                                    .when(has_page, |el| {
                                        el.child(secondary_button(
                                            "discover-open-page",
                                            self.l10n.text("discover-open-page"),
                                            cx.listener(|this, _, _, cx| {
                                                this.open_discover_page(cx)
                                            }),
                                        ))
                                    })
                                    .when(has_record, |el| {
                                        el.child(primary_button(
                                            "discover-copy-record",
                                            self.l10n.text("discover-copy-record"),
                                            cx.listener(|this, _, _, cx| {
                                                this.copy_discover_record(cx)
                                            }),
                                        ))
                                    }),
                            ),
                    ),
            )
            .into_any_element()
    }
}

fn source_icon(source: DiscoverSource) -> &'static str {
    match source {
        DiscoverSource::All => "grid",
        DiscoverSource::UniPocket => "package",
        DiscoverSource::RedX => "link",
    }
}

fn source_label(l10n: &Localizer, source: DiscoverSource) -> String {
    l10n.text(match source {
        DiscoverSource::All => "discover-source-all",
        DiscoverSource::UniPocket => "discover-source-unipocket",
        DiscoverSource::RedX => "discover-source-redx",
    })
}

fn category_label(l10n: &Localizer, category: DiscoverCategory) -> String {
    l10n.text(match category {
        DiscoverCategory::All => "discover-cat-all",
        DiscoverCategory::Avatars => "discover-cat-avatars",
        DiscoverCategory::Models => "discover-cat-models",
        DiscoverCategory::Worlds => "discover-cat-worlds",
        DiscoverCategory::Audio => "discover-cat-audio",
        DiscoverCategory::Visuals => "discover-cat-visuals",
        DiscoverCategory::Other => "discover-cat-other",
    })
}

fn category_icon(category: DiscoverCategory) -> &'static str {
    match category {
        DiscoverCategory::All => "grid",
        DiscoverCategory::Avatars => "user-plus",
        DiscoverCategory::Models => "package",
        DiscoverCategory::Worlds => "world",
        DiscoverCategory::Audio => "music",
        DiscoverCategory::Visuals => "image",
        DiscoverCategory::Other => "file",
    }
}

fn filter_row(
    id: impl Into<ElementId>,
    icon_name: &'static str,
    label: String,
    selected: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut gpui::App) + 'static,
) -> AnyElement {
    div()
        .id(id)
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
        .on_click(on_click)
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
                .child(label),
        )
        .into_any_element()
}

fn source_badge(l10n: &Localizer, item: &DiscoverItem) -> AnyElement {
    let (label, bg, fg) = match (item.source_unipocket, item.source_redx) {
        (true, true) => (
            l10n.text("discover-source-both"),
            theme::DARK_PURPLE,
            theme::HERO_PURPLE,
        ),
        (true, false) => (
            l10n.text("discover-source-unipocket"),
            theme::DARK_CYAN,
            theme::HERO_CYAN,
        ),
        (false, true) => (
            l10n.text("discover-source-redx"),
            theme::DARK_GREEN,
            theme::HERO_GREEN,
        ),
        (false, false) => (
            l10n.text("discover-source-unknown"),
            theme::CARD,
            theme::TEXT_MUTED,
        ),
    };
    badge(label, bg, fg).into_any_element()
}

fn title_block(title: String, subtitle: String) -> AnyElement {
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

fn detail_row(label: String, value: String) -> AnyElement {
    div()
        .flex()
        .items_start()
        .gap(px(10.0))
        .child(
            div()
                .w(px(72.0))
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
                .line_height(px(17.0))
                .text_color(theme::c(theme::TEXT_DIM))
                .child(value),
        )
        .into_any_element()
}

fn item_thumbnail(
    images: &std::collections::HashMap<String, std::sync::Arc<gpui::Image>>,
    url: Option<&str>,
    width: f32,
    height: f32,
    failed: bool,
    fit: ObjectFit,
    round_top: bool,
) -> AnyElement {
    if let Some(image) = url.and_then(|url| images.get(url).cloned()) {
        let mut image = img(image).w(px(width)).h(px(height)).object_fit(fit);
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
        ("package", theme::c(theme::TEXT_FAINT))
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
