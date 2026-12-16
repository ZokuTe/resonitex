use std::collections::BTreeMap;
use std::path::PathBuf;

use gpui::{
    AnyElement, App, ClickEvent, ClipboardItem, Context, ElementId, Rgba, SharedString, Window,
    div, prelude::*, px,
};
use resonite_mod::{Mod, ModArtifact, ModVersion, unknown_version};
use semver::Version;

use crate::format;
use crate::mods::{HARMONY_MOD_ID, ModAction, ModsEvent, PrereqState, RML_MOD_ID, prereq_state};
use crate::state::{Dialog, ModProgressView, ModsFilter, Page, Root, UiEvent};
use crate::theme;
use crate::ui::rtf::{RtfOptions, rtf_label};
use crate::ui::widgets::{PillTone, empty_state, icon, pill_button, section_label};

const FILTER_WIDTH: f32 = 204.0;
const DETAIL_WIDTH: f32 = 388.0;

impl Root {
    pub(crate) fn render_mods(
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
        let selected = self
            .mods_selected
            .as_ref()
            .and_then(|id| self.mods_map.get(id))
            .cloned();

        let loading = self.mods_loading;
        let error = self.mods_error.is_some();
        let filtered = self.mods_filtered();
        let content: AnyElement = if loading && self.mods_map.is_empty() {
            empty_state(
                "package",
                self.l10n.text("mods-loading"),
                self.l10n.text("mods-loading-body"),
            )
            .into_any_element()
        } else if error && self.mods_map.is_empty() {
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
                        .child(self.l10n.text("mods-error-body")),
                )
                .child(pill_button(
                    "mods-retry",
                    Some("refresh"),
                    self.l10n.text("common-retry"),
                    PillTone::Quiet,
                    cx.listener(|this, _, _, cx| this.reload_mods(cx, false)),
                ))
                .into_any_element()
        } else if filtered.is_empty() {
            empty_state(
                "package",
                self.l10n.text("mods-empty"),
                self.l10n.text("mods-empty-body"),
            )
            .into_any_element()
        } else {
            self.render_mods_list(&filtered, cx)
        };

        let filters = self.render_mods_filters(filter_width, cx);
        let header = self.render_mods_header(window, cx);
        let warning = self.render_mods_path_warning(cx);
        let prereq = self.render_mods_prereq_alert(cx);
        let main = div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .bg(theme::c(theme::BG))
            .child(header)
            .child(warning)
            .child(prereq)
            .child(content);

