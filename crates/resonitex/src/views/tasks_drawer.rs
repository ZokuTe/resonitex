//! Unified task drawer: the status-bar trigger and its popover panel.
//!
//! The trigger lives on the right of the 26px status bar (both on the login
//! screen and in the shell) and toggles a CPUI popover that opens upward from
//! the bottom-right corner. The drawer shows active tasks, a small overview
//! (main screen only) and recent task history.

use std::time::Duration;

use cpui::{Align, Color, CursorIcon, Font, IconName, Rect, Response, Scrollbar, Side, Ui};

use crate::i18n::Localizer;
use crate::state::{ConnState, Page, Root, Screen, SettingsTab};
use crate::tasks::{OverallProgress, TaskDestination, TaskId, TaskItem, TaskStatus};
use crate::ui::widgets::{icon, icon_button_small, section_label};

/// Height of the status-bar trigger, matching the 26px status bar.
const TRIGGER_HEIGHT: f32 = 26.0;
/// Horizontal padding around the trigger's painted content.
const TRIGGER_PADDING_X: f32 = 8.0;
/// Font size of the text painted in the trigger.
const TRIGGER_FONT_SIZE: f32 = 11.0;
/// Width of the compact thin progress bar in the trigger.
const TRIGGER_BAR_WIDTH: f32 = 56.0;
/// Height of the compact thin progress bar in the trigger.
const TRIGGER_BAR_HEIGHT: f32 = 4.0;
/// Gap between the trigger's bar and its text.
const TRIGGER_GAP: f32 = 6.0;
/// Gap between percent and active count.
const TRIGGER_ITEM_GAP: f32 = 6.0;
/// Size of the idle expand cue chevron.
const TRIGGER_CUE_SIZE: f32 = 10.0;
/// Gap between the version text and the expand cue.
const TRIGGER_CUE_GAP: f32 = 4.0;
/// Share of the bar that moves along it while the length of the work is unknown.
const SWEEP: f32 = 0.4;
/// Seconds one sweep across the bar takes.
const SWEEP_SECONDS: f32 = 1.5;
/// Delay between repaint requests while an indeterminate bar animates.
const SWEEP_REPAINT: Duration = Duration::from_millis(33);

/// Width of the popover drawer panel.
const DRAWER_WIDTH: f32 = 320.0;
/// Maximum height of the drawer's scroll area. Together with the popover
/// panel's padding (14px top and bottom), the header and the footer this keeps
/// the whole drawer around 360px tall; longer content scrolls inside.
const DRAWER_SCROLL_MAX_HEIGHT: f32 = 272.0;

/// What the collapsed status-bar trigger shows right now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum TriggerState {
    /// No active tasks: the version text and an expand cue.
    Idle,
    /// At least one active task reports a fraction.
    Determinate {
        fraction: f32,
        percent: u32,
        active: usize,
    },
    /// Active tasks exist but none of them knows its length.
    Indeterminate { active: usize },
}

impl TriggerState {
    fn active_count(self) -> usize {
        match self {
            Self::Idle => 0,
            Self::Determinate { active, .. } | Self::Indeterminate { active } => active,
        }
    }
}

/// Maps overall task progress to what the collapsed trigger should display.
///
/// A determinate fraction wins when at least one active task knows its
/// progress; all-indeterminate work shows the animated bar with no fake
/// percentage.
pub(crate) fn trigger_state(overall: OverallProgress) -> TriggerState {
    if overall.active == 0 {
        return TriggerState::Idle;
    }
    match overall.fraction.filter(|fraction| fraction.is_finite()) {
        Some(fraction) => {
            let fraction = fraction.clamp(0.0, 1.0);
            TriggerState::Determinate {
                fraction,
                percent: percent_of(fraction),
                active: overall.active,
            }
        }
        None => TriggerState::Indeterminate {
            active: overall.active,
        },
    }
}

/// Rounded completion percentage in `0..=100` for a `0.0..=1.0` fraction.
pub(crate) fn percent_of(fraction: f32) -> u32 {
    if !fraction.is_finite() {
        return 0;
    }
    (fraction.clamp(0.0, 1.0) * 100.0).round() as u32
}

/// The moving segment of an indeterminate bar at `phase` (0..1 within a cycle),
/// as `(start, end)` shares of the bar's width.
pub(crate) fn sweep_bounds(phase: f32) -> (f32, f32) {
    let phase = if phase.is_finite() { phase } else { 0.0 };
    let start = (phase * (1.0 + SWEEP) - SWEEP).max(0.0);
    let end = (start + SWEEP).min(1.0);
    (start, end)
}

/// Where a task's destination navigates when its row is clicked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct TaskRoute {
    pub page: Page,
    pub settings_tab: Option<SettingsTab>,
}

/// Maps a task destination to the page (and optional settings tab) it opens.
pub(crate) fn task_route(destination: TaskDestination) -> TaskRoute {
    match destination {
        TaskDestination::Chats => TaskRoute {
            page: Page::Chats,
            settings_tab: None,
        },
        TaskDestination::Inventory => TaskRoute {
            page: Page::Inventory,
            settings_tab: None,
        },
        TaskDestination::Mods => TaskRoute {
            page: Page::Mods,
            settings_tab: None,
        },
        TaskDestination::SettingsGame => TaskRoute {
            page: Page::Settings,
            settings_tab: Some(SettingsTab::Game),
        },
        TaskDestination::SettingsAbout => TaskRoute {
            page: Page::Settings,
            settings_tab: Some(SettingsTab::About),
        },
    }
}

/// Terminal state shown by a recent task row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RowStatus {
    Running,
    Succeeded,
    Failed,
    Cancelled,
}

