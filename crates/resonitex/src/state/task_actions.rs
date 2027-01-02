//! Root integration for the unified task center.
//!
//! Keeps task state transitions and the per-task action callbacks used by task
//! drawer buttons together, away from the main `state.rs` file.
//!
//! `Root::tasks` is private to the `state` module. Integrations living in child
//! modules of `state` may still drive simple task-model updates through
//! `self.tasks` (`start`, `update`, `set_progress`, `set_detail`), but terminal
//! transitions, retries, dismissal and history clearing must go through the
//! `Root` wrappers below (`finish_task`, `fail_task`, `mark_task_cancelled`,
//! `retry_task`, `cancel_task`, `dismiss_task`, `clear_task_history`) so action
//! callbacks are taken/pruned and cannot leak. Views and other modules outside
//! `state` get read-only access through `Root::tasks()`.

use super::*;
use crate::tasks::{TaskId, TaskStatus};

impl Root {
    pub(crate) fn set_task_cancel(&mut self, id: TaskId, action: impl FnOnce(&mut Root) + 'static) {
        self.task_actions.entry(id).or_default().cancel = Some(Box::new(action));
    }

    pub(crate) fn set_task_retry(&mut self, id: TaskId, action: impl FnOnce(&mut Root) + 'static) {
        self.task_actions.entry(id).or_default().retry = Some(Box::new(action));
    }

    pub(crate) fn cancel_task(&mut self, id: TaskId) -> bool {
        let Some(item) = self.tasks.active().iter().find(|item| item.id == id) else {
            return false;
        };
        if !item.can_cancel {
            return false;
        }
        let Some(callback) = self
            .task_actions
            .get_mut(&id)
            .and_then(|actions| actions.cancel.take())
        else {
            return false;
        };
        let entry_kept = self
            .task_actions
            .get(&id)
            .is_some_and(|actions| actions.cancel.is_some() || actions.retry.is_some());
        if !entry_kept {
            self.task_actions.remove(&id);
        }
        self.tasks.update(id, |item| item.can_cancel = false);
        callback(self);
        true
    }

    pub(crate) fn retry_task(&mut self, id: TaskId) -> bool {
        let eligible = self.tasks.history().iter().any(|item| {
            item.id == id
                && item.can_retry
                && matches!(&item.status, TaskStatus::Failed(_) | TaskStatus::Cancelled)
        });
        if !eligible {
            return false;
        }
        let Some(callback) = self
            .task_actions
            .get_mut(&id)
            .and_then(|actions| actions.retry.take())
        else {
            return false;
        };
        self.tasks.remove_history(id);
        self.task_actions.remove(&id);
        callback(self);
        true
    }

    pub(crate) fn dismiss_task(&mut self, id: TaskId) -> bool {
        if !self.tasks.remove_history(id) {
            return false;
        }
        self.task_actions.remove(&id);
        true
    }

    pub(crate) fn clear_task_history(&mut self) {
        self.tasks.clear_history();
        self.prune_task_actions();
    }

    /// On logout/account switch, keep finished entries visible in history but
    /// drop every retry action so stale uploads/downloads from the previous
    /// session cannot be re-run with old credentials or captured bytes.
    pub(crate) fn disable_task_retries(&mut self) {
        let ids: Vec<_> = self
            .tasks
            .active()
            .iter()
            .chain(self.tasks.history().iter())
            .map(|item| item.id)
            .collect();
        for id in ids {
            self.tasks.update(id, |item| item.can_retry = false);
        }
        for actions in self.task_actions.values_mut() {
            actions.retry = None;
        }
        self.prune_task_actions();
    }

    #[cfg(test)]
    pub(crate) fn start_task_for_test(&mut self, task: crate::tasks::StartTask) -> TaskId {
        self.tasks.start(task)
    }

    fn prune_task_actions(&mut self) {
        let tasks = &self.tasks;
        self.task_actions.retain(|id, actions| {
            if let Some(item) = tasks.active().iter().find(|item| item.id == *id) {
                if !item.can_cancel {
                    actions.cancel = None;
                }
                // Active retry callbacks stay registered while the task is
                // retryable, so starting one early survives other transitions.
                if !item.can_retry {
                    actions.retry = None;
                }
            } else if let Some(item) = tasks.history().iter().find(|item| item.id == *id) {
                actions.cancel = None;
                let retry_eligible = item.can_retry
                    && matches!(&item.status, TaskStatus::Failed(_) | TaskStatus::Cancelled);
                if !retry_eligible {
                    actions.retry = None;
                }
            } else {
                actions.cancel = None;
                actions.retry = None;
            }
            actions.cancel.is_some() || actions.retry.is_some()
        });
    }