        if let Some(rmod) = selected {
            let detail_width = if compact {
                (viewport_width - self.sidebar_width() - filter_width).max(320.0)
            } else {
                DETAIL_WIDTH
            };
            let detail = self.render_mods_detail(
                &rmod,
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
            .rounded_tl(px(theme::WINDOW_RADIUS))
            .child(filters)
            .child(main)
            .into_any_element()
    }

    fn render_mods_header(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let viewport_width: f32 = window.viewport_size().width.into();
        let filter_width = if viewport_width < 900.0 {
            160.0
        } else {
            FILTER_WIDTH
        };
        let compact = viewport_width < 1240.0;
        let selected = self
            .mods_selected
            .as_ref()
            .is_some_and(|id| self.mods_map.contains_key(id));
        let content_width = (viewport_width
            - self.sidebar_width()
            - filter_width
            - 48.0
            - if !compact && selected {
                DETAIL_WIDTH
            } else {
                0.0
            })
        .max(320.0);
        let narrow = content_width < 760.0;
        let search_width = if content_width < 500.0 {
            126.0
        } else if content_width < 760.0 {
            210.0
        } else {
            250.0
        };
        let show_deprecated = self.prefs.mods_show_deprecated;
        let visible = |rmod: &&Mod| show_deprecated || !rmod.is_deprecated() || rmod.is_installed();
        let installed = self
            .mods_map
            .values()
            .filter(visible)
            .filter(|m| m.is_installed())
            .count();
        let updates = self
            .mods_map
            .values()
            .filter(visible)
            .filter(|m| m.has_update())
            .count();
        let total = self.mods_map.values().filter(visible).count();
        let subtitle = if self.demo {
            self.l10n.text("mods-subtitle-demo")
        } else if self.mods_loading {
            self.l10n.text("mods-subtitle-loading")
        } else if self.mods_error.is_some() && self.mods_map.is_empty() {
            self.l10n.text("mods-subtitle-error")
        } else {
            self.l10n.text_with(
                "mods-subtitle-count",
                &[
                    ("total", total.to_string().as_str()),
                    ("installed", installed.to_string().as_str()),
                    ("updates", updates.to_string().as_str()),
                ],
            )
        };
        let has_updates = updates > 0 && !self.demo;
        let group = div()
            .flex()
            .items_center()
            .h(px(40.0))
            .p(px(3.0))
            .rounded_full()
            .bg(theme::c(theme::PANEL_SOFT))
            .border_1()
            .border_color(theme::c(theme::BORDER))
            .child(group_icon_button(
                "mods-refresh",
                "refresh",
                theme::TEXT_MUTED,
                false,
                self.l10n.text("mods-refresh"),
                cx.listener(|this, _, _, cx| this.reload_mods(cx, true)),
            ))
            .child(group_divider())
            .child(group_icon_button(
                "mods-discover",
                "search",
                theme::TEXT_MUTED,
                false,
                self.l10n.text("mods-discover"),
                cx.listener(|this, _, _, cx| this.discover_mods(cx)),
            ))
            .child(group_divider())
            .child(group_icon_button(
                "mods-update-all",
                "download",
                if has_updates {
                    theme::accent()
                } else {
                    theme::TEXT_FAINT
                },
                has_updates,
                self.l10n.text("mods-update-all"),
                cx.listener(|this, _, _, cx| this.update_all_mods(cx)),
            ))
            .child(group_divider())
            .child(group_icon_button(
                "mods-open-folder",
                "folder",
                theme::TEXT_MUTED,
                false,
                self.l10n.text("mods-open-folder"),
                cx.listener(|this, _, _, cx| this.open_mods_folder(Some("rml_mods"), cx)),
            ));
        let controls = div()
            .flex()
            .items_center()
            .gap(px(10.0))
            .child(div().w(px(search_width)).child(self.mods_search.clone()))
            .child(group);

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
                .gap(px(5.0))
                .px(px(20.0))
                .child(title_block(self.l10n.text("mods-title"), subtitle))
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
                .gap(px(14.0))
                .px(px(20.0))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(title_block(self.l10n.text("mods-title"), subtitle)),
                )
                .child(controls)
                .into_any_element()
        }
    }

    fn render_mods_path_warning(&self, cx: &mut Context<Self>) -> AnyElement {
        if self.demo {
            return div().into_any_element();
        }
        let effective = self.mods_effective_path();
        let valid = effective.as_ref().is_some_and(|path| path.is_dir());
        if valid {
            return div().into_any_element();
        }
        let (title, body) = match effective.as_ref() {
            Some(path) => (
                self.l10n.text("mods-path-invalid"),
                self.l10n.text_with(
                    "mods-path-invalid-body",
                    &[("path", path.display().to_string().as_str())],
                ),
            ),
            None => (
                self.l10n.text("mods-path-missing"),
                self.l10n.text("mods-path-missing-body"),
            ),
        };
        let mut buttons = div().flex().items_center().gap(px(6.0));
        buttons = buttons.child(pill_button(
            "mods-path-detect",
            None,
            self.l10n.text("mods-path-detect"),
            PillTone::Quiet,
            cx.listener(|this, _, _, cx| this.detect_mods_path(cx)),
        ));
        buttons = buttons.child(pill_button(
            "mods-path-choose",
            None,
            self.l10n.text("mods-path-choose"),
            PillTone::Tonal,
            cx.listener(|this, _, _, cx| this.pick_mods_folder(cx)),
        ));
        if self.prefs.mods_path.is_some() {
            buttons = buttons.child(pill_button(
                "mods-path-use-detected",
                None,
                self.l10n.text("mods-path-use-detected"),
                PillTone::Quiet,
                cx.listener(|this, _, _, cx| this.clear_mods_path_override(cx)),
            ));
        }
        notice_wrapper(
            div()
                .flex()
                .items_center()
                .gap(px(12.0))
                .px(px(12.0))
                .py(px(10.0))
                .rounded(px(16.0))
                .bg(theme::c(theme::PANEL))
                .border_1()
                .border_color(theme::alpha(theme::YELLOW, 0.26))
                .child(icon_tile(
                    "alert",
                    34.0,
                    16.0,
                    theme::YELLOW,
                    theme::alpha(theme::YELLOW, 0.12),
                ))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .child(
                            div()
                                .text_size(px(theme::FS_SMALL + 0.5))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(theme::c(theme::TEXT))
                                .child(title),
                        )
                        .child(
                            div()
                                .text_size(px(theme::FS_MICRO))
                                .line_height(px(15.0))
                                .text_color(theme::c(theme::TEXT_MUTED))
                                .child(body),
                        ),
                )
                .child(buttons),
        )
    }

    pub(crate) fn mods_prereq_alert_count(&self) -> u32 {
        self.mods_prereq_issues().len() as u32
    }

    fn mods_prereq_issues(&self) -> Vec<PrereqIssue> {
        [(RML_MOD_ID, "mods-rlm"), (HARMONY_MOD_ID, "mods-harmony")]
            .into_iter()
            .filter_map(|(mod_id, label_key)| {
                let rmod = self.mods_map.get(mod_id)?;
                let latest = rmod.latest_semver()?.clone();
                let state = prereq_state(rmod)?;
                Some(PrereqIssue {
                    mod_id,
                    label_key,
                    state,
                    latest,
                })
            })
            .collect()
    }

    fn render_mods_prereq_alert(&self, cx: &mut Context<Self>) -> AnyElement {
        let issues = self.mods_prereq_issues();
        if issues.is_empty() {
            return div().into_any_element();
        }
        let mut rows = div().flex().flex_col().gap(px(8.0));
        for issue in issues {
            let name = self.l10n.text(issue.label_key);
            let latest_text = issue.latest.to_string();
            let (text, action_key) = match &issue.state {
                PrereqState::Missing => (
                    self.l10n.text_with(
                        "mods-prereq-missing",
                        &[("name", name.as_str()), ("latest", latest_text.as_str())],
                    ),
                    "mods-install",
                ),
                PrereqState::Unknown { .. } => (
                    self.l10n.text_with(
                        "mods-prereq-unknown",
                        &[("name", name.as_str()), ("latest", latest_text.as_str())],
                    ),
                    "mods-update",
                ),
                PrereqState::Outdated {
                    installed,
                    latest: _,
                } => (
                    self.l10n.text_with(
                        "mods-prereq-outdated",
                        &[
                            ("name", name.as_str()),
                            ("installed", installed.to_string().as_str()),
                            ("latest", latest_text.as_str()),
                        ],
                    ),
                    "mods-update",
                ),
            };
            let action_label = self.l10n.text(action_key);
            let mod_id = issue.mod_id;
            let target = issue.latest.clone();
            rows = rows.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(theme::FS_SMALL))
                            .line_height(px(17.0))
                            .text_color(theme::c(theme::TEXT_DIM))
                            .child(text),
                    )
                    .child(pill_button(
                        ElementId::Name(format!("mods-prereq-alert-{mod_id}").into()),
                        Some("download"),
                        action_label,
                        PillTone::Tonal,
                        cx.listener(move |this, _, _, cx| {
                            this.mods_request_install(mod_id, Some(target.clone()), cx);
                        }),
                    )),
            );
        }
        notice_wrapper(
            div()
                .flex()
                .items_start()
                .gap(px(12.0))
                .px(px(12.0))
                .py(px(11.0))
                .rounded(px(16.0))
                .bg(theme::c(theme::PANEL))
                .border_1()
                .border_color(theme::alpha(theme::YELLOW, 0.26))
                .child(icon_tile(
                    "alert",
                    34.0,
                    16.0,
                    theme::YELLOW,
                    theme::alpha(theme::YELLOW, 0.12),
                ))
                .child(div().flex_1().min_w_0().child(rows)),
        )
    }

    fn render_mods_filters(&mut self, width: f32, cx: &mut Context<Self>) -> AnyElement {
        let active_filter = self.mods_filter;
        let active_category = self.mods_category.clone();
        let query = self.mods_query.trim().to_lowercase();
        let show_deprecated = self.prefs.mods_show_deprecated;
        let matches_visible = |rmod: &&Mod| {
            (show_deprecated || !rmod.is_deprecated() || rmod.is_installed())
                && mod_matches_query(rmod, &query)
        };
        let in_category = |rmod: &&Mod, category: Option<&str>| {
            category.is_none_or(|category| rmod.category == category)
        };
        // Status counts keep the selected category and search; category counts
        // keep the selected status and search. Every displayed count therefore
        // equals the number of rows the user gets after clicking that row.
        let total = self
            .mods_map
            .values()
            .filter(|rmod| matches_visible(rmod) && in_category(rmod, active_category.as_deref()))
            .count();
        let installed = self
            .mods_map
            .values()
            .filter(|rmod| {
                matches_visible(rmod)
                    && in_category(rmod, active_category.as_deref())
                    && rmod.is_installed()
            })
            .count();
        let updates = self
            .mods_map
            .values()
            .filter(|rmod| {
                matches_visible(rmod)
                    && in_category(rmod, active_category.as_deref())
                    && rmod.has_update()
            })
            .count();
        let matches_status = |rmod: &&Mod| {
            matches_visible(rmod)
                && match active_filter {
                    ModsFilter::All => true,
                    ModsFilter::Installed => rmod.is_installed(),
                    ModsFilter::Updates => rmod.has_update(),
                }
        };
        let category_total = self
            .mods_map
            .values()
            .filter(|rmod| matches_status(rmod))
            .count();
        let mut category_counts: BTreeMap<String, usize> = BTreeMap::new();
        for rmod in self.mods_map.values().filter(|rmod| matches_status(rmod)) {
            if !rmod.category.trim().is_empty() {
                *category_counts.entry(rmod.category.clone()).or_default() += 1;
            }
        }

        let mut rows = vec![filter_section(self.l10n.text("mods-filters"))];
        for filter in ModsFilter::ALL {
            let count = match filter {
                ModsFilter::All => total,
                ModsFilter::Installed => installed,
                ModsFilter::Updates => updates,
            };
            let selected = active_filter == filter;
            rows.push(filter_row(
                ElementId::Name(format!("mods-filter-{filter:?}").into()),
                match filter {
                    ModsFilter::All => "package",
                    ModsFilter::Installed => "check",
                    ModsFilter::Updates => "download",
                },
                self.l10n.text(filter.label_key()),
                Some(count.to_string()),
                selected,
                cx.listener(move |this, _, _, cx| this.set_mods_filter(filter, cx)),
            ));
        }
        rows.push(filter_section(self.l10n.text("mods-categories")));
        rows.push(filter_row(
            ElementId::Name("mods-category-all".into()),
            "grid",
            self.l10n.text("mods-category-all"),
            Some(category_total.to_string()),
            active_category.is_none(),
            cx.listener(|this, _, _, cx| this.set_mods_category(None, cx)),
        ));
        for (index, (category, count)) in category_counts.into_iter().enumerate() {
            let selected = active_category.as_deref() == Some(category.as_str());
            let chosen = category.clone();
            rows.push(filter_row(
                ElementId::Name(format!("mods-category-{index}").into()),
                "tag",
                category,
                Some(count.to_string()),
                selected,
                cx.listener(move |this, _, _, cx| {
                    this.set_mods_category(Some(chosen.clone()), cx);
                }),
            ));
        }

        let deprecated = self.prefs.mods_show_deprecated;
        rows.push(
            div()
                .px(px(8.0))
                .pt(px(8.0))
                .pb(px(2.0))
                .child(toggle_row(
                    "mods-show-deprecated",
                    self.l10n.text("mods-show-deprecated"),
                    deprecated,
                    cx.listener(|this, _, _, cx| this.toggle_mods_deprecated(cx)),
                ))
                .into_any_element(),
        );

        let mut prereq = div()
            .px(px(8.0))
            .pt(px(18.0))
            .pb(px(10.0))
            .flex()
            .flex_col()
            .gap(px(6.0))
            .child(
                div()
                    .px(px(8.0))
                    .child(section_label(self.l10n.text("mods-prerequisites"))),
            );
        for (mod_id, label_key, row_id) in [
            (RML_MOD_ID, "mods-rlm", "mods-prereq-rlm"),
            (HARMONY_MOD_ID, "mods-harmony", "mods-prereq-harmony"),
        ] {
            let rmod = self.mods_map.get(mod_id);
            let state = rmod.and_then(prereq_state);
            let installed_latest = rmod.is_some_and(|rmod| rmod.is_installed()) && state.is_none();
            let action_label = if installed_latest {
                self.l10n.text("mods-installed")
            } else if matches!(state, Some(PrereqState::Missing) | None) {
                self.l10n.text("mods-install")
            } else {
                self.l10n.text("mods-update")
            };
            let target = rmod.and_then(|rmod| rmod.latest_semver().cloned());
            prereq = prereq.child(prereq_row(
                row_id,
                self.l10n.text(label_key),
                installed_latest,
                self.l10n.text("mods-installed"),
                action_label,
                cx.listener(move |this, _, _, cx| {
                    this.mods_request_install(mod_id, target.clone(), cx);
                }),
            ));
        }
        rows.push(prereq.into_any_element());

        let mut legend = div()
            .px(px(8.0))
            .pt(px(18.0))
            .pb(px(12.0))
            .flex()
            .flex_col()
            .gap(px(4.0))
            .child(
                div()
                    .px(px(8.0))
                    .pb(px(3.0))
                    .child(section_label(self.l10n.text("mods-legend-title"))),
            );
        for (icon_name, label_key, color) in [
            ("download", "mods-install", theme::TEXT_DIM),
            ("arrow-up", "mods-update", theme::YELLOW),
            ("refresh", "mods-reinstall", theme::TEXT_DIM),
            ("trash", "mods-uninstall", theme::RED),
        ] {
            legend = legend.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .h(px(26.0))
                    .px(px(8.0))
                    .child(icon(icon_name, 15.0, theme::c(color)))
                    .child(
                        div()
                            .text_size(px(theme::FS_MICRO + 0.5))
                            .text_color(theme::c(theme::TEXT_MUTED))
                            .child(self.l10n.text(label_key)),
                    ),
            );
        }
        rows.push(legend.into_any_element());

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
                    .id("mods-filters-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .pb(px(12.0))
                    .children(rows),
            )
            .into_any_element()
    }

    fn render_mods_list(&mut self, mods: &[Mod], cx: &mut Context<Self>) -> AnyElement {
        let selected = self.mods_selected.clone();
        let rows: Vec<AnyElement> = mods
            .iter()
            .map(|rmod| {
                self.render_mod_row(rmod, selected.as_deref() == Some(rmod.id.as_str()), cx)
            })
            .collect();
        div()
            .w_full()
            .flex_1()
            .min_h_0()
            .p(px(18.0))
            .child(
                div()
                    .id("mods-list-scroll")
                    .w_full()
                    .h_full()
                    .overflow_y_scroll()
                    .rounded(px(theme::RADIUS_LG))
                    .border_1()
                    .border_color(theme::c(theme::BORDER))
                    .bg(theme::c(theme::PANEL))
                    .p(px(6.0))
                    .flex()
                    .flex_col()
                    .children(rows),
            )
            .into_any_element()
    }

    fn render_mod_row(&self, rmod: &Mod, selected: bool, cx: &mut Context<Self>) -> AnyElement {
        let id = rmod.id.clone();
        let busy = self.mods_operations.contains_key(&rmod.id);
        let label = if busy {
            self.l10n.text("mods-working")
        } else {
            mod_status_label(rmod, &self.l10n)
        };
        let status_color = if busy {
            theme::accent()
        } else {
            mod_status_color(rmod)
        };
        let updating = rmod.has_update();
        let installed = rmod.is_installed();
        let can_install = !rmod.is_unrecognized() && !installed && rmod.latest_semver().is_some();

        let mut slot = div()
            .w(px(76.0))
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_end()
            .gap(px(2.0));
        if !busy {
            if updating {
                let target_id = rmod.id.clone();
                slot = slot.child(icon_action_button(
                    ElementId::Name(format!("mods-row-update-{}", rmod.id).into()),
                    "arrow-up",
                    theme::YELLOW,
                    self.l10n.text("mods-update"),
                    cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.mods_request_install(target_id.clone(), None, cx);
                    }),
                ));
            } else if can_install {
                let target_id = rmod.id.clone();
                slot = slot.child(icon_action_button(
                    ElementId::Name(format!("mods-row-install-{}", rmod.id).into()),
                    "download",
                    theme::TEXT_DIM,
                    self.l10n.text("mods-install"),
                    cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.mods_request_install(target_id.clone(), None, cx);
                    }),
                ));
            } else if installed && !rmod.is_unrecognized() {
                let target_id = rmod.id.clone();
                slot = slot.child(icon_action_button(
                    ElementId::Name(format!("mods-row-reinstall-{}", rmod.id).into()),
                    "refresh",
                    theme::TEXT_DIM,
                    self.l10n.text("mods-reinstall"),
                    cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.mods_request_install(target_id.clone(), None, cx);
                    }),
                ));
            }
            if installed {
                let target_id = rmod.id.clone();
                slot = slot.child(icon_action_button(
                    ElementId::Name(format!("mods-row-uninstall-{}", rmod.id).into()),
                    "trash",
                    theme::RED,
                    self.l10n.text("mods-uninstall"),
                    cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.request_uninstall_mod(target_id.clone(), cx);
                    }),
                ));
            }
        }

        let authors = rmod
            .authors
            .iter()
            .map(|author| author.name.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        let tags = rmod
            .tags
            .as_ref()
            .map(|tags| tags.iter().take(2).cloned().collect::<Vec<_>>())
            .unwrap_or_default();

        div()
            .id(ElementId::Name(format!("mods-row-{}", rmod.id).into()))
            .flex()
            .items_center()
            .gap(px(12.0))
            .px(px(10.0))
            .py(px(11.0))
            .rounded(px(theme::RADIUS_MD))
            .border_1()
            .border_color(if selected {
                theme::accent_line()
            } else {
                theme::alpha(theme::TEXT, 0.0)
            })
            .bg(if selected {
                theme::c(theme::accent_wash())
            } else {
                theme::c(theme::PANEL)
            })
            .cursor_pointer()
            .when(!selected, |el| el.hover(|s| s.bg(theme::c(theme::HOVER))))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.select_mod(id.clone(), cx);
            }))
            .child(icon_tile(
                if rmod.is_unrecognized() {
                    "alert"
                } else {
                    "package"
                },
                42.0,
                19.0,
                status_color,
                if updating {
                    theme::c(theme::accent_dim())
                } else {
                    theme::c(theme::CARD)
                },
            ))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(3.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .min_w_0()
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(px(theme::FS_BODY + 1.0))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(theme::c(theme::TEXT))
                                    .child(rmod.name.clone()),
                            )
                            .when(rmod.is_deprecated(), |el| {
                                el.child(info_chip(
                                    self.l10n.text("mods-deprecated"),
                                    Some(theme::RED),
                                ))
                            })
                            .child(status_pill(label, status_color)),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_size(px(theme::FS_SMALL))
                            .line_height(px(17.0))
                            .text_color(theme::c(theme::TEXT_MUTED))
                            .child(if rmod.description.trim().is_empty() {
                                self.l10n.text("mods-no-description")
                            } else {
                                rmod.description.clone()
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .min_w_0()
                            .text_size(px(theme::FS_MICRO))
                            .text_color(theme::c(theme::TEXT_FAINT))
                            .child(div().truncate().child(authors))
                            .child(div().child("·"))
                            .child(div().truncate().child(rmod.category.clone()))
                            .when(!tags.is_empty(), |el| {
                                el.child(div().child("·"))
                                    .child(div().truncate().child(tags.join(" · ")))
                            }),
                    ),
            )
            .child(slot)
            .into_any_element()
    }

    fn render_mods_detail(
        &mut self,
        rmod: &Mod,
        width: Option<f32>,
        detail_width: f32,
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
        let _ = detail_width;

        let selected_version = self
            .mods_selected_version
            .as_ref()
            .filter(|version| rmod.versions.contains_key(*version))
            .or_else(|| rmod.latest_semver())
            .cloned();
        let selected_data = selected_version
            .as_ref()
            .and_then(|version| rmod.versions.get(version))
            .cloned();
        let busy = self.mods_operations.get(&rmod.id).copied();
        let installed = rmod.installed_version.clone();
        let status_color = mod_status_color(rmod);
        let status_label = mod_status_label(rmod, &self.l10n);

        let header = div()
            .flex()
            .items_center()
            .justify_between()
            .h(px(theme::COMPACT_HEADER_HEIGHT))
            .px(px(12.0))
            .border_b_1()
            .border_color(theme::c(theme::BORDER))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(round_icon_button(
                        "mods-detail-close",
                        "x",
                        30.0,
                        theme::TEXT_MUTED,
                        cx.listener(|this, _, _, cx| this.close_mod_detail(cx)),
                    ))
                    .child(section_label(self.l10n.text("mods-details"))),
            )
            .child(status_pill(status_label, status_color));

        let mut scroll = div()
            .id("mods-detail-scroll")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .p(px(18.0))
            .flex()
            .flex_col()
            .gap(px(16.0));

        scroll = scroll.child(
            div()
                .flex()
                .items_start()
                .gap(px(12.0))
                .child(icon_tile(
                    if rmod.is_unrecognized() {
                        "alert"
                    } else {
                        "package"
                    },
                    58.0,
                    27.0,
                    status_color,
                    if rmod.has_update() {
                        theme::c(theme::accent_dim())
                    } else {
                        theme::c(theme::CARD)
                    },
                ))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .child(
                            div()
                                .text_size(px(21.0))
                                .line_height(px(26.0))
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(theme::c(theme::TEXT))
                                .child(rmod.name.clone()),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(4.0))
                                .min_w_0()
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .truncate()
                                        .font_family(theme::MONO)
                                        .text_size(px(10.5))
                                        .text_color(theme::c(theme::TEXT_MUTED))
                                        .child(rmod.id.clone()),
                                )
                                .child(round_icon_button(
                                    "mods-copy-id",
                                    "copy",
                                    26.0,
                                    theme::TEXT_MUTED,
                                    {
                                        let id = rmod.id.clone();
                                        move |_, _, app| {
                                            app.write_to_clipboard(ClipboardItem::new_string(
                                                id.clone(),
                                            ));
                                        }
                                    },
                                )),
                        ),
                ),
        );

        if rmod.is_unrecognized() {
            scroll = scroll.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(3.0))
                    .px(px(12.0))
                    .py(px(10.0))
                    .rounded(px(14.0))
                    .bg(theme::c(theme::PANEL_SOFT))
                    .child(
                        div()
                            .text_size(px(theme::FS_SMALL + 0.5))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(theme::c(theme::TEXT))
                            .child(self.l10n.text("mods-unrecognized")),
                    )
                    .child(
                        div()
                            .text_size(px(theme::FS_SMALL))
                            .line_height(px(17.0))
                            .text_color(theme::c(theme::TEXT_MUTED))
                            .child(self.l10n.text("mods-unrecognized-body")),
                    ),
            );
        }

        let mut actions = div().flex().flex_wrap().items_center().gap(px(8.0));
        if busy.is_some() {
            if self
                .mods_progress
                .as_ref()
                .is_some_and(|progress| progress.mod_id == rmod.id)
            {
                if self.mods_cancelling {
                    actions = actions.child(
                        div()
                            .text_size(px(theme::FS_SMALL))
                            .text_color(theme::c(theme::TEXT_MUTED))
                            .child(self.l10n.text("mods-cancelling")),
                    );
                } else {
                    actions = actions.child(pill_button(
                        "mods-cancel",
                        Some("x"),
                        self.l10n.text("mods-cancel"),
                        PillTone::Quiet,
                        cx.listener(|this, _, _, cx| this.cancel_mods_operation(cx)),
                    ));
                }
            }
        } else if let Some(selected_version) = selected_version.as_ref() {
            let is_unrecognized_version = selected_data
                .as_ref()
                .is_some_and(ModVersion::is_unrecognized);
            let action_id = rmod.id.clone();
            let chosen_version = selected_version.clone();
            if let Some(installed_version) = installed.as_ref().filter(|_| !is_unrecognized_version)
            {
                let differs = installed.as_ref() != Some(selected_version);
                if differs {
                    let label = if selected_version < installed_version {
                        self.l10n.text_with(
                            "mods-downgrade-to",
                            &[("version", selected_version.to_string().as_str())],
                        )
                    } else {
                        self.l10n.text_with(
                            "mods-update-to",
                            &[("version", selected_version.to_string().as_str())],
                        )
                    };
                    actions = actions.child(pill_button(
                        "mods-action-primary",
                        Some("download"),
                        label,
                        PillTone::Filled,
                        cx.listener(move |this, _, _, cx| {
                            this.mods_request_install(
                                action_id.clone(),
                                Some(chosen_version.clone()),
                                cx,
                            );
                        }),
                    ));
                } else {
                    let chosen = chosen_version.clone();
                    let id = action_id.clone();
                    actions = actions.child(pill_button(
                        "mods-action-reinstall",
                        Some("refresh"),
                        self.l10n.text("mods-reinstall"),
                        PillTone::Quiet,
                        cx.listener(move |this, _, _, cx| {
                            this.mods_request_install(id.clone(), Some(chosen.clone()), cx);
                        }),
                    ));
                }
            } else if installed.is_none() && !is_unrecognized_version {
                actions = actions.child(pill_button(
                    "mods-action-install",
                    Some("download"),
                    self.l10n.text("mods-install"),
                    PillTone::Filled,
                    cx.listener(move |this, _, _, cx| {
                        this.mods_request_install(
                            action_id.clone(),
                            Some(chosen_version.clone()),
                            cx,
                        );
                    }),
                ));
            }
            if installed.is_some() {
                let id = rmod.id.clone();
                actions = actions.child(pill_button(
                    "mods-action-uninstall",
                    Some("trash"),
                    self.l10n.text("mods-uninstall"),
                    PillTone::Danger,
                    cx.listener(move |this, _, _, cx| {
                        this.request_uninstall_mod(id.clone(), cx);
                    }),
                ));
            }
        }
        let has_actions = busy.is_some()
            || selected_version.as_ref().is_some_and(|_| {
                let is_unrecognized = selected_data
                    .as_ref()
                    .is_some_and(ModVersion::is_unrecognized);
                installed.is_some() || !is_unrecognized
            });
        if has_actions {
            scroll = scroll.child(actions);
        }

        if let Some(progress) = self
            .mods_progress
            .as_ref()
            .filter(|progress| progress.mod_id == rmod.id)
        {
            scroll = scroll.child(progress_view(progress, &self.l10n));
        }

        if rmod.versions.is_empty() {
            scroll = scroll.child(
                div()
                    .text_size(px(theme::FS_SMALL))
                    .text_color(theme::c(theme::TEXT_MUTED))
                    .child(self.l10n.text("mods-no-version")),
            );
        } else {
            let mut chips = div().flex().flex_wrap().gap(px(6.0));
            for (version, _) in rmod.versions.iter().rev() {
                let active = selected_version.as_ref() == Some(version);
                let is_installed = rmod.installed_version.as_ref() == Some(version);
                let chosen = version.clone();
                let label = if *version == unknown_version() {
                    self.l10n.text("mods-unknown-version")
                } else {
                    version.to_string()
                };
                chips = chips.child(version_chip(
                    ElementId::Name(format!("mods-version-{}-{}", rmod.id, version).into()),
                    label,
                    active,
                    is_installed,
                    cx.listener(move |this, _, _, cx| {
                        this.select_mod_version(chosen.clone(), cx);
                    }),
                ));
            }
            scroll = scroll.child(section_block(
                self.l10n.text("mods-version"),
                chips.into_any_element(),
            ));
        }

        let mut chips = div().flex().flex_wrap().gap(px(6.0));
        chips = chips.child(info_chip(rmod.category.clone(), Some(theme::accent())));
        if rmod.is_deprecated() {
            chips = chips.child(info_chip(
                self.l10n.text("mods-deprecated"),
                Some(theme::RED),
            ));
        }
        for flag in rmod.flags.clone().unwrap_or_default() {
            if flag != "deprecated" {
                chips = chips.child(info_chip(flag, None));
            }
        }
        if let Some(platforms) = rmod.platforms.as_ref() {
            for platform in platforms {
                chips = chips.child(info_chip(platform.clone(), None));
            }
        } else {
            chips = chips.child(info_chip(self.l10n.text("mods-all-platforms"), None));
        }
        for tag_text in rmod.tags.clone().unwrap_or_default() {
            chips = chips.child(info_chip(tag_text, None));
        }
        scroll = scroll.child(chips);

        scroll = scroll.child(section_block(
            self.l10n.text("mods-description"),
            if rmod.description.trim().is_empty() {
                div()
                    .text_size(px(theme::FS_SMALL))
                    .text_color(theme::c(theme::TEXT_MUTED))
                    .child(self.l10n.text("mods-no-description"))
                    .into_any_element()
            } else {
                rtf_label(
                    &rmod.description,
                    RtfOptions::new(theme::FS_SMALL, 19.0, theme::TEXT_DIM).message(),
                )
            },
        ));

        if !rmod.authors.is_empty() {
            let mut authors = div()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(section_label(self.l10n.text("mods-authors")));
            for author in &rmod.authors {
                let mut row = div()
                    .flex()
                    .items_center()
                    .gap(px(9.0))
                    .px(px(10.0))
                    .py(px(7.0))
                    .rounded(px(12.0))
                    .bg(theme::c(theme::PANEL_SOFT))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_center()
                            .size(px(28.0))
                            .rounded_full()
                            .bg(theme::c(theme::CARD))
                            .text_size(px(11.0))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(theme::c(theme::TEXT_DIM))
                            .child(author.name.chars().next().unwrap_or('?').to_string()),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(px(theme::FS_SMALL + 0.2))
                            .text_color(theme::c(theme::TEXT))
                            .child(author.name.clone()),
                    );
                if let Some(url) = author.url.clone() {
                    row = row.child(round_icon_button(
                        ElementId::Name(format!("mods-author-link-{}", author.name).into()),
                        "external",
                        28.0,
                        theme::TEXT_MUTED,
                        move |_, _, _| {
                            let _ = open::that(&url);
                        },
                    ));
                }
                if let Some(url) = author.support.clone() {
                    row = row.child(round_icon_button(
                        ElementId::Name(format!("mods-author-support-{}", author.name).into()),
                        "link",
                        28.0,
                        theme::TEXT_MUTED,
                        move |_, _, _| {
                            let _ = open::that(&url);
                        },
                    ));
                }
                authors = authors.child(row);
            }
            scroll = scroll.child(authors);
        }

        let mut links = div().flex().flex_wrap().gap(px(6.0));
        let mut has_links = false;
        if let Some(url) = rmod.website.clone() {
            links = links.child(pill_button(
                "mods-website",
                Some("external"),
                self.l10n.text("mods-website"),
                PillTone::Quiet,
                move |_, _, _| {
                    let _ = open::that(&url);
                },
            ));
            has_links = true;
        }
        if let Some(url) = rmod.source_location.clone() {
            links = links.child(pill_button(
                "mods-source",
                Some("external"),
                self.l10n.text("mods-source"),
                PillTone::Quiet,
                move |_, _, _| {
                    let _ = open::that(&url);
                },
            ));
            has_links = true;
        }
        if let Some(url) = selected_data
            .as_ref()
            .and_then(|data| data.release_url.clone())
        {
            links = links.child(pill_button(
                "mods-release",
                Some("external"),
                self.l10n.text("mods-release"),
                PillTone::Quiet,
                move |_, _, _| {
                    let _ = open::that(&url);
                },
            ));
            has_links = true;
        }
        if has_links {
            scroll = scroll.child(section_block(
                self.l10n.text("mods-links"),
                links.into_any_element(),
            ));
        }

        if let Some(version_data) = selected_data.as_ref() {
            let mut artifacts = div()
                .flex()
                .flex_col()
                .gap(px(7.0))
                .child(section_label(self.l10n.text("mods-artifacts")));
            if version_data.artifacts.is_empty() {
                artifacts = artifacts.child(
                    div()
                        .text_size(px(theme::FS_SMALL))
                        .text_color(theme::c(theme::TEXT_MUTED))
                        .child(self.l10n.text("mods-no-artifacts")),
                );
            }
            for (index, artifact) in version_data.artifacts.iter().enumerate() {
                artifacts = artifacts.child(self.render_mod_artifact(rmod, artifact, index));
            }
            scroll = scroll.child(artifacts);

            if !version_data.dependencies.is_empty() {
                scroll = scroll.child(dependency_block(
                    &self.mods_map,
                    self.l10n.text("mods-dependencies"),
                    &version_data.dependencies,
                    false,
                ));
            }
            if !version_data.conflicts.is_empty() {
                scroll = scroll.child(dependency_block(
                    &self.mods_map,
                    self.l10n.text("mods-conflicts"),
                    &version_data.conflicts,
                    true,
                ));
            }
            if let Some(changelog) = version_data
                .changelog
                .as_deref()
                .filter(|text| !text.trim().is_empty())
            {
                scroll = scroll.child(section_block(
                    self.l10n.text("mods-changelog"),
                    div()
                        .px(px(11.0))
                        .py(px(9.0))
                        .rounded(px(14.0))
                        .bg(theme::c(theme::PANEL_SOFT))
                        .child(rtf_label(
                            changelog,
                            RtfOptions::new(theme::FS_SMALL, 19.0, theme::TEXT_DIM).message(),
                        ))
                        .into_any_element(),
                ));
            }
        }

        panel.child(header).child(scroll).into_any_element()
    }

    fn render_mod_artifact(&self, rmod: &Mod, artifact: &ModArtifact, index: usize) -> AnyElement {
        let filename = artifact
            .usable_filename()
            .unwrap_or_else(|_| self.l10n.text("mods-unknown-version"));
        let destination = artifact
            .install_location
            .clone()
            .unwrap_or_else(|| "/rml_mods".into());
        let url = artifact.url.clone();
        let checksum = artifact.sha256.to_lowercase();
        let pretty_checksum = if checksum.len() > 22 {
            format!("{}…{}", &checksum[..12], &checksum[checksum.len() - 6..])
        } else {
            checksum.clone()
        };
        let copy_id = format!("mods-copy-sha-{}-{index}", rmod.id);
        div()
            .flex()
            .flex_col()
            .gap(px(6.0))
            .p(px(11.0))
            .rounded(px(14.0))
            .bg(theme::c(theme::PANEL_SOFT))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(icon_tile(
                        "file",
                        30.0,
                        14.0,
                        theme::TEXT_DIM,
                        theme::c(theme::CARD),
                    ))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(px(theme::FS_SMALL + 0.4))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(theme::c(theme::TEXT))
                            .child(filename),
                    )
                    .child(info_chip(destination, None)),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(5.0))
                    .min_w_0()
                    .child(icon("link", 11.0, theme::c(theme::TEXT_FAINT)))
                    .child(
                        div()
                            .id(ElementId::Name(format!("mods-artifact-url-{index}").into()))
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .cursor_pointer()
                            .text_size(px(theme::FS_MICRO))
                            .text_color(theme::c(theme::TEXT_MUTED))
                            .hover(|s| s.text_color(theme::c(theme::accent())))
                            .on_click(move |_, _, _| {
                                let _ = open::that(&url);
                            })
                            .child(artifact.url.clone()),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .font_family(theme::MONO)
                            .text_size(px(10.0))
                            .text_color(theme::c(theme::TEXT_FAINT))
                            .child(pretty_checksum),
                    )
                    .child(round_icon_button(
                        ElementId::Name(copy_id.into()),
                        "copy",
                        26.0,
                        theme::TEXT_MUTED,
                        move |_, _, app| {
                            app.write_to_clipboard(ClipboardItem::new_string(checksum.clone()));
                        },
                    )),
            )
            .into_any_element()
    }

    pub(crate) fn render_uninstall_mod_dialog(
        &mut self,
        mod_id: &str,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let name = self
            .mods_map
            .get(mod_id)
            .map(|rmod| rmod.name.clone())
            .unwrap_or_else(|| mod_id.to_owned());
        let version = self
            .mods_map
            .get(mod_id)
            .and_then(|rmod| rmod.installed_version.as_ref())
            .map(ToString::to_string)
            .unwrap_or_else(|| "?".into());
        let body = self.l10n.text_with(
            "mods-uninstall-confirm-body",
            &[("name", name.as_str()), ("version", version.as_str())],
        );
        let id = mod_id.to_owned();
        crate::views::dialog_panel(
            self.l10n.text("mods-uninstall-confirm-title"),
            div()
                .text_size(px(12.5))
                .line_height(px(19.0))
                .text_color(theme::c(theme::TEXT_DIM))
                .child(body)
                .into_any_element(),
            div()
                .flex()
                .justify_end()
                .gap(px(8.0))
                .child(pill_button(
                    "dialog-cancel-uninstall-mod",
                    None,
                    self.l10n.text("common-cancel"),
                    PillTone::Quiet,
                    cx.listener(|this, _, _, cx| {
                        this.dialog = Dialog::None;
                        cx.notify();
                    }),
                ))
                .child(pill_button(
                    "dialog-confirm-uninstall-mod",
                    Some("trash"),
                    self.l10n.text("mods-uninstall"),
                    PillTone::Danger,
                    cx.listener(move |this, _, _, cx| {
                        this.confirm_uninstall_mod(id.clone(), cx);
                    }),
                ))
                .into_any_element(),
            cx,
        )
    }
}
// ---------------------------------------------------------------- actions