/// Classifies a task status for the recent-history row icon and tone.
pub(crate) fn row_status(status: &TaskStatus) -> RowStatus {
    match status {
        TaskStatus::Running => RowStatus::Running,
        TaskStatus::Succeeded => RowStatus::Succeeded,
        TaskStatus::Failed(_) => RowStatus::Failed,
        TaskStatus::Cancelled => RowStatus::Cancelled,
    }
}

/// Sums unread counts across conversation threads, saturating on overflow.
pub(crate) fn unread_total<I: IntoIterator<Item = u32>>(unreads: I) -> u32 {
    unreads.into_iter().fold(0u32, u32::saturating_add)
}

/// Tone for a non-normal connection warning in the overview.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ConnectionTone {
    Warning,
    Danger,
}

/// Returns the warning tone when the connection is not in a normal state
/// (Connected or Demo), or `None` otherwise.
pub(crate) fn connection_alert(conn: &ConnState) -> Option<ConnectionTone> {
    match conn {
        ConnState::Connected | ConnState::Demo => None,
        ConnState::Connecting | ConnState::Reconnecting(_) => Some(ConnectionTone::Warning),
        ConnState::Offline => Some(ConnectionTone::Danger),
    }
}

/// An action chosen inside the drawer, applied after its popover body ran so
/// task snapshots stay consistent while rendering.
enum DrawerAction {
    Cancel(TaskId),
    Retry(TaskId),
    Dismiss(TaskId),
    ClearHistory,
    Navigate(TaskRoute),
}

fn percent_label(l10n: &Localizer, percent: u32) -> String {
    l10n.text_with(
        "tasks-percent",
        &[("percent", percent.to_string().as_str())],
    )
}

fn active_count_label(l10n: &Localizer, active: usize) -> String {
    l10n.text_with(
        "tasks-active-count",
        &[("count", active.to_string().as_str())],
    )
}

