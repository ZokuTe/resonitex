//! Unified task drawer: the status-bar trigger and its popover panel.
//!
//! The trigger lives on the right of the 26px status bar (both on the login
//! screen and in the shell) and toggles a CPUI popover that opens upward from
//! the bottom-right corner. The drawer shows active tasks, a small overview
//! (main screen only) and recent task history.

use std::time::Duration;

use cpui::{
    Align, Color, CursorIcon, Font, IconName, Key, Motion, Rect, Response, Scrollbar, Side, Sizing,
    Ui,
};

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
    let percent = percent.to_string();
    l10n.text_with("tasks-percent", &[("percent", percent.as_str())])
}

fn active_count_label(l10n: &Localizer, active: usize) -> String {
    let active = active.to_string();
    l10n.text_with("tasks-active-count", &[("count", active.as_str())])
}

fn action_label(l10n: &Localizer, key: &str, title: &str) -> String {
    format!("{}: {}", l10n.text(key), title)
}

/// A localized description of where a row goes, for accessible names.
pub(crate) fn task_route_label(l10n: &Localizer, route: TaskRoute) -> String {
    match route.page {
        Page::Chats => l10n.text("chats-title"),
        Page::Worlds => l10n.text("nav-worlds"),
        Page::Discover => l10n.text("discover-title"),
        Page::Mods => l10n.text("mods-title"),
        Page::Status => l10n.text("nav-status"),
        Page::Inventory => l10n.text("nav-inventory"),
        Page::Contacts => l10n.text("contacts-title"),
        Page::Activity => l10n.text("activity-title"),
        Page::Settings => match route.settings_tab {
            Some(tab) => format!(
                "{} — {}",
                l10n.text("settings-title"),
                l10n.text(tab.label_key())
            ),
            None => l10n.text("settings-title"),
        },
    }
}

/// Accessible name shared by clickable task and overview rows.
pub(crate) fn row_accessible_label(l10n: &Localizer, title: &str, route: TaskRoute) -> String {
    format!("{title} — {}", task_route_label(l10n, route))
}