impl Root {
    pub(crate) fn on_mods_event(&mut self, event: ModsEvent, cx: &mut Context<Self>) {
        match event {
            ModsEvent::Loaded { seq, result } => {
                if seq != self.mods_seq {
                    return;
                }
                self.mods_loading = false;
                match result {
                    Ok(loaded) => {
                        self.mods_map = loaded.mods;
                        self.mods_error = None;
                        self.mods_loaded = true;
                        self.drop_stale_mod_selection();
                        if !self.demo
                            && !self.prefs.mods_auto_discovered
                            && !self.mods_discovering
                            && self.mods_effective_path().is_some_and(|path| path.is_dir())
                        {
                            self.prefs.mods_auto_discovered = true;
                            self.prefs.save();
                            self.discover_mods(cx);
                        }
                    }
                    Err(error) => {
                        tracing::warn!(%error, "mod index request failed");
                        self.mods_error = Some(error);
                        self.mods_loaded = true;
                    }
                }
                cx.notify();
            }
            ModsEvent::Discovered { seq, result } => {
                if seq != self.mods_discover_seq {
                    return;
                }
                self.mods_discovering = false;
                match result {
                    Ok(discovered) => {
                        let count = discovered.len().to_string();
                        self.notify_info(
                            self.l10n
                                .text_with("mods-discovered", &[("count", count.as_str())]),
                        );
                        self.reload_mods(cx, false);
                    }
                    Err(error) => {
                        tracing::warn!(%error, "mod discovery failed");
                        self.notify_error(
                            self.l10n
                                .text_with("mods-discover-failed", &[("error", error.as_str())]),
                        );
                    }
                }
                cx.notify();
            }
            ModsEvent::FolderChanged => {
                self.sync_mods_folder(cx);
            }
            ModsEvent::Synced { seq, result } => {
                if seq != self.mods_sync_seq {
                    return;
                }
                self.mods_syncing = false;
                match result {
                    Ok(loaded) => {
                        self.mods_map = loaded.mods;
                        self.mods_loaded = true;
                        self.mods_error = None;
                        self.drop_stale_mod_selection();
                        self.mods
                            .watch_folder(self.mods_effective_path(), self.demo);
                    }
                    Err(error) => {
                        tracing::warn!(%error, "mod folder sync failed");
                    }
                }
                cx.notify();
            }
            ModsEvent::Progress {
                mod_id,
                name,
                version,
                progress,
            } => {
                self.mods_progress = Some(ModProgressView {
                    mod_id,
                    name,
                    version,
                    progress,
                });
                cx.notify();
            }
            ModsEvent::Finished {
                mod_id,
                name,
                action,
                version,
                result,
            } => {
                self.mods_operations.remove(&mod_id);
                self.mods_cancelling = false;
                if self
                    .mods_progress
                    .as_ref()
                    .is_some_and(|progress| progress.mod_id == mod_id)
                {
                    self.mods_progress = None;
                }
                let success = result.is_ok();
                match &result {
                    Ok(()) => {
                        let key = match action {
                            ModAction::Install => "mods-installed-done",
                            ModAction::Update => "mods-updated-done",
                            ModAction::Uninstall => "mods-uninstalled-done",
                        };
                        let mut args = vec![("name", name.as_str())];
                        let version_owned = version.clone().unwrap_or_default();
                        if !version_owned.is_empty() {
                            args.push(("version", version_owned.as_str()));
                        }
                        self.notify_info(self.l10n.text_with(key, &args));
                    }
                    Err(error) if error == "operation cancelled" => {
                        self.notify_info(self.l10n.text("mods-cancelled"));
                    }
                    Err(error) => {
                        let action_label = self.l10n.text(match action {
                            ModAction::Install => "mods-action-install",
                            ModAction::Update => "mods-action-update",
                            ModAction::Uninstall => "mods-action-uninstall",
                        });
                        self.notify_error(self.l10n.text_with(
                            "mods-op-failed",
                            &[
                                ("action", action_label.as_str()),
                                ("name", name.as_str()),
                                ("error", error.as_str()),
                            ],
                        ));
                    }
                }
                if self.mods_batch_updating {
                    let _ = success;
                    self.mods_batch_done += 1;
                    if self.mods_batch_done >= self.mods_batch_total {
                        self.mods_batch_updating = false;
                        self.mods_batch_total = 0;
                        self.mods_batch_done = 0;
                        self.reload_mods(cx, false);
                    }
                } else if success {
                    self.reload_mods(cx, false);
                }
                cx.notify();
            }
        }
    }

