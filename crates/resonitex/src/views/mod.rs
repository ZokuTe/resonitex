use std::sync::Arc;
use std::time::{Duration, Instant};

use cpui::{
    App, AppControl, CursorIcon, FileDialog, FileDialogOutcome, Locale, Motion, Style, Ui, Window,
    Window as CpuiWindow,
};
use resonite_api::models::{OnlineStatus, Record};

use crate::i18n::{Language, Localizer};
use crate::prefs::{CloseAction, FriendOnlineThreshold};
use crate::state::{BannerTone, ConnState, Dialog, FileDialogRequest, Page, Root, UiEvent};
use crate::theme;
use crate::ui::widgets::{avatar_cache, icon_button, map_icon, pane_style};

const PAGE_KEYS: [&str; 9] = [
    "chats-title",
    "nav-worlds",
    "discover-title",
    "mods-title",
    "nav-status",
    "nav-inventory",
    "contacts-title",
    "activity-title",
    "settings-title",
];

fn page_index(page: Page) -> usize {
    match page {
        Page::Chats => 0,
        Page::Worlds => 1,
        Page::Discover => 2,
        Page::Mods => 3,
        Page::Status => 4,
        Page::Inventory => 5,
        Page::Contacts => 6,
        Page::Activity => 7,
        Page::Settings => 8,
    }
}

pub(crate) struct PageLabels {
    language: Language,
    labels: [String; 9],
}

impl PageLabels {
    fn new(l10n: &Localizer) -> Self {
        Self {
            language: l10n.language(),
            labels: std::array::from_fn(|index| l10n.text(PAGE_KEYS[index])),
        }
    }

    fn get(&self, page: Page) -> &str {
        &self.labels[page_index(page)]
    }
}

#[derive(Default)]
pub(crate) struct BadgeCache {
    unread_revision: Option<u64>,
    unread_total: u32,
    mods_revision: Option<u64>,
    mods_alerts: u32,
    friends_key: Option<(u64, FriendOnlineThreshold)>,
    friends_online: usize,
}

pub(crate) mod activity;
mod chats;
pub(crate) mod contacts;
mod discover;
pub(crate) mod inventory;
mod login;
mod mods;
pub(crate) mod palette;
mod settings;
mod status;
mod tasks_drawer;
mod worlds;

impl App for Root {
    fn paint(&mut self, tag: u32, frame: &mut cpui::Frame<'_>, rect: cpui::Rect) {
        crate::ui::loading::paint_logo(tag, frame, rect);
    }

    fn ui(&mut self, ui: &mut Ui<'_>) {
        *self.waker_set.lock().unwrap() = Some(ui.waker());

        // Lifecycle transitions come first so backgrounded frames skip tick,
        // animations and ensure work, and returning frames restore drafts and
        // resume the current page before rendering.
        let focused = ui.window_focused();
        self.background.window_present = true;
        let frame_elapsed = ui.elapsed();
        if focused {
            // Do not clear the custom-minimize flag during extra CPUI passes
            // of the very frame that requested minimize: focus is still
            // reported true there. A later focused frame, an observed focus
            // loss followed by focus, or an explicit show clears it.
            if self.background.minimize_frame != Some(frame_elapsed) {
                self.background.minimize_frame = None;
                self.background.user_minimized = false;
                self.background.app_minimized = false;
            }
        } else {
            self.background.minimize_frame = None;
        }
        self.lifecycle.mark_presented();
        let showing = !self.background.user_minimized && !self.background.app_minimized;
        let minimized = self.background.user_minimized || self.background.app_minimized;
        let input = self.lifecycle_input(true, showing, minimized);
        let was_active = self.window_active;
        let action = self.lifecycle.step(input, Instant::now());
        self.apply_lifecycle_action(action);
        let active_now = focused && self.lifecycle.is_active() && !self.window_hidden;
        if focused && !was_active && active_now {
            self.mark_selected_read();
        }
        if was_active && !focused {
            self.flush_game_options();
        }
        self.window_active = active_now;

        let theme_key = (
            self.prefs.appearance.clone(),
            self.prefs.accent.clone(),
            self.prefs.theme.clone(),
        );
        if self.applied_theme_key.as_ref() != Some(&theme_key) {
            let (light, dark) = theme::cpui_themes();
            ui.set_appearance(theme::appearance_from_code(
                self.prefs.appearance.as_deref(),
            ));
            ui.set_themes(light, dark);
            self.applied_theme_key = Some(theme_key);
        }
        theme::set_dark(ui.theme().is_dark());
        theme::set_panel_opacity(self.prefs.panel_opacity());
        ui.set_locale(
            Locale::for_language(self.l10n.language().locale()).unwrap_or_else(Locale::en),
        );
        ui.set_toast_insets(cpui::Edges {
            left: 12.0,
            right: 12.0,
            top: 12.0,
            bottom: 32.0,
        });

        if !self.is_backgrounded() {
            self.flush_deferred_work();
        }
        if self.drain_ui_events(Some(128)) {
            ui.request_repaint_after(Duration::from_millis(1));
        }

        // Draining events can leave background (a notification click) or
        // enter it (a grace timer wake). Re-check before running active work.
        if self.is_backgrounded() {
            // Static, load-free render: no tick, animations, page content or
            // ensure work while backgrounded.
            self.render_background_frame(ui);
            return;
        }

        self.tick(ui);
        // Our command palette and image preview are overlays rather than
        // framework dialogs, so keep page-level commands from firing behind
        // them.
        let preview_open = self.image_preview.is_some();
        let palette_open = self.palette_open;
        let refresh_action = ui.action(crate::AppCommand::Refresh);
        let back_action = ui.action(crate::AppCommand::Back);
        let palette_action = ui.action(crate::AppCommand::CommandPalette);
        let find_action = ui.action(crate::AppCommand::FindInChat);
        if refresh_action && !preview_open && !palette_open {
            self.refresh_current_page();
        }
        if back_action && !preview_open && !palette_open {
            if matches!(self.dialog, Dialog::None) {
                match self.page {
                    Page::Inventory if self.inventory_all_records => self.close_all_records(),
                    Page::Inventory => self.inventory_up(),
                    Page::Chats | Page::Contacts => {
                        self.selected_peer = None;
                        self.page_contact = None;
                        self.clear_person_editors();
                    }
                    _ => {}
                }
            } else {
                self.close_dialog_state();
                self.dialog_shown = None;
            }
        }
        if palette_action && !preview_open {
            if self.palette_open {
                self.close_palette();
            } else {
                self.open_palette();
            }
        }
        if find_action && !preview_open && !palette_open {
            self.open_chat_search();
        }
        self.process_file_dialog(ui);
        self.render_root(ui);
        if (self.window_opacity_dirty || self.panel_opacity_dirty) && !ui.input().down {
            self.prefs.save();
            self.window_opacity_dirty = false;
            self.panel_opacity_dirty = false;
        }

        if self.banner_seq != self.toast_seq {
            self.toast_seq = self.banner_seq;
            if let Some(banner) = &self.banner {
                let toast = ui.toast(banner.text.clone());
                match banner.tone {
                    BannerTone::Error => toast.danger(),
                    BannerTone::Info => toast,
                };
            }
        }
        if let Some(text) = self.pending_clipboard.take() {
            ui.copy_text(text);
        }
        if let Some(due) = self.pending_game_save() {
            ui.request_repaint_after(due.saturating_duration_since(Instant::now()));
        }
    }

