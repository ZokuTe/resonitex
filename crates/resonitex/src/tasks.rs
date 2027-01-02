//! Pure task center model used by the unified task drawer.
//!
//! This module owns task state only: active tasks, bounded history and generic
//! per-task actions. Source integrations and UI live elsewhere and drive this
//! model through [`TaskCenter`] and the `Root` task wrappers.

use std::collections::VecDeque;

pub type TaskId = u64;
pub const HISTORY_LIMIT: usize = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaskKind {
    ChatUpload,
    InventoryUpload,
    Download,
    Delete,
    Move,
    Repair,
    Mods,
    Migration,
    Login,
    Sync,
    #[allow(dead_code)]
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TaskDestination {
    Chats,
    Inventory,
    Mods,
    SettingsGame,
    #[allow(dead_code)]
    SettingsAbout,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TaskProgress {
    Bytes { done: u64, total: u64 },
    Steps { done: u64, total: u64 },
    Fraction(f32),
    Indeterminate,
}

impl TaskProgress {
    /// Normalized completion in `0.0..=1.0`, or `None` when indeterminate.
    pub fn fraction(self) -> Option<f32> {
        match self {
            Self::Bytes { done, total } | Self::Steps { done, total } => {
                if total == 0 {
                    None
                } else {
                    Some((done as f32 / total as f32).clamp(0.0, 1.0))
                }
            }
            Self::Fraction(value) => {
                if value.is_nan() {
                    Some(0.0)
                } else {
                    Some(value.clamp(0.0, 1.0))
                }
            }
            Self::Indeterminate => None,
        }
    }

    /// Total byte count for byte-based progress, if applicable.
    pub fn bytes_total(self) -> Option<u64> {
        match self {
            Self::Bytes { total, .. } => Some(total),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TaskStatus {
    Running,
    Succeeded,
    Failed(String),
    Cancelled,
}

#[derive(Clone, Debug, PartialEq)]
pub struct StartTask {
    kind: TaskKind,
    title: String,
    detail: Option<String>,
    progress: TaskProgress,
    destination: Option<TaskDestination>,
    can_cancel: bool,
    can_retry: bool,
}

impl StartTask {
    pub fn new(kind: TaskKind, title: impl Into<String>) -> Self {
        Self {
            kind,
            title: title.into(),
            detail: None,
            progress: TaskProgress::Indeterminate,
            destination: None,
            can_cancel: false,
            can_retry: false,
        }
    }

    pub fn detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    pub fn progress(mut self, progress: TaskProgress) -> Self {
        self.progress = progress;
        self
    }

    pub fn destination(mut self, destination: TaskDestination) -> Self {
        self.destination = Some(destination);
        self
    }

    pub fn can_cancel(mut self, can_cancel: bool) -> Self {
        self.can_cancel = can_cancel;
        self
    }

    pub fn can_retry(mut self, can_retry: bool) -> Self {
        self.can_retry = can_retry;
        self
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct TaskItem {
    pub id: TaskId,
    pub kind: TaskKind,
    pub title: String,
    pub detail: Option<String>,
    pub progress: TaskProgress,
    pub status: TaskStatus,
    pub destination: Option<TaskDestination>,
    pub can_cancel: bool,
    pub can_retry: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OverallProgress {
    pub fraction: Option<f32>,
    pub active: usize,
    pub indeterminate: usize,
}

#[derive(Default)]
pub struct TaskCenter {
    next_id: TaskId,
    active: Vec<TaskItem>,
    history: VecDeque<TaskItem>,
}

impl TaskCenter {
    fn contains_id(&self, id: TaskId) -> bool {
        self.active.iter().any(|item| item.id == id)
            || self.history.iter().any(|item| item.id == id)
    }

    fn allocate_id(&mut self) -> TaskId {
        loop {
            self.next_id = self.next_id.wrapping_add(1);
            let id = self.next_id;
            if !self.contains_id(id) {
                return id;
            }
        }
    }

    pub fn start(&mut self, task: StartTask) -> TaskId {
        let id = self.allocate_id();
        let item = TaskItem {
            id,
            kind: task.kind,
            title: task.title,
            detail: task.detail,
            progress: task.progress,
            status: TaskStatus::Running,
            destination: task.destination,
            can_cancel: task.can_cancel,
            can_retry: task.can_retry,
        };
        self.active.insert(0, item);
        id
    }

    pub fn update(&mut self, id: TaskId, f: impl FnOnce(&mut TaskItem)) -> bool {
        if let Some(item) = self.active.iter_mut().find(|item| item.id == id) {
            f(item);
            return true;
        }
        if let Some(item) = self.history.iter_mut().find(|item| item.id == id) {
            f(item);
            return true;
        }
        false
    }

    pub fn set_progress(&mut self, id: TaskId, progress: TaskProgress) -> bool {
        self.update(id, |item| item.progress = progress)
    }

    pub fn set_detail(&mut self, id: TaskId, detail: impl Into<String>) -> bool {
        let detail = detail.into();
        self.update(id, |item| item.detail = Some(detail))
    }

    fn finish_active(&mut self, id: TaskId, status: TaskStatus) -> bool {
        let Some(index) = self.active.iter().position(|item| item.id == id) else {
            return false;
        };
        let mut item = self.active.remove(index);
        item.status = status;
        item.can_cancel = false;
        if matches!(&item.status, TaskStatus::Succeeded) {
            item.can_retry = false;
        }
        self.history.push_front(item);
        self.history.truncate(HISTORY_LIMIT);
        true
    }

    pub fn finish(&mut self, id: TaskId) -> bool {
        self.finish_active(id, TaskStatus::Succeeded)
    }

    pub fn fail(&mut self, id: TaskId, error: impl Into<String>) -> bool {
        self.finish_active(id, TaskStatus::Failed(error.into()))
    }

    pub fn cancel(&mut self, id: TaskId) -> bool {
        self.finish_active(id, TaskStatus::Cancelled)
    }

    pub fn take_history(&mut self, id: TaskId) -> Option<TaskItem> {
        let index = self.history.iter().position(|item| item.id == id)?;
        self.history.remove(index)
    }

    pub fn remove_history(&mut self, id: TaskId) -> bool {
        self.take_history(id).is_some()
    }

    pub fn clear_history(&mut self) {
        self.history.clear();
    }

    pub fn get(&self, id: TaskId) -> Option<&TaskItem> {
        self.active
            .iter()
            .find(|item| item.id == id)
            .or_else(|| self.history.iter().find(|item| item.id == id))
    }

    pub fn active(&self) -> &[TaskItem] {
        &self.active
    }

    pub fn history(&self) -> &VecDeque<TaskItem> {
        &self.history
    }

    #[allow(dead_code)]
    pub fn active_count(&self) -> usize {
        self.active.len()
    }

    #[allow(dead_code)]
    pub fn has_active(&self) -> bool {
        !self.active.is_empty()
    }

    pub fn overall(&self) -> OverallProgress {
        let active = self.active.len();
        let mut indeterminate = 0usize;
        let byte_totals: Vec<f64> = self
            .active
            .iter()
            .filter_map(|item| item.progress.bytes_total())
            .filter(|total| *total > 0)
            .map(|total| total as f64)
            .collect();
        let count = byte_totals.len();
        let mean_bytes = if count > 0 {
            byte_totals.iter().sum::<f64>() / count as f64
        } else {
            0.0
        };
        let mut weighted_sum = 0.0f64;
        let mut weight_sum = 0.0f64;
        for item in &self.active {
            let Some(fraction) = item.progress.fraction() else {
                indeterminate += 1;
                continue;
            };
            let weight = match item.progress {
                TaskProgress::Bytes { total, .. } if total > 0 => total as f64,
                _ if count > 0 => mean_bytes,
                _ => 1.0,
            };
            weighted_sum += fraction as f64 * weight;
            weight_sum += weight;
        }
        let fraction = (weight_sum > 0.0).then(|| (weighted_sum / weight_sum) as f32);
        OverallProgress {
            fraction: fraction.map(|value| value.clamp(0.0, 1.0)),
            active,
            indeterminate,
        }
    }
}

/// Callback invoked by a task action button (cancel/retry) on the UI thread.
pub(crate) type TaskCallback = Box<dyn FnOnce(&mut crate::state::Root)>;

#[derive(Default)]
pub(crate) struct TaskActions {
    pub cancel: Option<TaskCallback>,
    pub retry: Option<TaskCallback>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn task(kind: TaskKind, title: &str) -> StartTask {
        StartTask::new(kind, title)
    }

    #[test]
    fn progress_fraction_clamps_and_handles_nan() {
        assert_eq!(
            TaskProgress::Bytes { done: 5, total: 10 }.fraction(),
            Some(0.5)
        );
        assert_eq!(
            TaskProgress::Steps {
                done: 15,
                total: 10
            }
            .fraction(),
            Some(1.0)
        );
        assert_eq!(TaskProgress::Fraction(1.5).fraction(), Some(1.0));
        assert_eq!(TaskProgress::Fraction(-0.5).fraction(), Some(0.0));
        assert_eq!(TaskProgress::Fraction(f32::NAN).fraction(), Some(0.0));
        assert_eq!(TaskProgress::Indeterminate.fraction(), None);
        assert_eq!(TaskProgress::Bytes { done: 1, total: 0 }.fraction(), None);
        assert_eq!(TaskProgress::Steps { done: 1, total: 0 }.fraction(), None);
    }

    #[test]
    fn progress_bytes_total_only_for_bytes() {
        assert_eq!(
            TaskProgress::Bytes { done: 1, total: 7 }.bytes_total(),
            Some(7)
        );
        assert_eq!(
            TaskProgress::Steps { done: 1, total: 7 }.bytes_total(),
            None
        );
        assert_eq!(TaskProgress::Fraction(0.5).bytes_total(), None);
        assert_eq!(TaskProgress::Indeterminate.bytes_total(), None);
    }

    #[test]
    fn start_uses_defaults_and_builders_override() {
        let mut center = TaskCenter::default();
        let id = center.start(
            task(TaskKind::Move, "Move files")
                .detail("3 items")
                .progress(TaskProgress::Fraction(0.25))
                .destination(TaskDestination::Inventory)
                .can_cancel(true)
                .can_retry(true),
        );
        let active = center.active();
        assert_eq!(active.len(), 1);
        let item = &active[0];
        assert_eq!(item.id, id);
        assert_eq!(item.kind, TaskKind::Move);
        assert_eq!(item.title, "Move files");
        assert_eq!(item.detail.as_deref(), Some("3 items"));
        assert_eq!(item.progress, TaskProgress::Fraction(0.25));
        assert_eq!(item.status, TaskStatus::Running);
        assert_eq!(item.destination, Some(TaskDestination::Inventory));
        assert!(item.can_cancel);
        assert!(item.can_retry);

        let id = center.start(task(TaskKind::Other, "Plain"));
        let item = &center.active()[0];
        assert_eq!(item.id, id);
        assert_eq!(item.detail, None);
        assert_eq!(item.progress, TaskProgress::Indeterminate);
        assert_eq!(item.destination, None);
        assert!(!item.can_cancel);
        assert!(!item.can_retry);
    }

    #[test]
    fn active_is_newest_first() {
        let mut center = TaskCenter::default();
        let first = center.start(task(TaskKind::Sync, "First"));
        let second = center.start(task(TaskKind::Sync, "Second"));
        let third = center.start(task(TaskKind::Sync, "Third"));
        let ids: Vec<TaskId> = center.active().iter().map(|item| item.id).collect();
        assert_eq!(ids, vec![third, second, first]);
        assert_eq!(center.active_count(), 3);
        assert!(center.has_active());
    }

    #[test]
    fn finish_moves_to_front_of_history_and_caps_it() {
        let mut center = TaskCenter::default();
        let mut ids = Vec::new();
        for _ in 0..(HISTORY_LIMIT + 1) {
            let id = center
                .start(task(TaskKind::Download, "Download").progress(TaskProgress::Fraction(0.5)));
            ids.push(id);
            assert!(center.finish(id));
        }
        assert!(!center.has_active());
        assert_eq!(center.history().len(), HISTORY_LIMIT);
        let history_ids: Vec<TaskId> = center.history().iter().map(|item| item.id).collect();
        let expected: Vec<TaskId> = ids.iter().rev().take(HISTORY_LIMIT).copied().collect();
        assert_eq!(history_ids, expected);
        let first = &center.history()[0];
        assert_eq!(first.status, TaskStatus::Succeeded);
        assert_eq!(first.progress, TaskProgress::Fraction(0.5));
        // Oldest item was evicted from history.
        assert!(center.take_history(ids[0]).is_none());
    }

    #[test]
    fn fail_and_cancel_set_statuses_and_move_to_history() {
        let mut center = TaskCenter::default();
        let a = center.start(task(TaskKind::Delete, "Delete"));
        let b = center.start(task(TaskKind::Login, "Login"));
        let c = center.start(task(TaskKind::Repair, "Repair"));

        assert!(center.fail(a, "network down"));
        assert!(center.cancel(b));
        assert!(center.finish(c));
        assert!(!center.fail(a, "again"));
        assert!(!center.cancel(9999));

        let history: Vec<(TaskId, TaskStatus)> = center
            .history()
            .iter()
            .map(|item| (item.id, item.status.clone()))
            .collect();
        assert_eq!(
            history,
            vec![
                (c, TaskStatus::Succeeded),
                (b, TaskStatus::Cancelled),
                (a, TaskStatus::Failed("network down".into())),
            ]
        );
    }

    #[test]
    fn update_progress_and_detail_search_active_then_history() {
        let mut center = TaskCenter::default();
        let id = center.start(task(TaskKind::ChatUpload, "Upload"));
        assert!(center.set_progress(id, TaskProgress::Steps { done: 1, total: 2 }));
        assert!(center.set_detail(id, "halfway"));
        assert!(center.finish(id));
        assert!(center.set_progress(id, TaskProgress::Fraction(1.0)));
        assert!(center.set_detail(id, "done"));
        let item = &center.history()[0];
        assert_eq!(item.progress, TaskProgress::Fraction(1.0));
        assert_eq!(item.detail.as_deref(), Some("done"));
        assert!(!center.set_progress(9999, TaskProgress::Indeterminate));
        let mut called = false;
        assert!(!center.update(9999, |_| called = true));
        assert!(!called);
    }

    #[test]
    fn take_remove_and_clear_history() {
        let mut center = TaskCenter::default();
        let a = center.start(task(TaskKind::Mods, "A"));
        let b = center.start(task(TaskKind::Mods, "B"));
        let c = center.start(task(TaskKind::Mods, "C"));
        for id in [a, b, c] {
            assert!(center.finish(id));
        }
        let taken = center.take_history(b).expect("b in history");
        assert_eq!(taken.id, b);
        assert!(center.take_history(b).is_none());
        assert!(center.remove_history(c));
        assert!(!center.remove_history(c));
        let remaining: Vec<TaskId> = center.history().iter().map(|item| item.id).collect();
        assert_eq!(remaining, vec![a]);
        center.clear_history();
        assert!(center.history().is_empty());
        assert!(center.take_history(a).is_none());
    }

    #[test]
    fn overall_empty_and_all_indeterminate() {
        let mut center = TaskCenter::default();
        assert_eq!(
            center.overall(),
            OverallProgress {
                fraction: None,
                active: 0,
                indeterminate: 0,
            }
        );
        center.start(task(TaskKind::Login, "Login"));
        center.start(task(TaskKind::Migration, "Migration").progress(TaskProgress::Indeterminate));
        assert_eq!(
            center.overall(),
            OverallProgress {
                fraction: None,
                active: 2,
                indeterminate: 2,
            }
        );
    }

    #[test]
    fn overall_indeterminate_is_counted_but_does_not_lower_fraction() {
        let mut center = TaskCenter::default();
        center.start(
            task(TaskKind::Download, "Bytes").progress(TaskProgress::Bytes {
                done: 50,
                total: 100,
            }),
        );
        center.start(task(TaskKind::Login, "Wait").progress(TaskProgress::Indeterminate));
        let overall = center.overall();
        assert_eq!(overall.active, 2);
        assert_eq!(overall.indeterminate, 1);
        assert_eq!(overall.fraction, Some(0.5));
    }

    #[test]
    fn overall_weights_bytes_and_uses_average_byte_total_for_non_bytes() {
        let mut center = TaskCenter::default();
        // Two byte tasks: totals 100 and 300 -> mean 200, fractions 0.5 and 0.0.
        center.start(
            task(TaskKind::Download, "Big").progress(TaskProgress::Bytes {
                done: 50,
                total: 100,
            }),
        );
        center.start(
            task(TaskKind::Download, "Huge").progress(TaskProgress::Bytes {
                done: 0,
                total: 300,
            }),
        );
        // Non-byte determinate task gets weight 200 with fraction 1.0.
        center.start(
            task(TaskKind::Move, "Steps").progress(TaskProgress::Steps { done: 4, total: 4 }),
        );
        // Weighted: (0.5*100 + 0*300 + 1.0*200) / (100 + 300 + 200) = 250 / 600.
        let overall = center.overall();
        assert_eq!(overall.active, 3);
        assert_eq!(overall.indeterminate, 0);
        let fraction = overall.fraction.expect("determinate");
        assert!((fraction - 250.0 / 600.0).abs() < 1e-6, "got {fraction}");
    }

    #[test]
    fn overall_zero_total_bytes_is_indeterminate_and_does_not_lower_fraction() {
        let mut center = TaskCenter::default();
        center.start(
            task(TaskKind::Download, "Unknown size")
                .progress(TaskProgress::Bytes { done: 5, total: 0 }),
        );
        center.start(task(TaskKind::Sync, "Sync").progress(TaskProgress::Fraction(0.5)));
        let overall = center.overall();
        assert_eq!(overall.active, 2);
        assert_eq!(overall.indeterminate, 1);
        assert_eq!(overall.fraction, Some(0.5));
    }

    #[test]
    fn get_searches_active_then_history() {
        let mut center = TaskCenter::default();
        let active = center.start(task(TaskKind::Sync, "Active"));
        let done = center.start(task(TaskKind::Sync, "Done"));
        assert_eq!(
            center.get(active).map(|item| item.title.as_str()),
            Some("Active")
        );
        assert_eq!(
            center.get(done).map(|item| item.status.clone()),
            Some(TaskStatus::Running)
        );
        assert!(center.finish(done));
        assert_eq!(
            center.get(done).map(|item| item.title.as_str()),
            Some("Done")
        );
        assert_eq!(
            center.get(done).map(|item| item.status.clone()),
            Some(TaskStatus::Succeeded)
        );
        assert!(center.get(9999).is_none());
    }

    #[test]
    fn terminal_transitions_update_action_flags() {
        let mut center = TaskCenter::default();
        let succeeded = center.start(
            task(TaskKind::Download, "Ok")
                .can_cancel(true)
                .can_retry(true),
        );
        let failed = center.start(
            task(TaskKind::Download, "Fail")
                .can_cancel(true)
                .can_retry(true),
        );
        let cancelled = center.start(
            task(TaskKind::Download, "Cancel")
                .can_cancel(true)
                .can_retry(true),
        );
        let failed_locked = center.start(task(TaskKind::Download, "Locked").can_cancel(true));

        assert!(center.finish(succeeded));
        assert!(center.fail(failed, "boom"));
        assert!(center.cancel(cancelled));
        assert!(center.fail(failed_locked, "boom"));

        let item = center.get(succeeded).expect("succeeded in history");
        assert_eq!(item.status, TaskStatus::Succeeded);
        assert!(!item.can_cancel);
        assert!(!item.can_retry);

        let item = center.get(failed).expect("failed in history");
        assert_eq!(item.status, TaskStatus::Failed("boom".into()));
        assert!(!item.can_cancel);
        assert!(item.can_retry);

        let item = center.get(cancelled).expect("cancelled in history");
        assert_eq!(item.status, TaskStatus::Cancelled);
        assert!(!item.can_cancel);
        assert!(item.can_retry);

        let item = center.get(failed_locked).expect("failed in history");
        assert!(!item.can_cancel);
        assert!(!item.can_retry);
    }

    #[test]
    fn ids_skip_existing_tasks_and_wrap() {
        let mut center = TaskCenter {
            next_id: u64::MAX,
            ..Default::default()
        };
        let first = center.start(task(TaskKind::Sync, "First"));
        assert_eq!(first, 0);
        let second = center.start(task(TaskKind::Sync, "Second"));
        assert_eq!(second, 1);

        // Wrapping back into occupied ids skips them.
        center.next_id = u64::MAX;
        let third = center.start(task(TaskKind::Sync, "Third"));
        assert_eq!(third, 2);

        // Ids still present in history are skipped too.
        assert!(center.finish(first));
        center.next_id = u64::MAX;
        let fourth = center.start(task(TaskKind::Sync, "Fourth"));
        assert_eq!(fourth, 3);
    }

    #[test]
    fn overall_non_byte_only_uses_equal_weights() {
        let mut center = TaskCenter::default();
        center.start(task(TaskKind::Sync, "A").progress(TaskProgress::Fraction(0.2)));
        center.start(task(TaskKind::Sync, "B").progress(TaskProgress::Steps { done: 3, total: 4 }));
        let overall = center.overall();
        assert_eq!(overall.indeterminate, 0);
        // (0.2 + 0.75) / 2 = 0.475
        let fraction = overall.fraction.expect("determinate");
        assert!((fraction - 0.475).abs() < 1e-6, "got {fraction}");
    }
}