    pub(crate) fn load_demo_mods(&mut self, cx: &mut Context<Self>) {
        self.mods.watch_folder(None, true);
        self.mods_map = crate::mods::demo_mods();
        self.mods_loaded = true;
        self.mods_loading = false;
        self.mods_error = None;
        cx.notify();
    }

    pub(crate) fn reload_mods(&mut self, cx: &mut Context<Self>, bypass_cache: bool) {
        if self.demo {
            self.load_demo_mods(cx);
            return;
        }
        self.mods_seq = self.mods_seq.wrapping_add(1);
        let seq = self.mods_seq;
        self.mods_loading = true;
        self.mods_error = None;
        let base = self.mods_base_dest();
        self.mods.watch_folder(base.clone(), self.demo);
        let manifest = self.mods_manifest_url();
        self.mods.load_all(base, manifest, bypass_cache, seq);
        cx.notify();
    }

    fn drop_stale_mod_selection(&mut self) {
        if let Some(selected) = self.mods_selected.clone()
            && !self.mods_map.contains_key(&selected)
        {
            self.mods_selected = None;
            self.mods_selected_version = None;
            return;
        }
        if let (Some(selected), Some(version)) = (
            self.mods_selected.as_deref(),
            self.mods_selected_version.as_ref(),
        ) {
            let version_valid = self
                .mods_map
                .get(selected)
                .is_some_and(|rmod| rmod.versions.contains_key(version));
            if !version_valid {
                self.mods_selected_version = None;
            }
        }
    }