impl Root {
    /// The focusable status-bar trigger that toggles the task drawer.
    ///
    /// Painted on a canvas above a transparent ghost button so the trigger
    /// keeps native button behaviour: hover/pressed fills, a visible focus
    /// ring, Enter/Space activation and an accessible button with value and
    /// range. The canvas takes no pointer events, so clicks land on the button.
    pub(super) fn render_tasks_trigger(&self, ui: &mut Ui<'_>) -> Response {
        let overall = self.tasks().overall();
        let state = trigger_state(overall);
        let title = self.l10n.text("tasks-title");
        let version_text = format!(
            "{} {}",
            self.l10n.text("app-name"),
            env!("CARGO_PKG_VERSION")
        );

        let percent_text = match state {
            TriggerState::Determinate { percent, .. } => percent_label(&self.l10n, percent),
            _ => String::new(),
        };
        let count_text = match state.active_count() {
            0 => String::new(),
            active => active_count_label(&self.l10n, active),
        };
        let value_text = match state {
            TriggerState::Idle => version_text.clone(),
            TriggerState::Determinate { .. } => {
                format!("{percent_text} · {count_text}")
            }
            TriggerState::Indeterminate { .. } => count_text.clone(),
        };

        let text_font = Font::ui(TRIGGER_FONT_SIZE);
        let num_font = Font::ui(TRIGGER_FONT_SIZE).tabular_nums();
        let (text_height, version_width, percent_width, count_width) = {
            let fonts = ui.font_system();
            let metrics = fonts.metrics(text_font);
            (
                metrics.ascent + metrics.descent,
                fonts.measure(text_font, &version_text),
                fonts.measure(num_font, &percent_text),
                fonts.measure(num_font, &count_text),
            )
        };
        let content_width = match state {
            TriggerState::Idle => version_width + TRIGGER_CUE_GAP + TRIGGER_CUE_SIZE,
            TriggerState::Determinate { .. } => {
                TRIGGER_BAR_WIDTH + TRIGGER_GAP + percent_width + TRIGGER_ITEM_GAP + count_width
            }
            TriggerState::Indeterminate { .. } => TRIGGER_BAR_WIDTH + TRIGGER_GAP + count_width,
        };
        let width = content_width.ceil() + TRIGGER_PADDING_X * 2.0;

        let eased_fraction = match state {
            TriggerState::Determinate { fraction, .. } => {
                ui.animate("tasks-trigger-fraction", fraction)
            }
            _ => 0.0,
        };
        let animate_sweep = ui.theme().motion > 0.0 && ui.window_focused();
        let sweep = if animate_sweep {
            let phase = (ui.elapsed().as_secs_f64() / f64::from(SWEEP_SECONDS)).fract() as f32;
            sweep_bounds(phase)
        } else {
            sweep_bounds(0.5)
        };

        let theme = ui.theme();
        let mut compact = theme;
        compact.control_height_sm = TRIGGER_HEIGHT;

        let trigger = ui.stack().w(width).h(TRIGGER_HEIGHT).children(|ui| {
            let trigger = ui.with_theme(compact, |ui| {
                ui.button("")
                    .ghost()
                    .small()
                    .w(width)
                    .aria_label(title.clone())
                    .aria_value(value_text.clone())
                    .when_some(
                        match state {
                            TriggerState::Determinate { fraction, .. } => {
                                Some((fraction as f64, 0.0, 1.0))
                            }
                            _ => None,
                        },
                        |button, (value, min, max)| button.aria_range(value, min, max),
                    )
                    .tooltip(title.clone())
                    .response()
            });
            if trigger.hovered() {
                ui.set_cursor(CursorIcon::Pointer);
            }
            let hovered = trigger.hovered();
            let version_text = version_text.clone();
            let percent_text = percent_text.clone();
            let count_text = count_text.clone();
            ui.canvas(width, TRIGGER_HEIGHT)
                .pointer_events_none()
                .paint(move |p| {
                    let (canvas_w, canvas_h) = p.size();
                    let theme = *p.theme();
                    let text_y = ((canvas_h - text_height) * 0.5).max(0.0);
                    let start = ((canvas_w - content_width) * 0.5).max(0.0);
                    let bar_y = ((canvas_h - TRIGGER_BAR_HEIGHT) * 0.5).max(0.0);
                    match state {
                        TriggerState::Idle => {
                            p.text(
                                text_font,
                                (start, text_y),
                                version_text.as_str(),
                                theme.muted_foreground,
                            );
                            let cue_color = if hovered {
                                theme.foreground
                            } else {
                                theme.muted_foreground.alpha(0.85)
                            };
                            let cue = Rect::new(
                                start + version_width + TRIGGER_CUE_GAP,
                                ((canvas_h - TRIGGER_CUE_SIZE) * 0.5).max(0.0),
                                TRIGGER_CUE_SIZE,
                                TRIGGER_CUE_SIZE,
                            );
                            p.icon(IconName::ChevronUp, cue, cue_color);
                        }
                        TriggerState::Determinate { .. } => {
                            let bar =
                                Rect::new(start, bar_y, TRIGGER_BAR_WIDTH, TRIGGER_BAR_HEIGHT);
                            p.rounded(bar, TRIGGER_BAR_HEIGHT * 0.5, theme.muted);
                            let fraction = eased_fraction.clamp(0.0, 1.0);
                            if fraction > 0.0 {
                                let fill_w = (TRIGGER_BAR_WIDTH * fraction).max(TRIGGER_BAR_HEIGHT);
                                let fill = Rect::new(
                                    start,
                                    bar_y,
                                    fill_w.min(TRIGGER_BAR_WIDTH),
                                    TRIGGER_BAR_HEIGHT,
                                );
                                p.rounded(fill, TRIGGER_BAR_HEIGHT * 0.5, theme.accent);
                            }
                            let percent_x = start + TRIGGER_BAR_WIDTH + TRIGGER_GAP;
                            p.text(
                                num_font,
                                (percent_x, text_y),
                                percent_text.as_str(),
                                theme.foreground,
                            );
                            p.text(
                                num_font,
                                (percent_x + percent_width + TRIGGER_ITEM_GAP, text_y),
                                count_text.as_str(),
                                theme.muted_foreground,
                            );
                        }
                        TriggerState::Indeterminate { .. } => {
                            let bar =
                                Rect::new(start, bar_y, TRIGGER_BAR_WIDTH, TRIGGER_BAR_HEIGHT);
                            p.rounded(bar, TRIGGER_BAR_HEIGHT * 0.5, theme.muted);
                            let (sweep_start, sweep_end) = sweep;
                            let span = (sweep_end - sweep_start).clamp(0.0, 1.0);
                            if span > 0.0 {
                                let fill_w = (TRIGGER_BAR_WIDTH * span).max(TRIGGER_BAR_HEIGHT);
                                let offset = (TRIGGER_BAR_WIDTH * sweep_start)
                                    .min(TRIGGER_BAR_WIDTH - fill_w)
                                    .max(0.0);
                                let fill =
                                    Rect::new(start + offset, bar_y, fill_w, TRIGGER_BAR_HEIGHT);
                                p.rounded(fill, TRIGGER_BAR_HEIGHT * 0.5, theme.accent);
                            }
                            let count_x = start + TRIGGER_BAR_WIDTH + TRIGGER_GAP;
                            p.text(
                                num_font,
                                (count_x, text_y),
                                count_text.as_str(),
                                theme.muted_foreground,
                            );
                        }
                    }
                });
            trigger
        });
        if matches!(state, TriggerState::Indeterminate { .. }) && animate_sweep {
            ui.request_repaint_after(SWEEP_REPAINT);
        }
        trigger
    }

    /// Declares the task drawer popover anchored to the status-bar trigger.
    pub(super) fn render_tasks_drawer(&mut self, ui: &mut Ui<'_>, trigger: &Response) {
        let show_overview = self.screen == Screen::Main;
        let mut action: Option<DrawerAction> = None;
        let drawn = ui
            .popover(trigger)
            .side(Side::Top)
            .align(Align::End)
            .w(DRAWER_WIDTH)
            .children(|ui| {
                self.tasks_drawer_body(ui, show_overview, &mut action);
            });
        if drawn.is_none() {
            return;
        }
        let Some(action) = action else {
            return;
        };
        match action {
            DrawerAction::Cancel(id) => {
                self.cancel_task(id);
            }
            DrawerAction::Retry(id) => {
                self.retry_task(id);
            }
            DrawerAction::Dismiss(id) => {
                self.dismiss_task(id);
            }
            DrawerAction::ClearHistory => {
                self.clear_task_history();
            }
            DrawerAction::Navigate(route) => {
                self.set_page(route.page);
                if let Some(tab) = route.settings_tab {
                    self.set_settings_tab(tab);
                }
            }
        }
    }

    fn tasks_drawer_body(
        &self,
        ui: &mut Ui<'_>,
        show_overview: bool,
        action: &mut Option<DrawerAction>,
    ) {
        ui.text(self.l10n.display("tasks-title"))
            .text_size(13.5)
            .font_semibold();
        ui.scroll()
            .w_fill()
            .max_h(DRAWER_SCROLL_MAX_HEIGHT)
            .scrollbar(Scrollbar::Auto)
            .scrollbar_gutter()
            .children(|ui| {
                ui.column().w_fill().gap(10).children(|ui| {
                    self.tasks_active_section(ui, action);
                    if show_overview {
                        self.tasks_overview_section(ui, action);
                    }
                    self.tasks_recent_section(ui, action);
                });
            });
        ui.text(format_args!(
            "{} {}",
            self.l10n.display("app-name"),
            env!("CARGO_PKG_VERSION")
        ))
        .text_size(10.5)
        .muted();
        if matches!(action, Some(DrawerAction::Navigate(_))) {
            ui.close_popover();
        }
    }