    fn update(&mut self, app: &mut AppControl<'_>) {
        *self.waker_set.lock().unwrap() = Some(app.waker());
        self.update_calls = self.update_calls.saturating_add(1);

        let mut activation_token = None;
        if let Some(instance) = &self.single_instance {
            instance.wake_with(app.waker());
            for activation in instance.activations() {
                self.focus_window_requested = true;
                if activation_token.is_none() {
                    activation_token = activation.activation_token().map(str::to_owned);
                }
            }
        }
        if app.reopened() {
            self.focus_window_requested = true;
        }

        if !self.tray_tried {
            self.tray_tried = true;
            let show = self.l10n.text("tray-show");
            let quit = self.l10n.text("tray-quit");
            match crate::tray::new_tray(show, quit) {
                Ok(tray) => {
                    tray.wake_with(app.waker());
                    self.tray = Some(tray);
                }
                Err(error) => {
                    tracing::warn!(%error, "could not create the system tray icon");
                }
            }
        }

        let mut tray_quit = false;
        if let Some(tray) = &self.tray {
            while let Some(command) = crate::tray::poll(tray) {
                match command {
                    crate::tray::TrayCommand::Show => {
                        self.focus_window_requested = true;
                    }
                    crate::tray::TrayCommand::Quit => {
                        tray_quit = true;
                    }
                }
            }
        }
        if tray_quit {
            self.cleanup_on_quit();
            app.quit();
            return;
        }

        // Explicit show requests (tray Show, notification click, reopened,
        // single-instance activation) clear minimize flags and leave the
        // background even before the compositor grants focus.
        let show_requested = self.focus_window_requested;
        if show_requested {
            self.focus_window_requested = false;
            self.begin_show_request();
            if app.windows().contains(&CpuiWindow::MAIN) {
                app.focus_window_with_token(CpuiWindow::MAIN, activation_token.as_deref());
            } else {
                self.dialog_shown = None;
                app.open_window(CpuiWindow::MAIN, crate::main_window_options(&self.prefs));
            }
        }

        let has_window = app.windows().contains(&CpuiWindow::MAIN);
        self.background.window_present = has_window;
        let app_minimized = has_window && app.is_window_minimized(CpuiWindow::MAIN);
        if has_window {
            self.background.app_minimized = app_minimized;
        }
        let visible = has_window
            && app.is_window_visible(CpuiWindow::MAIN)
            && !app_minimized
            && !self.background.user_minimized;
        let showing = visible || show_requested;

        let tray_idle = !has_window
            && self.update_calls > 1
            && !show_requested
            && self.prefs.close_action == CloseAction::Tray
            && self.tray.is_some();
        if !has_window && self.update_calls > 1 && !show_requested && !tray_idle {
            self.cleanup_on_quit();
            app.quit();
            return;
        }

        // CRITICAL ordering: step the lifecycle BEFORE flushing deferred work
        // or draining events. Entering background flushes game options, spills
        // drafts, suspends caches and sets window_hidden/window_active=false
        // here, so queued Incoming/Status events in this update see background
        // state, fire notifications, and never start hidden page/ensure work.
        // Only a minimized window, hidden window, or close-to-tray backgrounds;
        // a visible window stays active regardless of focus or occlusion.
        let minimized = app_minimized || self.background.user_minimized;
        let input = self.lifecycle_input(has_window, showing, minimized);
        let action = self.lifecycle.step(input, Instant::now());
        self.apply_lifecycle_action(action);

        if self.update_calls == 1 && !app.windows().contains(&CpuiWindow::MAIN) {
            // Startup opens the window and never backgrounds before its first
            // presented frame.
            self.clear_minimize_and_unhide();
            self.dialog_shown = None;
            app.open_window(CpuiWindow::MAIN, crate::main_window_options(&self.prefs));
        }

        if self.lifecycle.is_background() {
            self.window_hidden = true;
            self.window_active = false;
        } else if self.window_hidden {
            self.window_hidden = false;
        }

        self.drain_ui_events(None);

        // NotificationClicked during the drain requests focus/open. Its
        // handler already left background and restored drafts; tray/reopen
        // requests arriving here still get a chance to leave background.
        if self.focus_window_requested {
            self.focus_window_requested = false;
            if self.lifecycle.is_background() {
                self.begin_show_request();
                let input =
                    self.lifecycle_input(app.windows().contains(&CpuiWindow::MAIN), true, false);
                let action = self.lifecycle.step(input, Instant::now());
                self.apply_lifecycle_action(action);
            } else {
                self.clear_minimize_and_unhide();
            }
            if app.windows().contains(&CpuiWindow::MAIN) {
                app.focus_window_with_token(CpuiWindow::MAIN, activation_token.as_deref());
            } else {
                self.dialog_shown = None;
                app.open_window(CpuiWindow::MAIN, crate::main_window_options(&self.prefs));
            }
        }

        if !self.lifecycle.is_background() {
            self.flush_deferred_work();
        }
    }

    fn close_requested(&mut self, _window: Window) -> bool {
        // Close-to-tray backgrounds on the next update (the window closes
        // first); quit does not need to suspend before exiting. Flush pending
        // game options either way, and fully clean up when quitting.
        if self.prefs.close_action == CloseAction::Quit {
            self.cleanup_on_quit();
        } else {
            self.flush_game_options();
        }
        true
    }
}

impl Root {
    fn process_file_dialog(&mut self, ui: &mut Ui<'_>) {
        const KEY: &str = "resonitex-file-dialog";
        if let Some(request) = self.file_dialog_request.take() {
            let images_label = self.l10n.text("file-dialog-images");
            let audio_label = self.l10n.text("file-dialog-audio");
            let dialog = match &request {
                FileDialogRequest::Upload => FileDialog::open_file(),
                FileDialogRequest::Download { name, .. } => {
                    FileDialog::save_file().file_name(name.clone())
                }
                FileDialogRequest::Media { .. } => FileDialog::open_file()
                    .filter(
                        images_label.as_str(),
                        &["png", "jpg", "jpeg", "webp", "gif", "bmp"],
                    )
                    .filter(audio_label.as_str(), &["wav", "ogg", "mp3", "flac"]),
                FileDialogRequest::GamePath { .. } => FileDialog::open_folder(),
                FileDialogRequest::ImageSavePath => {
                    let dialog = FileDialog::open_folder();
                    let current = self.prefs.image_save_dir();
                    if current.is_dir() {
                        dialog.directory(current)
                    } else {
                        dialog
                    }
                }
                FileDialogRequest::ModsPath => {
                    FileDialog::open_folder().title(self.l10n.text("file-dialog-select-resonite"))
                }
            };
            ui.show_file_dialog(KEY, dialog);
            self.file_dialog_active = Some(request);
        }
        let Some(active) = self.file_dialog_active.clone() else {
            return;
        };
        let Some(outcome) = ui.file_dialog_outcome(KEY) else {
            return;
        };
        self.file_dialog_active = None;
        match outcome {
            FileDialogOutcome::Chosen(paths) => {
                let Some(path) = paths.first().cloned() else {
                    return;
                };
                match active {
                    FileDialogRequest::Upload => {
                        self.on_ui_event(UiEvent::UploadPicked(Some(path)));
                    }
                    FileDialogRequest::Download { url, name } => {
                        self.on_ui_event(UiEvent::DownloadPicked { url, name, path });
                    }
                    FileDialogRequest::Media { peer_id } => {
                        self.on_ui_event(UiEvent::MediaPicked { peer_id, path });
                    }
                    FileDialogRequest::GamePath { field } => {
                        self.on_ui_event(UiEvent::GamePathPicked { field, path });
                    }
                    FileDialogRequest::ImageSavePath => {
                        let text = path.display().to_string();
                        self.image_save_path = text.clone();
                        self.prefs.image_save_dir = Some(text);
                        self.prefs.save();
                    }
                    FileDialogRequest::ModsPath => {
                        self.on_ui_event(UiEvent::ModsPathPicked(Some(path)));
                    }
                }
            }
            FileDialogOutcome::Unavailable => {
                self.notify_error(self.l10n.text("file-dialog-unavailable"));
            }
            FileDialogOutcome::Cancelled => match active {
                FileDialogRequest::ModsPath => {
                    self.on_ui_event(UiEvent::ModsPathPicked(None));
                }
                _ => {}
            },
            _ => {}
        }
    }

    fn render_window_controls(&mut self, ui: &mut Ui<'_>) {
        let maximized = ui.window_maximized();
        let minimize_label = self.l10n.text("window-minimize");
        if ui
            .button(minimize_label.clone())
            .ghost()
            .icon(map_icon("minus"))
            .icon_only()
            .tooltip(minimize_label)
            .tab_stop(false)
            .clicked()
        {
            // Track the minimize app-side: on Wayland CPUI's
            // `is_window_minimized` can stay false after `minimize_window()`.
            // Suspending before the platform minimize call means caches/audio
            // are released even if the compositor ignores the request. The
            // CPUI renderer/surface stays alive while the window is hidden
            // (Wayland ignores hide_window once shown), which is the residual
            // frame-pin limitation; we keep the inline layout state instead of
            // routing minimize through close-to-tray.
            self.background.user_minimized = true;
            self.background.minimize_frame = Some(ui.elapsed());
            self.enter_background_now(crate::lifecycle::BackgroundReason::Minimized);
            ui.minimize_window();
        }
        let (max_icon, max_tip) = if maximized {
            ("window-restore", self.l10n.text("window-restore"))
        } else {
            ("window-maximize", self.l10n.text("window-maximize"))
        };
        if ui
            .button(max_tip.clone())
            .ghost()
            .icon(map_icon(max_icon))
            .icon_only()
            .tooltip(max_tip)
            .tab_stop(false)
            .maximize_button()
            .clicked()
        {
            ui.set_window_maximized(!maximized);
        }
        let close_label = self.l10n.text("window-close");
        if ui
            .button(close_label.clone())
            .ghost()
            .icon(map_icon("x"))
            .icon_only()
            .tooltip(close_label)
            .tab_stop(false)
            .clicked()
        {
            ui.request_close();
        }
    }