    fn sync_mods_folder(&mut self, cx: &mut Context<Self>) {
        if self.demo
            || self.mods_syncing
            || self.mods_loading
            || self.mods_discovering
            || !self.mods_operations.is_empty()
        {
            return;
        }
        let Some(base) = self.mods_effective_path().filter(|path| path.is_dir()) else {
            return;
        };
        self.mods_syncing = true;
        self.mods_sync_seq = self.mods_sync_seq.wrapping_add(1);
        let seq = self.mods_sync_seq;
        let manifest = self.mods_manifest_url();
        self.mods.sync(Some(base), manifest, seq);
        cx.notify();
    }

    pub(crate) fn discover_mods(&mut self, cx: &mut Context<Self>) {
        if self.demo {
            self.notify_info(self.l10n.text("mods-demo-readonly"));
            cx.notify();
            return;
        }
        if self.mods_discovering {
            return;
        }
        let Some(base) = self.mods_effective_path().filter(|path| path.is_dir()) else {
            self.notify_error(self.l10n.text("mods-path-missing"));
            cx.notify();
            return;
        };
        self.mods_discovering = true;
        self.mods_discover_seq = self.mods_discover_seq.wrapping_add(1);
        let seq = self.mods_discover_seq;
        let manifest = self.mods_manifest_url();
        self.mods.discover(Some(base), manifest, seq);
        cx.notify();
    }