    fn tasks_active_section(&self, ui: &mut Ui<'_>, action: &mut Option<DrawerAction>) {
        let items: Vec<TaskItem> = self.tasks().active().to_vec();
        ui.column().w_fill().gap(3).children(|ui| {
            if items.is_empty() {
                ui.text(self.l10n.display("tasks-empty-active"))
                    .text_size(11.5)
                    .muted()
                    .my(2);
                return;
            }
            section_label(ui, &self.l10n.text("tasks-section-active"));
            for item in &items {
                active_task_row(ui, item, &self.l10n, action);
            }
        });
    }

    fn tasks_overview_section(&self, ui: &mut Ui<'_>, action: &mut Option<DrawerAction>) {
        let t = ui.theme();
        let unread = unread_total(self.threads.iter().map(|thread| thread.unread));
        let online = self.online_friend_count();
        let storage = self.inventory_storage.clone();
        let update_version = self
            .update
            .available
            .as_ref()
            .map(|info| info.version.clone());
        let connection = connection_alert(&self.conn);
        if unread == 0
            && online == 0
            && storage.is_none()
            && update_version.is_none()
            && connection.is_none()
        {
            return;
        }
        ui.column().w_fill().gap(3).children(|ui| {
            section_label(ui, &self.l10n.text("tasks-section-overview"));
            if unread > 0 {
                let label = self
                    .l10n
                    .text_with("chats-unread", &[("count", unread.to_string().as_str())]);
                overview_row(
                    ui,
                    "chat",
                    &label,
                    t.muted_foreground,
                    Some(TaskRoute {
                        page: Page::Chats,
                        settings_tab: None,
                    }),
                    action,
                    |_| {},
                );
            }
            if online > 0 {
                let label = self.l10n.text_with(
                    "status-online-friends",
                    &[("count", online.to_string().as_str())],
                );
                overview_row(
                    ui,
                    "users",
                    &label,
                    t.muted_foreground,
                    Some(TaskRoute {
                        page: Page::Contacts,
                        settings_tab: None,
                    }),
                    action,
                    |_| {},
                );
            }
            if let Some(storage) = &storage {
                let used = crate::format::bytes(storage.used_bytes);
                let total = crate::format::bytes(storage.ceiling());
                let label = self.l10n.text_with(
                    "inventory-storage",
                    &[("used", used.as_str()), ("total", total.as_str())],
                );
                let fraction = storage.fraction();
                overview_row(
                    ui,
                    "inbox",
                    &label,
                    t.muted_foreground,
                    Some(TaskRoute {
                        page: Page::Inventory,
                        settings_tab: None,
                    }),
                    action,
                    move |ui| {
                        if fraction >= 0.9 {
                            ui.progress(Some(fraction as f64))
                                .w(72)
                                .tone(cpui::Tone::Danger);
                        } else {
                            ui.progress(Some(fraction as f64)).w(72);
                        }
                    },
                );
            }
            if let Some(version) = &update_version {
                let label = self.l10n.text_with(
                    "settings-update-available",
                    &[("version", version.as_str())],
                );
                overview_row(
                    ui,
                    "download",
                    &label,
                    t.accent,
                    Some(TaskRoute {
                        page: Page::Settings,
                        settings_tab: Some(SettingsTab::About),
                    }),
                    action,
                    |_| {},
                );
            }
            if let Some(tone) = connection {
                let color = match tone {
                    ConnectionTone::Warning => t.warning,
                    ConnectionTone::Danger => t.danger,
                };
                let label = self.conn.label(&self.l10n);
                ui.row()
                    .w_fill()
                    .min_h(34)
                    .px(8)
                    .py(5)
                    .gap(8)
                    .items_center()
                    .rounded(8.0)
                    .bg(color.alpha(0.10))
                    .children(|ui| {
                        icon(ui, "alert", 13.0, color);
                        ui.text(label).text_size(12.0).truncate().w_fill();
                    });
            }
        });
    }

    fn tasks_recent_section(&self, ui: &mut Ui<'_>, action: &mut Option<DrawerAction>) {
        let history: Vec<TaskItem> = self.tasks().history().iter().cloned().collect();
        if history.is_empty() {
            return;
        }
        ui.column().w_fill().gap(3).children(|ui| {
            ui.row().w_fill().items_center().gap(6).children(|ui| {
                section_label(ui, &self.l10n.text("tasks-section-recent"));
                ui.spacer();
                let clear = self.l10n.text("tasks-clear");
                if ui
                    .button(clear.clone())
                    .ghost()
                    .small()
                    .tooltip(clear)
                    .clicked()
                {
                    *action = Some(DrawerAction::ClearHistory);
                }
            });
            for item in &history {
                recent_task_row(ui, item, &self.l10n, action);
            }
        });
    }
}