    pub(crate) fn finish_task(&mut self, id: TaskId) -> bool {
        let changed = self.tasks.finish(id);
        self.prune_task_actions();
        changed
    }

    pub(crate) fn fail_task(&mut self, id: TaskId, error: impl Into<String>) -> bool {
        let changed = self.tasks.fail(id, error);
        self.prune_task_actions();
        changed
    }

    pub(crate) fn mark_task_cancelled(&mut self, id: TaskId) -> bool {
        let changed = self.tasks.cancel(id);
        self.prune_task_actions();
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tasks::{HISTORY_LIMIT, StartTask, TaskKind, TaskProgress, TaskStatus};

    fn runtime() -> tokio::runtime::Runtime {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .unwrap()
    }

    fn test_root() -> (Root, tokio::runtime::Runtime) {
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
        (Root::demo(backend), runtime)
    }

    #[test]
    fn cancel_task_requires_active_cancelable_item_and_takes_callback() {
        let (mut root, _runtime) = test_root();
        let id = root
            .tasks
            .start(StartTask::new(TaskKind::Download, "Download").can_cancel(true));
        let marker = Arc::new(Mutex::new(Vec::<&'static str>::new()));
        let marker_clone = marker.clone();
        root.set_task_cancel(id, move |root| {
            marker_clone.lock().unwrap().push("cancelled");
            root.tasks.set_detail(id, "cancel requested");
        });
        assert!(root.cancel_task(id));
        assert_eq!(*marker.lock().unwrap(), vec!["cancelled"]);
        assert_eq!(
            root.tasks.active()[0].detail.as_deref(),
            Some("cancel requested")
        );
        assert!(!root.tasks.active()[0].can_cancel);
        assert!(!root.task_actions.contains_key(&id));
        // Second cancel does nothing: no longer cancelable.
        assert!(!root.cancel_task(id));
        assert_eq!(marker.lock().unwrap().len(), 1);

        // Missing can_cancel means no callback and no state change.
        let locked = root.tasks.start(StartTask::new(TaskKind::Move, "Move"));
        assert!(!root.cancel_task(locked));

        // History items cannot be cancelled.
        root.finish_task(id);
        assert!(!root.cancel_task(id));
    }

    #[test]
    fn cancel_task_without_callback_leaves_can_cancel_unchanged() {
        let (mut root, _runtime) = test_root();
        let id = root
            .tasks
            .start(StartTask::new(TaskKind::Download, "No callback").can_cancel(true));
        assert!(!root.cancel_task(id));
        let item = root.tasks.get(id).expect("still active");
        assert!(item.can_cancel);
        assert_eq!(item.status, TaskStatus::Running);
        assert!(!root.task_actions.contains_key(&id));
    }

    #[test]
    fn retry_task_requires_history_retryable_item_and_callback() {
        let (mut root, _runtime) = test_root();
        let no_callback = root
            .tasks
            .start(StartTask::new(TaskKind::Sync, "Sync").can_retry(true));
        root.fail_task(no_callback, "boom");
        assert!(!root.retry_task(no_callback));
        assert_eq!(root.tasks.history().len(), 1);

        let no_retry = root.tasks.start(StartTask::new(TaskKind::Sync, "No retry"));
        root.fail_task(no_retry, "boom");
        let called = Arc::new(Mutex::new(0usize));
        let called_clone = called.clone();
        root.set_task_retry(no_retry, move |_| {
            *called_clone.lock().unwrap() += 1;
        });
        assert!(!root.retry_task(no_retry));
        assert_eq!(*called.lock().unwrap(), 0);
        assert_eq!(root.tasks.history().len(), 2);

        let retryable = root
            .tasks
            .start(StartTask::new(TaskKind::Download, "Download").can_retry(true));
        root.fail_task(retryable, "network");
        let called_clone = called.clone();
        root.set_task_retry(retryable, move |root| {
            *called_clone.lock().unwrap() += 1;
            root.tasks
                .start(StartTask::new(TaskKind::Download, "Download again"));
        });
        assert!(root.retry_task(retryable));
        assert_eq!(*called.lock().unwrap(), 1);
        assert_eq!(root.tasks.history().len(), 2);
        assert!(root.tasks.history().iter().all(|item| item.id != retryable));
        assert!(!root.task_actions.contains_key(&retryable));
        // Retry started a fresh active task.
        assert_eq!(root.tasks.active_count(), 1);
        // Retrying again fails: history item is gone.
        assert!(!root.retry_task(retryable));

        // Cancelled history items are retryable when flagged.
        let cancelled = root
            .tasks
            .start(StartTask::new(TaskKind::Sync, "Cancelled").can_retry(true));
        root.set_task_retry(cancelled, {
            let called_clone = called.clone();
            move |_| *called_clone.lock().unwrap() += 1
        });
        assert!(root.mark_task_cancelled(cancelled));
        assert!(root.retry_task(cancelled));
        assert_eq!(*called.lock().unwrap(), 2);
        assert!(root.tasks.get(cancelled).is_none());
    }

    #[test]
    fn retry_task_rejects_succeeded_item_even_if_marked_retryable() {
        let (mut root, _runtime) = test_root();
        let id = root
            .tasks
            .start(StartTask::new(TaskKind::Sync, "Done").can_retry(true));
        assert!(root.finish_task(id));
        // Succeeded clears can_retry; force it back to prove status gates retry.
        assert!(root.tasks.update(id, |item| item.can_retry = true));
        let called = Arc::new(Mutex::new(0usize));
        let called_clone = called.clone();
        root.set_task_retry(id, move |_| {
            *called_clone.lock().unwrap() += 1;
        });
        assert!(!root.retry_task(id));
        assert_eq!(*called.lock().unwrap(), 0);
        assert_eq!(root.tasks.history().len(), 1);
        assert_eq!(
            root.tasks.get(id).map(|item| item.status.clone()),
            Some(TaskStatus::Succeeded)
        );
    }

    #[test]
    fn dismiss_and_clear_history_keep_active_actions() {
        let (mut root, _runtime) = test_root();
        let active = root
            .tasks
            .start(StartTask::new(TaskKind::Download, "Active").can_cancel(true));
        root.set_task_cancel(active, |_| {});
        let a = root
            .tasks
            .start(StartTask::new(TaskKind::Mods, "A").can_retry(true));
        let b = root
            .tasks
            .start(StartTask::new(TaskKind::Mods, "B").can_retry(true));
        root.set_task_retry(a, |_| {});
        root.set_task_retry(b, |_| {});
        root.fail_task(a, "bad");
        root.fail_task(b, "bad");

        assert!(root.dismiss_task(b));
        assert!(!root.dismiss_task(b));
        assert!(!root.task_actions.contains_key(&b));
        assert!(root.task_actions.contains_key(&a));
        assert!(root.task_actions.contains_key(&active));
        assert_eq!(root.tasks.history().len(), 1);

        root.clear_task_history();
        assert!(root.tasks.history().is_empty());
        assert!(!root.task_actions.contains_key(&a));
        assert!(root.task_actions.contains_key(&active));
    }

    #[test]
    fn transitions_drop_cancel_callbacks_and_prune_retries() {
        let (mut root, _runtime) = test_root();

        // Succeeded clears can_retry and drops both callbacks.
        let succeeded = root.tasks.start(
            StartTask::new(TaskKind::Download, "Succeeded")
                .can_cancel(true)
                .can_retry(true),
        );
        root.set_task_cancel(succeeded, |_| {});
        root.set_task_retry(succeeded, |_| {});
        assert!(root.finish_task(succeeded));
        assert_eq!(
            root.tasks.get(succeeded).map(|item| item.status.clone()),
            Some(TaskStatus::Succeeded)
        );
        assert!(!root.task_actions.contains_key(&succeeded));

        // Failed/Cancelled keep the retry callback only when still eligible.
        let failed_retry = root.tasks.start(
            StartTask::new(TaskKind::Download, "Failed retry")
                .can_cancel(true)
                .can_retry(true),
        );
        root.set_task_cancel(failed_retry, |_| {});
        root.set_task_retry(failed_retry, |_| {});
        assert!(root.fail_task(failed_retry, "err"));
        let actions = root.task_actions.get(&failed_retry).expect("retry kept");
        assert!(actions.cancel.is_none());
        assert!(actions.retry.is_some());

        let cancelled_retry = root.tasks.start(
            StartTask::new(TaskKind::Download, "Cancelled retry")
                .can_cancel(true)
                .can_retry(true),
        );
        root.set_task_cancel(cancelled_retry, |_| {});
        root.set_task_retry(cancelled_retry, |_| {});
        assert!(root.mark_task_cancelled(cancelled_retry));
        let actions = root.task_actions.get(&cancelled_retry).expect("retry kept");
        assert!(actions.cancel.is_none());
        assert!(actions.retry.is_some());

        // Not flagged retryable: both callbacks are dropped and entry removed.
        let failed_locked = root
            .tasks
            .start(StartTask::new(TaskKind::Download, "Failed locked").can_cancel(true));
        root.set_task_cancel(failed_locked, |_| {});
        root.set_task_retry(failed_locked, |_| {});
        assert!(root.fail_task(failed_locked, "err"));
        assert!(!root.task_actions.contains_key(&failed_locked));

        // Cancel callbacks still belong to active, cancelable tasks; retry
        // callbacks for active tasks are dropped when can_retry is false.
        let active = root
            .tasks
            .start(StartTask::new(TaskKind::Move, "Active").can_cancel(true));
        root.set_task_cancel(active, |_| {});
        root.set_task_retry(active, |_| {});
        let dummy = root.tasks.start(StartTask::new(TaskKind::Sync, "Dummy"));
        assert!(root.finish_task(dummy));
        let actions = root.task_actions.get(&active).expect("active cancel kept");
        assert!(actions.cancel.is_some());
        assert!(actions.retry.is_none());
    }

    #[test]
    fn active_retry_callback_survives_other_finish_and_works_after_fail() {
        let (mut root, _runtime) = test_root();
        let retryable = root
            .tasks
            .start(StartTask::new(TaskKind::Download, "Retryable").can_retry(true));
        let called = Arc::new(Mutex::new(0usize));
        root.set_task_retry(retryable, {
            let called = called.clone();
            move |_| *called.lock().unwrap() += 1
        });

        let other = root.tasks.start(StartTask::new(TaskKind::Sync, "Other"));
        assert!(root.finish_task(other));
        assert!(
            root.task_actions
                .get(&retryable)
                .is_some_and(|actions| actions.retry.is_some())
        );

        assert!(root.fail_task(retryable, "network"));
        assert!(
            root.task_actions
                .get(&retryable)
                .is_some_and(|actions| actions.cancel.is_none() && actions.retry.is_some())
        );
        assert!(root.retry_task(retryable));
        assert_eq!(*called.lock().unwrap(), 1);
        assert!(root.tasks.get(retryable).is_none());
        assert!(!root.task_actions.contains_key(&retryable));
    }

    #[test]
    fn transitions_and_history_eviction_prune_actions() {
        let (mut root, _runtime) = test_root();
        let oldest = root
            .tasks
            .start(StartTask::new(TaskKind::Download, "Oldest").can_retry(true));
        root.set_task_cancel(oldest, |_| {});
        root.set_task_retry(oldest, |_| {});
        root.fail_task(oldest, "old failure");
        assert_eq!(
            root.tasks.history()[0].status,
            TaskStatus::Failed("old failure".into())
        );
        let oldest_actions = root.task_actions.get(&oldest).expect("retry kept");
        assert!(oldest_actions.cancel.is_none());
        assert!(oldest_actions.retry.is_some());

        for index in 1..=HISTORY_LIMIT {
            let id = root
                .tasks
                .start(StartTask::new(TaskKind::Download, format!("Task {index}")));
            root.set_task_cancel(id, |_| {});
            if index % 3 == 0 {
                assert!(root.mark_task_cancelled(id));
            } else if index % 3 == 1 {
                assert!(root.fail_task(id, "failure"));
            } else {
                assert!(root.finish_task(id));
            }
        }
        assert_eq!(root.tasks.history().len(), HISTORY_LIMIT);
        // Evicted history item loses its retry callback; cancel callbacks for
        // no-longer-active items are dropped, leaving no stale entries.
        assert!(!root.task_actions.contains_key(&oldest));
        assert!(root.task_actions.is_empty());
        for item in root.tasks.history() {
            assert!(!item.can_cancel);
        }
        assert!(!root.finish_task(9999));
    }

    #[test]
    fn cancel_and_retry_callbacks_are_dropped_when_tasks_disappear() {
        let (mut root, _runtime) = test_root();
        let active = root
            .tasks
            .start(StartTask::new(TaskKind::Move, "Active").can_cancel(true));
        root.set_task_cancel(active, |_| {});
        let failed = root
            .tasks
            .start(StartTask::new(TaskKind::Sync, "Failed").can_retry(true));
        root.set_task_retry(failed, |_| {});
        root.fail_task(failed, "boom");
        assert!(root.task_actions.contains_key(&active));
        assert!(root.task_actions.contains_key(&failed));
        assert!(root.dismiss_task(failed));
        assert!(!root.task_actions.contains_key(&failed));
        assert!(root.task_actions.contains_key(&active));
        assert!(root.mark_task_cancelled(active));
        assert!(!root.task_actions.contains_key(&active));
        assert!(root.task_actions.is_empty());
    }

    #[test]
    fn task_progress_and_status_visible_through_wrappers() {
        let (mut root, _runtime) = test_root();
        let id = root.tasks.start(
            StartTask::new(TaskKind::Repair, "Repair").progress(TaskProgress::Fraction(0.5)),
        );
        assert!(root.tasks.set_detail(id, "half"));
        assert!(root.task_actions.is_empty());
        let overall = root.tasks.overall();
        assert_eq!(overall.active, 1);
        assert_eq!(overall.fraction, Some(0.5));
    }
}