    pub(crate) fn update_all_mods(&mut self, cx: &mut Context<Self>) {
        if self.demo {
            self.notify_info(self.l10n.text("mods-demo-readonly"));
            cx.notify();
            return;
        }
        if self.mods_batch_updating {
            return;
        }
        let Some(base) = self.mods_effective_path().filter(|path| path.is_dir()) else {
            self.notify_error(self.l10n.text("mods-path-missing"));
            cx.notify();
            return;
        };
        let manifest = self.mods_manifest_url();
        let outdated: Vec<Mod> = self
            .mods_map
            .values()
            .filter(|rmod| rmod.has_update() && !self.mods_operations.contains_key(&rmod.id))
            .cloned()
            .collect();
        if outdated.is_empty() {
            return;
        }
        self.mods_batch_total = outdated.len();
        self.mods_batch_done = 0;
        self.mods_batch_updating = true;
        for rmod in outdated {
            let Some(version) = rmod.latest_semver().cloned() else {
                continue;
            };
            if self.mods_operations.contains_key(&rmod.id) {
                continue;
            }
            self.mods_operations
                .insert(rmod.id.clone(), ModAction::Update);
            self.mods
                .update(Some(base.clone()), manifest.clone(), rmod, version);
        }
        cx.notify();
    }

    pub(crate) fn mods_request_install(
        &mut self,
        mod_id: impl AsRef<str>,
        version: Option<Version>,
        cx: &mut Context<Self>,
    ) {
        if self.demo {
            self.notify_info(self.l10n.text("mods-demo-readonly"));
            cx.notify();
            return;
        }
        let mod_id = mod_id.as_ref();
        let Some(rmod) = self.mods_map.get(mod_id).cloned() else {
            self.notify_error(self.l10n.text("mods-not-found"));
            cx.notify();
            return;
        };
        if rmod.is_unrecognized() {
            self.notify_error(self.l10n.text("mods-unrecognized"));
            cx.notify();
            return;
        }
        let Some(base) = self.mods_effective_path().filter(|path| path.is_dir()) else {
            self.notify_error(self.l10n.text("mods-path-missing"));
            cx.notify();
            return;
        };
        if self.mods_operations.contains_key(&rmod.id) {
            self.notify_info(self.l10n.text("mods-busy"));
            cx.notify();
            return;
        }
        let target = version
            .filter(|version| rmod.versions.contains_key(version))
            .or_else(|| rmod.latest_semver().cloned());
        let Some(target) = target else {
            self.notify_error(self.l10n.text("mods-no-version"));
            cx.notify();
            return;
        };
        let action = match rmod.installed_version.as_ref() {
            Some(installed) if installed == &target => ModAction::Install,
            Some(_) => ModAction::Update,
            None => ModAction::Install,
        };
        self.mods_operations.insert(rmod.id.clone(), action);
        self.mods_progress = None;
        self.mods_cancelling = false;
        let manifest = self.mods_manifest_url();
        match action {
            ModAction::Install => self.mods.install(Some(base), manifest, rmod, target),
            ModAction::Update => self.mods.update(Some(base), manifest, rmod, target),
            ModAction::Uninstall => unreachable!(),
        }
        cx.notify();
    }

    fn request_uninstall_mod(&mut self, mod_id: String, cx: &mut Context<Self>) {
        if self.demo {
            self.notify_info(self.l10n.text("mods-demo-readonly"));
            cx.notify();
            return;
        }
        if self.mods_operations.contains_key(&mod_id) {
            self.notify_info(self.l10n.text("mods-busy"));
            cx.notify();
            return;
        }
        self.dialog = Dialog::UninstallMod { mod_id };
        cx.notify();
    }

    fn confirm_uninstall_mod(&mut self, mod_id: String, cx: &mut Context<Self>) {
        self.dialog = Dialog::None;
        let Some(rmod) = self.mods_map.get(&mod_id).cloned() else {
            cx.notify();
            return;
        };
        let Some(base) = self.mods_effective_path().filter(|path| path.is_dir()) else {
            self.notify_error(self.l10n.text("mods-path-missing"));
            cx.notify();
            return;
        };
        if self.mods_operations.contains_key(&rmod.id) {
            self.notify_info(self.l10n.text("mods-busy"));
            cx.notify();
            return;
        }
        self.mods_operations
            .insert(rmod.id.clone(), ModAction::Uninstall);
        self.mods_progress = None;
        self.mods_cancelling = false;
        let manifest = self.mods_manifest_url();
        self.mods.uninstall(Some(base), manifest, rmod);
        cx.notify();
    }

    pub(crate) fn cancel_mods_operation(&mut self, cx: &mut Context<Self>) {
        if self.mods_cancelling {
            return;
        }
        self.mods_cancelling = true;
        self.mods.cancel();
        cx.notify();
    }

    fn select_mod(&mut self, id: String, cx: &mut Context<Self>) {
        if self.mods_selected.as_deref() != Some(id.as_str()) {
            self.mods_selected_version = None;
        }
        self.mods_selected = Some(id);
        cx.notify();
    }

    fn close_mod_detail(&mut self, cx: &mut Context<Self>) {
        self.mods_selected = None;
        self.mods_selected_version = None;
        cx.notify();
    }

    fn select_mod_version(&mut self, version: Version, cx: &mut Context<Self>) {
        self.mods_selected_version = Some(version);
        cx.notify();
    }

    fn set_mods_filter(&mut self, filter: ModsFilter, cx: &mut Context<Self>) {
        self.mods_filter = filter;
        cx.notify();
    }

    fn set_mods_category(&mut self, category: Option<String>, cx: &mut Context<Self>) {
        self.mods_category = category;
        cx.notify();
    }

    fn toggle_mods_deprecated(&mut self, cx: &mut Context<Self>) {
        self.prefs.mods_show_deprecated = !self.prefs.mods_show_deprecated;
        self.prefs.save();
        cx.notify();
    }

    pub(crate) fn mods_effective_path(&self) -> Option<PathBuf> {
        if let Some(path) = self
            .prefs
            .mods_path
            .as_deref()
            .map(str::trim)
            .filter(|path| !path.is_empty())
        {
            return Some(PathBuf::from(path));
        }
        self.game.game_dir.clone()
    }

    pub(crate) fn rml_installed(&self) -> bool {
        if let Some(base) = self.mods_effective_path() {
            if base
                .join("Libraries")
                .join("ResoniteModLoader.dll")
                .is_file()
            {
                return true;
            }
        }
        self.mods_map
            .get(RML_MOD_ID)
            .is_some_and(|rmod| rmod.is_installed())
    }

    pub(crate) fn rml_launch_enabled(&self) -> bool {
        self.prefs
            .mods_rml_launch
            .unwrap_or_else(|| self.rml_installed())
    }

    pub(crate) fn mods_base_dest(&self) -> Option<PathBuf> {
        self.mods_effective_path()
    }

    pub(crate) fn mods_manifest_url(&self) -> Option<String> {
        self.prefs
            .mods_manifest_url
            .as_deref()
            .map(str::trim)
            .filter(|url| !url.is_empty())
            .map(str::to_owned)
    }

