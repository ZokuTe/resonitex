//! Task center integration for mod operations and account login/switch flows.
//!
//! Keeps task lifecycle mapping (events -> `TaskCenter` updates, cancel/retry
//! callbacks) out of `state.rs` and `views/mods.rs`; those files only call the
//! hooks below at their existing request/event points.

use semver::Version;

use super::*;
use crate::mods::{ModAction, is_operation_cancelled};
use crate::tasks::{StartTask, TaskDestination, TaskId, TaskKind, TaskProgress};

/// Active login/switch task plus the milestones still missing before the
/// account is considered synced (contacts, conversation list, account data).
#[derive(Debug, Clone)]
pub(super) struct LoginTaskState {
    task_id: TaskId,
    contacts_done: bool,
    chats_done: bool,
    storage_done: bool,
}

/// Accumulates per-artifact backend progress into monotonic operation totals.
#[derive(Debug, Default)]
pub(super) struct ModsProgressTracker {
    started: bool,
    artifact_count: usize,
    seen_index: usize,
    seen_downloaded: u64,
    seen_total: Option<u64>,
    completed_downloaded: u64,
    completed_total: Option<u64>,
    max_done: u64,
    last_total: Option<u64>,
    last_filename: String,
}

impl ModsProgressTracker {
    fn aggregate(
        &mut self,
        progress: &resonite_mod::InstallProgress,
    ) -> resonite_mod::InstallProgress {
        if !self.started || progress.artifact_count != self.artifact_count {
            self.started = true;
            self.artifact_count = progress.artifact_count;
            self.seen_index = progress.artifact_index;
            self.seen_downloaded = 0;
            self.seen_total = None;
            self.completed_downloaded = 0;
            self.completed_total = (progress.artifact_index == 0).then_some(0);
            self.max_done = 0;
            self.last_total = None;
            self.last_filename.clear();
        }
        if progress.artifact_index < self.seen_index {
            return resonite_mod::InstallProgress {
                artifact_index: self.seen_index,
                artifact_count: self.artifact_count,
                filename: self.last_filename.clone(),
                downloaded: self.max_done,
                total: self.last_total,
            };
        }
        if progress.artifact_index > self.seen_index {
            let skipped = progress.artifact_index > self.seen_index + 1;
            self.completed_downloaded = self
                .completed_downloaded
                .saturating_add(self.seen_downloaded);
            self.completed_total = match (self.completed_total, self.seen_total) {
                (Some(done), Some(total)) if !skipped => Some(done.saturating_add(total)),
                _ => None,
            };
            self.seen_index = progress.artifact_index;
            self.seen_downloaded = 0;
            self.seen_total = None;
        }
        self.seen_downloaded = self.seen_downloaded.max(progress.downloaded);
        self.seen_total = progress.total.or(self.seen_total);
        let raw_done = self
            .completed_downloaded
            .saturating_add(progress.downloaded);
        let done = self.max_done.max(raw_done);
        self.max_done = done;
        let total = match (self.completed_total, progress.total) {
            (Some(completed), Some(current)) => Some(completed.saturating_add(current).max(done)),
            _ => None,
        };
        self.last_total = total;
        self.last_filename = progress.filename.clone();
        resonite_mod::InstallProgress {
            artifact_index: self.seen_index,
            artifact_count: self.artifact_count,
            filename: progress.filename.clone(),
            downloaded: done,
            total,
        }
    }
}

impl Root {
    // ------------------------------------------------------------------ mods

    /// Starts a `TaskKind::Mods` task for an install/update/uninstall
    /// operation and registers its cancel/retry callbacks.
    pub(crate) fn start_mods_operation_task(
        &mut self,
        mod_id: &str,
        name: &str,
        action: ModAction,
        version: Option<&str>,
    ) -> TaskId {
        let snapshot = self.mods_map.get(mod_id).cloned();
        self.start_mods_operation_task_with_snapshot(mod_id, name, action, version, snapshot)
    }

    fn mods_operation_title(&self, action: ModAction, name: &str, version_text: &str) -> String {
        match action {
            ModAction::Install => self.l10n.text_with(
                "task-mods-installing",
                &[("name", name), ("version", version_text)],
            ),
            ModAction::Update => self.l10n.text_with(
                "task-mods-updating",
                &[("name", name), ("version", version_text)],
            ),
            ModAction::Uninstall => self.l10n.text_with("task-mods-removing", &[("name", name)]),
        }
    }

    fn mods_operation_failure_detail(&self, action: ModAction, name: &str, error: &str) -> String {
        let action_label = self.l10n.text(match action {
            ModAction::Install => "mods-action-install",
            ModAction::Update => "mods-action-update",
            ModAction::Uninstall => "mods-action-uninstall",
        });
        self.l10n.text_with(
            "mods-op-failed",
            &[
                ("action", action_label.as_str()),
                ("name", name),
                ("error", error),
            ],
        )
    }

    fn start_mods_operation_task_with_snapshot(
        &mut self,
        mod_id: &str,
        name: &str,
        action: ModAction,
        version: Option<&str>,
        snapshot: Option<resonite_mod::Mod>,
    ) -> TaskId {
        if let Some(previous) = self.mods_task_ids.remove(mod_id) {
            self.mark_task_cancelled(previous);
        }
        self.mods_cancelling.remove(mod_id);
        self.mods_task_progress.remove(mod_id);
        let version_text = version.unwrap_or_default();
        let title = self.mods_operation_title(action, name, version_text);
        let detail = self.l10n.text("mods-working");
        let cancellable = matches!(action, ModAction::Install | ModAction::Update);
        let task_id = self.tasks.start(
            StartTask::new(TaskKind::Mods, title)
                .detail(detail)
                .progress(TaskProgress::Indeterminate)
                .destination(TaskDestination::Mods)
                .can_cancel(cancellable)
                .can_retry(true),
        );
        self.mods_task_ids.insert(mod_id.to_owned(), task_id);
        if cancellable {
            let cancel_mod_id = mod_id.to_owned();
            self.set_task_cancel(task_id, move |root| {
                let cancelling = root.l10n.text("mods-cancelling");
                root.tasks.set_detail(task_id, cancelling);
                root.cancel_mods_operation(&cancel_mod_id);
            });
        }
        let retry_mod_id = mod_id.to_owned();
        let retry_name = name.to_owned();
        let retry_version = Version::parse(version_text).ok();
        self.set_task_retry(task_id, move |root| {
            root.retry_mods_operation_snapshot(
                snapshot,
                &retry_mod_id,
                &retry_name,
                action,
                retry_version,
            );
        });
        task_id
    }