/// A row for an active task: progress ring, title, optional detail, trailing
/// percentage when determinate and an optional cancel button.
fn active_task_row(
    ui: &mut Ui<'_>,
    item: &TaskItem,
    l10n: &Localizer,
    action: &mut Option<DrawerAction>,
) {
    let t = ui.theme();
    let hover_bg = t.muted;
    let active_bg = t.secondary;
    let clickable = item.destination.is_some();
    let route = item.destination.map(task_route);
    let fraction = item.progress.fraction();
    let (_, response) = ui
        .row()
        .w_fill()
        .min_h(46)
        .px(8)
        .py(6)
        .gap(9)
        .items_center()
        .rounded(8.0)
        .when(clickable, move |row| {
            row.hover(move |s| s.bg(hover_bg))
                .active(move |s| s.bg(active_bg))
        })
        .children_with_response(|ui| {
            ui.progress_ring(fraction.map(f64::from)).size(20.0);
            ui.column().w_fill().min_w(0).gap(1).children(|ui| {
                ui.text(item.title.as_str())
                    .text_size(12.5)
                    .font_medium()
                    .truncate();
                if let Some(detail) = &item.detail {
                    ui.text(detail.as_str())
                        .text_size(11.0)
                        .muted()
                        .tabular_nums(true)
                        .truncate();
                }
            });
            if let Some(fraction) = fraction {
                ui.text(percent_label(l10n, percent_of(fraction)))
                    .text_size(11.0)
                    .muted()
                    .tabular_nums(true);
            }
            if item.can_cancel {
                let cancel = l10n.text("tasks-cancel");
                if icon_button_small(ui, "x", cancel) {
                    *action = Some(DrawerAction::Cancel(item.id));
                }
            }
        });
    if clickable {
        if response.hovered() {
            ui.set_cursor(CursorIcon::Pointer);
        }
        if response.clicked()
            && let Some(route) = route
        {
            *action = Some(DrawerAction::Navigate(route));
        }
    }
}

/// A row for a finished task: status icon, title, error or detail line, a
/// retry button when the task can be retried and a dismiss button.
fn recent_task_row(
    ui: &mut Ui<'_>,
    item: &TaskItem,
    l10n: &Localizer,
    action: &mut Option<DrawerAction>,
) {
    let t = ui.theme();
    let hover_bg = t.muted;
    let active_bg = t.secondary;
    let status = row_status(&item.status);
    let (icon_name, tone) = match status {
        RowStatus::Succeeded => (IconName::Check, t.success),
        RowStatus::Failed => (IconName::Warning, t.danger),
        RowStatus::Cancelled => (IconName::Ban, t.muted_foreground),
        RowStatus::Running => (IconName::Clock, t.accent),
    };
    let clickable = item.destination.is_some();
    let route = item.destination.map(task_route);
    let (_, response) = ui
        .row()
        .w_fill()
        .min_h(42)
        .px(8)
        .py(5)
        .gap(8)
        .items_center()
        .rounded(8.0)
        .when(clickable, move |row| {
            row.hover(move |s| s.bg(hover_bg))
                .active(move |s| s.bg(active_bg))
        })
        .children_with_response(|ui| {
            ui.icon(icon_name).size(14.0).text_color(tone);
            ui.column().w_fill().min_w(0).gap(1).children(|ui| {
                ui.text(item.title.as_str())
                    .text_size(12.5)
                    .font_medium()
                    .truncate();
                match &item.status {
                    TaskStatus::Failed(error) if !error.is_empty() => {
                        ui.text(error.as_str())
                            .text_size(11.0)
                            .text_color(t.danger)
                            .truncate();
                    }
                    _ => {
                        if let Some(detail) = &item.detail {
                            ui.text(detail.as_str())
                                .text_size(11.0)
                                .muted()
                                .tabular_nums(true)
                                .truncate();
                        }
                    }
                }
            });
            if item.can_retry
                && matches!(item.status, TaskStatus::Failed(_) | TaskStatus::Cancelled)
            {
                let retry = l10n.text("tasks-retry");
                if icon_button_small(ui, "refresh", retry) {
                    *action = Some(DrawerAction::Retry(item.id));
                }
            }
            let dismiss = l10n.text("tasks-dismiss");
            if icon_button_small(ui, "x", dismiss) {
                *action = Some(DrawerAction::Dismiss(item.id));
            }
        });
    if clickable {
        if response.hovered() {
            ui.set_cursor(CursorIcon::Pointer);
        }
        if response.clicked()
            && let Some(route) = route
        {
            *action = Some(DrawerAction::Navigate(route));
        }
    }
}