    pub(crate) fn save_mods_manifest(&mut self, cx: &mut Context<Self>) {
        let raw = self.mods_manifest_input.read(cx).text().trim().to_string();
        if raw.is_empty() {
            self.prefs.mods_manifest_url = None;
            self.prefs.save();
            self.mods_loaded = false;
            self.notify_info(self.l10n.text("mods-manifest-reset-done"));
            if self.page == Page::Mods {
                self.reload_mods(cx, false);
            }
            cx.notify();
            return;
        }
        let parsed = reqwest::Url::parse(&raw);
        let valid = parsed
            .as_ref()
            .is_ok_and(|url| matches!(url.scheme(), "http" | "https"));
        if !valid {
            self.notify_error(self.l10n.text("mods-manifest-invalid"));
            cx.notify();
            return;
        }
        self.prefs.mods_manifest_url = Some(raw);
        self.prefs.save();
        self.mods_loaded = false;
        self.notify_info(self.l10n.text("mods-manifest-saved"));
        if self.page == Page::Mods {
            self.reload_mods(cx, false);
        }
        cx.notify();
    }

    pub(crate) fn pick_mods_folder(&mut self, cx: &mut Context<Self>) {
        let tx = self.ui_tx.clone();
        std::thread::spawn(move || {
            let path = rfd::FileDialog::new()
                .set_title("Select Resonite folder")
                .pick_folder();
            let _ = tx.send_blocking(UiEvent::ModsPathPicked(path));
        });
        cx.notify();
    }

    pub(crate) fn detect_mods_path(&mut self, cx: &mut Context<Self>) {
        let previous = self.prefs.mods_path.clone();
        self.game.refresh();
        if let Some(path) = self.game.game_dir.clone() {
            self.prefs.mods_path = None;
            self.prefs.mods_auto_discovered = false;
            self.prefs.save();
            self.notify_info(self.l10n.text_with(
                "mods-path-detected",
                &[("path", path.display().to_string().as_str())],
            ));
            self.mods_loaded = false;
            if self.page == Page::Mods {
                self.reload_mods(cx, false);
            }
        } else {
            self.prefs.mods_path = previous;
            self.notify_error(self.l10n.text("mods-path-not-detected"));
        }
        cx.notify();
    }

    pub(crate) fn clear_mods_path_override(&mut self, cx: &mut Context<Self>) {
        self.prefs.mods_path = None;
        self.prefs.mods_auto_discovered = false;
        self.prefs.save();
        self.mods_loaded = false;
        if self.page == Page::Mods {
            self.reload_mods(cx, false);
        }
        cx.notify();
    }

    pub(crate) fn open_mods_folder(&mut self, child: Option<&str>, cx: &mut Context<Self>) {
        let Some(base) = self.mods_effective_path().filter(|path| path.is_dir()) else {
            self.notify_error(self.l10n.text("mods-path-missing"));
            cx.notify();
            return;
        };
        let path = child.map(|child| base.join(child)).unwrap_or(base);
        if child.is_some() {
            let _ = std::fs::create_dir_all(&path);
            self.mods
                .watch_folder(self.mods_effective_path(), self.demo);
        }
        let _ = open::that(path);
    }

    fn mods_filtered(&self) -> Vec<Mod> {
        let query = self.mods_query.trim().to_lowercase();
        let mut mods: Vec<Mod> = self
            .mods_map
            .values()
            .filter(|rmod| {
                if !self.prefs.mods_show_deprecated && rmod.is_deprecated() && !rmod.is_installed()
                {
                    return false;
                }
                match self.mods_filter {
                    ModsFilter::All => true,
                    ModsFilter::Installed => rmod.is_installed(),
                    ModsFilter::Updates => rmod.has_update(),
                }
            })
            .filter(|rmod| {
                self.mods_category
                    .as_deref()
                    .is_none_or(|category| rmod.category == category)
            })
            .filter(|rmod| mod_matches_query(rmod, &query))
            .cloned()
            .collect();
        mods.sort_by(|a, b| {
            let rank = |rmod: &Mod| {
                if rmod.has_update() {
                    0
                } else if rmod.is_installed() {
                    1
                } else {
                    2
                }
            };
            rank(a)
                .cmp(&rank(b))
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
        mods
    }
}

fn mod_matches_query(rmod: &Mod, query: &str) -> bool {
    if query.is_empty() {
        return true;
    }
    [
        rmod.id.as_str(),
        rmod.name.as_str(),
        rmod.description.as_str(),
        rmod.category.as_str(),
    ]
    .iter()
    .any(|value| value.to_lowercase().contains(query))
        || rmod
            .authors
            .iter()
            .any(|author| author.name.to_lowercase().contains(query))
        || rmod
            .tags
            .as_ref()
            .is_some_and(|tags| tags.iter().any(|tag| tag.to_lowercase().contains(query)))
}

struct PrereqIssue {
    mod_id: &'static str,
    label_key: &'static str,
    state: PrereqState,
    latest: Version,
}

// ---------------------------------------------------------------- helpers

fn notice_wrapper(inner: impl IntoElement) -> AnyElement {
    div()
        .flex_shrink_0()
        .px(px(18.0))
        .pt(px(12.0))
        .child(inner)
        .into_any_element()
}

fn icon_tile(
    icon_name: &'static str,
    size: f32,
    icon_size: f32,
    color: u32,
    bg: Rgba,
) -> AnyElement {
    div()
        .flex()
        .items_center()
        .justify_center()
        .size(px(size))
        .flex_shrink_0()
        .rounded(px(size * 0.34))
        .bg(bg)
        .child(icon(icon_name, icon_size, theme::c(color)))
        .into_any_element()
}

fn round_icon_button(
    id: impl Into<ElementId>,
    icon_name: &'static str,
    size: f32,
    color: u32,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .size(px(size))
        .flex_shrink_0()
        .rounded_full()
        .cursor_pointer()
        .text_color(theme::c(color))
        .hover(|s| s.bg(theme::c(theme::HOVER)))
        .on_click(on_click)
        .child(icon(icon_name, size * 0.46, theme::c(color)))
}

fn group_icon_button(
    id: impl Into<ElementId>,
    icon_name: &'static str,
    color: u32,
    active: bool,
    tooltip: String,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let tooltip: SharedString = tooltip.into();
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .size(px(34.0))
        .rounded_full()
        .flex_shrink_0()
        .cursor_pointer()
        .when(active, |el| el.bg(theme::alpha(theme::accent(), 0.14)))
        .when(!active, |el| {
            el.hover(|s| s.bg(theme::alpha(theme::TEXT, 0.07)))
        })
        .tooltip(move |_window, cx| {
            cx.new(|_| TextTooltip {
                text: tooltip.clone(),
            })
            .into()
        })
        .on_click(on_click)
        .child(icon(icon_name, 15.0, theme::c(color)))
}

fn group_divider() -> impl IntoElement {
    div()
        .w(px(1.0))
        .h(px(16.0))
        .flex_shrink_0()
        .bg(theme::c(theme::BORDER))
}

fn mod_status_label(rmod: &Mod, l10n: &crate::i18n::Localizer) -> String {
    if rmod.is_unrecognized() {
        return l10n.text("mods-unrecognized-status");
    }
    if let Some(installed) = rmod.installed_version.as_ref() {
        if let Some(latest) = rmod.latest_semver()
            && rmod.has_update()
        {
            return format!("v{installed} → v{latest}");
        }
        return format!("v{installed}");
    }
    rmod.latest_semver()
        .map(ToString::to_string)
        .unwrap_or_else(|| "—".into())
}

fn mod_status_color(rmod: &Mod) -> u32 {
    if rmod.is_unrecognized() {
        theme::HERO_CYAN
    } else if rmod.has_update() {
        theme::HERO_YELLOW
    } else if rmod.is_installed() {
        theme::HERO_GREEN
    } else {
        theme::TEXT_MUTED
    }
}

fn status_pill(label: String, color: u32) -> AnyElement {
    div()
        .flex()
        .flex_shrink_0()
        .items_center()
        .gap(px(5.0))
        .h(px(24.0))
        .px(px(9.0))
        .rounded_full()
        .bg(theme::alpha(color, 0.10))
        .border_1()
        .border_color(theme::alpha(color, 0.24))
        .text_size(px(theme::FS_MICRO))
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .text_color(theme::c(color))
        .child(div().size(px(5.0)).rounded_full().bg(theme::c(color)))
        .child(label)
        .into_any_element()
}

fn info_chip(label: impl Into<SharedString>, color: Option<u32>) -> AnyElement {
    let label: SharedString = label.into();
    let mut chip = div()
        .flex()
        .items_center()
        .h(px(24.0))
        .px(px(9.0))
        .rounded(px(9.0))
        .border_1()
        .text_size(px(theme::FS_MICRO + 0.3))
        .font_weight(gpui::FontWeight::MEDIUM);
    chip = if let Some(color) = color {
        chip.bg(theme::alpha(color, 0.10))
            .border_color(theme::alpha(color, 0.22))
            .text_color(theme::c(color))
    } else {
        chip.bg(theme::c(theme::PANEL_SOFT))
            .border_color(theme::c(theme::BORDER))
            .text_color(theme::c(theme::TEXT_DIM))
    };
    chip.child(label).into_any_element()
}

fn version_chip(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    active: bool,
    installed: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let label: SharedString = label.into();
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(5.0))
        .h(px(30.0))
        .px(px(11.0))
        .rounded_full()
        .border_1()
        .cursor_pointer()
        .text_size(px(theme::FS_SMALL - 0.2))
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .when(active, |el| {
            el.bg(theme::c(theme::accent_dim()))
                .border_color(theme::accent_line())
                .text_color(theme::c(theme::accent()))
        })
        .when(!active, |el| {
            el.bg(theme::c(theme::PANEL_SOFT))
                .border_color(theme::c(theme::BORDER))
                .text_color(theme::c(theme::TEXT_DIM))
                .hover(|s| s.bg(theme::c(theme::HOVER)))
        })
        .on_click(on_click)
        .when(installed, |el| {
            el.child(icon("check", 11.0, theme::c(theme::GREEN)))
        })
        .child(label)
        .into_any_element()
}

fn filter_section(title: String) -> AnyElement {
    div()
        .px(px(16.0))
        .pt(px(20.0))
        .pb(px(6.0))
        .child(section_label(title))
        .into_any_element()
}

fn filter_row(
    id: impl Into<ElementId>,
    icon_name: &'static str,
    label: String,
    trailing: Option<String>,
    selected: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(9.0))
        .h(px(36.0))
        .mx(px(8.0))
        .px(px(8.0))
        .rounded_full()
        .cursor_pointer()
        .when(selected, |el| el.bg(theme::c(theme::accent_wash())))
        .when(!selected, |el| el.hover(|s| s.bg(theme::c(theme::HOVER))))
        .on_click(on_click)
        .child(icon(
            icon_name,
            15.0,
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
                .text_size(px(theme::FS_SMALL + 0.2))
                .text_color(if selected {
                    theme::c(theme::TEXT)
                } else {
                    theme::c(theme::TEXT_DIM)
                })
                .child(label),
        )
        .when_some(trailing, |el, trailing| {
            el.child(
                div()
                    .text_size(px(theme::FS_MICRO))
                    .text_color(if selected {
                        theme::c(theme::accent())
                    } else {
                        theme::c(theme::TEXT_FAINT)
                    })
                    .child(trailing),
            )
        })
        .into_any_element()
}

fn toggle_row(
    id: impl Into<ElementId>,
    label: String,
    active: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_between()
        .gap(px(8.0))
        .h(px(38.0))
        .px(px(8.0))
        .rounded_full()
        .cursor_pointer()
        .hover(|s| s.bg(theme::c(theme::HOVER)))
        .on_click(on_click)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_size(px(theme::FS_SMALL + 0.2))
                .text_color(theme::c(theme::TEXT_DIM))
                .child(label),
        )
        .child(
            div()
                .flex()
                .items_center()
                .w(px(34.0))
                .h(px(20.0))
                .px(px(3.0))
                .rounded_full()
                .bg(if active {
                    theme::c(theme::accent())
                } else {
                    theme::c(theme::ACTIVE)
                })
                .when(active, |el| el.justify_end())
                .when(!active, |el| el.justify_start())
                .child(div().size(px(14.0)).rounded_full().bg(if active {
                    theme::c(theme::on_accent())
                } else {
                    theme::c(theme::TEXT_MUTED)
                })),
        )
        .into_any_element()
}