    fn render_status_bar(&mut self, ui: &mut Ui<'_>) {
        let t = ui.theme();
        let muted = t.muted_foreground;
        let trigger = if self.screen == crate::state::Screen::Login {
            let status = self.l10n.text("login-status");
            ui.row()
                .w_fill()
                .h(26)
                .px(14)
                .gap(7)
                .items_center()
                .children(|ui| {
                    ui.text(format_args!("{status} · api.resonite.com"))
                        .text_size(11.0)
                        .text_color(muted);
                    ui.spacer();
                    self.render_tasks_trigger(ui)
                })
        } else {
            let conn_text = self.conn.label(&self.l10n);
            let online = self.online_status_text(self.online_status);
            let dot = self.status_dot_color();
            let username = self.me.as_ref().map(|user| format!("@{}", user.username));
            let friends_count = self.cached_online_friend_count().to_string();
            let friends_text = self.l10n.text_with(
                "status-online-friends",
                &[("count", friends_count.as_str())],
            );
            let storage = self.inventory_storage.as_ref().map(|storage| {
                let used = crate::format::bytes(storage.used_bytes);
                let total = crate::format::bytes(storage.ceiling());
                let text = self.l10n.text_with(
                    "inventory-storage",
                    &[("used", used.as_str()), ("total", total.as_str())],
                );
                (storage.fraction(), text)
            });
            ui.row()
                .w_fill()
                .h(26)
                .px(14)
                .gap(7)
                .items_center()
                .children(|ui| {
                    ui.container(Style::default().w(6).h(6).rounded(999.0).bg(dot));
                    ui.text(conn_text).text_size(11.0).text_color(muted);
                    ui.text("·").text_size(11.0).text_color(muted);
                    ui.text(online).text_size(11.0).text_color(muted);
                    if let Some(username) = username {
                        ui.text("·").text_size(11.0).text_color(muted);
                        ui.text(username).text_size(11.0).text_color(t.foreground);
                    }
                    ui.text("·").text_size(11.0).text_color(muted);
                    crate::ui::widgets::icon(ui, "users", 12.0, muted);
                    ui.text(friends_text)
                        .text_size(11.0)
                        .text_color(muted)
                        .tabular_nums(true);
                    ui.spacer();
                    if let Some((fraction, details)) = storage {
                        ui.text(details)
                            .text_size(11.0)
                            .text_color(muted)
                            .tabular_nums(true);
                        if fraction >= 0.9 {
                            ui.progress(Some(fraction as f64))
                                .w(72)
                                .tone(cpui::Tone::Danger);
                        } else {
                            ui.progress(Some(fraction as f64)).w(72);
                        }
                    }
                    self.render_tasks_trigger(ui)
                })
        };
        self.render_tasks_drawer(ui, &trigger);
    }

    fn render_background_frame(&self, ui: &mut Ui<'_>) {
        // A minimal static backdrop keeps CPUI's frame valid without declaring
        // pages, spinners, reveals or any widget that could spawn ensure/load
        // work or schedule repaints while suspended.
        let t = ui.theme();
        let frame_bg = theme::frame_color(&t).alpha(self.prefs.window_opacity());
        ui.container(Style::column().fill().bg(frame_bg))
            .children(|_| {});
    }

    fn render_root(&mut self, ui: &mut Ui<'_>) {
        if !self.is_backgrounded() {
            self.flush_deferred_work();
        }
        let t = ui.theme();
        // Only the outermost backdrop is translucent; panes and cards stay
        // opaque so content never stacks faded layers on top of each other.
        let frame_bg = theme::frame_color(&t).alpha(self.prefs.window_opacity());
        let system_decorations = self.prefs.uses_system_decorations();
        ui.set_decorations(system_decorations);
        if self.screen == crate::state::Screen::Login {
            let mut outer = Style::column().fill().bg(frame_bg);
            if !system_decorations {
                outer = outer.border(1, t.border);
            }
            ui.container(outer).children(|ui| {
                if !system_decorations {
                    let focused = ui.window_focused();
                    let page_title = self.l10n.text("login-title");
                    ui.row()
                        .w_fill()
                        .h(40)
                        .px(8)
                        .gap(4)
                        .items_center()
                        .opacity(if focused { 1.0 } else { 0.72 })
                        .drag_window()
                        .children(|ui| {
                            ui.text(page_title)
                                .text_size(12.5)
                                .font_medium()
                                .muted()
                                .truncate();
                            ui.spacer();
                            self.render_window_controls(ui);
                        });
                }
                ui.row()
                    .w_fill()
                    .h(cpui::Sizing::Grow(1.0))
                    .min_h(0)
                    .px(6)
                    .pt(6)
                    .children(|ui| {
                        self.render_login(ui);
                    });
                self.render_status_bar(ui);
            });
        } else {
            self.render_shell(ui, frame_bg, system_decorations);
        }
        if !self.is_backgrounded() {
            self.render_overlays(ui);
        }
    }

    fn render_shell(&mut self, ui: &mut Ui<'_>, frame_bg: cpui::Color, system_decorations: bool) {
        let page = self.page;
        let background = self.is_backgrounded();
        let expansion = if background {
            // Background frames are static: skip the sidebar motion animation
            // and request no repaint loop.
            if self.sidebar_expanded { 1.0 } else { 0.0 }
        } else {
            ui.animate_with(
                "sidebar-expansion",
                if self.sidebar_expanded { 1.0 } else { 0.0 },
                Motion::new(0.18),
            )
        };
        let sidebar_width = 52.0 + (184.0 - 52.0) * expansion;
        let t = ui.theme();
        let labels = self.page_labels_arc();
        let mut outer = Style::column().fill().bg(frame_bg);
        if !system_decorations {
            outer = outer.border(1, t.border);
        }

        ui.container(outer).children(|ui| {
            let row = ui
                .row()
                .w_fill()
                .h(cpui::Sizing::Grow(1.0))
                .min_h(0)
                .px(6)
                .pt(6);
            let row = if system_decorations {
                // With system decorations there is no title-bar toggle button, so
                // the gap between the sidebar and the main area doubles as a
                // full-height invisible handle that reveals the accent on hover.
                row
            } else {
                row.gap(6)
            };
            row.children(|ui| {
                // Winc-style sidebar card: full height from the top margin
                // to the status bar, with its own drag strip.
                ui.container(
                    Style::column()
                        .w(sidebar_width)
                        .h_fill()
                        .rounded(10.0)
                        .bg(theme::panel_bg(&t))
                        .border(1, t.border)
                        .overflow_hidden(),
                )
                .children(|ui| {
                    self.render_rail(ui, expansion);
                });

                if system_decorations {
                    // 4px visible bar + 1px margins = the original 6px gap,
                    // leaving the rounded accent strip slightly inset.
                    let accent = t.accent.alpha(0.5);
                    let active = t.accent.alpha(0.75);
                    let (_, toggle) = ui
                        .column()
                        .w(4)
                        .h_fill()
                        .mx(1)
                        .rounded(2.0)
                        .hover(move |s| s.bg(accent))
                        .active(move |s| s.bg(active))
                        .children_with_response(|_| {});
                    if toggle.hovered() {
                        ui.set_cursor(CursorIcon::Pointer);
                    }
                    if toggle.clicked() {
                        self.toggle_sidebar();
                    }
                }

                // Main area: the title bar and page panes sit directly
                // on the frame backdrop, without an enclosing card.
                ui.column().w_fill().h_fill().min_w(0).children(|ui| {
                    if !system_decorations {
                        let focused = ui.window_focused();
                        ui.row()
                            .w_fill()
                            .h(40)
                            .px(8)
                            .gap(4)
                            .items_center()
                            .opacity(if focused { 1.0 } else { 0.72 })
                            .drag_window()
                            .children(|ui| {
                                if icon_button(ui, "panel", self.l10n.text("rail-collapse")) {
                                    self.toggle_sidebar();
                                }
                                ui.text(labels.get(page))
                                    .text_size(12.5)
                                    .font_medium()
                                    .muted()
                                    .truncate();
                                ui.spacer();
                                self.render_window_controls(ui);
                            });
                    }

                    let split_list = matches!(page, Page::Chats | Page::Contacts);
                    let content_row = ui
                        .row()
                        .w_fill()
                        .h_fill()
                        .min_h(0)
                        .when(!split_list, |r| r.gap(6));
                    content_row.children(|ui| {
                        if split_list {
                            let width = self.split_list_width;
                            let (_, list_pane) = ui
                                .container(pane_style(&t).w(width))
                                .children_with_response(|ui| {
                                    self.render_list(ui);
                                });
                            // A borderless divider that only shows while hovered or
                            // dragged (or keyboard-focused), matching the sidebar toggle
                            // strip used when the app draws its own title bar (4px wide,
                            // 2px radius, accent tint).
                            let list_left = list_pane.rect().x;
                            let resize_label = self.l10n.text("split-list-resize");
                            let mut divider_response = None;
                            ui.column().w(6).h_fill().children(|ui| {
                                divider_response = Some(
                                    ui.canvas(6.0, cpui::Sizing::Percent(1.0))
                                        .focusable()
                                        .keys(&[
                                            cpui::Key::Left,
                                            cpui::Key::Right,
                                            cpui::Key::Home,
                                            cpui::Key::End,
                                        ])
                                        .rounded(3)
                                        .aria_role(cpui::accesskit::Role::Splitter)
                                        .aria_label(resize_label.as_str())
                                        .aria_value(format_args!("{}", width.round()))
                                        .aria_range(width as f64, 220.0, 460.0)
                                        .paint(|p| {
                                            let response = p.response();
                                            let alpha = if response.pressed() {
                                                0.75
                                            } else if response.hovered()
                                                || response.focus_ring() > 0.0
                                            {
                                                0.5
                                            } else {
                                                0.0
                                            };
                                            if alpha > 0.0 {
                                                let (w, h) = p.size();
                                                p.rounded(
                                                    cpui::Rect::new((w - 4.0) * 0.5, 0.0, 4.0, h),
                                                    2.0,
                                                    p.theme().accent.alpha(alpha),
                                                );
                                            }
                                        }),
                                );
                            });
                            let divider = divider_response.expect("divider canvas");
                            if divider.hovered() || divider.pressed() {
                                ui.set_cursor(CursorIcon::ResizeHorizontal);
                            }
                            ui.grab(&divider);
                            let mut new_width = width;
                            if divider.focused() {
                                let step = 12.0;
                                if ui.key_pressed_on(&divider, cpui::Key::Left) {
                                    new_width -= step;
                                }
                                if ui.key_pressed_on(&divider, cpui::Key::Right) {
                                    new_width += step;
                                }
                                if ui.key_pressed_on(&divider, cpui::Key::Home) {
                                    new_width = 220.0;
                                }
                                if ui.key_pressed_on(&divider, cpui::Key::End) {
                                    new_width = 460.0;
                                }
                            }
                            let was_dragging = ui.local("split-list-dragging", || false);
                            let dragging = divider.pressed();
                            if was_dragging != dragging {
                                ui.local_mut(
                                    "split-list-dragging",
                                    || false,
                                    |state| {
                                        *state = dragging;
                                    },
                                );
                            }
                            // Track the press offset inside the 6px handle like CPUI's
                            // own Resizable, and measure against the fixed left edge of
                            // the list pane: never against the divider's own previous
                            // rect, which moves with the width and causes feedback jitter.
                            let mut grab = ui.local("split-list-grab", || 3.0_f32);
                            if dragging
                                && !was_dragging
                                && let Some((x, _)) = ui.pointer()
                            {
                                grab = (x - divider.rect().x).clamp(0.0, 6.0);
                                ui.local_mut(
                                    "split-list-grab",
                                    || 3.0_f32,
                                    |saved| {
                                        *saved = grab;
                                    },
                                );
                            }
                            if dragging && let Some((x, _)) = ui.pointer() {
                                new_width = x - list_left - grab;
                            }
                            new_width = new_width.clamp(220.0, 460.0);
                            let mut persist = was_dragging && !dragging;
                            if new_width != self.split_list_width {
                                self.split_list_width = new_width;
                                self.prefs.split_list_width = Some(new_width);
                                if !dragging {
                                    persist = true;
                                }
                            }
                            if persist {
                                self.prefs.save();
                            }
                            self.render_page_reveal(ui, page);
                        } else {
                            self.render_page_reveal(ui, page);
                        }
                    });
                });
            });
            self.render_status_bar(ui);
        });
    }