/// A compact clickable overview row: icon, label filling the rest and optional
/// trailing content (such as a storage progress bar).
fn overview_row<'a>(
    ui: &mut Ui<'a>,
    icon_name: &str,
    label: &str,
    tone: Color,
    route: Option<TaskRoute>,
    action: &mut Option<DrawerAction>,
    trailing: impl FnOnce(&mut Ui<'a>),
) {
    let t = ui.theme();
    let clickable = route.is_some();
    let hover_bg = t.muted;
    let active_bg = t.secondary;
    let (_, response) = ui
        .row()
        .w_fill()
        .min_h(34)
        .px(8)
        .py(5)
        .gap(8)
        .items_center()
        .rounded(8.0)
        .when(clickable, move |row| {
            row.hover(move |s| s.bg(hover_bg))
                .active(move |s| s.bg(active_bg))
        })
        .children_with_response(|ui| {
            icon(ui, icon_name, 13.0, tone);
            ui.text(label).text_size(12.0).truncate().w_fill();
            trailing(ui);
        });
    if clickable {
        if response.hovered() {
            ui.set_cursor(CursorIcon::Pointer);
        }
        if response.clicked()
            && let Some(route) = route
        {
            *action = Some(DrawerAction::Navigate(route));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trigger_state_maps_idle_determinate_and_indeterminate() {
        assert_eq!(
            trigger_state(OverallProgress {
                fraction: None,
                active: 0,
                indeterminate: 0,
            }),
            TriggerState::Idle
        );
        assert_eq!(
            trigger_state(OverallProgress {
                fraction: Some(0.62),
                active: 3,
                indeterminate: 1,
            }),
            TriggerState::Determinate {
                fraction: 0.62,
                percent: 62,
                active: 3,
            }
        );
        assert_eq!(
            trigger_state(OverallProgress {
                fraction: None,
                active: 2,
                indeterminate: 2,
            }),
            TriggerState::Indeterminate { active: 2 }
        );
    }

    #[test]
    fn trigger_state_clamps_and_ignores_non_finite_fractions() {
        assert_eq!(
            trigger_state(OverallProgress {
                fraction: Some(1.5),
                active: 1,
                indeterminate: 0,
            }),
            TriggerState::Determinate {
                fraction: 1.0,
                percent: 100,
                active: 1,
            }
        );
        assert_eq!(
            trigger_state(OverallProgress {
                fraction: Some(-0.25),
                active: 1,
                indeterminate: 0,
            }),
            TriggerState::Determinate {
                fraction: 0.0,
                percent: 0,
                active: 1,
            }
        );
        assert_eq!(
            trigger_state(OverallProgress {
                fraction: Some(f32::NAN),
                active: 1,
                indeterminate: 1,
            }),
            TriggerState::Indeterminate { active: 1 }
        );
    }

    #[test]
    fn percent_of_rounds_and_guards() {
        assert_eq!(percent_of(0.0), 0);
        assert_eq!(percent_of(0.624), 62);
        assert_eq!(percent_of(0.625), 63);
        assert_eq!(percent_of(1.0), 100);
        assert_eq!(percent_of(2.0), 100);
        assert_eq!(percent_of(-1.0), 0);
        assert_eq!(percent_of(f32::NAN), 0);
        assert_eq!(percent_of(f32::INFINITY), 0);
    }

    #[test]
    fn sweep_bounds_stays_inside_the_bar_like_cpui_progress() {
        for phase in [0.0, 0.1, 0.25, 0.5, 0.75, 0.9, 1.0] {
            let (start, end) = sweep_bounds(phase);
            assert!(start >= 0.0 && end <= 1.0, "phase {phase}: {start}..{end}");
            assert!(end >= start, "phase {phase}: {start}..{end}");
            let span = end - start;
            assert!(span <= SWEEP + 1e-6, "phase {phase}: span {span}");
            assert!(
                (end - start) > 0.0 || phase == 1.0 || phase == 0.0,
                "phase {phase}: empty sweep"
            );
        }
        assert_eq!(sweep_bounds(0.0), (0.0, SWEEP));
        assert_eq!(sweep_bounds(f32::NAN), (0.0, SWEEP));
        let (start, end) = sweep_bounds(0.5);
        assert!((start - 0.3).abs() < 1e-6, "start {start}");
        assert!((end - 0.7).abs() < 1e-6, "end {end}");
        let (start, end) = sweep_bounds(1.0);
        assert_eq!(end, 1.0);
        assert!(end - start < SWEEP);
    }

    #[test]
    fn task_route_maps_every_destination() {
        assert_eq!(
            task_route(TaskDestination::Chats),
            TaskRoute {
                page: Page::Chats,
                settings_tab: None,
            }
        );
        assert_eq!(
            task_route(TaskDestination::Inventory),
            TaskRoute {
                page: Page::Inventory,
                settings_tab: None,
            }
        );
        assert_eq!(
            task_route(TaskDestination::Mods),
            TaskRoute {
                page: Page::Mods,
                settings_tab: None,
            }
        );
        assert_eq!(
            task_route(TaskDestination::SettingsGame),
            TaskRoute {
                page: Page::Settings,
                settings_tab: Some(SettingsTab::Game),
            }
        );
        assert_eq!(
            task_route(TaskDestination::SettingsAbout),
            TaskRoute {
                page: Page::Settings,
                settings_tab: Some(SettingsTab::About),
            }
        );
    }

    #[test]
    fn row_status_classifies_terminal_states() {
        assert_eq!(row_status(&TaskStatus::Running), RowStatus::Running);
        assert_eq!(row_status(&TaskStatus::Succeeded), RowStatus::Succeeded);
        assert_eq!(
            row_status(&TaskStatus::Failed("network".into())),
            RowStatus::Failed
        );
        assert_eq!(row_status(&TaskStatus::Cancelled), RowStatus::Cancelled);
    }

    #[test]
    fn unread_total_sums_and_saturates() {
        assert_eq!(unread_total(std::iter::empty()), 0);
        assert_eq!(unread_total([0u32, 2, 3]), 5);
        assert_eq!(
            unread_total([u32::MAX, 5]),
            u32::MAX,
            "sum must not overflow"
        );
    }

    #[test]
    fn connection_alert_only_for_abnormal_states() {
        assert_eq!(connection_alert(&ConnState::Connected), None);
        assert_eq!(connection_alert(&ConnState::Demo), None);
        assert_eq!(
            connection_alert(&ConnState::Connecting),
            Some(ConnectionTone::Warning)
        );
        assert_eq!(
            connection_alert(&ConnState::Reconnecting(4)),
            Some(ConnectionTone::Warning)
        );
        assert_eq!(
            connection_alert(&ConnState::Offline),
            Some(ConnectionTone::Danger)
        );
    }
}

#[cfg(test)]
mod harness_tests {
    use super::*;
    use cpui::Key;
    use cpui_test::{Harness, Role, Setup};

    fn demo_harness(setup: Setup, page: Page) -> (Harness<Root>, tokio::runtime::Runtime) {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .unwrap();
        let handle = runtime.handle().clone();
        let (raw_tx, raw_rx) = async_channel::unbounded::<crate::state::UiEvent>();
        let (net_tx, _net_rx) = tokio::sync::mpsc::unbounded_channel();
        let net = crate::net::Net::spawn(&handle, "U-test".into(), net_tx).expect("net");
        let mods = crate::mods::ModsHandle::new(handle.clone(), raw_tx.clone(), true);
        let backend = crate::state::Backend {
            runtime: handle,
            net,
            mods,
            tx: raw_tx,
            rx: Some(raw_rx),
            prefs: crate::prefs::Prefs::for_demo(),
            demo: true,
            wake: std::sync::Arc::new(std::sync::Mutex::new(None)),
            session_cache: crate::state::test_session_cache(),
        };
        let mut root = Root::demo(backend);
        root.l10n = crate::i18n::Localizer::new(crate::i18n::Language::En);
        root.start();
        root.page = page;
        (Harness::with(setup, root), runtime)
    }

    #[test]
    fn status_bar_trigger_opens_drawer_navigates_and_escape_restores_focus() {
        let (mut harness, _runtime) = demo_harness(Setup::new().size(1160.0, 680.0), Page::Worlds);
        harness.frame();
        let title = harness.app.l10n.text("tasks-title");
        let version = format!(
            "{} {}",
            harness.app.l10n.text("app-name"),
            env!("CARGO_PKG_VERSION")
        );
        let trigger = harness.get(Role::Button, &title);
        assert_eq!(trigger.node.value(), Some(version.as_str()));
        assert!(trigger.rect().w > 0.0 && trigger.rect().h == 26.0);

        harness.click(Role::Button, &title);
        harness.advance(std::time::Duration::from_millis(220));
        let empty = harness.app.l10n.text("tasks-empty-active");
        harness.get(Role::Label, &empty);

        // The demo storage row opens Inventory and closes the drawer.
        let storage = harness
            .app
            .inventory_storage
            .as_ref()
            .expect("demo storage");
        let used = crate::format::bytes(storage.used_bytes);
        let total = crate::format::bytes(storage.ceiling());
        let storage_label = harness.app.l10n.text_with(
            "inventory-storage",
            &[("used", used.as_str()), ("total", total.as_str())],
        );
        // The same storage summary also sits on the status bar; the drawer's
        // row is the one above it.
        let mut rows: Vec<_> = harness
            .all(Role::Label)
            .into_iter()
            .filter(|element| element.name() == Some(storage_label.as_str()))
            .collect();
        rows.sort_by(|a, b| a.rect().y.total_cmp(&b.rect().y));
        let storage_row = rows.first().expect("storage overview row");
        assert!(rows.len() >= 2, "status bar and drawer both show storage");
        harness.click_at(storage_row.center());
        harness.advance(std::time::Duration::from_millis(220));
        assert_eq!(harness.app.page, Page::Inventory);
        assert!(harness.find(Role::Label, &empty).is_none());

        // Reopen, then Escape closes and returns focus to the trigger.
        harness.app.set_page(Page::Worlds);
        harness.frame();
        harness.click(Role::Button, &title);
        harness.advance(std::time::Duration::from_millis(220));
        harness.get(Role::Label, &empty);
        harness.key(Key::Escape);
        harness.advance(std::time::Duration::from_millis(220));
        assert!(harness.find(Role::Label, &empty).is_none());
        let focused = harness.focused().expect("focus returns to the trigger");
        assert_eq!(focused.name(), Some(title.as_str()));

        // Enter and Space on the focused trigger also toggle the drawer.
        harness.key(Key::Enter);
        harness.advance(std::time::Duration::from_millis(220));
        harness.get(Role::Label, &empty);
        harness.key(Key::Escape);
        harness.advance(std::time::Duration::from_millis(220));
        harness.key(Key::Space);
        harness.advance(std::time::Duration::from_millis(220));
        harness.get(Role::Label, &empty);
    }

    #[test]
    fn every_drawer_button_has_an_accessible_name_on_main_and_login() {
        let (mut harness, _runtime) = demo_harness(Setup::new().size(1160.0, 680.0), Page::Chats);
        harness.frame();
        let title = harness.app.l10n.text("tasks-title");
        harness.click(Role::Button, &title);
        harness.advance(std::time::Duration::from_millis(220));
        for button in harness.all(Role::Button) {
            assert!(
                button.name().is_some_and(|name| !name.is_empty()),
                "every button in the drawer must carry an accessible name"
            );
        }
        harness.key(Key::Escape);
        harness.advance(std::time::Duration::from_millis(220));

        harness.app.screen = Screen::Login;
        harness.frame();
        harness.click(Role::Button, &title);
        harness.advance(std::time::Duration::from_millis(220));
        let empty = harness.app.l10n.text("tasks-empty-active");
        harness.get(Role::Label, &empty);
        // Overview is hidden on the login screen.
        let overview = harness.app.l10n.text("tasks-section-overview");
        assert!(harness.find(Role::Label, &overview).is_none());
    }
}

#[cfg(test)]
mod row_harness_tests {
    use super::*;
    use cpui_test::{Harness, Role, Setup};

    struct ActiveRowProbe {
        item: TaskItem,
        action: Option<DrawerAction>,
    }

    impl cpui::App for ActiveRowProbe {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            let l10n = Localizer::new(crate::i18n::Language::En);
            ui.column().w(300).children(|ui| {
                active_task_row(ui, &self.item, &l10n, &mut self.action);
            });
        }
    }

    struct RecentRowProbe {
        item: TaskItem,
        action: Option<DrawerAction>,
    }

    impl cpui::App for RecentRowProbe {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            let l10n = Localizer::new(crate::i18n::Language::En);
            ui.column().w(300).children(|ui| {
                recent_task_row(ui, &self.item, &l10n, &mut self.action);
            });
        }
    }

    fn active_item(can_cancel: bool) -> TaskItem {
        TaskItem {
            id: 7,
            kind: crate::tasks::TaskKind::Download,
            title: "Downloading pack".into(),
            detail: Some("12 MiB of 24 MiB".into()),
            progress: crate::tasks::TaskProgress::Fraction(0.5),
            status: TaskStatus::Running,
            destination: Some(TaskDestination::Mods),
            can_cancel,
            can_retry: false,
        }
    }

    #[test]
    fn active_row_cancel_button_does_not_navigate_and_row_click_does() {
        let l10n = Localizer::new(crate::i18n::Language::En);
        let cancel = l10n.text("tasks-cancel");
        let mut harness = Harness::with(
            Setup::new().size(360.0, 120.0),
            ActiveRowProbe {
                item: active_item(true),
                action: None,
            },
        );
        harness.frame();
        let title = harness.get(Role::Label, "Downloading pack");
        assert!(title.rect().w > 0.0);
        // Percent text uses the localized key until locales land.
        harness.get(Role::Label, &l10n.text("tasks-percent"));

        harness.click(Role::Button, &cancel);
        assert!(matches!(harness.app.action, Some(DrawerAction::Cancel(7))));
        assert_eq!(harness.app.item.id, 7);

        let mut harness = Harness::with(
            Setup::new().size(360.0, 120.0),
            ActiveRowProbe {
                item: active_item(false),
                action: None,
            },
        );
        harness.frame();
        assert!(harness.find(Role::Button, &cancel).is_none());
        let title = harness.get(Role::Label, "Downloading pack");
        harness.click_at(title.center());
        assert!(matches!(
            harness.app.action,
            Some(DrawerAction::Navigate(TaskRoute {
                page: Page::Mods,
                settings_tab: None,
            }))
        ));
    }

    #[test]
    fn active_row_without_destination_is_not_clickable() {
        let mut item = active_item(false);
        item.destination = None;
        item.progress = crate::tasks::TaskProgress::Indeterminate;
        let mut harness = Harness::with(
            Setup::new().size(360.0, 120.0),
            ActiveRowProbe { item, action: None },
        );
        harness.frame();
        let title = harness.get(Role::Label, "Downloading pack");
        harness.click_at(title.center());
        assert!(harness.app.action.is_none());
        // No fake percentage for indeterminate work.
        let l10n = Localizer::new(crate::i18n::Language::En);
        assert!(
            harness
                .find(Role::Label, &l10n.text("tasks-percent"))
                .is_none()
        );
    }

    #[test]
    fn recent_row_failed_shows_error_and_retry_and_dismiss_work() {
        let l10n = Localizer::new(crate::i18n::Language::En);
        let retry = l10n.text("tasks-retry");
        let dismiss = l10n.text("tasks-dismiss");
        let item = TaskItem {
            id: 9,
            kind: crate::tasks::TaskKind::Mods,
            title: "Install mod".into(),
            detail: Some("old detail".into()),
            progress: crate::tasks::TaskProgress::Fraction(0.2),
            status: TaskStatus::Failed("network down".into()),
            destination: Some(TaskDestination::SettingsAbout),
            can_cancel: false,
            can_retry: true,
        };
        let mut harness = Harness::with(
            Setup::new().size(360.0, 140.0),
            RecentRowProbe { item, action: None },
        );
        harness.frame();
        harness.get(Role::Label, "network down");
        assert!(harness.find(Role::Label, "old detail").is_none());

        harness.click(Role::Button, &retry);
        assert!(matches!(harness.app.action, Some(DrawerAction::Retry(9))));
        harness.app.action = None;
        harness.frame();
        harness.click(Role::Button, &dismiss);
        assert!(matches!(harness.app.action, Some(DrawerAction::Dismiss(9))));

        // Clicking the row itself navigates instead of retrying or dismissing.
        harness.app.action = None;
        harness.frame();
        let title = harness.get(Role::Label, "Install mod");
        harness.click_at(title.center());
        assert!(matches!(
            harness.app.action,
            Some(DrawerAction::Navigate(TaskRoute {
                page: Page::Settings,
                settings_tab: Some(SettingsTab::About),
            }))
        ));
    }

    #[test]
    fn recent_row_succeeded_and_cancelled_have_their_own_affordances() {
        let l10n = Localizer::new(crate::i18n::Language::En);
        let retry = l10n.text("tasks-retry");
        let dismiss = l10n.text("tasks-dismiss");

        let mut succeeded = TaskItem {
            id: 11,
            kind: crate::tasks::TaskKind::Download,
            title: "Done".into(),
            detail: Some("saved".into()),
            progress: crate::tasks::TaskProgress::Fraction(1.0),
            status: TaskStatus::Succeeded,
            destination: None,
            can_cancel: false,
            can_retry: true,
        };
        succeeded.can_retry = false;
        let mut harness = Harness::with(
            Setup::new().size(360.0, 140.0),
            RecentRowProbe {
                item: succeeded,
                action: None,
            },
        );
        harness.frame();
        harness.get(Role::Label, "saved");
        assert!(harness.find(Role::Button, &retry).is_none());
        harness.get(Role::Button, &dismiss);

        let cancelled = TaskItem {
            id: 12,
            kind: crate::tasks::TaskKind::Sync,
            title: "Cancelled".into(),
            detail: None,
            progress: crate::tasks::TaskProgress::Indeterminate,
            status: TaskStatus::Cancelled,
            destination: None,
            can_cancel: false,
            can_retry: true,
        };
        let mut harness = Harness::with(
            Setup::new().size(360.0, 140.0),
            RecentRowProbe {
                item: cancelled,
                action: None,
            },
        );
        harness.frame();
        harness.get(Role::Button, &retry);
        harness.get(Role::Button, &dismiss);
    }
}