fn prereq_row(
    id: &'static str,
    label: String,
    installed_latest: bool,
    installed_label: String,
    action_label: String,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let mut row = div()
        .id(ElementId::Name(format!("{id}-wrap").into()))
        .flex()
        .items_center()
        .justify_between()
        .gap(px(6.0))
        .h(px(40.0))
        .px(px(8.0))
        .rounded(px(12.0))
        .bg(theme::c(theme::PANEL_SOFT))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_size(px(theme::FS_SMALL))
                .text_color(theme::c(theme::TEXT_DIM))
                .child(label),
        );
    if installed_latest {
        row = row.child(
            div()
                .flex()
                .items_center()
                .gap(px(3.0))
                .text_size(px(theme::FS_MICRO))
                .text_color(theme::c(theme::GREEN))
                .child(icon("check", 11.0, theme::c(theme::GREEN)))
                .child(installed_label),
        );
    } else {
        row = row.child(mod_action_button(
            ElementId::Name(format!("{id}-action").into()),
            action_label,
            on_click,
        ));
    }
    row.into_any_element()
}

fn mod_action_button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let label: SharedString = label.into();
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .h(px(30.0))
        .px(px(12.0))
        .rounded_full()
        .bg(theme::c(theme::accent_dim()))
        .text_color(theme::c(theme::accent()))
        .text_size(px(theme::FS_MICRO + 0.5))
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .cursor_pointer()
        .hover(|s| s.bg(theme::alpha(theme::accent(), 0.24)))
        .on_click(on_click)
        .child(label)
        .into_any_element()
}

fn icon_action_button(
    id: impl Into<ElementId>,
    icon_name: &'static str,
    color: u32,
    tooltip: String,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let tooltip: SharedString = tooltip.into();
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .size(px(34.0))
        .flex_shrink_0()
        .rounded_full()
        .cursor_pointer()
        .hover(|s| s.bg(theme::alpha(color, 0.10)))
        .tooltip(move |_window, cx| {
            cx.new(|_| TextTooltip {
                text: tooltip.clone(),
            })
            .into()
        })
        .on_click(on_click)
        .child(icon(icon_name, 18.0, theme::c(color)))
        .into_any_element()
}

struct TextTooltip {
    text: SharedString,
}

impl gpui::Render for TextTooltip {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .px(px(8.0))
            .py(px(5.0))
            .rounded(px(8.0))
            .bg(theme::c(theme::CARD))
            .border_1()
            .border_color(theme::c(theme::BORDER_STRONG))
            .text_size(px(theme::FS_MICRO))
            .text_color(theme::c(theme::TEXT))
            .child(self.text.clone())
    }
}

fn title_block(title: String, subtitle: String) -> AnyElement {
    div()
        .w_full()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(px(3.0))
        .child(
            div()
                .w_full()
                .min_w_0()
                .whitespace_nowrap()
                .text_size(px(22.0))
                .line_height(px(27.0))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .child(title),
        )
        .child(
            div()
                .w_full()
                .min_w_0()
                .whitespace_nowrap()
                .text_size(px(theme::FS_MICRO + 0.5))
                .text_color(theme::c(theme::TEXT_MUTED))
                .child(subtitle),
        )
        .into_any_element()
}

fn section_block(title: String, content: AnyElement) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap(px(6.0))
        .child(section_label(title))
        .child(content)
        .into_any_element()
}

fn progress_view(progress: &ModProgressView, l10n: &crate::i18n::Localizer) -> AnyElement {
    let fraction = progress
        .progress
        .total
        .filter(|total| *total > 0)
        .map(|total| (progress.progress.downloaded as f64 / total as f64).clamp(0.0, 1.0) as f32)
        .unwrap_or(0.0);
    let downloaded = format::bytes(progress.progress.downloaded);
    let text = if let Some(total) = progress.progress.total.filter(|total| *total > 0) {
        l10n.text_with(
            "mods-progress",
            &[
                ("filename", progress.progress.filename.as_str()),
                ("downloaded", downloaded.as_str()),
                ("total", format::bytes(total).as_str()),
            ],
        )
    } else {
        l10n.text_with(
            "mods-progress-unknown",
            &[
                ("filename", progress.progress.filename.as_str()),
                ("downloaded", downloaded.as_str()),
            ],
        )
    };
    div()
        .flex()
        .flex_col()
        .gap(px(6.0))
        .px(px(11.0))
        .py(px(10.0))
        .rounded(px(14.0))
        .bg(theme::c(theme::PANEL_SOFT))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(8.0))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_size(px(theme::FS_SMALL))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(theme::c(theme::TEXT))
                        .child(format!("{} v{}", progress.name, progress.version)),
                )
                .child(
                    div()
                        .text_size(px(theme::FS_MICRO))
                        .text_color(theme::c(theme::TEXT_MUTED))
                        .child(text),
                ),
        )
        .child(
            div()
                .h(px(6.0))
                .w_full()
                .rounded_full()
                .bg(theme::c(theme::CARD))
                .overflow_hidden()
                .child(
                    div()
                        .h_full()
                        .w(px((320.0 * fraction).max(if fraction > 0.0 {
                            6.0
                        } else {
                            0.0
                        })))
                        .rounded_full()
                        .bg(theme::c(theme::accent())),
                ),
        )
        .into_any_element()
}

fn dependency_block(
    index: &resonite_mod::ModIndex,
    title: String,
    deps: &std::collections::HashMap<String, String>,
    conflict: bool,
) -> AnyElement {
    let color = if conflict {
        theme::RED
    } else {
        theme::accent()
    };
    let mut rows = div()
        .flex()
        .flex_col()
        .gap(px(6.0))
        .child(section_label(title));
    for (id, requirement) in deps {
        let name = index.get(id).map(|rmod| rmod.name.clone());
        let (primary, secondary) = match name {
            Some(name) => (name, Some(id.clone())),
            None => (id.clone(), None),
        };
        let mut row = div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .px(px(10.0))
            .py(px(7.0))
            .rounded(px(12.0))
            .bg(theme::c(theme::PANEL_SOFT))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(1.0))
                    .child(
                        div()
                            .truncate()
                            .text_size(px(theme::FS_SMALL))
                            .text_color(theme::c(theme::TEXT))
                            .child(primary),
                    ),
            );
        if let Some(secondary) = secondary {
            row = row.child(
                div()
                    .min_w_0()
                    .max_w(px(150.0))
                    .truncate()
                    .font_family(theme::MONO)
                    .text_size(px(9.5))
                    .text_color(theme::c(theme::TEXT_FAINT))
                    .child(secondary),
            );
        }
        row = row.child(info_chip(requirement.clone(), Some(color)));
        rows = rows.child(row);
    }
    rows.into_any_element()
}