    /// Re-runs the operation for the same mod/version from a task history
    /// retry. The snapshot captured at task start keeps this working after the
    /// user has left the Mods page and its index cache was cleared.
    pub(crate) fn retry_mods_operation_snapshot(
        &mut self,
        snapshot: Option<resonite_mod::Mod>,
        mod_id: &str,
        name: &str,
        action: ModAction,
        version: Option<Version>,
    ) {
        if self.demo {
            return;
        }
        let Some(rmod) = snapshot else {
            self.fail_mods_retry_snapshot(None, mod_id, name, action, version, "mods-not-found");
            return;
        };
        // Refresh from the index when it is loaded; otherwise use the captured
        // snapshot so retrying from another page still works.
        let rmod = self.mods_map.get(&rmod.id).cloned().unwrap_or(rmod);
        if matches!(action, ModAction::Install | ModAction::Update) && rmod.is_unrecognized() {
            self.fail_mods_retry_snapshot(
                Some(rmod),
                mod_id,
                name,
                action,
                version,
                "mods-unrecognized",
            );
            return;
        }
        let Some(base) = self.mods_effective_path().filter(|path| path.is_dir()) else {
            self.fail_mods_retry_snapshot(
                Some(rmod),
                mod_id,
                name,
                action,
                version,
                "mods-path-missing",
            );
            return;
        };
        if self.mods_operations.contains_key(&rmod.id) {
            self.fail_mods_retry_snapshot(Some(rmod), mod_id, name, action, version, "mods-busy");
            return;
        }
        let manifest = self.mods_manifest_url();
        match action {
            ModAction::Uninstall => {
                self.mods_operations
                    .insert(rmod.id.clone(), ModAction::Uninstall);
                self.mods_progress = None;
                self.start_mods_operation_task_with_snapshot(
                    &rmod.id,
                    &rmod.name,
                    ModAction::Uninstall,
                    None,
                    Some(rmod.clone()),
                );
                self.mods.uninstall(Some(base), manifest, rmod);
            }
            ModAction::Install | ModAction::Update => {
                let target = version
                    .filter(|version| rmod.versions.contains_key(version))
                    .or_else(|| rmod.latest_semver().cloned());
                let Some(target) = target else {
                    self.fail_mods_retry_snapshot(
                        Some(rmod),
                        mod_id,
                        name,
                        action,
                        None,
                        "mods-no-version",
                    );
                    return;
                };
                let target_text = target.to_string();
                self.mods_operations.insert(rmod.id.clone(), action);
                self.mods_progress = None;
                self.start_mods_operation_task_with_snapshot(
                    &rmod.id,
                    &rmod.name,
                    action,
                    Some(&target_text),
                    Some(rmod.clone()),
                );
                match action {
                    ModAction::Install => self.mods.install(Some(base), manifest, rmod, target),
                    ModAction::Update => self.mods.update(Some(base), manifest, rmod, target),
                    ModAction::Uninstall => unreachable!(),
                }
            }
        }
    }

    /// Leaves a fresh failed, retryable Mods task visible when a retry cannot
    /// start (missing folder, busy operation, invalid snapshot).
    pub(crate) fn fail_mods_retry_snapshot(
        &mut self,
        snapshot: Option<resonite_mod::Mod>,
        mod_id: &str,
        name: &str,
        action: ModAction,
        version: Option<Version>,
        error_key: &str,
    ) -> TaskId {
        let error = self.l10n.text(error_key);
        let version_text = version
            .as_ref()
            .map(ToString::to_string)
            .unwrap_or_default();
        let title = self.mods_operation_title(action, name, &version_text);
        let detail = self.mods_operation_failure_detail(action, name, &error);
        let task_id = self.tasks.start(
            StartTask::new(TaskKind::Mods, title)
                .detail(detail.clone())
                .progress(TaskProgress::Indeterminate)
                .destination(TaskDestination::Mods)
                .can_cancel(false)
                .can_retry(true),
        );
        let retry_mod_id = mod_id.to_owned();
        let retry_name = name.to_owned();
        self.set_task_retry(task_id, move |root| {
            root.retry_mods_operation_snapshot(
                snapshot,
                &retry_mod_id,
                &retry_name,
                action,
                version,
            );
        });
        let _ = self.fail_task(task_id, detail);
        task_id
    }

    /// Updates the matching mod task from a backend `ModsEvent::Progress`
    /// and returns the aggregated (monotonic across artifacts) progress.
    pub(crate) fn on_mods_task_progress(
        &mut self,
        mod_id: &str,
        progress: &resonite_mod::InstallProgress,
    ) -> resonite_mod::InstallProgress {
        let Some(&task_id) = self.mods_task_ids.get(mod_id) else {
            return progress.clone();
        };
        let progress = self
            .mods_task_progress
            .entry(mod_id.to_owned())
            .or_default()
            .aggregate(progress);
        let downloaded = format::bytes(progress.downloaded);
        let detail = match progress.total {
            Some(total) => {
                let total = format::bytes(total);
                self.l10n.text_with(
                    "mods-progress",
                    &[
                        ("filename", progress.filename.as_str()),
                        ("downloaded", downloaded.as_str()),
                        ("total", total.as_str()),
                    ],
                )
            }
            None => self.l10n.text_with(
                "mods-progress-unknown",
                &[
                    ("filename", progress.filename.as_str()),
                    ("downloaded", downloaded.as_str()),
                ],
            ),
        };
        self.tasks.set_detail(task_id, detail);
        let state = match progress.total {
            Some(total) if total > 0 => TaskProgress::Bytes {
                done: progress.downloaded,
                total,
            },
            _ => TaskProgress::Indeterminate,
        };
        self.tasks.set_progress(task_id, state);
        progress
    }

    /// Completes/fails/cancels the task for a `ModsEvent::Finished` event.
    ///
    /// The backend result is authoritative: an explicit cancellation error is
    /// `Cancelled`, any other error is `Failed`, and success is `Succeeded`
    /// even when a cancel was requested after the operation finished.
    pub(crate) fn on_mods_task_finished(
        &mut self,
        mod_id: &str,
        name: &str,
        action: ModAction,
        result: &Result<(), String>,
    ) {
        self.mods_cancelling.remove(mod_id);
        self.mods_task_progress.remove(mod_id);
        let Some(task_id) = self.mods_task_ids.remove(mod_id) else {
            return;
        };
        match result {
            Ok(()) => {
                self.finish_task(task_id);
            }
            Err(error) if is_operation_cancelled(error) => {
                self.mark_task_cancelled(task_id);
            }
            Err(error) => {
                let text = self.mods_operation_failure_detail(action, name, error);
                self.fail_task(task_id, text);
            }
        }
    }

    /// Starts a `TaskKind::Sync` task for a manifest/folder sync. Ordinary
    /// index/list loads do not call this.
    pub(crate) fn start_mods_sync_task(&mut self) -> TaskId {
        if let Some(previous) = self.mods_sync_task.take() {
            self.mark_task_cancelled(previous);
        }
        let title = self.l10n.text("task-mods-syncing");
        let detail = self.l10n.text("task-mods-detail-syncing");
        let task_id = self.tasks.start(
            StartTask::new(TaskKind::Sync, title)
                .detail(detail)
                .progress(TaskProgress::Indeterminate)
                .destination(TaskDestination::Mods)
                .can_retry(true),
        );
        self.mods_sync_task = Some(task_id);
        self.set_task_retry(task_id, |root| {
            root.retry_mods_sync();
        });
        task_id
    }

    /// Creates a fresh, visibly failed Sync task for a retry that cannot run
    /// immediately (missing path or another mods operation is busy) without
    /// disturbing the operation that is already active.
    pub(crate) fn fail_mods_sync_retry(&mut self, error: &str) -> TaskId {
        let title = self.l10n.text("task-mods-syncing");
        let detail = self.l10n.text("task-mods-detail-syncing");
        let task_id = self.tasks.start(
            StartTask::new(TaskKind::Sync, title)
                .detail(detail)
                .progress(TaskProgress::Indeterminate)
                .destination(TaskDestination::Mods)
                .can_retry(true),
        );
        self.set_task_retry(task_id, |root| {
            root.retry_mods_sync();
        });
        let text = self.l10n.text_with("mods-sync-failed", &[("error", error)]);
        self.fail_task(task_id, text);
        task_id
    }

    /// Completes or fails the manifest sync task. `error == None` means the
    /// matching `ModsEvent::Synced` succeeded.
    pub(crate) fn complete_mods_sync_task(&mut self, error: Option<&str>) {
        let Some(task_id) = self.mods_sync_task.take() else {
            return;
        };
        match error {
            None => {
                self.finish_task(task_id);
            }
            Some(error) => {
                let text = self.l10n.text_with("mods-sync-failed", &[("error", error)]);
                self.fail_task(task_id, text);
            }
        }
    }

    /// Cancels an in-flight sync task when sequence invalidation or cache
    /// clearing makes its completion event unreachable, so it cannot stick.
    pub(crate) fn cancel_orphaned_mods_sync_task(&mut self) {
        if let Some(task_id) = self.mods_sync_task.take() {
            self.mark_task_cancelled(task_id);
        }
    }