/// Eases the trigger's determinate bar only while focused and with motion on;
/// otherwise snaps to the fraction without asking for more frames.
fn trigger_fraction(ui: &mut Ui<'_>, state: TriggerState) -> f32 {
    let (target, determinate) = match state {
        TriggerState::Determinate { fraction, .. } => (fraction, true),
        _ => (0.0, false),
    };
    let animate = determinate && ui.window_focused() && ui.theme().motion > 0.0;
    if animate {
        ui.animate("tasks-trigger-fraction", target)
    } else {
        ui.animate_with("tasks-trigger-fraction", target, Motion::new(0.0))
    }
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
        let combined_text = match state {
            TriggerState::Determinate { .. } => format!("{percent_text} · {count_text}"),
            _ => String::new(),
        };
        let value_text = match state {
            TriggerState::Idle => version_text.as_str(),
            TriggerState::Determinate { .. } => combined_text.as_str(),
            TriggerState::Indeterminate { .. } => count_text.as_str(),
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

        let eased_fraction = trigger_fraction(ui, state);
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
                    .aria_label(title.as_str())
                    .aria_value(value_text)
                    .when_some(
                        match state {
                            TriggerState::Determinate { fraction, .. } => {
                                Some((fraction as f64, 0.0, 1.0))
                            }
                            _ => None,
                        },
                        |button, (value, min, max)| button.aria_range(value, min, max),
                    )
                    .tooltip(title.as_str())
                    .response()
            });
            if trigger.hovered() {
                ui.set_cursor(CursorIcon::Pointer);
            }
            let hovered = trigger.hovered();
            ui.canvas(width, TRIGGER_HEIGHT)
                .pointer_events_none()
                .paint(|p| {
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
        &mut self,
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
                    ui.key("tasks-active", |ui| {
                        self.tasks_active_section(ui, action);
                    });
                    if show_overview {
                        ui.key("tasks-overview", |ui| {
                            self.tasks_overview_section(ui, action);
                        });
                    }
                    ui.key("tasks-recent", |ui| {
                        self.tasks_recent_section(ui, action);
                    });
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
        let items = self.tasks().active();
        let allow_navigation = self.screen != Screen::Login;
        ui.column().w_fill().gap(3).children(|ui| {
            if items.is_empty() {
                ui.text(self.l10n.display("tasks-empty-active"))
                    .text_size(11.5)
                    .muted()
                    .my(2);
                return;
            }
            section_label(ui, &self.l10n.text("tasks-section-active"));
            for item in items {
                active_task_row(ui, item, &self.l10n, action, allow_navigation);
            }
        });
    }

    fn tasks_overview_section(&mut self, ui: &mut Ui<'_>, action: &mut Option<DrawerAction>) {
        let unread = self.cached_unread_total();
        let online = self.cached_online_friend_count();
        let t = ui.theme();
        let l10n = &self.l10n;
        let storage = self.inventory_storage.as_ref();
        let update_version = self
            .update
            .available
            .as_ref()
            .map(|info| info.version.as_str());
        let connection = connection_alert(&self.conn);
        let conn_label = connection.map(|_| self.conn.label(l10n));
        if unread == 0
            && online == 0
            && storage.is_none()
            && update_version.is_none()
            && connection.is_none()
        {
            return;
        }
        ui.column().w_fill().gap(3).children(|ui| {
            section_label(ui, &l10n.text("tasks-section-overview"));
            if unread > 0 {
                let count = unread.to_string();
                let label = l10n.text_with("chats-unread", &[("count", count.as_str())]);
                overview_row(
                    ui,
                    l10n,
                    OverviewRowSpec {
                        key: "overview-unread",
                        icon: "chat",
                        label: &label,
                        tone: t.muted_foreground,
                        route: Some(TaskRoute {
                            page: Page::Chats,
                            settings_tab: None,
                        }),
                    },
                    action,
                    |_| {},
                );
            }
            if online > 0 {
                let count = online.to_string();
                let label = l10n.text_with("status-online-friends", &[("count", count.as_str())]);
                overview_row(
                    ui,
                    l10n,
                    OverviewRowSpec {
                        key: "overview-online",
                        icon: "users",
                        label: &label,
                        tone: t.muted_foreground,
                        route: Some(TaskRoute {
                            page: Page::Contacts,
                            settings_tab: None,
                        }),
                    },
                    action,
                    |_| {},
                );
            }
            if let Some(storage) = storage {
                let used = crate::format::bytes(storage.used_bytes);
                let total = crate::format::bytes(storage.ceiling());
                let label = l10n.text_with(
                    "inventory-storage",
                    &[("used", used.as_str()), ("total", total.as_str())],
                );
                let fraction = storage.fraction();
                overview_row(
                    ui,
                    l10n,
                    OverviewRowSpec {
                        key: "overview-storage",
                        icon: "inbox",
                        label: &label,
                        tone: t.muted_foreground,
                        route: Some(TaskRoute {
                            page: Page::Inventory,
                            settings_tab: None,
                        }),
                    },
                    action,
                    |ui| {
                        let progress = ui
                            .progress(Some(fraction as f64))
                            .w(72)
                            .aria_label(label.as_str());
                        if fraction >= 0.9 {
                            progress.tone(cpui::Tone::Danger);
                        } else {
                            drop(progress);
                        }
                    },
                );
            }
            if let Some(version) = update_version {
                let label = l10n.text_with("settings-update-available", &[("version", version)]);
                overview_row(
                    ui,
                    l10n,
                    OverviewRowSpec {
                        key: "overview-update",
                        icon: "download",
                        label: &label,
                        tone: t.accent,
                        route: Some(TaskRoute {
                            page: Page::Settings,
                            settings_tab: Some(SettingsTab::About),
                        }),
                    },
                    action,
                    |_| {},
                );
            }
            if let Some(tone) = connection {
                let color = match tone {
                    ConnectionTone::Warning => t.warning,
                    ConnectionTone::Danger => t.danger,
                };
                let label = conn_label.as_deref().unwrap_or_default();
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
        let history = self.tasks().history();
        if history.is_empty() {
            return;
        }
        let allow_navigation = self.screen != Screen::Login;
        ui.column().w_fill().gap(3).children(|ui| {
            ui.row().w_fill().items_center().gap(6).children(|ui| {
                section_label(ui, &self.l10n.text("tasks-section-recent"));
                ui.spacer();
                let clear = self.l10n.text("tasks-clear");
                if ui
                    .button(clear.as_str())
                    .ghost()
                    .small()
                    .tooltip(clear.as_str())
                    .clicked()
                {
                    *action = Some(DrawerAction::ClearHistory);
                }
            });
            for item in history {
                recent_task_row(ui, item, &self.l10n, action, allow_navigation);
            }
        });
    }
}

/// Size and padding of a drawer row's box.
#[derive(Clone, Copy)]
struct DrawerRowLayout {
    min_h: f32,
    px: f32,
    py: f32,
    gap: f32,
}

/// Shared shell for clickable drawer rows: the container handles pointer hover
/// and presses, while a focusable transparent canvas provides an accessible
/// link, a focus ring and Enter/Space activation without intercepting the
/// inner action buttons.
fn drawer_row<'a>(
    ui: &mut Ui<'a>,
    layout: DrawerRowLayout,
    control: Option<(TaskRoute, &str)>,
    action: &mut Option<DrawerAction>,
    content: impl FnOnce(&mut Ui<'a>, &mut Option<DrawerAction>),
) {
    let t = ui.theme();
    let hover_bg = t.muted;
    let active_bg = t.secondary;
    let route = control.map(|(route, _)| route);
    let label = control.map(|(_, label)| label).unwrap_or_default();
    let (_, response) = ui
        .stack()
        .w_fill()
        .min_h(layout.min_h)
        .rounded(8.0)
        .when(route.is_some(), move |row| {
            row.hover(move |s| s.bg(hover_bg))
                .active(move |s| s.bg(active_bg))
        })
        .children_with_response(|ui| {
            if let Some(route) = route {
                let control = ui
                    .canvas(Sizing::FILL, Sizing::FILL)
                    .focusable()
                    .keys(&[Key::Enter, Key::Space])
                    .rounded(8.0)
                    .aria_role(cpui::accesskit::Role::Link)
                    .aria_label(label)
                    .paint(|_| {});
                if control.clicked()
                    || ui.key_pressed_on(&control, Key::Enter)
                    || ui.key_pressed_on(&control, Key::Space)
                {
                    *action = Some(DrawerAction::Navigate(route));
                }
            }
            ui.row()
                .w_fill()
                .min_h(layout.min_h)
                .px(layout.px)
                .py(layout.py)
                .gap(layout.gap)
                .items_center()
                .children(|ui| content(ui, action));
        });
    if route.is_some() {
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

/// A row for an active task: progress ring, title, optional detail, trailing
/// percentage when determinate and an optional cancel button.
fn active_task_row(
    ui: &mut Ui<'_>,
    item: &TaskItem,
    l10n: &Localizer,
    action: &mut Option<DrawerAction>,
    allow_navigation: bool,
) {
    ui.key(item.id, |ui| {
        let route = if allow_navigation {
            item.destination.map(task_route)
        } else {
            None
        };
        let accessible = route.map(|route| row_accessible_label(l10n, &item.title, route));
        let fraction = item.progress.fraction();
        drawer_row(
            ui,
            DrawerRowLayout {
                min_h: 46.0,
                px: 8.0,
                py: 6.0,
                gap: 9.0,
            },
            route.zip(accessible.as_deref()),
            action,
            |ui, action| {
                let ring = ui
                    .progress_ring(fraction.map(f64::from))
                    .size(20.0)
                    .aria_label(item.title.as_str());
                if let Some(fraction) = fraction {
                    ring.aria_value(percent_label(l10n, percent_of(fraction)));
                } else {
                    drop(ring);
                }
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
                    let cancel = action_label(l10n, "tasks-cancel", &item.title);
                    if icon_button_small(ui, "x", cancel) {
                        *action = Some(DrawerAction::Cancel(item.id));
                    }
                }
            },
        );
    });
}

/// A row for a finished task: status icon, title, error or detail line, a
/// retry button when the task can be retried and a dismiss button.
fn recent_task_row(
    ui: &mut Ui<'_>,
    item: &TaskItem,
    l10n: &Localizer,
    action: &mut Option<DrawerAction>,
    allow_navigation: bool,
) {
    ui.key(item.id, |ui| {
        let t = ui.theme();
        let status = row_status(&item.status);
        let (icon_name, tone) = match status {
            RowStatus::Succeeded => (IconName::Check, t.success),
            RowStatus::Failed => (IconName::Warning, t.danger),
            RowStatus::Cancelled => (IconName::Ban, t.muted_foreground),
            RowStatus::Running => (IconName::Clock, t.accent),
        };
        let route = if allow_navigation {
            item.destination.map(task_route)
        } else {
            None
        };
        let accessible = route.map(|route| row_accessible_label(l10n, &item.title, route));
        drawer_row(
            ui,
            DrawerRowLayout {
                min_h: 42.0,
                px: 8.0,
                py: 5.0,
                gap: 8.0,
            },
            route.zip(accessible.as_deref()),
            action,
            |ui, action| {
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
                    let retry = action_label(l10n, "tasks-retry", &item.title);
                    if icon_button_small(ui, "refresh", retry) {
                        *action = Some(DrawerAction::Retry(item.id));
                    }
                }
                let dismiss = action_label(l10n, "tasks-dismiss", &item.title);
                if icon_button_small(ui, "x", dismiss) {
                    *action = Some(DrawerAction::Dismiss(item.id));
                }
            },
        );
    });
}

struct OverviewRowSpec<'a> {
    key: &'static str,
    icon: &'a str,
    label: &'a str,
    tone: Color,
    route: Option<TaskRoute>,
}

/// A compact clickable overview row: icon, label filling the rest and optional
/// trailing content (such as a storage progress bar).
fn overview_row<'u, 'a>(
    ui: &mut Ui<'u>,
    l10n: &Localizer,
    spec: OverviewRowSpec<'a>,
    action: &mut Option<DrawerAction>,
    trailing: impl FnOnce(&mut Ui<'u>),
) {
    let OverviewRowSpec {
        key,
        icon: icon_name,
        label,
        tone,
        route,
    } = spec;
    ui.key(key, |ui| {
        let accessible = route.map(|route| row_accessible_label(l10n, label, route));
        drawer_row(
            ui,
            DrawerRowLayout {
                min_h: 34.0,
                px: 8.0,
                py: 5.0,
                gap: 8.0,
            },
            route.zip(accessible.as_deref()),
            action,
            |ui, _action| {
                icon(ui, icon_name, 13.0, tone);
                ui.text(label).text_size(12.0).truncate().w_fill();
                trailing(ui);
            },
        );
    });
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
    fn row_accessible_labels_include_title_and_localized_destination() {
        let l10n = Localizer::new(crate::i18n::Language::En);
        let mods = task_route(TaskDestination::Mods);
        assert_eq!(task_route_label(&l10n, mods), l10n.text("mods-title"));
        let label = row_accessible_label(&l10n, "Downloading pack", mods);
        assert_eq!(
            label,
            format!("Downloading pack — {}", l10n.text("mods-title"))
        );
        assert!(!label.contains("mods-title"), "raw key fallback: {label}");
        let about = task_route(TaskDestination::SettingsAbout);
        assert_eq!(
            task_route_label(&l10n, about),
            format!(
                "{} — {}",
                l10n.text("settings-title"),
                l10n.text("settings-tab-about")
            )
        );
    }

    #[test]
    fn drawer_strings_exist_in_every_language() {
        let plain_keys = [
            "app-name",
            "tasks-title",
            "tasks-empty-active",
            "tasks-section-active",
            "tasks-section-overview",
            "tasks-section-recent",
            "tasks-cancel",
            "tasks-retry",
            "tasks-dismiss",
            "tasks-clear",
            "chats-title",
            "nav-worlds",
            "discover-title",
            "mods-title",
            "nav-status",
            "nav-inventory",
            "contacts-title",
            "activity-title",
            "settings-title",
            "settings-tab-account",
            "settings-tab-appearance",
            "settings-tab-notifications",
            "settings-tab-game",
            "settings-tab-data",
            "settings-tab-about",
        ];
        let formatted_keys = [
            ("tasks-percent", "percent", "50"),
            ("tasks-active-count", "count", "3"),
            ("chats-unread", "count", "2"),
            ("status-online-friends", "count", "2"),
            ("settings-update-available", "version", "1.2.3"),
        ];
        for language in crate::i18n::Language::ALL {
            let l10n = Localizer::new(language);
            for key in plain_keys {
                let value = l10n.text(key);
                assert!(!value.is_empty(), "{}: {key}", language.code());
                assert_ne!(value, key, "{}: {key}", language.code());
            }
            for (key, arg, value) in formatted_keys {
                let text = l10n.text_with(key, &[(arg, value)]);
                assert_ne!(text, key, "{}: {key}", language.code());
                assert!(
                    text.contains(value),
                    "{}: {key} did not include {value}: {text}",
                    language.code()
                );
            }
            let storage =
                l10n.text_with("inventory-storage", &[("used", "1 GB"), ("total", "5 GB")]);
            assert_ne!(storage, "inventory-storage", "{}", language.code());
            assert!(
                storage.contains("1 GB") && storage.contains("5 GB"),
                "{}: {storage}",
                language.code()
            );
        }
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
    use crate::i18n::Language;
    use crate::state::ThreadView;
    use crate::tasks::{StartTask, TaskKind, TaskProgress};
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
        root.l10n = Localizer::new(Language::En);
        root.start();
        root.page = page;
        (Harness::with(setup, root), runtime)
    }

    fn open_drawer(harness: &mut Harness<Root>) -> String {
        harness.frame();
        let title = harness.app.l10n.text("tasks-title");
        harness.click(Role::Button, &title);
        harness.advance(std::time::Duration::from_millis(220));
        title
    }

    fn focused_name<A: cpui::App>(harness: &Harness<A>) -> Option<String> {
        harness.focused().and_then(|f| f.name().map(str::to_string))
    }

    fn focus_named<A: cpui::App>(harness: &mut Harness<A>, name: &str) {
        for _ in 0..20 {
            if focused_name(harness).as_deref() == Some(name) {
                return;
            }
            harness.key(Key::Tab);
        }
        assert_eq!(
            focused_name(harness).as_deref(),
            Some(name),
            "focus did not reach {name:?} within 20 Tab presses"
        );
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
        assert_ne!(empty, "tasks-empty-active");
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
        let storage_route = TaskRoute {
            page: Page::Inventory,
            settings_tab: None,
        };
        let storage_row = row_accessible_label(&harness.app.l10n, &storage_label, storage_route);
        let row = harness.get(Role::Link, &storage_row);
        assert!(row.rect().w > 0.0 && row.rect().h > 0.0);
        harness.click(Role::Link, &storage_row);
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
    fn storage_is_only_in_the_drawer_and_survives_leaving_inventory() {
        let (mut harness, _runtime) = demo_harness(Setup::new().size(1160.0, 680.0), Page::Worlds);
        harness.frame();
        let storage = harness
            .app
            .inventory_storage
            .as_ref()
            .expect("demo storage")
            .clone();
        let used = crate::format::bytes(storage.used_bytes);
        let total = crate::format::bytes(storage.ceiling());
        let storage_label = harness.app.l10n.text_with(
            "inventory-storage",
            &[("used", used.as_str()), ("total", total.as_str())],
        );
        let storage_row = row_accessible_label(
            &harness.app.l10n,
            &storage_label,
            TaskRoute {
                page: Page::Inventory,
                settings_tab: None,
            },
        );
        // Closed drawer: the status bar must not duplicate storage usage.
        assert!(harness.find(Role::Label, &storage_label).is_none());
        assert!(harness.find(Role::Link, &storage_row).is_none());
        assert!(
            harness
                .find(Role::ProgressIndicator, &storage_label)
                .is_none()
        );

        let _title = open_drawer(&mut harness);
        harness.get(Role::Link, &storage_row);

        // Navigate to Inventory through the drawer, then leave again: storage
        // stays available for the drawer even though the inventory page was
        // unloaded.
        harness.click(Role::Link, &storage_row);
        harness.advance(std::time::Duration::from_millis(220));
        assert_eq!(harness.app.page, Page::Inventory);
        harness.app.set_page(Page::Worlds);
        harness.frame();
        assert!(harness.find(Role::Label, &storage_label).is_none());
        let _title = open_drawer(&mut harness);
        harness.get(Role::Link, &storage_row);
    }

    #[test]
    fn populated_drawer_shows_active_recent_overview_rows_and_controls() {
        let (mut harness, _runtime) = demo_harness(Setup::new().size(1160.0, 900.0), Page::Worlds);
        let active = harness.app.start_task_for_test(
            StartTask::new(TaskKind::Download, "Downloading pack")
                .detail("12 MiB of 24 MiB")
                .progress(TaskProgress::Fraction(0.5))
                .destination(TaskDestination::Mods)
                .can_cancel(true),
        );
        harness.app.set_task_cancel(active, |_| {});
        let failed = harness.app.start_task_for_test(
            StartTask::new(TaskKind::Mods, "Install mod")
                .progress(TaskProgress::Fraction(0.2))
                .destination(TaskDestination::SettingsAbout)
                .can_retry(true),
        );
        assert!(harness.app.fail_task(failed, "network down"));
        harness.app.update.available = Some(crate::update::UpdateInfo {
            version: "9.9.9".into(),
            url: String::new(),
        });
        harness.app.threads = vec![std::sync::Arc::new(ThreadView {
            peer_id: "U-DemoMori".into(),
            name: "Mori".into(),
            preview: "hello".into(),
            at: chrono::Utc::now(),
            unread: 2,
            pinned: false,
        })];
        harness.app.threads_revision = harness.app.threads_revision.wrapping_add(1);

        let title = open_drawer(&mut harness);
        let l10n = Localizer::new(Language::En);
        for key in [
            "tasks-section-active",
            "tasks-section-overview",
            "tasks-section-recent",
        ] {
            let text = l10n.text(key);
            assert_ne!(text, key);
            let shown = text.to_uppercase();
            assert_ne!(shown, key.to_uppercase(), "raw key fallback must not pass");
            harness.get(Role::Label, &shown);
        }

        // Active row: formatted progress, labeled indicator, link control and
        // contextual cancel button.
        let active_route = task_route(TaskDestination::Mods);
        let active_row = row_accessible_label(&l10n, "Downloading pack", active_route);
        assert!(!active_row.contains("tasks-"));
        harness.get(Role::Link, &active_row);
        let percent = l10n.text_with("tasks-percent", &[("percent", "50")]);
        assert_ne!(percent, "tasks-percent");
        harness.get(Role::Label, &percent);
        assert!(harness.find(Role::Label, "tasks-percent").is_none());
        let ring = harness.get(Role::ProgressIndicator, "Downloading pack");
        assert_eq!(ring.node.value(), Some(percent.as_str()));
        assert_eq!(ring.node.numeric_value(), Some(0.5));
        assert_eq!(ring.node.min_numeric_value(), Some(0.0));
        assert_eq!(ring.node.max_numeric_value(), Some(1.0));
        let cancel = format!("{}: {}", l10n.text("tasks-cancel"), "Downloading pack");
        assert!(!cancel.contains("tasks-cancel"));
        harness.get(Role::Button, &cancel);

        // Recent row: error line, retry/dismiss actions, link control.
        harness.get(Role::Label, "network down");
        let retry = format!("{}: {}", l10n.text("tasks-retry"), "Install mod");
        let dismiss = format!("{}: {}", l10n.text("tasks-dismiss"), "Install mod");
        assert!(!retry.contains("tasks-retry"));
        assert!(!dismiss.contains("tasks-dismiss"));
        harness.get(Role::Button, &retry);
        harness.get(Role::Button, &dismiss);
        let recent_route = task_route(TaskDestination::SettingsAbout);
        let recent_row = row_accessible_label(&l10n, "Install mod", recent_route);
        assert!(!recent_row.contains("tasks-") && !recent_row.contains("settings-tab-about"));
        harness.get(Role::Link, &recent_row);

        // Overview rows: unread, online friends, storage (with labeled progress)
        // and update available.
        let unread_label = l10n.text_with("chats-unread", &[("count", "2")]);
        let unread_route = TaskRoute {
            page: Page::Chats,
            settings_tab: None,
        };
        let unread_row = row_accessible_label(&l10n, &unread_label, unread_route);
        harness.get(Role::Link, &unread_row);
        let online = harness.app.online_friend_count();
        assert!(online > 0, "demo has an online friend");
        let online_count = online.to_string();
        let online_label =
            l10n.text_with("status-online-friends", &[("count", online_count.as_str())]);
        let online_row = row_accessible_label(
            &l10n,
            &online_label,
            TaskRoute {
                page: Page::Contacts,
                settings_tab: None,
            },
        );
        harness.get(Role::Link, &online_row);
        let storage = harness
            .app
            .inventory_storage
            .as_ref()
            .expect("demo storage");
        let used = crate::format::bytes(storage.used_bytes);
        let total = crate::format::bytes(storage.ceiling());
        let storage_label = l10n.text_with(
            "inventory-storage",
            &[("used", used.as_str()), ("total", total.as_str())],
        );
        let storage_row = row_accessible_label(
            &l10n,
            &storage_label,
            TaskRoute {
                page: Page::Inventory,
                settings_tab: None,
            },
        );
        harness.get(Role::Link, &storage_row);
        let storage_progress = harness.get(Role::ProgressIndicator, &storage_label);
        assert_eq!(
            storage_progress.node.numeric_value(),
            Some(storage.fraction() as f64)
        );
        let update_label = l10n.text_with("settings-update-available", &[("version", "9.9.9")]);
        let update_row = row_accessible_label(
            &l10n,
            &update_label,
            TaskRoute {
                page: Page::Settings,
                settings_tab: Some(SettingsTab::About),
            },
        );
        harness.get(Role::Link, &update_row);

        // Every button in the populated drawer is named, and none name a raw key.
        for button in harness.all(Role::Button) {
            let name = button.name().expect("named button");
            assert!(!name.is_empty());
            assert_ne!(name, "tasks-cancel");
            assert_ne!(name, "tasks-retry");
            assert_ne!(name, "tasks-dismiss");
            assert_ne!(name, "tasks-clear");
        }

        // Keyboard activation of an overview link closes the drawer and navigates.
        harness.key(Key::Escape);
        harness.advance(std::time::Duration::from_millis(220));
        harness.click(Role::Button, &title);
        harness.advance(std::time::Duration::from_millis(220));
        let active_row_el = harness.get(Role::Link, &active_row);
        focus_named(&mut harness, &active_row);
        assert_eq!(focused_name(&harness).as_deref(), Some(active_row.as_str()));
        assert!(active_row_el.rect().w > 0.0);
        harness.key(Key::Enter);
        harness.advance(std::time::Duration::from_millis(220));
        assert_eq!(harness.app.page, Page::Mods);
        assert!(harness.find(Role::Link, &active_row).is_none());
    }

    #[test]
    fn overview_row_focus_survives_dynamic_overview_changes() {
        let (mut harness, _runtime) = demo_harness(Setup::new().size(1160.0, 900.0), Page::Worlds);
        harness.app.threads = vec![std::sync::Arc::new(ThreadView {
            peer_id: "U-DemoMori".into(),
            name: "Mori".into(),
            preview: "hello".into(),
            at: chrono::Utc::now(),
            unread: 2,
            pinned: false,
        })];
        harness.app.threads_revision = harness.app.threads_revision.wrapping_add(1);
        harness.app.update.available = None;
        let _title = open_drawer(&mut harness);
        let l10n = Localizer::new(Language::En);

        let online = harness.app.online_friend_count();
        assert!(online > 0, "demo has an online friend");
        let online_count = online.to_string();
        let online_label =
            l10n.text_with("status-online-friends", &[("count", online_count.as_str())]);
        let online_row = row_accessible_label(
            &l10n,
            &online_label,
            TaskRoute {
                page: Page::Contacts,
                settings_tab: None,
            },
        );
        let unread_label = l10n.text_with("chats-unread", &[("count", "2")]);
        let unread_row = row_accessible_label(
            &l10n,
            &unread_label,
            TaskRoute {
                page: Page::Chats,
                settings_tab: None,
            },
        );
        harness.get(Role::Link, &unread_row);
        harness.get(Role::Link, &online_row);
        focus_named(&mut harness, &online_row);

        // Unread row before online disappears: online keeps focus via its key.
        harness.app.threads.clear();
        harness.app.threads_revision = harness.app.threads_revision.wrapping_add(1);
        harness.frame();
        assert!(harness.find(Role::Link, &unread_row).is_none());
        assert_eq!(
            focused_name(&harness).as_deref(),
            Some(online_row.as_str()),
            "overview row focus must follow its stable key"
        );

        // Unread returns and update appears (None -> Some): still on online.
        harness.app.threads = vec![std::sync::Arc::new(ThreadView {
            peer_id: "U-DemoMori".into(),
            name: "Mori".into(),
            preview: "hello".into(),
            at: chrono::Utc::now(),
            unread: 2,
            pinned: false,
        })];
        harness.app.threads_revision = harness.app.threads_revision.wrapping_add(1);
        harness.app.update.available = Some(crate::update::UpdateInfo {
            version: "9.9.9".into(),
            url: String::new(),
        });
        harness.frame();
        let update_label = l10n.text_with("settings-update-available", &[("version", "9.9.9")]);
        let update_row = row_accessible_label(
            &l10n,
            &update_label,
            TaskRoute {
                page: Page::Settings,
                settings_tab: Some(SettingsTab::About),
            },
        );
        harness.get(Role::Link, &update_row);
        assert_eq!(focused_name(&harness).as_deref(), Some(online_row.as_str()));

        // Focus update, remove the unread row before it, and activate it.
        focus_named(&mut harness, &update_row);
        harness.app.threads.clear();
        harness.app.threads_revision = harness.app.threads_revision.wrapping_add(1);
        harness.frame();
        assert!(harness.find(Role::Link, &unread_row).is_none());
        assert_eq!(
            focused_name(&harness).as_deref(),
            Some(update_row.as_str()),
            "update overview row focus must survive sibling removal"
        );
        harness.key(Key::Enter);
        harness.advance(std::time::Duration::from_millis(220));
        assert_eq!(harness.app.page, Page::Settings);
        assert_eq!(harness.app.settings_tab, SettingsTab::About);
    }

    #[test]
    fn row_focus_survives_sections_appearing_and_disappearing() {
        // Overview section appears before a focused recent row.
        let (mut harness, _runtime) = demo_harness(Setup::new().size(1160.0, 900.0), Page::Worlds);
        harness.app.start_task_for_test(
            StartTask::new(TaskKind::Download, "Downloading pack")
                .progress(TaskProgress::Fraction(0.5))
                .destination(TaskDestination::Mods)
                .can_cancel(true),
        );
        let failed = harness.app.start_task_for_test(
            StartTask::new(TaskKind::Mods, "Install mod")
                .destination(TaskDestination::SettingsAbout)
                .can_retry(true),
        );
        assert!(harness.app.fail_task(failed, "network down"));
        let storage = harness.app.inventory_storage.take().expect("demo storage");
        harness.app.threads.clear();
        harness.app.threads_revision = harness.app.threads_revision.wrapping_add(1);
        harness.app.people.clear();
        harness.app.people_revision = harness.app.people_revision.wrapping_add(1);
        harness.app.update.available = None;
        let _title = open_drawer(&mut harness);
        let l10n = Localizer::new(Language::En);
        let overview_heading = l10n.text("tasks-section-overview").to_uppercase();
        assert!(harness.find(Role::Label, &overview_heading).is_none());
        let recent_row = row_accessible_label(
            &l10n,
            "Install mod",
            task_route(TaskDestination::SettingsAbout),
        );
        focus_named(&mut harness, &recent_row);

        harness.app.inventory_storage = Some(storage);
        harness.frame();
        harness.get(Role::Label, &overview_heading);
        assert_eq!(
            focused_name(&harness).as_deref(),
            Some(recent_row.as_str()),
            "recent row focus must survive the overview section appearing"
        );

        // Recent section disappears after a focused active row, and the active
        // row keeps focus and activates its own destination.
        let (mut harness, _runtime) = demo_harness(Setup::new().size(1160.0, 900.0), Page::Worlds);
        harness.app.start_task_for_test(
            StartTask::new(TaskKind::Download, "Downloading pack")
                .progress(TaskProgress::Fraction(0.5))
                .destination(TaskDestination::Mods)
                .can_cancel(true),
        );
        let failed = harness.app.start_task_for_test(
            StartTask::new(TaskKind::Mods, "Install mod")
                .destination(TaskDestination::SettingsAbout)
                .can_retry(true),
        );
        assert!(harness.app.fail_task(failed, "network down"));
        let _title = open_drawer(&mut harness);
        let active_row =
            row_accessible_label(&l10n, "Downloading pack", task_route(TaskDestination::Mods));
        let recent_row = row_accessible_label(
            &l10n,
            "Install mod",
            task_route(TaskDestination::SettingsAbout),
        );
        focus_named(&mut harness, &active_row);
        assert!(harness.app.dismiss_task(failed));
        harness.frame();
        assert!(
            harness
                .find(
                    Role::Label,
                    &l10n.text("tasks-section-recent").to_uppercase()
                )
                .is_none()
        );
        assert!(harness.find(Role::Link, &recent_row).is_none());
        assert_eq!(
            focused_name(&harness).as_deref(),
            Some(active_row.as_str()),
            "active row focus must survive the recent section disappearing"
        );
        harness.key(Key::Enter);
        harness.advance(std::time::Duration::from_millis(220));
        assert_eq!(harness.app.page, Page::Mods);
    }

    #[test]
    fn clear_history_button_empties_recent_section() {
        let (mut harness, _runtime) = demo_harness(Setup::new().size(1160.0, 680.0), Page::Worlds);
        let failed = harness
            .app
            .start_task_for_test(StartTask::new(TaskKind::Mods, "Install mod").can_retry(true));
        assert!(harness.app.fail_task(failed, "network down"));
        assert!(!harness.app.tasks().history().is_empty());

        open_drawer(&mut harness);
        let l10n = Localizer::new(Language::En);
        let clear = l10n.text("tasks-clear");
        assert_ne!(clear, "tasks-clear");
        harness.click(Role::Button, &clear);
        harness.frame();
        assert!(harness.app.tasks().history().is_empty());
        assert!(
            harness
                .find(
                    Role::Label,
                    &l10n.text("tasks-section-recent").to_uppercase()
                )
                .is_none()
        );
    }

    #[test]
    fn outside_click_dismisses_drawer() {
        let (mut harness, _runtime) = demo_harness(Setup::new().size(1160.0, 680.0), Page::Worlds);
        open_drawer(&mut harness);
        let empty = harness.app.l10n.text("tasks-empty-active");
        harness.get(Role::Label, &empty);
        harness.click_at((24.0, 320.0));
        harness.advance(std::time::Duration::from_millis(220));
        assert!(harness.find(Role::Label, &empty).is_none());
    }

    #[test]
    fn login_screen_rows_are_read_only_and_navigation_is_disabled() {
        let (mut harness, _runtime) = demo_harness(Setup::new().size(1160.0, 680.0), Page::Worlds);
        harness.app.start_task_for_test(
            StartTask::new(TaskKind::Download, "Downloading pack")
                .progress(TaskProgress::Fraction(0.5))
                .destination(TaskDestination::Mods)
                .can_cancel(true),
        );
        let failed = harness.app.start_task_for_test(
            StartTask::new(TaskKind::Mods, "Install mod")
                .destination(TaskDestination::SettingsAbout)
                .can_retry(true),
        );
        assert!(harness.app.fail_task(failed, "network down"));
        harness.app.screen = Screen::Login;

        let _title = open_drawer(&mut harness);
        let l10n = Localizer::new(Language::En);
        let active_row =
            row_accessible_label(&l10n, "Downloading pack", task_route(TaskDestination::Mods));
        let recent_row = row_accessible_label(
            &l10n,
            "Install mod",
            task_route(TaskDestination::SettingsAbout),
        );
        assert!(harness.find(Role::Link, &active_row).is_none());
        assert!(harness.find(Role::Link, &recent_row).is_none());
        let title = harness.get(Role::Label, "Downloading pack");
        harness.click_at(title.center());
        harness.advance(std::time::Duration::from_millis(220));
        assert_eq!(harness.app.screen, Screen::Login);
        assert_eq!(harness.app.page, Page::Worlds);
        // Still open: clicking the row did not silently close the drawer.
        harness.get(
            Role::Label,
            &l10n.text("tasks-section-active").to_uppercase(),
        );
        // Overview stays hidden on the login screen.
        assert!(
            harness
                .find(
                    Role::Label,
                    &l10n.text("tasks-section-overview").to_uppercase()
                )
                .is_none()
        );
        // Inner actions remain available and named.
        let cancel = format!("{}: {}", l10n.text("tasks-cancel"), "Downloading pack");
        harness.get(Role::Button, &cancel);
    }

    #[test]
    fn every_drawer_button_has_an_accessible_name_on_main_and_login() {
        let (mut harness, _runtime) = demo_harness(Setup::new().size(1160.0, 680.0), Page::Chats);
        let title = open_drawer(&mut harness);
        for button in harness.all(Role::Button) {
            let name = button.name().expect("named button");
            assert!(!name.is_empty());
            assert!(!name.starts_with("tasks-"));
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
        let overview = harness
            .app
            .l10n
            .text("tasks-section-overview")
            .to_uppercase();
        assert!(harness.find(Role::Label, &overview).is_none());
    }

    struct TriggerFractionProbe {
        target: f32,
        shown: f32,
    }

    impl cpui::App for TriggerFractionProbe {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            let state = trigger_state(OverallProgress {
                fraction: Some(self.target),
                active: 1,
                indeterminate: 0,
            });
            self.shown = trigger_fraction(ui, state);
        }
    }

    #[test]
    fn trigger_fraction_animates_only_when_focused_with_motion() {
        let mut harness = Harness::with(
            Setup::new().motion(true),
            TriggerFractionProbe {
                target: 0.25,
                shown: 0.0,
            },
        );
        harness.frame();
        assert!((harness.app.shown - 0.25).abs() < 1e-6);

        harness.app.target = 0.75;
        let output = harness.frame();
        assert!(
            output.repaint,
            "focused motion should ease toward the target"
        );
        assert!(harness.app.shown < 0.75 - 1e-6);
        assert!(harness.app.shown >= 0.25 - 1e-6);
        let output = harness.settle();
        assert!(!output.repaint);
        assert!((harness.app.shown - 0.75).abs() < 1e-6);

        // Unfocused: snap immediately without scheduling repaint frames.
        harness.app.target = 0.1;
        harness.ctx.set_window_focused(false);
        let output = harness.frame();
        assert!(
            !output.repaint,
            "unfocused trigger must not ease or request repaint"
        );
        assert!((harness.app.shown - 0.1).abs() < 1e-6);

        // Motion disabled: snap immediately too.
        let mut harness = Harness::with(
            Setup::new(),
            TriggerFractionProbe {
                target: 0.2,
                shown: 0.0,
            },
        );
        harness.frame();
        assert!((harness.app.shown - 0.2).abs() < 1e-6);
        harness.app.target = 0.9;
        let output = harness.frame();
        assert!(
            !output.repaint,
            "motion-off trigger must not request repaint"
        );
        assert!((harness.app.shown - 0.9).abs() < 1e-6);
    }

    #[test]
    fn determinate_trigger_reports_percent_and_indeterminate_has_none() {
        let (mut harness, _runtime) = demo_harness(Setup::new().size(1160.0, 680.0), Page::Worlds);
        harness.app.start_task_for_test(
            StartTask::new(TaskKind::Download, "Downloading pack")
                .progress(TaskProgress::Fraction(0.5)),
        );
        harness.frame();
        let title = harness.app.l10n.text("tasks-title");
        let percent = harness
            .app
            .l10n
            .text_with("tasks-percent", &[("percent", "50")]);
        let active = harness
            .app
            .l10n
            .text_with("tasks-active-count", &[("count", "1")]);
        let trigger = harness.get(Role::Button, &title);
        let value = format!("{percent} · {active}");
        assert_eq!(trigger.node.value(), Some(value.as_str()));
        assert_eq!(trigger.node.numeric_value(), Some(0.5));

        // Indeterminate work shows the active count with no fake percentage.
        let (mut harness, _runtime) = demo_harness(Setup::new().size(1160.0, 680.0), Page::Worlds);
        harness.app.start_task_for_test(
            StartTask::new(TaskKind::Download, "Downloading pack")
                .progress(TaskProgress::Indeterminate),
        );
        harness.frame();
        let trigger = harness.get(Role::Button, &title);
        assert_eq!(trigger.node.value(), Some(active.as_str()));
        assert_eq!(trigger.node.numeric_value(), None);
        assert!(!trigger.node.value().unwrap().contains('%'));
    }
}

#[cfg(test)]
mod row_harness_tests {
    use super::*;
    use cpui_test::{Harness, Role, Setup};

    struct ActiveRowProbe {
        item: TaskItem,
        action: Option<DrawerAction>,
        allow_navigation: bool,
    }

    impl cpui::App for ActiveRowProbe {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            let l10n = Localizer::new(crate::i18n::Language::En);
            ui.column().w(300).children(|ui| {
                active_task_row(
                    ui,
                    &self.item,
                    &l10n,
                    &mut self.action,
                    self.allow_navigation,
                );
            });
        }
    }

    struct RecentRowProbe {
        item: TaskItem,
        action: Option<DrawerAction>,
        allow_navigation: bool,
    }

    impl cpui::App for RecentRowProbe {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            let l10n = Localizer::new(crate::i18n::Language::En);
            ui.column().w(300).children(|ui| {
                recent_task_row(
                    ui,
                    &self.item,
                    &l10n,
                    &mut self.action,
                    self.allow_navigation,
                );
            });
        }
    }

    struct OverviewRowProbe {
        action: Option<DrawerAction>,
    }

    impl cpui::App for OverviewRowProbe {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            let l10n = Localizer::new(crate::i18n::Language::En);
            let tone = ui.theme().muted_foreground;
            ui.column().w(300).children(|ui| {
                overview_row(
                    ui,
                    &l10n,
                    OverviewRowSpec {
                        key: "overview-unread",
                        icon: "chat",
                        label: "2 unread",
                        tone,
                        route: Some(TaskRoute {
                            page: Page::Chats,
                            settings_tab: None,
                        }),
                    },
                    &mut self.action,
                    |_| {},
                );
            });
        }
    }

    struct KeyedRowsProbe {
        items: Vec<TaskItem>,
        action: Option<DrawerAction>,
    }

    impl cpui::App for KeyedRowsProbe {
        fn ui(&mut self, ui: &mut Ui<'_>) {
            let l10n = Localizer::new(crate::i18n::Language::En);
            ui.column().w(300).children(|ui| {
                for item in &self.items {
                    active_task_row(ui, item, &l10n, &mut self.action, true);
                }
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
        let cancel = format!("{}: {}", l10n.text("tasks-cancel"), "Downloading pack");
        assert!(!cancel.contains("tasks-cancel"));
        let row_label =
            row_accessible_label(&l10n, "Downloading pack", task_route(TaskDestination::Mods));
        let mut harness = Harness::with(
            Setup::new().size(360.0, 120.0),
            ActiveRowProbe {
                item: active_item(true),
                action: None,
                allow_navigation: true,
            },
        );
        harness.frame();
        let title = harness.get(Role::Label, "Downloading pack");
        assert!(title.rect().w > 0.0);
        let percent = l10n.text_with("tasks-percent", &[("percent", "50")]);
        assert_ne!(percent, "tasks-percent");
        harness.get(Role::Label, &percent);
        assert!(harness.find(Role::Label, "tasks-percent").is_none());
        let ring = harness.get(Role::ProgressIndicator, "Downloading pack");
        assert_eq!(ring.node.value(), Some(percent.as_str()));
        assert_eq!(ring.node.numeric_value(), Some(0.5));
        harness.get(Role::Link, &row_label);

        harness.click(Role::Button, &cancel);
        assert!(matches!(harness.app.action, Some(DrawerAction::Cancel(7))));
        assert_eq!(harness.app.item.id, 7);

        let mut harness = Harness::with(
            Setup::new().size(360.0, 120.0),
            ActiveRowProbe {
                item: active_item(false),
                action: None,
                allow_navigation: true,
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
    fn active_row_supports_keyboard_enter_space_and_inner_action_tab() {
        let l10n = Localizer::new(crate::i18n::Language::En);
        let row_label =
            row_accessible_label(&l10n, "Downloading pack", task_route(TaskDestination::Mods));
        let cancel = format!("{}: {}", l10n.text("tasks-cancel"), "Downloading pack");
        let mut harness = Harness::with(
            Setup::new().size(360.0, 120.0),
            ActiveRowProbe {
                item: active_item(true),
                action: None,
                allow_navigation: true,
            },
        );
        harness.frame();
        harness.key(Key::Tab);
        assert_eq!(
            harness.focused().and_then(|f| f.name().map(str::to_string)),
            Some(row_label.clone())
        );
        harness.key(Key::Enter);
        assert!(matches!(
            harness.app.action,
            Some(DrawerAction::Navigate(TaskRoute {
                page: Page::Mods,
                settings_tab: None,
            }))
        ));
        harness.app.action = None;
        harness.frame();
        harness.key(Key::Space);
        assert!(matches!(
            harness.app.action,
            Some(DrawerAction::Navigate(TaskRoute {
                page: Page::Mods,
                settings_tab: None,
            }))
        ));
        harness.app.action = None;
        harness.frame();
        harness.key(Key::Tab);
        assert_eq!(
            harness.focused().and_then(|f| f.name().map(str::to_string)),
            Some(cancel)
        );
        harness.key(Key::Enter);
        assert!(matches!(harness.app.action, Some(DrawerAction::Cancel(7))));
    }

    #[test]
    fn active_row_without_destination_is_not_clickable() {
        let mut item = active_item(false);
        item.destination = None;
        item.progress = crate::tasks::TaskProgress::Indeterminate;
        let mut harness = Harness::with(
            Setup::new().size(360.0, 120.0),
            ActiveRowProbe {
                item,
                action: None,
                allow_navigation: true,
            },
        );
        harness.frame();
        let title = harness.get(Role::Label, "Downloading pack");
        harness.click_at(title.center());
        assert!(harness.app.action.is_none());
        assert!(harness.all(Role::Link).is_empty());
        // No fake percentage for indeterminate work.
        assert!(
            harness.all(Role::Label).iter().all(|label| {
                label
                    .name()
                    .is_none_or(|name| !name.contains('%') && name != "tasks-percent")
            }),
            "indeterminate task must not show a percent label"
        );
        let ring = harness.get(Role::ProgressIndicator, "Downloading pack");
        assert_eq!(ring.node.numeric_value(), None);
        assert!(ring.node.value().is_none_or(|value| !value.contains('%')));
    }

    #[test]
    fn active_row_on_login_is_not_a_link_and_does_not_navigate() {
        let l10n = Localizer::new(crate::i18n::Language::En);
        let row_label =
            row_accessible_label(&l10n, "Downloading pack", task_route(TaskDestination::Mods));
        let mut harness = Harness::with(
            Setup::new().size(360.0, 120.0),
            ActiveRowProbe {
                item: active_item(true),
                action: None,
                allow_navigation: false,
            },
        );
        harness.frame();
        assert!(harness.find(Role::Link, &row_label).is_none());
        let title = harness.get(Role::Label, "Downloading pack");
        harness.click_at(title.center());
        assert!(harness.app.action.is_none());
        let cancel = format!("{}: {}", l10n.text("tasks-cancel"), "Downloading pack");
        harness.get(Role::Button, &cancel);
    }

    #[test]
    fn recent_row_failed_shows_error_and_retry_and_dismiss_work() {
        let l10n = Localizer::new(crate::i18n::Language::En);
        let retry = format!("{}: {}", l10n.text("tasks-retry"), "Install mod");
        let dismiss = format!("{}: {}", l10n.text("tasks-dismiss"), "Install mod");
        assert!(!retry.contains("tasks-retry"));
        assert!(!dismiss.contains("tasks-dismiss"));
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
        let row_label = row_accessible_label(
            &l10n,
            "Install mod",
            task_route(TaskDestination::SettingsAbout),
        );
        let mut harness = Harness::with(
            Setup::new().size(360.0, 140.0),
            RecentRowProbe {
                item,
                action: None,
                allow_navigation: true,
            },
        );
        harness.frame();
        harness.get(Role::Label, "network down");
        assert!(harness.find(Role::Label, "old detail").is_none());
        harness.get(Role::Link, &row_label);

        harness.click(Role::Button, &retry);
        assert!(matches!(harness.app.action, Some(DrawerAction::Retry(9))));
        harness.app.action = None;
        harness.frame();
        harness.click(Role::Button, &dismiss);
        assert!(matches!(harness.app.action, Some(DrawerAction::Dismiss(9))));

        // Clicking the row itself navigates instead of retrying or dismissing.
        harness.app.action = None;
        harness.frame();
        harness.click(Role::Link, &row_label);
        assert!(matches!(
            harness.app.action,
            Some(DrawerAction::Navigate(TaskRoute {
                page: Page::Settings,
                settings_tab: Some(SettingsTab::About),
            }))
        ));
    }

    #[test]
    fn recent_row_keyboard_activation_works() {
        let l10n = Localizer::new(crate::i18n::Language::En);
        let row_label = row_accessible_label(
            &l10n,
            "Install mod",
            task_route(TaskDestination::SettingsAbout),
        );
        let item = TaskItem {
            id: 9,
            kind: crate::tasks::TaskKind::Mods,
            title: "Install mod".into(),
            detail: None,
            progress: crate::tasks::TaskProgress::Indeterminate,
            status: TaskStatus::Failed("network down".into()),
            destination: Some(TaskDestination::SettingsAbout),
            can_cancel: false,
            can_retry: true,
        };
        let mut harness = Harness::with(
            Setup::new().size(360.0, 140.0),
            RecentRowProbe {
                item,
                action: None,
                allow_navigation: true,
            },
        );
        harness.frame();
        harness.key(Key::Tab);
        assert_eq!(
            harness.focused().and_then(|f| f.name().map(str::to_string)),
            Some(row_label)
        );
        harness.key(Key::Enter);
        assert!(matches!(
            harness.app.action,
            Some(DrawerAction::Navigate(TaskRoute {
                page: Page::Settings,
                settings_tab: Some(SettingsTab::About),
            }))
        ));
        harness.app.action = None;
        harness.frame();
        harness.key(Key::Space);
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
        let retry_done = format!("{}: {}", l10n.text("tasks-retry"), "Done");
        let dismiss_done = format!("{}: {}", l10n.text("tasks-dismiss"), "Done");
        let mut harness = Harness::with(
            Setup::new().size(360.0, 140.0),
            RecentRowProbe {
                item: succeeded,
                action: None,
                allow_navigation: true,
            },
        );
        harness.frame();
        harness.get(Role::Label, "saved");
        assert!(harness.find(Role::Button, &retry_done).is_none());
        harness.get(Role::Button, &dismiss_done);
        assert!(harness.all(Role::Link).is_empty());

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
        let retry_cancelled = format!("{}: {}", l10n.text("tasks-retry"), "Cancelled");
        let dismiss_cancelled = format!("{}: {}", l10n.text("tasks-dismiss"), "Cancelled");
        let mut harness = Harness::with(
            Setup::new().size(360.0, 140.0),
            RecentRowProbe {
                item: cancelled,
                action: None,
                allow_navigation: true,
            },
        );
        harness.frame();
        harness.get(Role::Button, &retry_cancelled);
        harness.get(Role::Button, &dismiss_cancelled);
    }

    #[test]
    fn overview_row_is_a_focusable_link_with_keyboard_activation() {
        let l10n = Localizer::new(crate::i18n::Language::En);
        let row_label = row_accessible_label(
            &l10n,
            "2 unread",
            TaskRoute {
                page: Page::Chats,
                settings_tab: None,
            },
        );
        let mut harness = Harness::with(
            Setup::new().size(360.0, 100.0),
            OverviewRowProbe { action: None },
        );
        harness.frame();
        harness.get(Role::Link, &row_label);
        harness.key(Key::Tab);
        assert_eq!(
            harness.focused().and_then(|f| f.name().map(str::to_string)),
            Some(row_label.clone())
        );
        harness.key(Key::Enter);
        assert!(matches!(
            harness.app.action,
            Some(DrawerAction::Navigate(TaskRoute {
                page: Page::Chats,
                settings_tab: None,
            }))
        ));
        harness.app.action = None;
        harness.frame();
        harness.key(Key::Space);
        assert!(matches!(
            harness.app.action,
            Some(DrawerAction::Navigate(TaskRoute {
                page: Page::Chats,
                settings_tab: None,
            }))
        ));
        harness.app.action = None;
        harness.frame();
        harness.click(Role::Link, &row_label);
        assert!(matches!(
            harness.app.action,
            Some(DrawerAction::Navigate(TaskRoute {
                page: Page::Chats,
                settings_tab: None,
            }))
        ));
    }

    #[test]
    fn rows_keep_focus_with_task_id_across_list_mutations() {
        let l10n = Localizer::new(crate::i18n::Language::En);
        let first = TaskItem {
            id: 1,
            kind: crate::tasks::TaskKind::Download,
            title: "First task".into(),
            detail: None,
            progress: crate::tasks::TaskProgress::Indeterminate,
            status: TaskStatus::Running,
            destination: Some(TaskDestination::Mods),
            can_cancel: false,
            can_retry: false,
        };
        let second = TaskItem {
            id: 2,
            kind: crate::tasks::TaskKind::Download,
            title: "Second task".into(),
            detail: None,
            progress: crate::tasks::TaskProgress::Indeterminate,
            status: TaskStatus::Running,
            destination: Some(TaskDestination::Inventory),
            can_cancel: false,
            can_retry: false,
        };
        let first_row =
            row_accessible_label(&l10n, "First task", task_route(TaskDestination::Mods));
        let second_row =
            row_accessible_label(&l10n, "Second task", task_route(TaskDestination::Inventory));
        let mut harness = Harness::with(
            Setup::new().size(360.0, 140.0),
            KeyedRowsProbe {
                items: vec![first, second],
                action: None,
            },
        );
        harness.frame();
        harness.key(Key::Tab);
        assert_eq!(
            harness.focused().and_then(|f| f.name().map(str::to_string)),
            Some(first_row.clone())
        );
        harness.app.items.swap(0, 1);
        harness.frame();
        harness.get(Role::Link, &second_row);
        assert_eq!(
            harness.focused().and_then(|f| f.name().map(str::to_string)),
            Some(first_row),
            "focus must follow the task id, not its list position"
        );
        harness.key(Key::Enter);
        assert!(matches!(
            harness.app.action,
            Some(DrawerAction::Navigate(TaskRoute {
                page: Page::Mods,
                settings_tab: None,
            }))
        ));
    }
}
