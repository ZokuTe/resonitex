//! Task center integration for mod operations and account login/switch flows.
//!
//! Keeps task lifecycle mapping (events -> `TaskCenter` updates, cancel/retry
//! callbacks) out of `state.rs` and `views/mods.rs`; those files only call the
//! hooks below at their existing request/event points.

use semver::Version;

use super::*;
use crate::mods::ModAction;
use crate::tasks::{StartTask, TaskDestination, TaskId, TaskKind, TaskProgress};

/// Active login/switch task plus the milestones still missing before the
/// account is considered synced (contacts, conversation list, account data).
#[derive(Debug, Clone)]
pub(crate) struct LoginTaskState {
    pub(crate) task_id: TaskId,
    pub(crate) contacts_done: bool,
    pub(crate) chats_done: bool,
    pub(crate) storage_done: bool,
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
        if let Some(previous) = self.mods_task_ids.remove(mod_id) {
            self.mark_task_cancelled(previous);
        }
        let version_text = version.unwrap_or_default();
        let title = match action {
            ModAction::Install => self.l10n.text_with(
                "task-mods-installing",
                &[("name", name), ("version", version_text)],
            ),
            ModAction::Update => self.l10n.text_with(
                "task-mods-updating",
                &[("name", name), ("version", version_text)],
            ),
            ModAction::Uninstall => self.l10n.text_with("task-mods-removing", &[("name", name)]),
        };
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
            self.set_task_cancel(task_id, move |root| {
                let cancelling = root.l10n.text("mods-cancelling");
                root.tasks.set_detail(task_id, cancelling);
                root.cancel_mods_operation();
            });
        }
        let retry_mod_id = mod_id.to_owned();
        let retry_version = Version::parse(version_text).ok();
        self.set_task_retry(task_id, move |root| {
            root.retry_mods_operation_task(&retry_mod_id, action, retry_version.clone());
        });
        task_id
    }

    /// Re-runs the operation for the same mod/version from a task history retry.
    pub(crate) fn retry_mods_operation_task(
        &mut self,
        mod_id: &str,
        action: ModAction,
        version: Option<Version>,
    ) {
        match action {
            ModAction::Uninstall => self.uninstall_mod(mod_id),
            ModAction::Install | ModAction::Update => self.mods_request_install(mod_id, version),
        }
    }

    /// Updates the matching mod task from a backend `ModsEvent::Progress`.
    pub(crate) fn on_mods_task_progress(
        &mut self,
        mod_id: &str,
        progress: &resonite_mod::InstallProgress,
    ) {
        let Some(&task_id) = self.mods_task_ids.get(mod_id) else {
            return;
        };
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
        let Some(task_id) = self.mods_task_ids.remove(mod_id) else {
            return;
        };
        match result {
            Ok(()) => {
                self.finish_task(task_id);
            }
            Err(error) if error == "operation cancelled" => {
                self.mark_task_cancelled(task_id);
            }
            Err(error) => {
                let action_label = self.l10n.text(match action {
                    ModAction::Install => "mods-action-install",
                    ModAction::Update => "mods-action-update",
                    ModAction::Uninstall => "mods-action-uninstall",
                });
                let text = self.l10n.text_with(
                    "mods-op-failed",
                    &[
                        ("action", action_label.as_str()),
                        ("name", name),
                        ("error", error.as_str()),
                    ],
                );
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
            root.mods_folder_dirty = true;
            root.retry_mods_sync();
        });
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
        assert!(root.mods_cancelling);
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
            result: Err("operation cancelled".into()),
        });
        assert!(!root.mods_cancelling);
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

        // Retry keeps the callback: it re-arms the dirty flag and reruns sync
        // (path missing here so no fresh sync starts, but callback is consumed
        // without leaving stale action state).
        assert!(root.retry_task(task_id));
        assert!(!root.task_actions.contains_key(&task_id));
        assert!(root.tasks.get(task_id).is_none());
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

        // A non-auth error during the post-login sync fails the task too.
        root.username_input = "alice".into();
        root.password_input = "secret".into();
        root.submit_login();
        let second = root.tasks.active()[0].id;
        root.on_net(NetEvent::Error(ApiError::Network("offline".into())));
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
}
