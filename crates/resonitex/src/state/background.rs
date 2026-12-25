//! Background/tray lifecycle integration and draft spill helpers.
//!
//! All methods here are hooks called from `state.rs` (`mod background`),
//! `views/mod.rs` (`update`/`ui`) and tests. Keeping the heavier logic in this
//! child module keeps `state.rs` additions minimal for parallel work.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use super::*;
use crate::lifecycle::{BackgroundReason, LifecycleAction, LifecycleInput, LifecycleMachine};

const DRAFTS_KEY: &str = "drafts";
const DRAFTS_MAX_BYTES: usize = crate::session_cache::PRIVATE_STATE_MAX_BYTES;

/// Runtime state owned by the background/tray lifecycle. Kept separate from
/// the pure [`LifecycleMachine`] so `Root` only gains a couple of fields.
#[derive(Default)]
pub(crate) struct BackgroundState {
    /// Set by Resonitex's own minimize button. On Wayland `is_window_minimized`
    /// can remain false, so this app-tracked flag keeps the window hidden until
    /// focus, restore, tray show or a focused frame clears it.
    pub(crate) user_minimized: bool,
    /// Last value sampled from `AppControl::is_window_minimized`.
    pub(crate) app_minimized: bool,
    /// Last pointer-down state observed in `ui()`, used to defer focus grace.
    pub(crate) pointer_down: bool,
    /// Occlusion is part of the pure state machine; CPUI 0.4.3 does not expose
    /// an occlusion query to `App::update`, so this stays false in production
    /// and can be driven by tests.
    pub(crate) occluded: bool,
    /// Whether the main window currently exists, sampled for timer wakes.
    pub(crate) window_present: bool,
    /// Allocator trim sequence and single pending timer.
    pub(crate) alloc_trim_seq: u64,
    pub(crate) alloc_trim_pending: Option<u64>,
    /// Number of accepted trim requests (used by tests to check the hook).
    pub(crate) alloc_trim_runs: u64,
    /// One-shot grace and trim timers. Old handles are aborted on re-arm,
    /// focus return, resume and quit so rapid focus toggles cannot pile up
    /// sleeping tasks.
    grace_task: Option<tokio::task::JoinHandle<()>>,
    trim_task: Option<tokio::task::JoinHandle<()>>,
    /// True once the draft blob is on disk and in-memory draft fields were
    /// cleared. A repeated empty save must not delete that spilled blob.
    drafts_spilled: bool,
    /// `ui.elapsed()` of the frame that requested custom minimize. Within that
    /// same CPUI frame's extra passes focus is still reported true; only a
    /// later focused frame (or observed focus loss/explicit show) clears
    /// `user_minimized`.
    pub(crate) minimize_frame: Option<Duration>,
    #[cfg(test)]
    pub(crate) notifications: std::sync::Arc<Mutex<Vec<RecordedNotification>>>,
}

#[cfg(test)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RecordedNotification {
    pub(crate) summary: String,
    pub(crate) body: String,
    pub(crate) peer: Option<String>,
}