    fn render_page_reveal(&mut self, ui: &mut Ui<'_>, page: Page) {
        let background = self.is_backgrounded();
        ui.column().w_fill().h_fill().min_w(0).children(|ui| {
            if background {
                // Static page reveal: no animation clock while backgrounded.
                self.render_page_content(ui, page, 1.0);
                return;
            }
            let drawn = ui.reveal(("page-body", page), true).children(|ui, shown| {
                self.render_page_content(ui, page, 0.55 + 0.45 * shown);
            });
            if drawn.is_none() {
                // A newly keyed reveal starts at zero on its first pass; still
                // draw the page so no frame is blank.
                self.render_page_content(ui, page, 0.55);
            }
        });
    }

    fn render_page_content(&mut self, ui: &mut Ui<'_>, page: Page, opacity: f32) {
        ui.container(Style::column().fill().opacity(opacity))
            .children(|ui| match page {
                Page::Chats => self.render_chats(ui),
                Page::Worlds => self.render_worlds(ui),
                Page::Discover => self.render_discover(ui),
                Page::Mods => self.render_mods(ui),
                Page::Status => self.render_status(ui),
                Page::Inventory => self.render_inventory(ui),
                Page::Contacts => self.render_contacts_page(ui),
                Page::Activity => self.render_activity(ui),
                Page::Settings => self.render_settings(ui),
            });
    }

    fn render_rail(&mut self, ui: &mut Ui<'_>, expansion: f32) {
        let mut selected = self.page;
        let show_text = expansion > 0.55;
        let text_opacity = ((expansion - 0.45) / 0.45).clamp(0.0, 1.0);
        let pages = [
            Page::Chats,
            Page::Contacts,
            Page::Worlds,
            Page::Discover,
            Page::Inventory,
            Page::Mods,
            Page::Activity,
            Page::Status,
        ];
        let labels = self.page_labels_arc();
        let chats_badge = self.cached_unread_total();
        let mods_badge = self.cached_mods_alert_count();
        ui.column().fill().p(8).pt(6).gap(2).children(|ui| {
            self.render_account_footer(ui, show_text, text_opacity);
            ui.column().w_fill().gap(2).children(|ui| {
                for page in pages {
                    let badge = if page == Page::Chats {
                        chats_badge
                    } else if page == Page::Mods {
                        mods_badge
                    } else {
                        0
                    };
                    let active = selected == page;
                    if self.nav_item(
                        ui,
                        page,
                        labels.get(page),
                        badge,
                        active,
                        show_text,
                        text_opacity,
                    ) {
                        selected = page;
                    }
                }
            });
            ui.spacer();
            ui.row().w_fill().px(8).children(|ui| {
                ui.separator();
            });
            let active = selected == Page::Settings;
            if self.nav_item(
                ui,
                Page::Settings,
                labels.get(Page::Settings),
                0,
                active,
                show_text,
                text_opacity,
            ) {
                selected = Page::Settings;
            }
        });
        if selected != self.page {
            self.set_page(selected);
        }
    }

    fn nav_item(
        &self,
        ui: &mut Ui<'_>,
        page: Page,
        label: &str,
        badge: u32,
        active: bool,
        show_text: bool,
        text_opacity: f32,
    ) -> bool {
        let t = ui.theme();
        let active_bg = t.muted;
        let hover_bg = t.muted;
        let pressed_bg = t.secondary;
        let icon_color = if active { t.accent } else { t.muted_foreground };
        let text_color = if active {
            t.foreground
        } else {
            t.muted_foreground
        };
        let icon_name = map_icon(page.icon());
        let row = if show_text {
            ui.row()
                .w_fill()
                .h(34)
                .px(8)
                .gap(8)
                .items_center()
                .rounded(6.0)
                .when(active, |c| c.bg(active_bg))
                .when(!active, move |c| {
                    c.hover(move |s| s.bg(hover_bg))
                        .active(move |s| s.bg(pressed_bg))
                })
        } else {
            ui.row()
                .w_fill()
                .h(36)
                .px(0)
                .gap(0)
                .justify_center()
                .items_center()
                .rounded(8.0)
                .when(active, |c| c.bg(active_bg))
                .when(!active, move |c| {
                    c.hover(move |s| s.bg(hover_bg))
                        .active(move |s| s.bg(pressed_bg))
                })
        };
        let (_, response) = row.children_with_response(|ui| {
            if show_text && active {
                ui.container(Style::default().w(3).h(15).rounded(2.0).bg(t.accent));
            }
            crate::ui::widgets::icon(
                ui,
                page.icon(),
                if show_text { 16.0 } else { 18.0 },
                icon_color,
            );
            if show_text {
                ui.container(Style::default().opacity(text_opacity))
                    .children(|ui| {
                        ui.row().w_fill().gap(6).items_center().children(|ui| {
                            ui.text(label)
                                .text_sm()
                                .text_color(text_color)
                                .when(active, |el| el.font_medium())
                                .truncate();
                            if badge > 0 {
                                ui.spacer();
                                ui.badge(badge.min(99)).warning();
                            }
                        });
                    });
            } else if badge > 0 {
                ui.container(
                    Style::default()
                        .w(6)
                        .h(6)
                        .rounded(999.0)
                        .bg(t.accent)
                        .border(2, t.background)
                        .absolute()
                        .top(5)
                        .right(5),
                );
            }
        });
        let _ = icon_name;
        response.clicked()
    }