    /// Cancels every active mods/login task when the session is reset so no
    /// indeterminate spinner survives the state wipe or escapes via a late event.
    pub(crate) fn cleanup_mods_auth_tasks_on_reset(&mut self) {
        // The login/switch task must survive the account-data reset that
        // happens right after LoginOk or account switching; explicit logout
        // and back navigation already cancel/fail it before reset_data.
        self.cancel_orphaned_mods_sync_task();
        let ids: Vec<_> = self.mods_task_ids.drain().map(|(_, id)| id).collect();
        self.mods_task_progress.clear();
        for id in ids {
            if self.tasks.active().iter().any(|item| item.id == id) {
                let _ = self.mark_task_cancelled(id);
            }
        }
    }

    /// Invalidates an in-flight folder sync before a reload or reset so its
    /// ignored completion cannot leave the task running or block future syncs.
    pub(crate) fn supersede_mods_sync(&mut self, requeue: bool) {
        if self.mods_syncing || self.mods_sync_task.is_some() {
            self.mods_syncing = false;
            self.mods_sync_seq = self.mods_sync_seq.wrapping_add(1);
            if requeue {
                self.mods_folder_dirty = true;
            }
        }
        self.cancel_orphaned_mods_sync_task();
    }

    // ------------------------------------------------------- login / account

    fn begin_login_task(&mut self, title: String) -> TaskId {
        self.cancel_login_task();
        let detail = self.l10n.text("login-submitting");
        let task_id = self.tasks.start(
            StartTask::new(TaskKind::Login, title)
                .detail(detail)
                .progress(TaskProgress::Indeterminate),
        );
        self.login_task = Some(LoginTaskState {
            task_id,
            contacts_done: false,
            chats_done: false,
            storage_done: false,
        });
        task_id
    }

    /// Starts the task for a credential login form submission.
    pub(crate) fn start_sign_in_task(&mut self, username: &str) -> TaskId {
        let name = username.trim();
        let title = if name.is_empty() {
            self.l10n.text("task-login-signing-in")
        } else {
            self.l10n
                .text_with("task-login-signing-in-as", &[("name", name)])
        };
        self.begin_login_task(title)
    }

    /// Starts the task for resuming a saved account from the login screen.
    pub(crate) fn start_continue_saved_account_task(&mut self, username: &str) -> TaskId {
        self.start_sign_in_task(username)
    }

    /// Starts the task for switching accounts from the main screen.
    pub(crate) fn start_switch_account_task(&mut self) -> TaskId {
        let title = self.l10n.text("task-login-switching");
        self.begin_login_task(title)
    }

    /// Marks an active login/switch task cancelled (backing out or logout)
    /// without touching task history of earlier attempts.
    pub(crate) fn cancel_login_task(&mut self) {
        if let Some(state) = self.login_task.take() {
            self.mark_task_cancelled(state.task_id);
        }
    }

    /// Fails the active login/switch task with localized/error text.
    pub(crate) fn fail_login_task(&mut self, error: impl Into<String>) {
        if let Some(state) = self.login_task.take() {
            self.fail_task(state.task_id, error);
        }
    }

    fn update_login_task_phase(&mut self) {
        let Some(state) = self.login_task.as_ref() else {
            return;
        };
        let key = if !state.contacts_done {
            "task-login-phase-contacts"
        } else if !state.chats_done {
            "task-login-phase-chats"
        } else {
            "task-login-phase-storage"
        };
        let detail = self.l10n.text(key);
        let task_id = state.task_id;
        self.tasks.set_detail(task_id, detail);
    }

    fn finish_login_task_if_complete(&mut self) {
        let complete = self
            .login_task
            .as_ref()
            .is_some_and(|state| state.contacts_done && state.chats_done && state.storage_done);
        if complete && let Some(state) = self.login_task.take() {
            self.finish_task(state.task_id);
        }
    }

    /// `LoginOk` arrived: authentication succeeded, contacts are next.
    pub(crate) fn on_login_ok_task(&mut self) {
        self.update_login_task_phase();
    }

    /// The authenticated profile (`Me`) arrived (also the first event after
    /// resuming an account, where no `LoginOk` is emitted).
    pub(crate) fn on_login_me_task(&mut self) {
        self.update_login_task_phase();
    }

    /// Contact list finished loading for the login/switch session.
    pub(crate) fn on_login_contacts_done_task(&mut self) {
        if let Some(state) = self.login_task.as_mut() {
            state.contacts_done = true;
        }
        self.update_login_task_phase();
        self.finish_login_task_if_complete();
    }

    /// Initial conversation list (recent messages with empty peer id) loaded.
    pub(crate) fn on_login_threads_loaded_task(&mut self) {
        if let Some(state) = self.login_task.as_mut() {
            state.chats_done = true;
        }
        self.update_login_task_phase();
        self.finish_login_task_if_complete();
    }