#[cfg(test)]
impl BackgroundState {
    pub(crate) fn record_notification(&self, summary: String, body: String, peer: Option<String>) {
        self.notifications
            .lock()
            .unwrap()
            .push(RecordedNotification {
                summary,
                body,
                peer,
            });
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct BackgroundDrafts {
    #[serde(default)]
    composer: String,
    #[serde(default)]
    composer_peer: Option<String>,
    #[serde(default)]
    composer_drafts: BTreeMap<String, String>,
    #[serde(default)]
    note_input: String,
    #[serde(default)]
    tag_input: String,
    #[serde(default)]
    profile_tagline: String,
    #[serde(default)]
    profile_bio: String,
    #[serde(default)]
    mods_manifest_input: String,
    #[serde(default)]
    game_extra_args: String,
    #[serde(default)]
    username_input: String,
}

impl BackgroundDrafts {
    fn is_empty(&self) -> bool {
        self.composer.is_empty()
            && self.composer_drafts.is_empty()
            && self.note_input.is_empty()
            && self.tag_input.is_empty()
            && self.profile_tagline.is_empty()
            && self.profile_bio.is_empty()
            && self.mods_manifest_input.is_empty()
            && self.game_extra_args.is_empty()
            && self.username_input.is_empty()
    }
}

impl Root {
    // ---- lifecycle input/effects -------------------------------------------

    /// Whether the app is currently in the background/suspended state.
    pub(crate) fn is_backgrounded(&self) -> bool {
        self.lifecycle.is_background() || self.window_hidden
    }

    /// Builds a lifecycle input from sampled visibility/focus/minimized state.
    /// `dialog_open` includes modal app dialogs and the native file dialog;
    /// secrets and other fields never influence lifecycle decisions.
    pub(crate) fn lifecycle_input(
        &self,
        has_window: bool,
        showing: bool,
        focused: bool,
        app_minimized: bool,
    ) -> LifecycleInput {
        LifecycleInput {
            has_window,
            showing,
            focused,
            minimized: app_minimized || self.background.user_minimized,
            occluded: self.background.occluded,
            dialog_open: self.modal_dialog_open(),
            pointer_down: self.background.pointer_down,
        }
    }

    fn modal_dialog_open(&self) -> bool {
        self.file_dialog_active.is_some() || !matches!(self.dialog, Dialog::None)
    }

    /// Rebuilds an input for timer wakes without an `AppControl`, from the
    /// state most recently sampled by `update`/`ui`.
    fn lifecycle_input_from_sampled(&self) -> LifecycleInput {
        let has_window = self.background.window_present;
        let minimized = self.background.app_minimized || self.background.user_minimized;
        let showing = has_window && !minimized && !self.background.occluded;
        let focused = self.window_active
            && !minimized
            && !self.background.occluded
            && !self.lifecycle.is_background();
        self.lifecycle_input(has_window, showing, focused, self.background.app_minimized)
    }

    /// Applies side effects of one lifecycle step. Entering background always
    /// flushes/saves/suspends and marks the window hidden before events drain.
    pub(crate) fn apply_lifecycle_action(&mut self, action: LifecycleAction) {
        if let Some((seq, deadline)) = action.arm_grace {
            self.flush_game_options();
            self.window_active = false;
            self.spawn_lifecycle_wake(seq, deadline);
        } else if !self.lifecycle.is_grace() {
            // Focus returned, background was entered, or shutdown cancelled
            // the timer: abort the old sleep so it does not linger.
            self.cancel_grace_timer();
        }
        if action.leave {
            self.leave_background_effects();
        }
        if let Some(reason) = action.enter {
            self.enter_background_effects(reason);
        }
    }

    fn enter_background_effects(&mut self, _reason: BackgroundReason) {
        self.flush_game_options();
        self.save_background_drafts();
        self.window_active = false;
        self.window_hidden = true;
        // `suspend_session` clears every page cache, media caches, audio/voice,
        // RTF caches and stops the mods watcher via `clear_mods_caches`.
        self.suspend_session();
        self.schedule_alloc_trim();
    }

    fn leave_background_effects(&mut self) {
        self.cancel_alloc_trim();
        self.background.user_minimized = false;
        self.background.app_minimized = false;
        self.background.minimize_frame = None;
        self.window_hidden = false;
        self.restore_background_drafts();
        self.resume_session();
    }

    /// Forces a background transition (custom minimize / close-to-tray).
    /// Returns true when this call actually entered the background.
    pub(crate) fn enter_background_now(&mut self, reason: BackgroundReason) -> bool {
        let action = self.lifecycle.force_background(reason);
        if let Some(reason) = action.enter {
            self.enter_background_effects(reason);
            true
        } else {
            false
        }
    }

    /// Prepares an explicit show/focus/reopen request before the next step:
    /// clears app-tracked minimize flags, unhides and asks the machine to
    /// leave background even if focus has not arrived yet (Wayland tray show).
    pub(crate) fn begin_show_request(&mut self) {
        self.background.user_minimized = false;
        self.background.app_minimized = false;
        self.background.minimize_frame = None;
        self.window_hidden = false;
        self.lifecycle.request_show();
    }

    /// Clears the app-tracked minimize flag and unhides for an explicit show
    /// request when the lifecycle is already active (e.g. notification click
    /// handled in a drain).
    pub(crate) fn clear_minimize_and_unhide(&mut self) {
        self.background.user_minimized = false;
        self.background.app_minimized = false;
        self.background.minimize_frame = None;
        self.window_hidden = false;
    }

    // ---- timers -----------------------------------------------------------

    fn spawn_lifecycle_wake(&mut self, seq: u64, deadline: Instant) {
        self.cancel_grace_timer();
        let delay = deadline.saturating_duration_since(Instant::now());
        let tx = self.ui_tx.clone();
        let runtime = self.runtime.clone();
        let task = runtime.spawn(async move {
            tokio::time::sleep(delay).await;
            let _ = tx.send(UiEvent::LifecycleWake { seq }).await;
        });
        self.background.grace_task = Some(task);
    }

    fn cancel_grace_timer(&mut self) {
        if let Some(task) = self.background.grace_task.take() {
            task.abort();
        }
    }

    /// Handles a grace timer event. Stale sequences are ignored inside the
    /// state machine; a valid wake may background the app or re-arm grace when
    /// a modal dialog/pointer is active.
    pub(crate) fn handle_lifecycle_wake(&mut self, seq: u64) {
        self.handle_lifecycle_wake_at(seq, Instant::now());
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn handle_lifecycle_wake_at(&mut self, seq: u64, now: Instant) {
        let input = self.lifecycle_input_from_sampled();
        let action = self.lifecycle.on_grace_timer(seq, input, now);
        self.apply_lifecycle_action(action);
    }

    /// Schedules the single delayed allocator trim for the current background
    /// session. Repeated background entries while one is pending coalesce.
    pub(crate) fn schedule_alloc_trim(&mut self) {
        if !self.lifecycle.is_background() || self.background.alloc_trim_pending.is_some() {
            return;
        }
        self.background.alloc_trim_seq = self.background.alloc_trim_seq.wrapping_add(1);
        let seq = self.background.alloc_trim_seq;
        self.background.alloc_trim_pending = Some(seq);
        let tx = self.ui_tx.clone();
        let runtime = self.runtime.clone();
        let task = runtime.spawn(async move {
            tokio::time::sleep(crate::lifecycle::ALLOC_TRIM_DELAY).await;
            let _ = tx.send(UiEvent::AllocTrim { seq }).await;
        });
        self.background.trim_task = Some(task);
    }

    fn cancel_alloc_trim(&mut self) {
        if let Some(task) = self.background.trim_task.take() {
            task.abort();
        }
        self.background.alloc_trim_seq = self.background.alloc_trim_seq.wrapping_add(1);
        self.background.alloc_trim_pending = None;
    }

    /// Handles `UiEvent::AllocTrim`: only runs while still backgrounded with
    /// the matching pending sequence; resume/quit invalidates the sequence.
    pub(crate) fn handle_alloc_trim(&mut self, seq: u64) {
        if !self.lifecycle.is_background() || self.background.alloc_trim_pending != Some(seq) {
            return;
        }
        self.background.alloc_trim_pending = None;
        if let Some(task) = self.background.trim_task.take() {
            task.abort();
        }
        self.background.alloc_trim_runs = self.background.alloc_trim_runs.wrapping_add(1);
        let runtime = self.runtime.clone();
        runtime.spawn_blocking(crate::memory::trim_allocator);
    }

    // ---- notification click / tray show -----------------------------------

    /// Called at the start of `UiEvent::NotificationClicked`. Leaves grace or
    /// background immediately (the update afterwards asks CPUI to focus/open
    /// the window), cancels pending timers and returns true when drafts may
    /// have been spilled and need restoring.
    pub(crate) fn prepare_notification_click(&mut self) -> bool {
        let was_inactive = self.lifecycle.force_active();
        self.background.user_minimized = false;
        self.background.app_minimized = false;
        self.background.minimize_frame = None;
        self.window_hidden = false;
        self.cancel_alloc_trim();
        was_inactive
    }

    /// Final part of a background notification click: restore spilled drafts,
    /// load the selected chat's draft and reload the current page.
    pub(crate) fn finish_notification_click(&mut self, peer_id: &str) {
        self.restore_background_drafts();
        if self.composer.is_empty()
            && let Some(draft) = self.composer_drafts.get(peer_id).cloned()
        {
            self.composer = draft;
        }
        self.resume_session();
    }

    // ---- drafts spill -----------------------------------------------------

    fn background_drafts_snapshot(&self) -> BackgroundDrafts {
        let mut drafts = BackgroundDrafts {
            composer: self.composer.clone(),
            composer_peer: if self.composer.is_empty() {
                None
            } else {
                self.selected_peer.clone()
            },
            note_input: self.note_input.clone(),
            tag_input: self.tag_input.clone(),
            profile_tagline: self.profile_tagline.clone(),
            profile_bio: self.profile_bio.clone(),
            mods_manifest_input: self.mods_manifest_input.clone(),
            game_extra_args: self.game_extra_args.clone(),
            username_input: self.username_input.clone(),
            ..BackgroundDrafts::default()
        };
        for (peer, text) in &self.composer_drafts {
            if !text.is_empty() {
                drafts.composer_drafts.insert(peer.clone(), text.clone());
            }
        }
        drafts
    }

    fn clear_draft_fields(&mut self) {
        self.composer = String::new();
        self.composer_drafts = HashMap::new();
        self.note_input = String::new();
        self.tag_input = String::new();
        self.profile_tagline = String::new();
        self.profile_bio = String::new();
        self.mods_manifest_input = String::new();
        self.game_extra_args = String::new();
        self.username_input = String::new();
    }

    /// Spills unsaved drafts to the session temp cache (private state) before
    /// `suspend_session` clears heavy state. Passwords/TOTP/secrets are never
    /// included. On write failure all fields stay in memory untouched.
    /// Returns true when the drafts are safely stored or already spilled.
    pub(crate) fn save_background_drafts(&mut self) -> bool {
        let snapshot = self.background_drafts_snapshot();
        if snapshot.is_empty() {
            // A repeated save after a successful spill must not delete the
            // saved blob; only remove a stale blob when nothing was spilled.
            if !self.background.drafts_spilled {
                self.session_cache.remove_private_state(DRAFTS_KEY);
            }
            return true;
        }
        let Ok(bytes) = serde_json::to_vec(&snapshot) else {
            tracing::warn!("could not serialize background drafts");
            return false;
        };
        if bytes.len() > DRAFTS_MAX_BYTES {
            tracing::warn!(
                bytes = bytes.len(),
                "background drafts exceed the private state limit; keeping in memory"
            );
            return false;
        }
        if self
            .session_cache
            .write_private_state(DRAFTS_KEY, &bytes)
            .is_none()
        {
            tracing::warn!("could not write background drafts to the session cache");
            return false;
        }
        self.clear_draft_fields();
        self.background.drafts_spilled = true;
        true
    }

    /// Restores spilled drafts and deletes the private state file. Fields that
    /// already contain non-empty values (edited or updated meanwhile) are not
    /// overwritten; missing composer draft entries are merged.
    pub(crate) fn restore_background_drafts(&mut self) -> bool {
        let Some(bytes) = self.session_cache.read_private_state(DRAFTS_KEY) else {
            self.background.drafts_spilled = false;
            return false;
        };
        self.session_cache.remove_private_state(DRAFTS_KEY);
        self.background.drafts_spilled = false;
        let Ok(saved) = serde_json::from_slice::<BackgroundDrafts>(&bytes) else {
            tracing::warn!("background drafts were unreadable and dropped");
            return false;
        };
        let mut applied = false;

        for (peer, text) in saved.composer_drafts {
            if text.is_empty() {
                continue;
            }
            let keep_current = self
                .composer_drafts
                .get(&peer)
                .is_some_and(|existing| !existing.is_empty());
            if !keep_current {
                self.composer_drafts.insert(peer, text);
                applied = true;
            }
        }

        if !saved.composer.is_empty() {
            let same_peer = matches!(
                (&saved.composer_peer, &self.selected_peer),
                (Some(saved_peer), Some(current)) if saved_peer == current
            );
            if same_peer {
                if self.composer.is_empty() {
                    self.composer = saved.composer;
                    applied = true;
                }
            } else if let Some(saved_peer) = &saved.composer_peer {
                let keep_current = self
                    .composer_drafts
                    .get(saved_peer)
                    .is_some_and(|existing| !existing.is_empty());
                if !keep_current {
                    self.composer_drafts
                        .insert(saved_peer.clone(), saved.composer);
                    applied = true;
                }
            } else if self.composer.is_empty() {
                self.composer = saved.composer;
                applied = true;
            }
        }

        fn restore_field(target: &mut String, saved: String) -> bool {
            if target.is_empty() && !saved.is_empty() {
                *target = saved;
                true
            } else {
                false
            }
        }

        applied |= restore_field(&mut self.note_input, saved.note_input);
        applied |= restore_field(&mut self.tag_input, saved.tag_input);
        applied |= restore_field(&mut self.profile_tagline, saved.profile_tagline);
        applied |= restore_field(&mut self.profile_bio, saved.profile_bio);
        applied |= restore_field(&mut self.mods_manifest_input, saved.mods_manifest_input);
        applied |= restore_field(&mut self.game_extra_args, saved.game_extra_args);
        applied |= restore_field(&mut self.username_input, saved.username_input);
        applied
    }

    /// Clears drafts on account reset/logout. Global config inputs are reset
    /// from persisted prefs instead of being left blank after a spill.
    pub(crate) fn reset_background_drafts_state(&mut self) {
        self.session_cache.remove_private_state(DRAFTS_KEY);
        self.background.drafts_spilled = false;
        self.composer = String::new();
        self.composer_drafts = HashMap::new();
        self.note_input = String::new();
        self.tag_input = String::new();
        self.profile_tagline = String::new();
        self.profile_bio = String::new();
        self.mods_manifest_input = self.prefs.mods_manifest_url.clone().unwrap_or_default();
        self.game_extra_args = self.prefs.game_launch.extra.clone();
        self.username_input = self.prefs.last_username.clone();
    }

    fn clear_background_drafts_for_quit(&mut self) {
        self.session_cache.remove_private_state(DRAFTS_KEY);
        self.background.drafts_spilled = false;
        self.clear_draft_fields();
    }

    /// Full cleanup for Tray Quit and non-tray last-window quit: flush pending
    /// game options, discard drafts, stop audio/voice/RTF/mods, clear the
    /// session temp cache and invalidate pending timers before quitting.
    pub(crate) fn cleanup_on_quit(&mut self) {
        self.lifecycle.shutdown();
        self.cancel_grace_timer();
        self.cancel_alloc_trim();
        self.flush_game_options();
        self.clear_background_drafts_for_quit();
        self.stop_audio_playback();
        self.stop_voice_recording();
        self.evict_media_caches();
        crate::ui::rtf::clear_caches();
        self.mods.stop_watching();
        self.mods.invalidate_pending();
        self.session_cache.clear();
        self.window_active = false;
    }

    #[allow(dead_code)]
    pub(crate) fn lifecycle_machine(&self) -> &LifecycleMachine {
        &self.lifecycle
    }
}