    fn render_account_footer(&mut self, ui: &mut Ui<'_>, show_text: bool, text_opacity: f32) {
        let t = ui.theme();
        let person = self.me_person();
        if let Some(person) = &person {
            self.ensure_person_avatar(person);
        }
        let dot = self.status_dot_color();
        let (name, status) = if show_text {
            let name = person
                .as_ref()
                .map(|p| crate::ui::rtf::plain_text(&p.display_name))
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| self.l10n.text("common-signed-in"));
            let status = if matches!(self.conn, ConnState::Connected | ConnState::Demo) {
                self.online_status_text(self.online_status)
            } else {
                self.conn.label(&self.l10n)
            };
            (name, status)
        } else {
            (String::new(), String::new())
        };
        let hover_bg = t.muted;
        let row = if show_text {
            ui.row()
                .w_fill()
                .h(44)
                .px(8)
                .gap(8)
                .items_center()
                .rounded(6.0)
                .hover(move |s| s.bg(hover_bg))
        } else {
            ui.row()
                .w_fill()
                .h(40)
                .px(0)
                .gap(0)
                .justify_center()
                .items_center()
                .rounded(6.0)
                .hover(move |s| s.bg(hover_bg))
        };
        let (_, trigger) = row.children_with_response(|ui| {
            if !show_text {
                ui.container(
                    Style::default()
                        .w(36)
                        .h(36)
                        .rounded(999.0)
                        .justify_center()
                        .items_center(),
                )
                .children(|ui| {
                    if let Some(person) = &person {
                        avatar_cache(ui, &self.avatars, person, 28.0, false);
                    } else {
                        ui.container(Style::default().w(28).h(28).rounded(999.0).bg(t.muted));
                    }
                    ui.container(
                        Style::default()
                            .w(8)
                            .h(8)
                            .rounded(999.0)
                            .bg(dot)
                            .border(2, t.background)
                            .absolute()
                            .bottom(3)
                            .right(3),
                    );
                });
            } else if let Some(person) = &person {
                avatar_cache(ui, &self.avatars, person, 28.0, true);
            } else {
                ui.container(Style::default().w(28).h(28).rounded(999.0).bg(t.muted));
            }
            if show_text {
                ui.container(Style::default().opacity(text_opacity))
                    .children(|ui| {
                        ui.column().w_fill().gap(0).children(|ui| {
                            ui.text(name).text_sm().font_medium().truncate();
                            ui.row().gap(5).items_center().children(|ui| {
                                ui.container(Style::default().w(5).h(5).rounded(999.0).bg(dot));
                                ui.text(status).text_size(10.0).muted().truncate();
                            });
                        });
                    });
            }
        });
        let accounts: Vec<(String, String, bool)> = self
            .prefs
            .accounts
            .iter()
            .filter(|account| !account.token.is_empty())
            .map(|account| {
                (
                    account.user_id.clone(),
                    account.username.clone(),
                    account.user_id == self.me_id,
                )
            })
            .collect();
        let active_status = self.online_status;
        let mut switch_to: Option<String> = None;
        let mut add_account = false;
        ui.dropdown_menu(&trigger).children(|ui| {
            if accounts.len() > 1 {
                ui.menu_label(self.l10n.text("account-switch-title"));
                for (user_id, username, active) in &accounts {
                    let label = if username.trim().is_empty() {
                        format!("@{user_id}")
                    } else {
                        format!("@{username}")
                    };
                    if ui
                        .menu_item(label)
                        .checked(*active)
                        .keep_open(false)
                        .clicked()
                        && !*active
                    {
                        switch_to = Some(user_id.clone());
                    }
                }
                ui.menu_separator();
            }
            for status in [
                OnlineStatus::Sociable,
                OnlineStatus::Online,
                OnlineStatus::Away,
                OnlineStatus::Busy,
                OnlineStatus::Invisible,
            ] {
                let text = self.online_status_text(status);
                let checked = status == active_status;
                if ui
                    .menu_item(text)
                    .checked(checked)
                    .keep_open(false)
                    .clicked()
                    && !checked
                {
                    self.set_online_status(status);
                }
            }
            ui.menu_separator();
            if ui
                .menu_item(self.l10n.text("account-add"))
                .disabled(self.demo)
                .clicked()
            {
                add_account = true;
            }
            if ui.menu_item(self.l10n.text("menu-copy-id")).clicked() {
                let id = self.me_id.clone();
                self.copy_to_clipboard(id);
            }
            if ui.menu_item(self.l10n.text("common-sign-out")).clicked() {
                self.logout_stored();
            }
        });
        if let Some(user_id) = switch_to {
            self.switch_account(&user_id);
        }
        if add_account {
            self.begin_add_account();
        }
    }

    fn status_dot_color(&self) -> cpui::Color {
        if matches!(self.conn, ConnState::Connected | ConnState::Demo) {
            self.online_status_color(self.online_status)
        } else {
            self.conn.color()
        }
    }

    fn render_list(&mut self, ui: &mut Ui<'_>) {
        match self.page {
            Page::Chats => self.render_thread_list(ui),
            Page::Contacts => self.render_contact_list(ui),
            _ => {}
        }
    }

    fn online_status_text(&self, status: OnlineStatus) -> String {
        self.l10n.text(match status {
            OnlineStatus::Invisible => "presence-invisible",
            OnlineStatus::Away => "presence-away",
            OnlineStatus::Busy => "presence-busy",
            OnlineStatus::Online => "presence-online",
            OnlineStatus::Sociable => "presence-sociable",
            OnlineStatus::Offline => "presence-offline",
        })
    }

    fn online_status_color(&self, status: OnlineStatus) -> cpui::Color {
        theme::online_status_color(status, status.is_online())
    }

    fn page_labels_arc(&mut self) -> Arc<PageLabels> {
        if let Some(labels) = &self.page_labels
            && labels.language == self.l10n.language()
        {
            return labels.clone();
        }
        let labels = Arc::new(PageLabels::new(&self.l10n));
        self.page_labels = Some(labels.clone());
        labels
    }

    pub(crate) fn cached_unread_total(&mut self) -> u32 {
        if self.badge_cache.unread_revision != Some(self.threads_revision) {
            self.badge_cache.unread_total = self.unread_total();
            self.badge_cache.unread_revision = Some(self.threads_revision);
        }
        self.badge_cache.unread_total
    }

    pub(crate) fn cached_mods_alert_count(&mut self) -> u32 {
        if self.badge_cache.mods_revision != Some(self.mods_revision) {
            self.badge_cache.mods_alerts = self.mods_prereq_alert_count();
            self.badge_cache.mods_revision = Some(self.mods_revision);
        }
        self.badge_cache.mods_alerts
    }

    pub(crate) fn cached_online_friend_count(&mut self) -> usize {
        let key = (self.people_revision, self.prefs.friend_online_threshold());
        if self.badge_cache.friends_key != Some(key) {
            self.badge_cache.friends_online = self.online_friend_count();
            self.badge_cache.friends_key = Some(key);
        }
        self.badge_cache.friends_online
    }

    fn dialog_key(&self) -> Option<&'static str> {
        match &self.dialog {
            Dialog::None => None,
            Dialog::AddContact => Some("add-contact"),
            Dialog::RemoveContact { .. } => Some("remove-contact"),
            Dialog::ClearHistory => Some("clear-history"),
            Dialog::NewFolder => Some("new-folder"),
            Dialog::DeleteRecord { .. } => Some("delete-record"),
            Dialog::DeleteMany => Some("delete-many"),
            Dialog::MoveRecord { .. } => Some("move-record"),
            Dialog::GameMigration => Some("game-migration"),
        }
    }

    fn render_overlays(&mut self, ui: &mut Ui<'_>) {
        self.render_dialogs(ui);
        self.render_image_preview(ui);
        self.render_command_palette(ui);
    }

    fn render_dialogs(&mut self, ui: &mut Ui<'_>) {
        let key = self.dialog_key();
        if key != self.dialog_shown {
            if let Some(old) = self.dialog_shown {
                ui.close_dialog(old);
            }
            if let Some(new) = key {
                ui.open_dialog(new);
            }
            self.dialog_shown = key;
        }
        let Some(key) = key else {
            return;
        };

        match self.dialog.clone() {
            Dialog::AddContact => {
                if ui.is_dialog_open(key) {
                    ui.dialog(key)
                        .title(self.l10n.text("common-add-contact"))
                        .children(|ui| {
                            let hint = self.l10n.text("contacts-add-hint");
                            ui.text(hint).muted().text_sm();
                            let search_label = self.l10n.text("placeholder-add-search");
                            let input = ui
                                .text_input(&mut self.add_search)
                                .placeholder(search_label.clone())
                                .aria_label(search_label)
                                .reject_multiline_paste()
                                .autofocus();
                            if input.changed() {
                                self.queue_add_search();
                            }
                            if self.add_busy {
                                ui.row().children(|ui| {
                                    ui.spinner().size(18);
                                });
                            }
                            for index in 0..self.add_results.len() {
                                let label = {
                                    let Some(user) = self.add_results.get(index) else {
                                        continue;
                                    };
                                    format!("{} ({})", user.display_name(), user.username)
                                };
                                if ui.button(label).w_fill().clicked() {
                                    let id =
                                        self.add_results.get(index).map(|user| user.id.clone());
                                    if let Some(id) = id {
                                        self.contact_action(&id, crate::net::ContactAction::Add);
                                    }
                                }
                            }
                            ui.row().w_fill().justify_end().gap(8).children(|ui| {
                                if ui.button(self.l10n.text("common-cancel")).clicked() {
                                    self.dialog = Dialog::None;
                                }
                            });
                        });
                }
                if ui.dialog_dismissed(key) {
                    self.dialog = Dialog::None;
                    self.dialog_shown = None;
                }
            }
            Dialog::RemoveContact { peer_id } => {
                let title = self.l10n.text("dialog-remove-title");
                let name = self
                    .people
                    .get(&peer_id)
                    .map(|p| crate::ui::rtf::plain_text(&p.display_name))
                    .unwrap_or_else(|| peer_id.clone());
                let body = self
                    .l10n
                    .text_with("dialog-remove-body", &[("name", name.as_str())]);
                let dialog = ui
                    .alert_dialog(key, title)
                    .description(body)
                    .confirm(self.l10n.text("common-remove"))
                    .danger();
                if dialog.confirmed() {
                    self.contact_action(&peer_id, crate::net::ContactAction::Remove);
                    ui.close_dialog(key);
                    self.dialog = Dialog::None;
                    self.dialog_shown = None;
                }
                if ui.dialog_dismissed(key) {
                    self.dialog = Dialog::None;
                    self.dialog_shown = None;
                }
            }
            Dialog::ClearHistory => {
                let title = self.l10n.text("dialog-clear-history-title");
                let body = self.l10n.text("dialog-clear-history-body");
                let dialog = ui
                    .alert_dialog(key, title)
                    .description(body)
                    .confirm(self.l10n.text("dialog-clear-history-confirm"))
                    .danger();
                if dialog.confirmed() {
                    self.clear_history();
                    ui.close_dialog(key);
                    self.dialog = Dialog::None;
                    self.dialog_shown = None;
                }
                if ui.dialog_dismissed(key) {
                    self.dialog = Dialog::None;
                    self.dialog_shown = None;
                }
            }
            Dialog::NewFolder => {
                if ui.is_dialog_open(key) {
                    ui.dialog(key)
                        .title(self.l10n.text("inventory-new-folder"))
                        .children(|ui| {
                            let body = self.l10n.text("inventory-new-folder-body");
                            ui.text(body).muted().text_sm();
                            let folder_label = self.l10n.text("placeholder-folder-name");
                            let submitted = ui
                                .text_input(&mut self.folder_input)
                                .placeholder(folder_label.clone())
                                .aria_label(folder_label)
                                .reject_multiline_paste()
                                .autofocus()
                                .submitted();
                            if submitted {
                                self.create_folder();
                            }
                            ui.row().w_fill().justify_end().gap(8).children(|ui| {
                                if ui.button(self.l10n.text("common-cancel")).clicked() {
                                    self.dialog = Dialog::None;
                                }
                                if ui
                                    .button(self.l10n.text("inventory-create-folder"))
                                    .primary()
                                    .clicked()
                                {
                                    self.create_folder();
                                }
                            });
                        });
                }
                if ui.dialog_dismissed(key) {
                    self.dialog = Dialog::None;
                    self.dialog_shown = None;
                }
            }
            Dialog::DeleteRecord { id, all_records } => {
                if ui.is_dialog_open(key) {
                    let record = self.record_by_id(&id);
                    let name = record
                        .as_ref()
                        .map(|record| crate::ui::rtf::plain_text(&record.name))
                        .unwrap_or_else(|| id.clone());
                    let kind = record
                        .as_ref()
                        .map(|record| {
                            crate::views::inventory::record_type_label(&self.l10n, record.kind())
                        })
                        .unwrap_or_default();
                    let is_folder = record.as_ref().is_some_and(Record::is_directory);
                    let is_deleted = record.as_ref().is_some_and(|record| record.is_deleted);
                    let is_chat = record
                        .as_ref()
                        .is_some_and(crate::inventory::is_message_item);
                    let broken = if all_records && record.is_some() {
                        let (_, categories, _) = self.all_records_view();
                        self.all_records
                            .iter()
                            .position(|candidate| candidate.id == id)
                            .and_then(|index| categories.get(index).copied())
                            == Some(crate::inventory::RecordCategory::BrokenPath)
                    } else {
                        false
                    };
                    let path = record
                        .as_ref()
                        .and_then(|record| record.path.clone())
                        .filter(|path| !path.trim().is_empty())
                        .unwrap_or_else(|| self.l10n.text("all-records-no-path"));
                    let ids = self.delete_record_ids(&id, all_records);
                    let descendant_count = ids.len().saturating_sub(1).to_string();
                    let stage = self.delete_stage;
                    let title = match stage {
                        1 => self.l10n.text("delete-record-warning-title"),
                        2 => self.l10n.text("delete-record-confirm-title"),
                        _ => self.l10n.text("delete-record-final-title"),
                    };
                    ui.dialog(key).title(title).children(|ui| match stage {
                        1 => {
                            ui.text(format!("{name} · {kind}")).font_medium();
                            ui.text(path.clone()).text_sm().muted().truncate_middle();
                            ui.text(self.l10n.display("delete-record-warning-body"))
                                .text_sm();
                            if is_folder {
                                if all_records {
                                    let warning = self.l10n.text_with(
                                        "delete-record-folder-warning",
                                        &[("count", descendant_count.as_str())],
                                    );
                                    ui.text(warning).text_sm();
                                } else {
                                    ui.text(
                                        self.l10n.display("delete-record-folder-warning-simple"),
                                    )
                                    .text_sm();
                                }
                            }
                            if is_chat {
                                ui.text(self.l10n.display("delete-record-chat-warning"))
                                    .text_sm();
                            }
                            if is_deleted {
                                ui.text(self.l10n.display("delete-record-already-deleted"))
                                    .text_sm();
                            }
                            if broken {
                                ui.text(self.l10n.display("delete-record-broken-warning"))
                                    .text_sm();
                            }
                            ui.row().w_fill().justify_end().gap(8).children(|ui| {
                                if ui.button(self.l10n.text("common-cancel")).clicked() {
                                    self.close_dialog_state();
                                }
                                if ui
                                    .button(self.l10n.text("delete-record-continue"))
                                    .danger()
                                    .clicked()
                                {
                                    self.delete_stage = 2;
                                }
                            });
                        }
                        2 => {
                            ui.text(format!("{name} · {kind}")).font_medium();
                            ui.text(self.l10n.display("delete-record-confirm-hint"))
                                .text_sm()
                                .muted();
                            ui.checkbox(
                                &mut self.delete_ack,
                                self.l10n.display("delete-record-ack"),
                            );
                            let phrase_label = self.l10n.text("delete-record-phrase-placeholder");
                            ui.text_input(&mut self.delete_confirm)
                                .placeholder(phrase_label.as_str())
                                .aria_label(phrase_label.as_str())
                                .reject_multiline_paste()
                                .autofocus();
                            let can_continue = self.delete_ack
                                && self
                                    .delete_confirm
                                    .trim()
                                    .eq_ignore_ascii_case(crate::inventory::DELETE_CONFIRMATION);
                            let reason = if self.delete_ack {
                                self.l10n.text("inventory-delete-confirm-reason")
                            } else {
                                self.l10n.text("delete-record-ack-reason")
                            };
                            ui.row().w_fill().justify_end().gap(8).children(|ui| {
                                if ui.button(self.l10n.text("common-cancel")).clicked() {
                                    self.close_dialog_state();
                                }
                                let next = ui
                                    .button(self.l10n.text("delete-record-next"))
                                    .primary()
                                    .disabled(!can_continue);
                                let next = if can_continue {
                                    next
                                } else {
                                    next.focusable_when_disabled(true)
                                        .tooltip(reason.clone())
                                        .aria_description(reason)
                                };
                                if next.clicked() {
                                    self.delete_stage = 3;
                                }
                            });
                        }
                        _ => {
                            let body = if is_folder && all_records {
                                self.l10n.text_with(
                                    "delete-record-final-folder-body",
                                    &[
                                        ("name", name.as_str()),
                                        ("count", descendant_count.as_str()),
                                    ],
                                )
                            } else {
                                self.l10n.text_with(
                                    "delete-record-final-body",
                                    &[("name", name.as_str())],
                                )
                            };
                            ui.text(body).text_sm();
                            ui.row().w_fill().justify_end().gap(8).children(|ui| {
                                if ui.button(self.l10n.text("common-cancel")).clicked() {
                                    self.close_dialog_state();
                                }
                                if ui
                                    .button(self.l10n.text("delete-record-final"))
                                    .danger()
                                    .clicked()
                                {
                                    self.confirm_delete(id.clone(), all_records);
                                }
                            });
                        }
                    });
                }
                if ui.dialog_dismissed(key) {
                    self.close_dialog_state();
                    self.dialog_shown = None;
                }
            }
            Dialog::DeleteMany => {
                if ui.is_dialog_open(key) {
                    let selected_count = self.delete_many_roots.len();
                    let total_count = self.delete_many_plan.len();
                    let expanded = total_count.saturating_sub(selected_count);
                    let plan_set: std::collections::HashSet<&str> =
                        self.delete_many_plan.iter().map(String::as_str).collect();
                    let message_count = self
                        .all_records
                        .iter()
                        .filter(|record| {
                            plan_set.contains(record.id.as_str())
                                && crate::inventory::is_message_item(record)
                        })
                        .count();
                    let selected_text = selected_count.to_string();
                    let total_text = total_count.to_string();
                    let expanded_text = expanded.to_string();
                    let message_text = message_count.to_string();
                    let summary = self.l10n.text_with(
                        "delete-many-summary",
                        &[
                            ("selected", selected_text.as_str()),
                            ("total", total_text.as_str()),
                        ],
                    );
                    let expanded_warning = (expanded > 0).then(|| {
                        self.l10n.text_with(
                            "delete-many-expanded-warning",
                            &[("count", expanded_text.as_str())],
                        )
                    });
                    let message_warning = (message_count > 0).then(|| {
                        self.l10n.text_with(
                            "delete-many-message-warning",
                            &[("count", message_text.as_str())],
                        )
                    });
                    let stage = self.delete_stage;
                    let title = match stage {
                        1 => self.l10n.text("delete-many-warning-title"),
                        2 => self.l10n.text("delete-record-confirm-title"),
                        _ => self.l10n.text("delete-record-final-title"),
                    };
                    ui.dialog(key).title(title).children(|ui| match stage {
                        1 => {
                            ui.text(summary).font_medium();
                            ui.text(self.l10n.display("delete-record-warning-body"))
                                .text_sm();
                            if let Some(warning) = expanded_warning.clone() {
                                ui.text(warning).text_sm();
                            }
                            if let Some(warning) = message_warning.clone() {
                                ui.text(warning).text_sm();
                            }
                            ui.row().w_fill().justify_end().gap(8).children(|ui| {
                                if ui.button(self.l10n.text("common-cancel")).clicked() {
                                    self.close_dialog_state();
                                }
                                if ui
                                    .button(self.l10n.text("delete-record-continue"))
                                    .danger()
                                    .clicked()
                                {
                                    self.delete_stage = 2;
                                }
                            });
                        }
                        2 => {
                            ui.text(summary).font_medium();
                            ui.text(self.l10n.display("delete-record-confirm-hint"))
                                .text_sm()
                                .muted();
                            ui.checkbox(
                                &mut self.delete_ack,
                                self.l10n.display("delete-record-ack"),
                            );
                            let phrase_label = self.l10n.text("delete-record-phrase-placeholder");
                            ui.text_input(&mut self.delete_confirm)
                                .placeholder(phrase_label.as_str())
                                .aria_label(phrase_label.as_str())
                                .reject_multiline_paste()
                                .autofocus();
                            let can_continue = self.delete_ack
                                && self
                                    .delete_confirm
                                    .trim()
                                    .eq_ignore_ascii_case(crate::inventory::DELETE_CONFIRMATION);
                            let reason = if self.delete_ack {
                                self.l10n.text("inventory-delete-confirm-reason")
                            } else {
                                self.l10n.text("delete-record-ack-reason")
                            };
                            ui.row().w_fill().justify_end().gap(8).children(|ui| {
                                if ui.button(self.l10n.text("common-cancel")).clicked() {
                                    self.close_dialog_state();
                                }
                                let next = ui
                                    .button(self.l10n.text("delete-record-next"))
                                    .primary()
                                    .disabled(!can_continue);
                                let next = if can_continue {
                                    next
                                } else {
                                    next.focusable_when_disabled(true)
                                        .tooltip(reason.clone())
                                        .aria_description(reason)
                                };
                                if next.clicked() {
                                    self.delete_stage = 3;
                                }
                            });
                        }
                        _ => {
                            let body = self.l10n.text_with(
                                "delete-many-final-body",
                                &[("total", total_text.as_str())],
                            );
                            ui.text(body).text_sm();
                            ui.row().w_fill().justify_end().gap(8).children(|ui| {
                                if ui.button(self.l10n.text("common-cancel")).clicked() {
                                    self.close_dialog_state();
                                }
                                if ui
                                    .button(self.l10n.text("delete-record-final"))
                                    .danger()
                                    .clicked()
                                {
                                    self.confirm_delete_many();
                                }
                            });
                        }
                    });
                }
                if ui.dialog_dismissed(key) {
                    self.close_dialog_state();
                    self.dialog_shown = None;
                }
            }
            Dialog::MoveRecord { id } => {
                if ui.is_dialog_open(key) {
                    let record = self.record_by_id(&id);
                    let name = record
                        .as_ref()
                        .map(|record| crate::ui::rtf::plain_text(&record.name))
                        .unwrap_or_else(|| id.clone());
                    let current_path = record.as_ref().and_then(|record| record.path.clone());
                    let folders = self.all_records_folders();
                    let query = self.move_folder_search.trim().to_lowercase();
                    let body = self
                        .l10n
                        .text_with("all-records-move-to", &[("name", name.as_str())]);
                    let search_label = self.l10n.text("all-records-move-search-placeholder");
                    ui.dialog(key)
                        .title(self.l10n.text("all-records-move-title"))
                        .children(|ui| {
                            ui.text(body).text_sm();
                            ui.text_input(&mut self.move_folder_search)
                                .placeholder(search_label.clone())
                                .aria_label(search_label)
                                .reject_multiline_paste()
                                .autofocus();
                            let mut shown = 0usize;
                            ui.scroll().h(220.0).children(|ui| {
                                ui.column().w_fill().gap(4).children(|ui| {
                                    for folder in folders.iter() {
                                        if !query.is_empty()
                                            && !folder.to_lowercase().contains(&query)
                                        {
                                            continue;
                                        }
                                        shown += 1;
                                        let is_current =
                                            current_path.as_deref() == Some(folder.as_str());
                                        let selected = self.move_folder_choice.as_deref()
                                            == Some(folder.as_str());
                                        let label = folder.clone();
                                        let selected_text = self.l10n.text_with(
                                            "all-records-move-selected",
                                            &[("path", folder.as_str())],
                                        );
                                        let current_reason =
                                            self.l10n.text("all-records-move-current");
                                        let button = ui
                                            .button(label)
                                            .small()
                                            .w_fill()
                                            .disabled(is_current)
                                            .when(selected, |button| button.outline());
                                        let button = if selected {
                                            button
                                                .tooltip(selected_text.clone())
                                                .aria_description(selected_text)
                                        } else if is_current {
                                            button
                                                .focusable_when_disabled(true)
                                                .tooltip(current_reason.clone())
                                                .aria_description(current_reason)
                                        } else {
                                            button
                                        };
                                        if button.clicked() {
                                            self.move_folder_choice = Some(folder.clone());
                                        }
                                    }
                                    if shown == 0 {
                                        ui.text(self.l10n.display("all-records-move-no-folders"))
                                            .text_sm()
                                            .muted();
                                    }
                                });
                            });
                            if let Some(choice) = self.move_folder_choice.clone() {
                                let selected = self.l10n.text_with(
                                    "all-records-move-selected",
                                    &[("path", choice.as_str())],
                                );
                                ui.text(selected).text_sm().muted().truncate_middle();
                            } else {
                                ui.text(self.l10n.display("all-records-move-none"))
                                    .text_sm()
                                    .muted();
                            }
                            let (can_move, move_reason) = if self.all_records_busy {
                                (false, Some(self.l10n.text("all-records-busy-reason")))
                            } else if self.move_folder_choice.is_none() {
                                (false, Some(self.l10n.text("all-records-move-none")))
                            } else {
                                (true, None)
                            };
                            let choice = self.move_folder_choice.clone();
                            ui.row().w_fill().justify_end().gap(8).children(|ui| {
                                if ui.button(self.l10n.text("common-cancel")).clicked() {
                                    self.close_dialog_state();
                                }
                                let confirm = ui
                                    .button(self.l10n.text("all-records-move-confirm"))
                                    .primary()
                                    .disabled(!can_move);
                                let confirm = if let Some(reason) = move_reason {
                                    confirm
                                        .focusable_when_disabled(true)
                                        .tooltip(reason.clone())
                                        .aria_description(reason)
                                } else {
                                    confirm
                                };
                                if confirm.clicked()
                                    && let Some(path) = choice
                                {
                                    self.move_all_record(id.clone(), path);
                                }
                            });
                        });
                }
                if ui.dialog_dismissed(key) {
                    self.close_dialog_state();
                    self.dialog_shown = None;
                }
            }
            Dialog::GameMigration => {
                if ui.is_dialog_open(key) {
                    let phrase = self.l10n.text("game-migration-confirm-phrase");
                    ui.dialog(key)
                        .title(self.l10n.text("game-migration-dialog-title"))
                        .children(|ui| {
                            let body = self.l10n.text_with(
                                "game-migration-dialog-body",
                                &[
                                    ("data", self.game_data_path.trim()),
                                    ("cache", self.game_cache_path.trim()),
                                ],
                            );
                            ui.text(body).text_sm();
                            let hint = self.l10n.text_with(
                                "game-migration-dialog-hint",
                                &[("phrase", phrase.as_str())],
                            );
                            ui.text(hint).muted().text_sm();
                            let phrase_label = self.l10n.text("game-migration-confirm-phrase");
                            ui.text_input(&mut self.game_migration_phrase)
                                .placeholder(phrase_label.as_str())
                                .aria_label(phrase_label.as_str())
                                .reject_multiline_paste()
                                .autofocus();
                            if self.game_migration.running {
                                let label = self.game_migration.label.clone();
                                ui.text(label).text_sm();
                                let progress = if self.game_migration.total == 0 {
                                    None
                                } else {
                                    Some(
                                        self.game_migration.copied as f64
                                            / self.game_migration.total as f64,
                                    )
                                };
                                ui.progress(progress);
                            }
                            if let Some(error) = self.game_migration.error.clone() {
                                let danger = ui.theme().danger;
                                ui.text(error).text_color(danger).text_sm();
                            }
                            let running_reason = self.l10n.text("game-migration-running-reason");
                            ui.row().w_fill().justify_end().gap(8).children(|ui| {
                                let cancel = ui
                                    .button(self.l10n.text("common-cancel"))
                                    .disabled(self.game_migration.running);
                                let cancel = if self.game_migration.running {
                                    cancel
                                        .focusable_when_disabled(true)
                                        .tooltip(running_reason.clone())
                                        .aria_description(running_reason.clone())
                                } else {
                                    cancel
                                };
                                if cancel.clicked() {
                                    self.dialog = Dialog::None;
                                }
                                let start = ui
                                    .button(self.l10n.text("game-migration-start"))
                                    .primary()
                                    .disabled(self.game_migration.running);
                                let start = if self.game_migration.running {
                                    start
                                        .focusable_when_disabled(true)
                                        .tooltip(running_reason.clone())
                                        .aria_description(running_reason)
                                } else {
                                    start
                                };
                                if start.clicked() {
                                    self.confirm_game_migration();
                                }
                            });
                        });
                }
                if ui.dialog_dismissed(key) {
                    if self.game_migration.running {
                        // The framework closes the dialog on Escape/scrim click,
                        // but a running copy needs its progress dialog: re-open
                        // it on the next frame instead of losing it.
                        self.dialog_shown = None;
                    } else {
                        self.dialog = Dialog::None;
                        self.dialog_shown = None;
                    }
                }
            }
            Dialog::None => {}
        }
    }
}