    /// Account storage/data sync response arrived.
    pub(crate) fn on_login_storage_loaded_task(&mut self) {
        if let Some(state) = self.login_task.as_mut() {
            state.storage_done = true;
        }
        self.update_login_task_phase();
        self.finish_login_task_if_complete();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::{Language, Localizer};
    use crate::mods::{ModsEvent, ModsHandle};
    use crate::net::Event as NetEvent;
    use crate::tasks::TaskStatus;
    use resonite_api::Error as ApiError;
    use resonite_api::models::StorageQuota;
    use resonite_mod::{InstallProgress, LoadedMods, Mod, ModIndex, ModVersion};
    use semver::Version;

    fn runtime() -> tokio::runtime::Runtime {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
    }

    fn test_root(screen: Screen) -> (Root, tokio::runtime::Runtime) {
        let runtime = runtime();
        let handle = runtime.handle().clone();
        let (raw_tx, raw_rx) = async_channel::unbounded::<UiEvent>();
        let mods = ModsHandle::new(handle.clone(), raw_tx.clone(), true);
        let backend = Backend {
            runtime: handle,
            net: Net::offline(),
            mods,
            tx: raw_tx,
            rx: Some(raw_rx),
            prefs: Prefs::for_demo(),
            demo: true,
            wake: Arc::new(Mutex::new(None)),
            session_cache: test_session_cache(),
        };
        let mut root = Root::with_backend(backend, None, String::new(), screen);
        root.l10n = Localizer::new(Language::En);
        root.demo = false;
        (root, runtime)
    }

    fn user(id: &str, username: &str) -> User {
        serde_json::from_value(serde_json::json!({
            "id": id,
            "username": username,
        }))
        .expect("user")
    }

    fn mod_with_versions(id: &str, name: &str, installed: Option<&str>) -> Mod {
        let mut versions = std::collections::BTreeMap::new();
        for text in ["1.0.0", "2.0.0"] {
            let version = Version::parse(text).unwrap();
            versions.insert(
                version.clone(),
                ModVersion {
                    semver: version,
                    ..Default::default()
                },
            );
        }
        Mod {
            id: id.into(),
            name: name.into(),
            versions,
            installed_version: installed.map(|value| Version::parse(value).unwrap()),
            ..Default::default()
        }
    }

    fn progress(filename: &str, downloaded: u64, total: Option<u64>) -> InstallProgress {
        InstallProgress {
            artifact_index: 0,
            artifact_count: 1,
            filename: filename.into(),
            downloaded,
            total,
        }
    }

    #[test]
    fn mods_task_progress_and_finish_success() {
        let (mut root, _runtime) = test_root(Screen::Main);
        let task_id =
            root.start_mods_operation_task("mod.a", "Mod A", ModAction::Install, Some("1.2.0"));
        let item = root.tasks.active()[0].clone();
        assert_eq!(item.id, task_id);
        assert_eq!(item.kind, TaskKind::Mods);
        assert_eq!(item.destination, Some(TaskDestination::Mods));
        assert!(item.can_cancel);
        assert!(item.can_retry);
        assert_eq!(item.status, TaskStatus::Running);
        assert_eq!(
            item.title,
            root.l10n.text_with(
                "task-mods-installing",
                &[("name", "Mod A"), ("version", "1.2.0")]
            )
        );

        root.on_mods_event(ModsEvent::Progress {
            mod_id: "mod.a".into(),
            name: "Mod A".into(),
            version: "1.2.0".into(),
            progress: progress("ModA.dll", 25, Some(100)),
        });
        let item = root.tasks.get(task_id).expect("active").clone();
        assert_eq!(
            item.progress,
            TaskProgress::Bytes {
                done: 25,
                total: 100
            }
        );
        let detail = item.detail.expect("detail");
        assert!(detail.contains("ModA.dll"), "detail was {detail:?}");

        // Unknown total stays indeterminate but still names the file.
        root.on_mods_event(ModsEvent::Progress {
            mod_id: "mod.a".into(),
            name: "Mod A".into(),
            version: "1.2.0".into(),
            progress: progress("ModA.dll", 40, None),
        });
        let item = root.tasks.get(task_id).expect("active").clone();
        assert_eq!(item.progress, TaskProgress::Indeterminate);
        assert!(item.detail.unwrap().contains("ModA.dll"));

        root.on_mods_event(ModsEvent::Finished {
            mod_id: "mod.a".into(),
            name: "Mod A".into(),
            action: ModAction::Install,
            version: Some("1.2.0".into()),
            result: Ok(()),
        });
        assert!(root.tasks.active().is_empty());
        let item = root.tasks.get(task_id).expect("history");
        assert_eq!(item.status, TaskStatus::Succeeded);
        assert!(!item.can_cancel);
        assert!(!item.can_retry);
        assert!(!root.mods_task_ids.contains_key("mod.a"));
    }

    #[test]
    fn mods_task_failure_and_retry_reruns_same_operation() {
        let (mut root, _runtime) = test_root(Screen::Main);
        let dir = std::env::temp_dir().join(format!(
            "resonitex-mods-retry-test-{}-{}",
            std::process::id(),
            Utc::now().timestamp_nanos_opt().unwrap_or_default()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        root.prefs.mods_path = Some(dir.display().to_string());
        root.page = Page::Chats;
        let mut map = ModIndex::new();
        map.insert(
            "mod.a".into(),
            mod_with_versions("mod.a", "Mod A", Some("1.0.0")),
        );
        root.mods_map = map;
        root.mods_loaded = true;

        let task_id =
            root.start_mods_operation_task("mod.a", "Mod A", ModAction::Update, Some("2.0.0"));
        root.mods_operations
            .insert("mod.a".into(), ModAction::Update);
        root.on_mods_event(ModsEvent::Finished {
            mod_id: "mod.a".into(),
            name: "Mod A".into(),
            action: ModAction::Update,
            version: Some("2.0.0".into()),
            result: Err("network down".into()),
        });
        let item = root.tasks.get(task_id).expect("history").clone();
        assert_eq!(
            item.status,
            TaskStatus::Failed(root.l10n.text_with(
                "mods-op-failed",
                &[
                    ("action", root.l10n.text("mods-action-update").as_str()),
                    ("name", "Mod A"),
                    ("error", "network down"),
                ],
            ))
        );
        assert!(item.can_retry);
        assert!(root.mods_operations.is_empty());

        // Leaving the Mods page clears its index cache; the retry snapshot must
        // still let the task re-run from the drawer on another page.
        root.clear_mods_caches();
        assert!(root.mods_map.is_empty());

        assert!(root.retry_task(task_id));
        assert!(root.tasks.get(task_id).is_none());
        assert_eq!(root.tasks.active_count(), 1);
        let active = root.tasks.active()[0].clone();
        assert_eq!(active.kind, TaskKind::Mods);
        assert_eq!(
            active.title,
            root.l10n.text_with(
                "task-mods-updating",
                &[("name", "Mod A"), ("version", "2.0.0")]
            )
        );
        assert_eq!(root.mods_operations.get("mod.a"), Some(&ModAction::Update));
        assert!(root.mods_task_ids.contains_key("mod.a"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn mods_cancel_states_follow_backend_outcome_and_clear_flags() {
        let (mut root, _runtime) = test_root(Screen::Main);

        // Cancelled outcome -> task Cancelled, flags cleared, retry available.
        let task_id =
            root.start_mods_operation_task("mod.c", "Mod C", ModAction::Install, Some("1.0.0"));
        root.mods_operations
            .insert("mod.c".into(), ModAction::Install);
        assert!(root.cancel_task(task_id));
        assert!(root.mods_cancelling.contains("mod.c"));
        assert_eq!(
            root.tasks.get(task_id).map(|item| item.status.clone()),
            Some(TaskStatus::Running)
        );
        assert!(!root.tasks.get(task_id).unwrap().can_cancel);
        root.on_mods_event(ModsEvent::Finished {
            mod_id: "mod.c".into(),
            name: "Mod C".into(),
            action: ModAction::Install,
            version: Some("1.0.0".into()),
            result: Err(resonite_mod::CANCELLED_MESSAGE.into()),
        });
        assert!(root.mods_cancelling.is_empty());
        let item = root.tasks.get(task_id).expect("history");
        assert_eq!(item.status, TaskStatus::Cancelled);
        assert!(item.can_retry);

        // Cancel requested but backend fails with a real error -> Failed.
        let failed_id =
            root.start_mods_operation_task("mod.f", "Mod F", ModAction::Install, Some("1.0.0"));
        assert!(root.cancel_task(failed_id));
        root.on_mods_event(ModsEvent::Finished {
            mod_id: "mod.f".into(),
            name: "Mod F".into(),
            action: ModAction::Install,
            version: Some("1.0.0".into()),
            result: Err("disk full".into()),
        });
        assert_eq!(
            root.tasks.get(failed_id).map(|item| item.status.clone()),
            Some(TaskStatus::Failed(root.l10n.text_with(
                "mods-op-failed",
                &[
                    ("action", root.l10n.text("mods-action-install").as_str()),
                    ("name", "Mod F"),
                    ("error", "disk full"),
                ],
            )))
        );

        // Cancel requested but the operation completed -> Succeeded.
        let ok_id =
            root.start_mods_operation_task("mod.o", "Mod O", ModAction::Update, Some("2.0.0"));
        assert!(root.cancel_task(ok_id));
        root.on_mods_event(ModsEvent::Finished {
            mod_id: "mod.o".into(),
            name: "Mod O".into(),
            action: ModAction::Update,
            version: Some("2.0.0".into()),
            result: Ok(()),
        });
        assert_eq!(
            root.tasks.get(ok_id).map(|item| item.status.clone()),
            Some(TaskStatus::Succeeded)
        );

        // Uninstall cannot be cancelled but can be retried.
        let uninstall_id =
            root.start_mods_operation_task("mod.u", "Mod U", ModAction::Uninstall, None);
        let item = root.tasks.get(uninstall_id).expect("active").clone();
        assert!(!item.can_cancel);
        assert!(item.can_retry);
        assert!(!root.cancel_task(uninstall_id));
        assert_eq!(
            item.title,
            root.l10n
                .text_with("task-mods-removing", &[("name", "Mod U")])
        );
    }

    #[test]
    fn mods_sync_task_finishes_fails_and_retries() {
        let (mut root, _runtime) = test_root(Screen::Main);
        root.mods_syncing = true;
        root.mods_sync_seq = 4;
        let task_id = root.start_mods_sync_task();
        let item = root.tasks.active()[0].clone();
        assert_eq!(item.id, task_id);
        assert_eq!(item.kind, TaskKind::Sync);
        assert_eq!(item.destination, Some(TaskDestination::Mods));
        assert!(!item.can_cancel);
        assert!(item.can_retry);
        assert_eq!(item.title, root.l10n.text("task-mods-syncing"));

        // Stale sequence does not complete the task.
        root.on_mods_event(ModsEvent::Synced {
            seq: 3,
            result: Ok(LoadedMods {
                mods: ModIndex::new(),
            }),
        });
        assert_eq!(root.tasks.active_count(), 1);

        root.on_mods_event(ModsEvent::Synced {
            seq: 4,
            result: Err("offline".into()),
        });
        assert!(root.tasks.active().is_empty());
        let item = root.tasks.get(task_id).expect("history");
        assert_eq!(
            item.status,
            TaskStatus::Failed(
                root.l10n
                    .text_with("mods-sync-failed", &[("error", "offline")])
            )
        );
        assert!(item.can_retry);

        // Retry with a missing folder replaces the history item with a fresh
        // visibly failed task instead of silently consuming it.
        assert!(root.retry_task(task_id));
        assert!(!root.task_actions.contains_key(&task_id));
        assert!(root.tasks.get(task_id).is_none());
        assert!(root.tasks.active().is_empty());
        let failed = root.tasks.history().front().expect("retried task");
        assert_eq!(failed.kind, TaskKind::Sync);
        assert_eq!(
            failed.status,
            TaskStatus::Failed(root.l10n.text_with(
                "mods-sync-failed",
                &[("error", root.l10n.text("mods-path-missing").as_str())],
            ))
        );
        assert!(failed.can_retry);
        assert!(root.mods_sync_task.is_none());
    }

    #[test]
    fn mods_retry_outside_page_fails_visibly_when_folder_is_missing() {
        let (mut root, _runtime) = test_root(Screen::Main);
        let dir = std::env::temp_dir().join(format!(
            "resonitex-mods-retry-missing-{}-{}",
            std::process::id(),
            Utc::now().timestamp_nanos_opt().unwrap_or_default()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        root.prefs.mods_path = Some(dir.display().to_string());
        let mut map = ModIndex::new();
        map.insert(
            "mod.a".into(),
            mod_with_versions("mod.a", "Mod A", Some("1.0.0")),
        );
        root.mods_map = map;
        root.mods_loaded = true;
        let task_id =
            root.start_mods_operation_task("mod.a", "Mod A", ModAction::Update, Some("2.0.0"));
        root.on_mods_event(ModsEvent::Finished {
            mod_id: "mod.a".into(),
            name: "Mod A".into(),
            action: ModAction::Update,
            version: Some("2.0.0".into()),
            result: Err("network down".into()),
        });
        root.clear_mods_caches();
        let _ = std::fs::remove_dir_all(&dir);

        assert!(root.retry_task(task_id));
        assert!(root.tasks.active().is_empty());
        let failed = root
            .tasks
            .history()
            .iter()
            .find(|item| item.kind == TaskKind::Mods)
            .expect("visible failed retry task");
        assert!(matches!(failed.status, TaskStatus::Failed(_)));
        assert!(failed.can_retry);
        assert!(failed.title.contains("Mod A"));
        assert!(
            failed
                .detail
                .as_deref()
                .is_some_and(|detail| { detail.contains(&root.l10n.text("mods-path-missing")) }),
            "unexpected detail: {:?}",
            failed.detail
        );
        assert!(root.mods_operations.is_empty());
    }

    #[test]
    fn mods_uninstall_retry_outside_page_uses_snapshot() {
        let (mut root, _runtime) = test_root(Screen::Main);
        let dir = std::env::temp_dir().join(format!(
            "resonitex-mods-retry-uninstall-{}-{}",
            std::process::id(),
            Utc::now().timestamp_nanos_opt().unwrap_or_default()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        root.prefs.mods_path = Some(dir.display().to_string());
        let mut map = ModIndex::new();
        map.insert(
            "mod.u".into(),
            mod_with_versions("mod.u", "Mod U", Some("1.0.0")),
        );
        root.mods_map = map;
        root.mods_loaded = true;
        let task_id = root.start_mods_operation_task("mod.u", "Mod U", ModAction::Uninstall, None);
        root.on_mods_event(ModsEvent::Finished {
            mod_id: "mod.u".into(),
            name: "Mod U".into(),
            action: ModAction::Uninstall,
            version: None,
            result: Err("file busy".into()),
        });
        root.clear_mods_caches();
        assert!(root.tasks.get(task_id).is_some_and(|item| item.can_retry));

        assert!(root.retry_task(task_id));
        assert_eq!(
            root.mods_operations.get("mod.u"),
            Some(&ModAction::Uninstall)
        );
        assert_eq!(root.tasks.active_count(), 1);
        assert!(root.tasks.active()[0].title.contains("Mod U"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn mods_unrecognized_uninstall_retry_uses_snapshot() {
        let (mut root, _runtime) = test_root(Screen::Main);
        let dir = std::env::temp_dir().join(format!(
            "resonitex-mods-retry-unrecognized-{}-{}",
            std::process::id(),
            Utc::now().timestamp_nanos_opt().unwrap_or_default()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        root.prefs.mods_path = Some(dir.display().to_string());
        let id = "dev.gawdl3y.resolute.unrecognized.mod.a";
        let mut map = ModIndex::new();
        map.insert(
            id.into(),
            mod_with_versions(id, "Unknown Mod", Some("1.0.0")),
        );
        root.mods_map = map;
        root.mods_loaded = true;
        let task_id = root.start_mods_operation_task(id, "Unknown Mod", ModAction::Uninstall, None);
        root.on_mods_event(ModsEvent::Finished {
            mod_id: id.into(),
            name: "Unknown Mod".into(),
            action: ModAction::Uninstall,
            version: None,
            result: Err("file busy".into()),
        });
        root.clear_mods_caches();
        assert!(root.retry_task(task_id));
        assert_eq!(root.mods_operations.get(id), Some(&ModAction::Uninstall));
        assert_eq!(root.tasks.active_count(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn leaving_mods_page_cancels_in_flight_sync_and_requeues_folder_sync() {
        let (mut root, _runtime) = test_root(Screen::Main);
        root.mods_syncing = true;
        root.mods_folder_dirty = false;
        let task_id = root.start_mods_sync_task();
        root.clear_mods_caches();
        assert!(!root.mods_syncing);
        assert!(root.mods_folder_dirty);
        assert_eq!(
            root.tasks.get(task_id).map(|item| item.status.clone()),
            Some(TaskStatus::Cancelled)
        );
        assert!(root.mods_sync_task.is_none());
    }

    #[test]
    fn login_success_waits_for_contacts_threads_and_storage() {
        let (mut root, _runtime) = test_root(Screen::Login);
        root.username_input = "alice".into();
        root.password_input = "secret".into();
        root.submit_login();
        assert!(root.login_busy);
        let task_id = root.tasks.active()[0].id;
        let item = root.tasks.active()[0].clone();
        assert_eq!(item.kind, TaskKind::Login);
        assert_eq!(item.destination, None);
        assert!(!item.can_cancel);
        assert!(!item.can_retry);
        assert_eq!(
            item.title,
            root.l10n
                .text_with("task-login-signing-in-as", &[("name", "alice")])
        );
        assert_eq!(
            item.detail.as_deref(),
            Some(root.l10n.text("login-submitting").as_str())
        );

        root.on_net(NetEvent::Me(user("U-alice", "alice")));
        assert_eq!(
            root.tasks.get(task_id).unwrap().detail.as_deref(),
            Some(root.l10n.text("task-login-phase-contacts").as_str())
        );

        root.on_net(NetEvent::Contacts(Vec::new()));
        root.on_net(NetEvent::ContactsDone);
        assert_eq!(
            root.tasks.get(task_id).unwrap().detail.as_deref(),
            Some(root.l10n.text("task-login-phase-chats").as_str())
        );

        root.on_net(NetEvent::Thread {
            peer_id: String::new(),
            messages: Vec::new(),
        });
        assert_eq!(
            root.tasks.get(task_id).unwrap().detail.as_deref(),
            Some(root.l10n.text("task-login-phase-storage").as_str())
        );
        // Still active until account data sync completes.
        assert_eq!(root.tasks.active_count(), 1);

        root.on_net(NetEvent::InventoryStorage(StorageQuota {
            used_bytes: 1,
            quota_bytes: 10,
            full_quota_bytes: 10,
        }));
        assert!(root.tasks.active().is_empty());
        let item = root.tasks.get(task_id).expect("history");
        assert_eq!(item.status, TaskStatus::Succeeded);
        assert!(!item.can_cancel);
        assert!(!item.can_retry);
    }

    #[test]
    fn login_failure_and_backend_error_keep_failure_in_history() {
        let (mut root, _runtime) = test_root(Screen::Login);
        root.username_input = "alice".into();
        root.password_input = "wrong".into();
        root.submit_login();
        let task_id = root.tasks.active()[0].id;
        root.on_net(NetEvent::LoginFailed(ApiError::Network("offline".into())));
        assert!(root.tasks.active().is_empty());
        let item = root.tasks.get(task_id).expect("history");
        assert_eq!(
            item.status,
            TaskStatus::Failed(root.l10n.text("login-error-network"))
        );
        assert!(!item.can_retry);
        assert!(!root.login_busy);

        // A non-auth failure of a post-login sync step fails the task.
        root.username_input = "alice".into();
        root.password_input = "secret".into();
        root.submit_login();
        let second = root.tasks.active()[0].id;
        root.on_net(NetEvent::ThreadsFailed(ApiError::Network("offline".into())));
        assert!(root.tasks.active().is_empty());
        assert_eq!(
            root.tasks.get(second).map(|item| item.status.clone()),
            Some(TaskStatus::Failed(root.l10n.text("error-network")))
        );
    }

    #[test]
    fn switch_continue_and_cancel_lifecycle() {
        let (mut root, _runtime) = test_root(Screen::Main);
        // Account switch from the main screen.
        root.start_switch_account_task();
        let switch_id = root.tasks.active()[0].id;
        assert_eq!(
            root.tasks.active()[0].title,
            root.l10n.text("task-login-switching")
        );
        root.on_net(NetEvent::Me(user("U-bob", "bob")));
        root.on_net(NetEvent::ContactsDone);
        root.on_net(NetEvent::Thread {
            peer_id: String::new(),
            messages: Vec::new(),
        });
        assert_eq!(root.tasks.active_count(), 1);
        root.on_net(NetEvent::InventoryStorage(StorageQuota::default()));
        assert_eq!(
            root.tasks.get(switch_id).map(|item| item.status.clone()),
            Some(TaskStatus::Succeeded)
        );

        // Continue saved account from login screen.
        root.start_continue_saved_account_task("carol");
        let continue_id = root.tasks.active()[0].id;
        assert_eq!(
            root.tasks.active()[0].title,
            root.l10n
                .text_with("task-login-signing-in-as", &[("name", "carol")])
        );
        // Server-side logout/auth failure fails the active task.
        root.on_net(NetEvent::LoggedOut);
        assert!(root.tasks.active().is_empty());
        assert_eq!(
            root.tasks.get(continue_id).map(|item| item.status.clone()),
            Some(TaskStatus::Failed(
                root.l10n.text("login-error-session-expired")
            ))
        );

        // Backing out of add-account cancels an active login task.
        root.screen = Screen::Main;
        root.me_id = "U-current".into();
        root.begin_add_account();
        assert!(root.adding_account);
        assert!(root.tasks.active().is_empty());
        root.username_input = "dave".into();
        root.password_input = "secret".into();
        root.submit_login();
        let add_id = root.tasks.active()[0].id;
        root.cancel_add_account();
        assert!(!root.adding_account);
        assert!(root.tasks.active().is_empty());
        assert_eq!(
            root.tasks.get(add_id).map(|item| item.status.clone()),
            Some(TaskStatus::Cancelled)
        );

        // Explicit logout cancels an active task instead of leaving it stuck.
        root.username_input = "erin".into();
        root.password_input = "secret".into();
        root.submit_login();
        let logout_id = root.tasks.active()[0].id;
        root.logout_stored();
        assert!(root.tasks.active().is_empty());
        assert_eq!(
            root.tasks.get(logout_id).map(|item| item.status.clone()),
            Some(TaskStatus::Cancelled)
        );
    }

    #[test]
    fn startup_and_reconnect_without_login_do_not_create_tasks() {
        let (mut root, _runtime) = test_root(Screen::Main);
        root.on_net(NetEvent::Me(user("U-session", "session")));
        root.on_net(NetEvent::ContactsDone);
        root.on_net(NetEvent::Thread {
            peer_id: String::new(),
            messages: Vec::new(),
        });
        root.on_net(NetEvent::InventoryStorage(StorageQuota::default()));
        root.on_net(NetEvent::HubConnected);
        assert!(root.tasks.active().is_empty());
        assert!(root.tasks.history().is_empty());
    }

    fn start_login_task(root: &mut Root) -> TaskId {
        root.username_input = "alice".into();
        root.password_input = "secret".into();
        root.submit_login();
        root.tasks.active()[0].id
    }

    fn unique_mods_dir(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "resonitex-mods-{tag}-{}-{}",
            std::process::id(),
            Utc::now().timestamp_nanos_opt().unwrap_or_default()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn post_login_sync_failures_fail_task_instead_of_hanging() {
        // Initial profile fetch failure.
        let (mut root, _runtime) = test_root(Screen::Login);
        let me_task = start_login_task(&mut root);
        root.on_net(NetEvent::MeFailed(ApiError::Network("offline".into())));
        assert!(root.tasks.active().is_empty());
        assert_eq!(
            root.tasks.get(me_task).map(|item| item.status.clone()),
            Some(TaskStatus::Failed(root.l10n.text("error-network")))
        );

        // Storage refresh failure.
        let (mut root, _runtime) = test_root(Screen::Login);
        let storage_task = start_login_task(&mut root);
        root.on_net(NetEvent::StorageFailed(ApiError::Network("offline".into())));
        assert!(root.tasks.active().is_empty());
        assert_eq!(
            root.tasks.get(storage_task).map(|item| item.status.clone()),
            Some(TaskStatus::Failed(root.l10n.text("error-network")))
        );

        // Initial conversation list failure.
        let (mut root, _runtime) = test_root(Screen::Login);
        let threads_task = start_login_task(&mut root);
        root.on_net(NetEvent::ThreadsFailed(ApiError::Network("offline".into())));
        assert!(root.tasks.active().is_empty());
        assert_eq!(
            root.tasks.get(threads_task).map(|item| item.status.clone()),
            Some(TaskStatus::Failed(root.l10n.text("error-network")))
        );

        // Initial contacts failure.
        let (mut root, _runtime) = test_root(Screen::Login);
        let contacts_task = start_login_task(&mut root);
        root.on_net(NetEvent::ContactsFailed(ApiError::Network(
            "offline".into(),
        )));
        assert!(root.tasks.active().is_empty());
        assert_eq!(
            root.tasks
                .get(contacts_task)
                .map(|item| item.status.clone()),
            Some(TaskStatus::Failed(root.l10n.text("error-network")))
        );
    }

    #[test]
    fn unrelated_error_does_not_fail_active_login_sync() {
        let (mut root, _runtime) = test_root(Screen::Login);
        let task_id = start_login_task(&mut root);
        root.on_net(NetEvent::Error(ApiError::Network("unrelated".into())));
        assert_eq!(
            root.tasks.active_count(),
            1,
            "an unrelated generic error must not fail the active login task"
        );
        assert_eq!(
            root.tasks.get(task_id).map(|item| item.status.clone()),
            Some(TaskStatus::Running)
        );

        root.on_net(NetEvent::Me(user("U-alice", "alice")));
        root.on_net(NetEvent::ContactsDone);
        root.on_net(NetEvent::Thread {
            peer_id: String::new(),
            messages: Vec::new(),
        });
        root.on_net(NetEvent::InventoryStorage(StorageQuota::default()));
        assert_eq!(
            root.tasks.get(task_id).map(|item| item.status.clone()),
            Some(TaskStatus::Succeeded)
        );
    }

    #[test]
    fn auth_failure_during_login_sync_clears_session_and_fails_task() {
        let (mut root, _runtime) = test_root(Screen::Login);
        let task_id = start_login_task(&mut root);
        root.on_net(NetEvent::StorageFailed(ApiError::Api {
            status: 401,
            body: String::new(),
        }));
        assert!(root.tasks.active().is_empty());
        assert_eq!(
            root.tasks.get(task_id).map(|item| item.status.clone()),
            Some(TaskStatus::Failed(
                root.l10n.text("login-error-session-expired")
            ))
        );
        assert_eq!(root.screen, Screen::Login);
        assert!(!root.login_busy);
    }

    #[test]
    fn storage_failure_without_login_task_does_not_show_banner() {
        let (mut root, _runtime) = test_root(Screen::Main);
        root.banner = None;
        root.on_net(NetEvent::StorageFailed(ApiError::Network("offline".into())));
        assert!(root.tasks.active().is_empty());
        assert!(root.tasks.history().is_empty());
        assert!(
            root.banner.is_none(),
            "background storage refresh failures should not surface a banner"
        );
    }

    #[test]
    fn mods_progress_aggregates_multi_artifact_bytes_monotonically() {
        let (mut root, _runtime) = test_root(Screen::Main);
        let task_id =
            root.start_mods_operation_task("mod.m", "Mod M", ModAction::Install, Some("1.0.0"));
        let total = Some(100);
        root.on_mods_event(ModsEvent::Progress {
            mod_id: "mod.m".into(),
            name: "Mod M".into(),
            version: "1.0.0".into(),
            progress: InstallProgress {
                artifact_index: 0,
                artifact_count: 2,
                filename: "a.dll".into(),
                downloaded: 50,
                total,
            },
        });
        assert_eq!(
            root.tasks.get(task_id).unwrap().progress,
            TaskProgress::Bytes {
                done: 50,
                total: 100
            }
        );
        root.on_mods_event(ModsEvent::Progress {
            mod_id: "mod.m".into(),
            name: "Mod M".into(),
            version: "1.0.0".into(),
            progress: InstallProgress {
                artifact_index: 1,
                artifact_count: 2,
                filename: "b.dll".into(),
                downloaded: 20,
                total: Some(80),
            },
        });
        assert_eq!(
            root.tasks.get(task_id).unwrap().progress,
            TaskProgress::Bytes {
                done: 70,
                total: 180
            }
        );
        assert_eq!(root.mods_progress.as_ref().unwrap().progress.downloaded, 70);
        root.on_mods_event(ModsEvent::Progress {
            mod_id: "mod.m".into(),
            name: "Mod M".into(),
            version: "1.0.0".into(),
            progress: InstallProgress {
                artifact_index: 1,
                artifact_count: 2,
                filename: "b.dll".into(),
                downloaded: 60,
                total: Some(80),
            },
        });
        assert_eq!(
            root.tasks.get(task_id).unwrap().progress,
            TaskProgress::Bytes {
                done: 110,
                total: 180
            }
        );
        // Out-of-order stale progress must not move the bar backwards or
        // replace the displayed filename with the stale artifact's name.
        root.on_mods_event(ModsEvent::Progress {
            mod_id: "mod.m".into(),
            name: "Mod M".into(),
            version: "1.0.0".into(),
            progress: InstallProgress {
                artifact_index: 0,
                artifact_count: 2,
                filename: "a.dll".into(),
                downloaded: 10,
                total: Some(100),
            },
        });
        let item = root.tasks.get(task_id).unwrap();
        assert_eq!(
            item.progress,
            TaskProgress::Bytes {
                done: 110,
                total: 180
            }
        );
        let detail = item.detail.as_deref().unwrap_or_default();
        assert!(
            detail.contains("b.dll"),
            "detail should keep the latest artifact name: {detail:?}"
        );
        assert!(
            !detail.contains("a.dll"),
            "stale filename leaked: {detail:?}"
        );
        assert_eq!(
            root.mods_progress.as_ref().unwrap().progress.filename,
            "b.dll"
        );
    }

    #[test]
    fn concurrent_update_all_cancel_one_and_start_another_uses_per_op_tokens() {
        let (mut root, _runtime) = test_root(Screen::Main);
        root.demo = false;
        let dir = unique_mods_dir("concurrent");
        root.prefs.mods_path = Some(dir.display().to_string());
        root.mods_path_cache = None;
        let mut map = ModIndex::new();
        for (id, name) in [("mod.a", "Mod A"), ("mod.b", "Mod B"), ("mod.c", "Mod C")] {
            map.insert(id.into(), mod_with_versions(id, name, Some("1.0.0")));
        }
        root.mods_map = map;
        root.mods_loaded = true;
        root.page = Page::Mods;
        root.mods_folder_dirty = false;
        root.mods_operations.clear();
        root.mods_batch_updating = false;

        root.update_all_mods();
        let task_a = *root.mods_task_ids.get("mod.a").expect("task a");
        let task_b = *root.mods_task_ids.get("mod.b").expect("task b");
        assert_eq!(root.mods.cancel_state("mod.a"), Some(false));
        assert_eq!(root.mods.cancel_state("mod.b"), Some(false));

        assert!(root.cancel_task(task_a));
        assert!(root.mods_cancelling.contains("mod.a"));
        assert!(!root.mods_cancelling.contains("mod.b"));
        assert_eq!(root.mods.cancel_state("mod.a"), Some(true));
        assert_eq!(root.mods.cancel_state("mod.b"), Some(false));
        let item_a = root.tasks.active().iter().find(|i| i.id == task_a).unwrap();
        assert!(!item_a.can_cancel);
        let item_b = root.tasks.active().iter().find(|i| i.id == task_b).unwrap();
        assert!(item_b.can_cancel);

        // Starting another operation keeps earlier cancellation tokens intact.
        root.mods_request_install("mod.c", Some(Version::parse("2.0.0").unwrap()));
        let task_c = *root.mods_task_ids.get("mod.c").expect("task c");
        assert!(root.mods_cancelling.contains("mod.a"));
        assert!(!root.mods_cancelling.contains("mod.c"));
        assert_eq!(root.mods.cancel_state("mod.a"), Some(true));
        assert_eq!(root.mods.cancel_state("mod.b"), Some(false));
        assert_eq!(root.mods.cancel_state("mod.c"), Some(false));
        assert_eq!(root.tasks.active_count(), 3);

        // Finishing the cancelled member only clears its own state.
        root.on_mods_event(ModsEvent::Finished {
            mod_id: "mod.a".into(),
            name: "Mod A".into(),
            action: ModAction::Update,
            version: Some("2.0.0".into()),
            result: Err(resonite_mod::CANCELLED_MESSAGE.into()),
        });
        assert!(root.mods_cancelling.is_empty());
        assert_eq!(
            root.tasks.get(task_a).map(|item| item.status.clone()),
            Some(TaskStatus::Cancelled)
        );
        assert_eq!(root.tasks.active_count(), 2);
        assert_eq!(root.mods.cancel_state("mod.b"), Some(false));
        assert_eq!(root.mods.cancel_state("mod.c"), Some(false));
        let item_b = root.tasks.active().iter().find(|i| i.id == task_b).unwrap();
        assert!(item_b.can_cancel);
        let item_c = root.tasks.active().iter().find(|i| i.id == task_c).unwrap();
        assert!(item_c.can_cancel);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn reset_data_during_login_switch_keeps_login_task_until_sync_completes() {
        // LoginOk resets account data after authentication; the task must stay
        // active through contacts/threads/storage instead of being cancelled.
        let (mut root, _runtime) = test_root(Screen::Login);
        let task_id = root.start_sign_in_task("alice");
        root.reset_data();
        assert_eq!(
            root.tasks.get(task_id).map(|item| item.status.clone()),
            Some(TaskStatus::Running)
        );
        root.on_net(NetEvent::Me(user("U-alice", "alice")));
        root.on_net(NetEvent::ContactsDone);
        root.on_net(NetEvent::Thread {
            peer_id: String::new(),
            messages: Vec::new(),
        });
        assert_eq!(
            root.tasks.get(task_id).map(|item| item.status.clone()),
            Some(TaskStatus::Running)
        );
        root.on_net(NetEvent::InventoryStorage(StorageQuota::default()));
        assert_eq!(
            root.tasks.get(task_id).map(|item| item.status.clone()),
            Some(TaskStatus::Succeeded)
        );

        // Switching accounts and continuing a saved account both call
        // leave_account_data (reset_data) after starting the task.
        let (mut root, _runtime) = test_root(Screen::Main);
        let switch_id = root.start_switch_account_task();
        root.leave_account_data();
        assert_eq!(
            root.tasks.get(switch_id).map(|item| item.status.clone()),
            Some(TaskStatus::Running)
        );
        root.on_net(NetEvent::Me(user("U-bob", "bob")));
        root.on_net(NetEvent::ContactsDone);
        root.on_net(NetEvent::Thread {
            peer_id: String::new(),
            messages: Vec::new(),
        });
        root.on_net(NetEvent::InventoryStorage(StorageQuota::default()));
        assert_eq!(
            root.tasks.get(switch_id).map(|item| item.status.clone()),
            Some(TaskStatus::Succeeded)
        );

        let (mut root, _runtime) = test_root(Screen::Login);
        let continue_id = root.start_continue_saved_account_task("carol");
        root.leave_account_data();
        assert_eq!(
            root.tasks.get(continue_id).map(|item| item.status.clone()),
            Some(TaskStatus::Running)
        );
        root.on_net(NetEvent::LoggedOut);
        assert_eq!(
            root.tasks.get(continue_id).map(|item| item.status.clone()),
            Some(TaskStatus::Failed(
                root.l10n.text("login-error-session-expired")
            ))
        );
    }

    #[test]
    fn reset_data_cancels_an_in_flight_sync_task() {
        let (mut root, _runtime) = test_root(Screen::Main);
        root.demo = false;
        root.mods_syncing = true;
        root.mods_sync_seq = 7;
        let task_id = root.start_mods_sync_task();
        assert_eq!(root.tasks.active_count(), 1);

        root.reset_data();
        assert!(!root.mods_syncing);
        assert!(root.tasks.active().is_empty());
        assert_eq!(
            root.tasks.get(task_id).map(|item| item.status.clone()),
            Some(TaskStatus::Cancelled)
        );
        assert!(root.mods_sync_task.is_none());
    }

    #[test]
    fn reload_during_sync_supersedes_task_and_starts_fresh_sync() {
        let (mut root, _runtime) = test_root(Screen::Main);
        root.demo = false;
        root.page = Page::Mods;
        let dir = unique_mods_dir("reload-sync");
        root.prefs.mods_path = Some(dir.display().to_string());
        root.mods_path_cache = None;
        root.mods_loaded = true;
        root.mods_map = ModIndex::new();
        root.mods_folder_dirty = false;
        root.prefs.mods_auto_discovered = true;
        root.mods_syncing = true;
        root.mods_sync_seq = 5;
        let old_task = root.start_mods_sync_task();
        let old_seq = root.mods_sync_seq;

        root.reload_mods(false);
        assert!(!root.mods_syncing);
        assert!(root.mods_folder_dirty);
        assert!(root.mods_sync_seq > old_seq);
        assert_eq!(root.tasks.active_count(), 0);
        assert_eq!(
            root.tasks.get(old_task).map(|item| item.status.clone()),
            Some(TaskStatus::Cancelled)
        );

        let load_seq = root.mods_seq;
        root.on_mods_event(ModsEvent::Loaded {
            seq: load_seq,
            result: Ok(LoadedMods {
                mods: ModIndex::new(),
            }),
        });
        assert!(root.mods_syncing);
        assert_eq!(root.tasks.active_count(), 1);
        let new_task = root.tasks.active()[0].id;
        let new_seq = root.mods_sync_seq;
        assert_ne!(new_task, old_task);

        // Stale completion from the superseded sync must not touch the new task.
        root.on_mods_event(ModsEvent::Synced {
            seq: old_seq,
            result: Ok(LoadedMods {
                mods: ModIndex::new(),
            }),
        });
        assert!(root.mods_syncing);
        assert_eq!(root.tasks.active_count(), 1);
        assert_eq!(
            root.tasks.get(new_task).map(|item| item.status.clone()),
            Some(TaskStatus::Running)
        );

        root.on_mods_event(ModsEvent::Synced {
            seq: new_seq,
            result: Ok(LoadedMods {
                mods: ModIndex::new(),
            }),
        });
        assert!(!root.mods_syncing);
        assert_eq!(
            root.tasks.get(new_task).map(|item| item.status.clone()),
            Some(TaskStatus::Succeeded)
        );
        root.mods.stop_watching();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sync_retry_while_busy_fails_new_task_and_starts_when_pending_finishes() {
        let (mut root, _runtime) = test_root(Screen::Main);
        root.demo = false;
        root.page = Page::Mods;
        let dir = unique_mods_dir("retry-busy");
        root.prefs.mods_path = Some(dir.display().to_string());
        root.mods_path_cache = None;
        root.mods_loaded = true;
        root.mods_map = ModIndex::new();
        root.mods_folder_dirty = false;
        root.prefs.mods_auto_discovered = true;

        root.mods_syncing = true;
        root.mods_sync_seq = 3;
        let failed_task = root.start_mods_sync_task();
        root.on_mods_event(ModsEvent::Synced {
            seq: 3,
            result: Err("offline".into()),
        });
        assert_eq!(
            root.tasks.get(failed_task).map(|item| item.status.clone()),
            Some(TaskStatus::Failed(
                root.l10n
                    .text_with("mods-sync-failed", &[("error", "offline")],)
            ))
        );

        // Pretend a folder load is in flight when retry is requested.
        root.mods_loading = true;
        root.mods_seq = 9;
        assert!(root.retry_task(failed_task));
        assert!(root.tasks.get(failed_task).is_none());
        assert!(root.mods_folder_dirty);
        let retried = root
            .tasks
            .history()
            .front()
            .expect("new failed retry task")
            .clone();
        assert_ne!(retried.id, failed_task);
        assert_eq!(retried.kind, TaskKind::Sync);
        assert_eq!(
            retried.status,
            TaskStatus::Failed(root.l10n.text_with(
                "mods-sync-failed",
                &[("error", root.l10n.text("mods-busy").as_str())],
            ))
        );
        assert!(retried.can_retry);

        // The pending load finishing settles the queued dirty sync into a
        // fresh running Sync task.
        root.on_mods_event(ModsEvent::Loaded {
            seq: 9,
            result: Ok(LoadedMods {
                mods: ModIndex::new(),
            }),
        });
        assert!(root.mods_syncing);
        assert_eq!(root.tasks.active_count(), 1);
        assert_eq!(root.tasks.active()[0].kind, TaskKind::Sync);
        root.mods.stop_watching();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
