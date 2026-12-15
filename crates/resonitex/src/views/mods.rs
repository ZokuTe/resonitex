use std::collections::BTreeSet;
use std::path::PathBuf;

use gpui::{
    AnyElement, App, ClickEvent, ClipboardItem, Context, ElementId, SharedString, Window, div,
    prelude::*, px,
};
use resonite_mod::{Mod, ModArtifact, ModVersion, unknown_version};
use semver::Version;

use crate::format;
use crate::mods::{HARMONY_MOD_ID, ModAction, ModsEvent, PrereqState, RML_MOD_ID, prereq_state};
use crate::state::{Dialog, ModProgressView, ModsFilter, Page, Root, UiEvent};
use crate::theme;
use crate::ui::rtf::{RtfOptions, rtf_label};
use crate::ui::widgets::{
    danger_button, empty_state, filter_pill, icon, icon_button, primary_button, secondary_button,
    section_label, tag,
};

const FILTER_WIDTH: f32 = 198.0;
const DETAIL_WIDTH: f32 = 372.0;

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
        let detail_column = !compact && selected.is_some();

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
                .child(secondary_button(
                    "mods-retry",
                    self.l10n.text("common-retry"),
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
        let main = div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .bg(theme::c(theme::BG))
            .child(header)
            .child(warning)
            .child(self.render_mods_prereq_alert(cx))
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

        let _ = detail_column;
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
            - 40.0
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
            238.0
        };
        let installed = self.mods_map.values().filter(|m| m.is_installed()).count();
        let updates = self.mods_map.values().filter(|m| m.has_update()).count();
        let total = self.mods_map.len();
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
        let updates_disabled = updates == 0 || self.demo;
        let controls = div()
            .flex()
            .items_center()
            .gap(px(6.0))
            .child(div().w(px(search_width)).child(self.mods_search.clone()))
            .child(icon_button(
                "mods-refresh",
                "refresh",
                14.0,
                theme::c(theme::TEXT_MUTED),
                cx.listener(|this, _, _, cx| this.reload_mods(cx, true)),
            ))
            .child(icon_button(
                "mods-discover",
                "search",
                14.0,
                theme::c(theme::TEXT_MUTED),
                cx.listener(|this, _, _, cx| this.discover_mods(cx)),
            ))
            .child(icon_button(
                "mods-update-all",
                "download",
                14.0,
                if updates_disabled {
                    theme::c(theme::TEXT_FAINT)
                } else {
                    theme::c(theme::accent())
                },
                cx.listener(|this, _, _, cx| this.update_all_mods(cx)),
            ))
            .child(icon_button(
                "mods-open-folder",
                "folder",
                14.0,
                theme::c(theme::TEXT_MUTED),
                cx.listener(|this, _, _, cx| this.open_mods_folder(Some("rml_mods"), cx)),
            ));

        if narrow {
            div()
                .w_full()
                .h(px(theme::HEADER_HEIGHT + 30.0))
                .flex_shrink_0()
                .border_b_1()
                .border_color(theme::c(theme::BORDER))
                .flex()
                .flex_col()
                .items_start()
                .justify_center()
                .gap(px(4.0))
                .px(px(18.0))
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
                .gap(px(12.0))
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
        buttons = buttons.child(secondary_button(
            "mods-path-detect",
            self.l10n.text("mods-path-detect"),
            cx.listener(|this, _, _, cx| this.detect_mods_path(cx)),
        ));
        buttons = buttons.child(secondary_button(
            "mods-path-choose",
            self.l10n.text("mods-path-choose"),
            cx.listener(|this, _, _, cx| this.pick_mods_folder(cx)),
        ));
        if self.prefs.mods_path.is_some() {
            buttons = buttons.child(secondary_button(
                "mods-path-use-detected",
                self.l10n.text("mods-path-use-detected"),
                cx.listener(|this, _, _, cx| this.clear_mods_path_override(cx)),
            ));
        }
        div()
            .flex_shrink_0()
            .flex()
            .items_center()
            .gap(px(12.0))
            .px(px(18.0))
            .py(px(10.0))
            .border_b_1()
            .border_color(theme::c(theme::BORDER))
            .bg(theme::c(theme::PANEL))
            .child(icon("alert", 16.0, theme::c(theme::YELLOW)))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(
                        div()
                            .text_size(px(theme::FS_SMALL))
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
            .child(buttons)
            .into_any_element()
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
        let mut rows = div().flex().flex_col().gap(px(6.0));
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
                    .gap(px(8.0))
                    .child(icon("alert", 14.0, theme::c(theme::YELLOW)))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(theme::FS_SMALL))
                            .line_height(px(17.0))
                            .text_color(theme::c(theme::TEXT_DIM))
                            .child(text),
                    )
                    .child(mod_action_button(
                        ElementId::Name(format!("mods-prereq-alert-{mod_id}").into()),
                        action_label,
                        true,
                        cx.listener(move |this, _, _, cx| {
                            this.mods_request_install(mod_id, Some(target.clone()), cx);
                        }),
                    )),
            );
        }
        div()
            .flex_shrink_0()
            .flex()
            .flex_col()
            .px(px(18.0))
            .py(px(10.0))
            .border_b_1()
            .border_color(theme::c(theme::BORDER))
            .bg(theme::c(theme::PANEL))
            .child(rows)
            .into_any_element()
    }

    fn render_mods_filters(&mut self, width: f32, cx: &mut Context<Self>) -> AnyElement {
        let active_filter = self.mods_filter;
        let active_category = self.mods_category.clone();
        let categories: BTreeSet<String> = self
            .mods_map
            .values()
            .map(|rmod| rmod.category.clone())
            .filter(|category| !category.trim().is_empty())
            .collect();
        let mut rows = vec![
            div()
                .px(px(14.0))
                .pt(px(16.0))
                .pb(px(4.0))
                .child(section_label(self.l10n.text("mods-filters")))
                .into_any_element(),
        ];
        for filter in ModsFilter::ALL {
            let selected = active_filter == filter;
            rows.push(filter_row(
                ElementId::Name(format!("mods-filter-{filter:?}").into()),
                match filter {
                    ModsFilter::All => "package",
                    ModsFilter::Installed => "check",
                    ModsFilter::Updates => "download",
                },
                self.l10n.text(filter.label_key()),
                selected,
                cx.listener(move |this, _, _, cx| this.set_mods_filter(filter, cx)),
            ));
        }
        rows.push(
            div()
                .px(px(14.0))
                .pt(px(16.0))
                .pb(px(4.0))
                .child(section_label(self.l10n.text("mods-categories")))
                .into_any_element(),
        );
        rows.push(filter_row(
            ElementId::Name("mods-category-all".into()),
            "grid",
            self.l10n.text("mods-category-all"),
            active_category.is_none(),
            cx.listener(|this, _, _, cx| this.set_mods_category(None, cx)),
        ));
        for (index, category) in categories.into_iter().enumerate() {
            let selected = active_category.as_deref() == Some(category.as_str());
            let chosen = category.clone();
            rows.push(filter_row(
                ElementId::Name(format!("mods-category-{index}").into()),
                "tag",
                category,
                selected,
                cx.listener(move |this, _, _, cx| {
                    this.set_mods_category(Some(chosen.clone()), cx);
                }),
            ));
        }

        let deprecated = self.prefs.mods_show_deprecated;
        rows.push(
            div()
                .px(px(14.0))
                .pt(px(16.0))
                .pb(px(6.0))
                .child(filter_pill(
                    "mods-show-deprecated",
                    self.l10n.text("mods-show-deprecated"),
                    deprecated,
                    cx.listener(|this, _, _, cx| this.toggle_mods_deprecated(cx)),
                ))
                .into_any_element(),
        );

        let mut prereq = div()
            .px(px(14.0))
            .pt(px(12.0))
            .pb(px(10.0))
            .flex()
            .flex_col()
            .gap(px(6.0))
            .child(section_label(self.l10n.text("mods-prerequisites")));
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
            .id("mods-list-scroll")
            .w_full()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .p(px(18.0))
            .flex()
            .flex_col()
            .gap(px(8.0))
            .children(rows)
            .into_any_element()
    }

    fn render_mod_row(&self, rmod: &Mod, selected: bool, cx: &mut Context<Self>) -> AnyElement {
        let id = rmod.id.clone();
        let busy = self.mods_operations.get(&rmod.id).copied();
        let label = mod_status_label(rmod, &self.l10n);
        let status_color = mod_status_color(rmod);
        let updating = rmod.has_update();
        let installed = rmod.is_installed();
        let can_install = !rmod.is_unrecognized() && !installed && rmod.latest_semver().is_some();
        let action_id_for_click = rmod.id.clone();

        let mut right = div().flex().items_center().gap(px(8.0));
        if busy.is_some() {
            right = right.child(
                div()
                    .text_size(px(theme::FS_MICRO))
                    .text_color(theme::c(theme::accent()))
                    .child(self.l10n.text("mods-working")),
            );
        } else if updating {
            right = right.child(mod_action_button(
                ElementId::Name(format!("mods-row-update-{}", rmod.id).into()),
                self.l10n.text("mods-update"),
                true,
                cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.mods_request_install(action_id_for_click.clone(), None, cx);
                }),
            ));
        } else if can_install {
            right = right.child(mod_action_button(
                ElementId::Name(format!("mods-row-install-{}", rmod.id).into()),
                self.l10n.text("mods-install"),
                true,
                cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.mods_request_install(action_id_for_click.clone(), None, cx);
                }),
            ));
        } else if installed {
            right = right.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .text_size(px(theme::FS_MICRO))
                    .text_color(theme::c(theme::GREEN))
                    .child(icon("check", 12.0, theme::c(theme::GREEN)))
                    .child(self.l10n.text("mods-installed")),
            );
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
            .gap(px(11.0))
            .p(px(10.0))
            .rounded(px(theme::RADIUS_MD))
            .border_1()
            .border_color(if selected {
                theme::accent_line()
            } else {
                theme::c(theme::BORDER)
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
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(36.0))
                    .flex_shrink_0()
                    .rounded(px(theme::RADIUS_SM))
                    .bg(theme::c(if updating {
                        theme::accent_dim()
                    } else {
                        theme::CARD
                    }))
                    .child(icon(
                        if rmod.is_unrecognized() {
                            "alert"
                        } else {
                            "package"
                        },
                        17.0,
                        theme::c(status_color),
                    )),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .text_size(px(theme::FS_BODY))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(theme::c(theme::TEXT))
                                    .child(rmod.name.clone()),
                            )
                            .when(rmod.is_deprecated(), |el| {
                                el.child(tag(self.l10n.text("mods-deprecated")))
                            })
                            .when(rmod.has_update(), |el| {
                                el.child(tag(self.l10n.text("mods-update-available")))
                            }),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_size(px(theme::FS_SMALL))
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
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_end()
                    .gap(px(4.0))
                    .child(
                        div()
                            .text_size(px(theme::FS_MICRO))
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(theme::c(status_color))
                            .child(label),
                    )
                    .child(right),
            )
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

        let mut header = div()
            .flex()
            .items_center()
            .justify_between()
            .h(px(theme::COMPACT_HEADER_HEIGHT))
            .px(px(10.0))
            .border_b_1()
            .border_color(theme::c(theme::BORDER))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .child(icon_button(
                        "mods-detail-close",
                        "x",
                        14.0,
                        theme::c(theme::TEXT_MUTED),
                        cx.listener(|this, _, _, cx| this.close_mod_detail(cx)),
                    ))
                    .child(section_label(self.l10n.text("mods-details"))),
            )
            .child(tag(if let Some(version) = installed.as_ref() {
                self.l10n.text_with(
                    "mods-installed-version",
                    &[("version", version.to_string().as_str())],
                )
            } else {
                self.l10n.text("mods-not-installed")
            }));
        if self.mods_operations.contains_key(&rmod.id) {
            header = header.child(
                div()
                    .text_size(px(theme::FS_MICRO))
                    .text_color(theme::c(theme::accent()))
                    .child(self.l10n.text("mods-working")),
            );
        }

        let mut scroll = div()
            .id("mods-detail-scroll")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .p(px(16.0))
            .flex()
            .flex_col()
            .gap(px(14.0));

        let mut heading = div().flex().items_start().gap(px(10.0)).child(
            div()
                .flex()
                .items_center()
                .justify_center()
                .size(px(46.0))
                .flex_shrink_0()
                .rounded(px(theme::RADIUS_MD))
                .bg(theme::c(if rmod.has_update() {
                    theme::accent_dim()
                } else {
                    theme::CARD
                }))
                .child(icon(
                    if rmod.is_unrecognized() {
                        "alert"
                    } else {
                        "package"
                    },
                    23.0,
                    theme::c(status_color),
                )),
        );
        heading = heading.child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(3.0))
                .child(
                    div()
                        .text_size(px(19.0))
                        .line_height(px(24.0))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(theme::c(theme::TEXT))
                        .child(rmod.name.clone()),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(5.0))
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
                        .child(icon_button(
                            "mods-copy-id",
                            "copy",
                            12.0,
                            theme::c(theme::TEXT_MUTED),
                            {
                                let id = rmod.id.clone();
                                move |_, _, app| {
                                    app.write_to_clipboard(ClipboardItem::new_string(id.clone()));
                                }
                            },
                        )),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.0))
                        .text_size(px(theme::FS_MICRO))
                        .text_color(theme::c(status_color))
                        .child(icon(
                            if rmod.has_update() {
                                "download"
                            } else {
                                "check"
                            },
                            11.0,
                            theme::c(status_color),
                        ))
                        .child(status_label),
                ),
        );
        scroll = scroll.child(heading);

        if rmod.is_unrecognized() {
            scroll = scroll.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(3.0))
                    .child(
                        div()
                            .text_size(px(theme::FS_SMALL))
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

        // Action buttons
        let mut actions = div().flex().flex_wrap().items_center().gap(px(6.0));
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
                    actions = actions.child(secondary_button(
                        "mods-cancel",
                        self.l10n.text("mods-cancel"),
                        cx.listener(|this, _, _, cx| this.cancel_mods_operation(cx)),
                    ));
                }
            }
        } else if let Some(selected_version) = selected_version.as_ref() {
            let version_data = selected_data.as_ref();
            let is_unrecognized_version = version_data.is_some_and(ModVersion::is_unrecognized);
            let action_id = rmod.id.clone();
            let chosen_version = selected_version.clone();
            if let Some(installed_version) = installed.as_ref().filter(|_| !is_unrecognized_version)
            {
                let differs = installed.as_ref() != Some(selected_version);
                let (label, primary) = if differs {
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
                    (label, true)
                } else {
                    (self.l10n.text("mods-reinstall"), false)
                };
                if primary {
                    actions = actions.child(primary_button(
                        "mods-action-primary",
                        label,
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
                    actions = actions.child(secondary_button(
                        "mods-action-reinstall",
                        label,
                        cx.listener(move |this, _, _, cx| {
                            this.mods_request_install(id.clone(), Some(chosen.clone()), cx);
                        }),
                    ));
                }
            } else if installed.is_none() && !is_unrecognized_version {
                let chosen = chosen_version.clone();
                actions = actions.child(primary_button(
                    "mods-action-install",
                    self.l10n.text("mods-install"),
                    cx.listener(move |this, _, _, cx| {
                        this.mods_request_install(action_id.clone(), Some(chosen.clone()), cx);
                    }),
                ));
            }
            if installed.is_some() {
                let id = rmod.id.clone();
                actions = actions.child(danger_button(
                    "mods-action-uninstall",
                    self.l10n.text("mods-uninstall"),
                    cx.listener(move |this, _, _, cx| {
                        this.request_uninstall_mod(id.clone(), cx);
                    }),
                ));
            }
        }
        scroll = scroll.child(actions);

        // Progress
        if let Some(progress) = self
            .mods_progress
            .as_ref()
            .filter(|progress| progress.mod_id == rmod.id)
        {
            scroll = scroll.child(progress_view(progress, &self.l10n));
        }

        // Versions
        if rmod.versions.is_empty() {
            scroll = scroll.child(
                div()
                    .text_size(px(theme::FS_SMALL))
                    .text_color(theme::c(theme::TEXT_MUTED))
                    .child(self.l10n.text("mods-no-version")),
            );
        } else {
            let mut versions = div()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .child(section_label(self.l10n.text("mods-version")));
            let mut pills = div().flex().flex_wrap().gap(px(5.0));
            for (version, _) in rmod.versions.iter().rev() {
                let active = selected_version.as_ref() == Some(version);
                let chosen = version.clone();
                let label = if *version == unknown_version() {
                    self.l10n.text("mods-unknown-version")
                } else {
                    version.to_string()
                };
                let label = if rmod.installed_version.as_ref() == Some(version) {
                    format!("{label} · {}", self.l10n.text("mods-installed"))
                } else {
                    label
                };
                pills = pills.child(filter_pill(
                    ElementId::Name(format!("mods-version-{}-{}", rmod.id, version).into()),
                    label,
                    active,
                    cx.listener(move |this, _, _, cx| {
                        this.select_mod_version(chosen.clone(), cx);
                    }),
                ));
            }
            versions = versions.child(pills);
            scroll = scroll.child(versions);
        }

        // Tags/chips
        let mut chips = div().flex().flex_wrap().gap(px(5.0));
        chips = chips.child(tag(rmod.category.clone()));
        if rmod.is_deprecated() {
            chips = chips.child(tag(self.l10n.text("mods-deprecated")));
        }
        for flag in rmod.flags.clone().unwrap_or_default() {
            if flag != "deprecated" {
                chips = chips.child(tag(flag));
            }
        }
        if let Some(platforms) = rmod.platforms.as_ref() {
            for platform in platforms {
                chips = chips.child(tag(platform.clone()));
            }
        } else {
            chips = chips.child(tag(self.l10n.text("mods-all-platforms")));
        }
        for tag_text in rmod.tags.clone().unwrap_or_default() {
            chips = chips.child(tag(tag_text));
        }
        scroll = scroll.child(chips);

        // Description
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
                    RtfOptions::new(theme::FS_SMALL, 18.0, theme::TEXT_DIM).message(),
                )
            },
        ));

        // Authors
        if !rmod.authors.is_empty() {
            let mut authors = div()
                .flex()
                .flex_col()
                .gap(px(5.0))
                .child(section_label(self.l10n.text("mods-authors")));
            for author in &rmod.authors {
                let mut row = div()
                    .flex()
                    .items_center()
                    .gap(px(7.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_center()
                            .size(px(22.0))
                            .rounded_full()
                            .bg(theme::c(theme::CARD))
                            .text_size(px(10.0))
                            .text_color(theme::c(theme::TEXT_DIM))
                            .child(author.name.chars().next().unwrap_or('?').to_string()),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(px(theme::FS_SMALL))
                            .text_color(theme::c(theme::TEXT_DIM))
                            .child(author.name.clone()),
                    );
                if let Some(url) = author.url.clone() {
                    row = row.child(icon_button(
                        ElementId::Name(format!("mods-author-link-{}", author.name).into()),
                        "external",
                        12.0,
                        theme::c(theme::TEXT_MUTED),
                        move |_, _, _| {
                            let _ = open::that(&url);
                        },
                    ));
                }
                if let Some(url) = author.support.clone() {
                    row = row.child(icon_button(
                        ElementId::Name(format!("mods-author-support-{}", author.name).into()),
                        "link",
                        12.0,
                        theme::c(theme::TEXT_MUTED),
                        move |_, _, _| {
                            let _ = open::that(&url);
                        },
                    ));
                }
                authors = authors.child(row);
            }
            scroll = scroll.child(authors);
        }

        // Links
        let mut links = div().flex().flex_wrap().gap(px(10.0));
        let mut has_links = false;
        if let Some(url) = rmod.website.clone() {
            links = links.child(external_link(
                "mods-website",
                self.l10n.text("mods-website"),
                url,
            ));
            has_links = true;
        }
        if let Some(url) = rmod.source_location.clone() {
            links = links.child(external_link(
                "mods-source",
                self.l10n.text("mods-source"),
                url,
            ));
            has_links = true;
        }
        if let Some(url) = selected_data
            .as_ref()
            .and_then(|data| data.release_url.clone())
        {
            links = links.child(external_link(
                "mods-release",
                self.l10n.text("mods-release"),
                url,
            ));
            has_links = true;
        }
        if has_links {
            scroll = scroll.child(section_block(
                self.l10n.text("mods-links"),
                links.into_any_element(),
            ));
        }

        // Selected version artifacts/dependencies/conflicts/changelog
        if let Some(version_data) = selected_data.as_ref() {
            let mut artifacts = div()
                .flex()
                .flex_col()
                .gap(px(6.0))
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
                artifacts = artifacts.child(self.render_mod_artifact(rmod, artifact, index, cx));
            }
            scroll = scroll.child(artifacts);

            if !version_data.dependencies.is_empty() {
                scroll = scroll.child(dependency_block(
                    &self.l10n,
                    &self.mods_map,
                    self.l10n.text("mods-dependencies"),
                    &version_data.dependencies,
                ));
            }
            if !version_data.conflicts.is_empty() {
                scroll = scroll.child(dependency_block(
                    &self.l10n,
                    &self.mods_map,
                    self.l10n.text("mods-conflicts"),
                    &version_data.conflicts,
                ));
            }
            if let Some(changelog) = version_data
                .changelog
                .as_deref()
                .filter(|text| !text.trim().is_empty())
            {
                scroll = scroll.child(section_block(
                    self.l10n.text("mods-changelog"),
                    rtf_label(
                        changelog,
                        RtfOptions::new(theme::FS_SMALL, 18.0, theme::TEXT_DIM).message(),
                    ),
                ));
            }
        }

        panel.child(header).child(scroll).into_any_element()
    }

    fn render_mod_artifact(
        &self,
        rmod: &Mod,
        artifact: &ModArtifact,
        index: usize,
        _cx: &mut Context<Self>,
    ) -> AnyElement {
        let filename = artifact
            .usable_filename()
            .unwrap_or_else(|_| self.l10n.text("mods-unknown-version"));
        let destination = artifact
            .install_location
            .clone()
            .unwrap_or_else(|| "/rml_mods".into());
        let url = artifact.url.clone();
        let checksum = artifact.sha256.to_lowercase();
        let pretty_checksum = if checksum.len() > 20 {
            format!("{}…{}", &checksum[..10], &checksum[checksum.len() - 6..])
        } else {
            checksum.clone()
        };
        let _ = rmod;
        let copy_id = format!("mods-copy-sha-{index}");
        div()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .p(px(9.0))
            .rounded(px(theme::RADIUS_SM))
            .border_1()
            .border_color(theme::c(theme::BORDER))
            .bg(theme::c(theme::CARD))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(icon("file", 12.0, theme::c(theme::TEXT_MUTED)))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(px(theme::FS_SMALL))
                            .text_color(theme::c(theme::TEXT))
                            .child(filename),
                    )
                    .child(
                        div()
                            .text_size(px(theme::FS_MICRO))
                            .text_color(theme::c(theme::TEXT_MUTED))
                            .child(destination),
                    ),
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
                    .gap(px(5.0))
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
                    .child(icon_button(
                        ElementId::Name(copy_id.into()),
                        "copy",
                        11.0,
                        theme::c(theme::TEXT_MUTED),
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
                .child(secondary_button(
                    "dialog-cancel-uninstall-mod",
                    self.l10n.text("common-cancel"),
                    cx.listener(|this, _, _, cx| {
                        this.dialog = Dialog::None;
                        cx.notify();
                    }),
                ))
                .child(danger_button(
                    "dialog-confirm-uninstall-mod",
                    self.l10n.text("mods-uninstall"),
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
                        if let Some(selected) = self.mods_selected.clone()
                            && !self.mods_map.contains_key(&selected)
                        {
                            self.mods_selected = None;
                            self.mods_selected_version = None;
                        }
                        if !self.demo
                            && !self.prefs.mods_auto_discovered
                            && !self.mods_discovering
                            && self.mods_effective_path().is_some_and(|path| path.is_dir())
                        {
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
        let manifest = self.mods_manifest_url();
        self.mods.load_all(base, manifest, bypass_cache, seq);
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
        }
        let _ = open::that(path);
    }

    pub(crate) fn set_rml_launch_option(&mut self, cx: &mut Context<Self>) {
        let value = "Libraries/ResoniteModLoader.dll";
        self.game_load_assembly
            .update(cx, |input, cx| input.set_text(value, cx));
        self.save_game_options(cx);
        self.notify_info(self.l10n.text("mods-rml-launch-set"));
        cx.notify();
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
            .filter(|rmod| {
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
                .any(|value| value.to_lowercase().contains(&query))
                    || rmod
                        .authors
                        .iter()
                        .any(|author| author.name.to_lowercase().contains(&query))
                    || rmod.tags.as_ref().is_some_and(|tags| {
                        tags.iter().any(|tag| tag.to_lowercase().contains(&query))
                    })
            })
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

struct PrereqIssue {
    mod_id: &'static str,
    label_key: &'static str,
    state: PrereqState,
    latest: Version,
}

// ---------------------------------------------------------------- helpers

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

fn filter_row(
    id: impl Into<ElementId>,
    icon_name: &'static str,
    label: String,
    selected: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(9.0))
        .h(px(32.0))
        .mx(px(8.0))
        .px(px(8.0))
        .rounded(px(theme::RADIUS_SM))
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

fn prereq_row(
    id: &'static str,
    label: String,
    installed: bool,
    installed_label: String,
    install_label: String,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let mut row = div()
        .id(ElementId::Name(format!("{id}-wrap").into()))
        .flex()
        .items_center()
        .justify_between()
        .gap(px(6.0))
        .h(px(30.0))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_size(px(theme::FS_MICRO))
                .text_color(theme::c(theme::TEXT_DIM))
                .child(label),
        );
    if installed {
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
        row = row.child(
            div()
                .id(ElementId::Name(id.into()))
                .cursor_pointer()
                .text_size(px(theme::FS_MICRO))
                .text_color(theme::c(theme::accent()))
                .on_click(on_click)
                .child(install_label),
        );
    }
    row.into_any_element()
}

fn mod_action_button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    primary: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let label: SharedString = label.into();
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .h(px(28.0))
        .px(px(10.0))
        .rounded(px(theme::RADIUS_SM))
        .when(primary, |el| {
            el.bg(theme::c(theme::accent()))
                .text_color(theme::c(theme::on_accent()))
                .hover(|s| s.bg(theme::c(theme::accent_hover())))
        })
        .when(!primary, |el| {
            el.border_1()
                .border_color(theme::c(theme::BORDER_STRONG))
                .text_color(theme::c(theme::TEXT))
                .hover(|s| s.bg(theme::c(theme::HOVER)))
        })
        .text_size(px(theme::FS_MICRO))
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .cursor_pointer()
        .on_click(on_click)
        .child(label)
        .into_any_element()
}

fn title_block(title: String, subtitle: String) -> AnyElement {
    div()
        .w_full()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(px(1.0))
        .child(
            div()
                .w_full()
                .min_w_0()
                .whitespace_nowrap()
                .text_size(px(theme::FS_TITLE))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .child(title),
        )
        .child(
            div()
                .w_full()
                .min_w_0()
                .whitespace_nowrap()
                .text_size(px(theme::FS_MICRO))
                .text_color(theme::c(theme::TEXT_MUTED))
                .child(subtitle),
        )
        .into_any_element()
}

fn section_block(title: String, content: AnyElement) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap(px(5.0))
        .child(section_label(title))
        .child(content)
        .into_any_element()
}

fn external_link(id: &'static str, label: String, url: String) -> AnyElement {
    div()
        .id(ElementId::Name(id.into()))
        .flex()
        .items_center()
        .gap(px(4.0))
        .cursor_pointer()
        .text_size(px(theme::FS_SMALL))
        .text_color(theme::c(theme::TEXT_DIM))
        .hover(|s| s.text_color(theme::c(theme::accent())))
        .on_click(move |_, _, _| {
            let _ = open::that(&url);
        })
        .child(label)
        .child(icon("external", 10.0, theme::c(theme::TEXT_FAINT)))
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
        .gap(px(4.0))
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
                        .text_size(px(theme::FS_MICRO))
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
                .h(px(4.0))
                .w_full()
                .rounded_full()
                .bg(theme::c(theme::CARD))
                .overflow_hidden()
                .child(
                    div()
                        .h_full()
                        .w(px((260.0 * fraction).max(if fraction > 0.0 {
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
    l10n: &crate::i18n::Localizer,
    index: &resonite_mod::ModIndex,
    title: String,
    deps: &std::collections::HashMap<String, String>,
) -> AnyElement {
    let mut rows = div()
        .flex()
        .flex_col()
        .gap(px(4.0))
        .child(section_label(title));
    for (id, requirement) in deps {
        let name = index.get(id).map(|rmod| rmod.name.clone());
        let label = match name {
            Some(name) => format!("{name} ({id}) {requirement}"),
            None => format!("{id} {requirement}"),
        };
        rows = rows.child(
            div()
                .text_size(px(theme::FS_SMALL))
                .line_height(px(17.0))
                .text_color(theme::c(theme::TEXT_DIM))
                .child(label),
        );
    }
    let _ = l10n;
    rows.into_any_element()
}