#[cfg(test)]
mod polish_tests {
    use super::*;
    use cpui_test::{Harness, Role, Setup};
    use resonite_api::models::Record;

    fn demo_harness(setup: Setup, page: Page) -> (Harness<Root>, tokio::runtime::Runtime) {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .unwrap();
        let handle = runtime.handle().clone();
        let (raw_tx, raw_rx) = async_channel::unbounded::<UiEvent>();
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
            wake: Arc::new(std::sync::Mutex::new(None)),
            session_cache: crate::state::test_session_cache(),
        };
        let mut root = Root::demo(backend);
        root.l10n = Localizer::new(Language::En);
        root.start();
        root.page = page;
        (Harness::with(setup, root), runtime)
    }

    #[test]
    fn palette_footer_shows_key_chips_and_action_words() {
        let (mut harness, _runtime) = demo_harness(Setup::new().size(1160.0, 680.0), Page::Chats);
        harness.frame();
        harness.app.palette_open = true;
        harness.app.palette_focus = true;
        harness.frame();
        for key in ["↑", "↓", "Enter", "Esc"] {
            let chip = harness.get(Role::Label, key);
            assert!(chip.rect().h > 8.0, "key chip {key} should be visible");
        }
        for key in [
            "palette-key-choose",
            "palette-key-open",
            "palette-key-close",
        ] {
            let label = harness.app.l10n.text(key);
            let element = harness.get(Role::Label, &label);
            assert!(element.rect().h > 8.0, "{key} should be visible");
        }
    }

    #[test]
    fn all_records_view_opens_moves_and_confirms_deletion() {
        let (mut harness, _runtime) =
            demo_harness(Setup::new().size(1280.0, 720.0), Page::Inventory);
        harness.app.inventory_selected = None;
        harness.frame();
        let open_label = harness.app.l10n.text("all-records-open");
        harness.click(Role::Button, &open_label);
        harness.frame();
        assert!(harness.app.inventory_all_records);
        assert!(
            harness
                .app
                .all_records
                .iter()
                .any(|record| record.id == "R-demo-orphan")
        );
        for filter in crate::state::AllRecordsFilter::ALL {
            let label = harness.app.l10n.text(filter.label_key());
            harness.get(Role::RadioButton, &label);
        }
        for button in harness.all(Role::Button) {
            assert!(
                button.name().is_some_and(|name| !name.is_empty()),
                "every button in the all-records view must carry an accessible name"
            );
        }

        harness.app.all_records_selected = Some("R-demo-orphan".into());
        harness.frame();
        let move_label = harness.app.l10n.text("all-records-move");
        harness.click(Role::Button, &move_label);
        harness.advance(std::time::Duration::from_millis(300));
        assert!(matches!(
            harness.app.dialog,
            crate::state::Dialog::MoveRecord { .. }
        ));
        harness.app.move_folder_choice = Some("Inventory".into());
        harness.advance(std::time::Duration::from_millis(100));
        let confirm = harness.app.l10n.text("all-records-move-confirm");
        harness.click(Role::Button, &confirm);
        harness.advance(std::time::Duration::from_millis(100));
        assert!(matches!(harness.app.dialog, crate::state::Dialog::None));
        assert_eq!(
            harness
                .app
                .all_records
                .iter()
                .find(|record| record.id == "R-demo-orphan")
                .and_then(|record| record.path.as_deref()),
            Some("Inventory")
        );

        harness.app.all_records_selected = Some("R-demo-attachment".into());
        harness.frame();
        let delete_label = harness.app.l10n.text("common-delete");
        harness.click(Role::Button, &delete_label);
        harness.advance(std::time::Duration::from_millis(300));
        assert_eq!(harness.app.delete_stage, 1);
        let continue_label = harness.app.l10n.text("delete-record-continue");
        harness.click(Role::Button, &continue_label);
        harness.frame();
        assert_eq!(harness.app.delete_stage, 2);
        harness.app.delete_ack = true;
        harness.app.delete_confirm = "DELETE".into();
        harness.frame();
        let next_label = harness.app.l10n.text("delete-record-next");
        harness.click(Role::Button, &next_label);
        harness.frame();
        assert_eq!(harness.app.delete_stage, 3);
        let final_label = harness.app.l10n.text("delete-record-final");
        harness.click(Role::Button, &final_label);
        harness.frame();
        assert!(matches!(harness.app.dialog, crate::state::Dialog::None));
        assert!(
            !harness
                .app
                .all_records
                .iter()
                .any(|record| record.id == "R-demo-attachment")
        );
    }

    #[test]
    fn all_records_multi_select_and_bulk_delete_toolbar() {
        let (mut harness, _runtime) =
            demo_harness(Setup::new().size(1280.0, 720.0), Page::Inventory);
        harness.app.inventory_selected = None;
        harness.frame();
        let open_label = harness.app.l10n.text("all-records-open");
        harness.click(Role::Button, &open_label);
        harness.frame();
        let (order, _, _) = harness.app.all_records_view();
        let first_id = harness.app.all_records[order[0]].id.clone();
        let second_id = harness.app.all_records[order[1]].id.clone();
        let mut rows = harness.all(Role::Row);
        rows.sort_by(|a, b| a.rect().y.total_cmp(&b.rect().y));
        assert!(rows.len() >= 2, "all records table has data rows");
        let first_center = rows[0].center();
        let second_center = rows[1].center();

        harness.click_at(first_center);
        harness.frame();
        assert_eq!(harness.app.all_records_checked.len(), 1);
        assert!(harness.app.all_records_checked.contains(&first_id));
        assert_eq!(
            harness.app.all_records_selected.as_deref(),
            Some(first_id.as_str())
        );

        harness.hold_command(true);
        harness.click_at(second_center);
        harness.hold_command(false);
        harness.frame();
        assert_eq!(harness.app.all_records_checked.len(), 2);
        assert!(harness.app.all_records_checked.contains(&first_id));
        assert!(harness.app.all_records_checked.contains(&second_id));

        let clear_label = harness.app.l10n.text("all-records-clear-selection");
        harness.click(Role::Button, &clear_label);
        harness.frame();
        assert!(harness.app.all_records_checked.is_empty());
        assert!(harness.app.all_records_selected.is_none());

        let select_all = harness.app.l10n.text("all-records-select-all");
        harness.click(Role::Button, &select_all);
        harness.frame();
        assert_eq!(
            harness.app.all_records_checked.len(),
            harness.app.all_records.len()
        );
        let count = harness.app.all_records.len().to_string();
        let selected_label = harness
            .app
            .l10n
            .text_with("all-records-selected-count", &[("count", count.as_str())]);
        harness.get(Role::Label, &selected_label);

        let delete_selected = harness.app.l10n.text("all-records-delete-selected");
        harness.click(Role::Button, &delete_selected);
        harness.advance(std::time::Duration::from_millis(300));
        assert!(matches!(
            harness.app.dialog,
            crate::state::Dialog::DeleteMany
        ));
        let cancel_label = harness.app.l10n.text("common-cancel");
        harness.click(Role::Button, &cancel_label);
        harness.advance(std::time::Duration::from_millis(100));
        assert!(matches!(harness.app.dialog, crate::state::Dialog::None));
        assert!(!harness.app.all_records_checked.is_empty());

        harness.click(Role::Button, &delete_selected);
        harness.advance(std::time::Duration::from_millis(300));
        let continue_label = harness.app.l10n.text("delete-record-continue");
        harness.click(Role::Button, &continue_label);
        harness.frame();
        assert_eq!(harness.app.delete_stage, 2);
        harness.app.delete_ack = true;
        harness.app.delete_confirm = "DELETE".into();
        harness.frame();
        let next_label = harness.app.l10n.text("delete-record-next");
        harness.click(Role::Button, &next_label);
        harness.frame();
        assert_eq!(harness.app.delete_stage, 3);
        let final_label = harness.app.l10n.text("delete-record-final");
        harness.click(Role::Button, &final_label);
        harness.frame();
        assert!(matches!(harness.app.dialog, crate::state::Dialog::None));
        assert!(harness.app.all_records.is_empty());
        assert!(harness.app.all_records_checked.is_empty());
    }

    #[test]
    fn all_records_header_back_returns_without_stale_table_indices() {
        let (mut harness, _runtime) =
            demo_harness(Setup::new().size(1280.0, 720.0), Page::Inventory);
        harness.app.inventory_selected = None;
        harness.frame();
        let open_label = harness.app.l10n.text("all-records-open");
        harness.click(Role::Button, &open_label);
        harness.frame();
        assert!(harness.app.inventory_all_records);
        assert!(!harness.app.all_records.is_empty());
        let back_label = harness.app.l10n.text("all-records-back");
        harness.click(Role::Button, &back_label);
        harness.frame();
        assert!(!harness.app.inventory_all_records);
        assert!(!harness.app.inventory_records.is_empty());
    }

    #[test]
    fn worlds_join_disabled_button_carries_reason() {
        let (mut harness, _runtime) = demo_harness(Setup::new().size(1280.0, 720.0), Page::Worlds);
        let world = Record {
            id: "W-no-link".into(),
            name: "No Link World".into(),
            ..Default::default()
        };
        harness.app.worlds = Arc::new(vec![world.clone()]);
        harness.app.selected_world = Some(Arc::new(world));
        harness.app.world_preview_open = true;
        harness.app.worlds_loading = false;
        harness.app.sessions_loading = false;
        harness.frame();
        let join_label = harness.app.l10n.text("worlds-join");
        let reason = harness.app.l10n.text("worlds-join-unavailable");
        let button = harness.get(Role::Button, &join_label);
        assert_eq!(button.node.description(), Some(reason.as_str()));
    }
}
