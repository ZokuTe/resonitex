//! Task-center hooks for media, inventory, download and migration operations.
//!
//! The task model lives in `crate::tasks`; the root wrappers in
//! `state/task_actions.rs` own terminal/action transitions. This module only
//! maps existing media/inventory/download/migration events onto tasks and
//! remembers the small amount of state needed for retry or cleanup.

use super::*;
use crate::net::UploadStage;
use crate::tasks::{StartTask, TaskDestination, TaskId, TaskKind, TaskProgress};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::Arc;

#[derive(Default)]
pub(crate) struct MediaTaskSources {
    chat_uploads: HashSet<TaskId>,
    chat_uploads_by_message: HashMap<String, TaskId>,
    inventory_uploads: HashMap<String, VecDeque<TaskId>>,
    record_actions: HashMap<u64, RecordActionTask>,
    downloads: HashSet<TaskId>,
    migration: Option<TaskId>,
}

struct RecordActionTask {
    task_id: TaskId,
    total: u64,
}

/// Retry source for a chat attachment upload.
pub(crate) enum ChatUploadSource {
    File {
        peer_id: String,
        path: PathBuf,
        filename: String,
    },
    Bytes {
        peer_id: String,
        filename: String,
        mime: String,
        data: Arc<Vec<u8>>,
        duration_ms: Option<u64>,
    },
}

fn upload_progress(stage: UploadStage, done: u64, total: u64) -> TaskProgress {
    match stage {
        UploadStage::Reading => TaskProgress::Fraction(0.05),
        UploadStage::Preprocessing => TaskProgress::Fraction(0.15),
        UploadStage::Uploading if total > 0 => TaskProgress::Bytes { done, total },
        UploadStage::Uploading => TaskProgress::Fraction(0.5),
        UploadStage::Saving => TaskProgress::Fraction(0.95),
    }
}

impl Root {
    /// Reads a picked attachment on a worker thread and feeds it into the
    /// regular media preparation/upload flow. Also used by chat-upload retry.
    pub(crate) fn spawn_media_pick_read(&mut self, peer_id: String, path: PathBuf) {
        let generation = self.data_generation;
        let tx = self.ui_tx.clone();
        std::thread::spawn(move || {
            let filename = path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("attachment")
                .to_string();
            let mime = crate::inventory::mime_for(&filename).to_string();
            if let Ok(metadata) = std::fs::metadata(&path)
                && metadata.len() > 25 * 1024 * 1024
            {
                tracing::warn!(path = %path.display(), "attachment is too large");
                return;
            }
            let source_path = path.clone();
            match std::fs::read(&path) {
                Ok(data) => {
                    let _ = tx.send_blocking(UiEvent::MediaReady {
                        generation,
                        peer_id,
                        filename,
                        mime,
                        data,
                        duration_ms: None,
                        source_path: Some(source_path),
                    });
                }
                Err(error) => {
                    tracing::warn!(%error, "could not read attachment");
                }
            }
        });
    }

    pub(crate) fn start_chat_upload_task(&mut self, source: ChatUploadSource) -> TaskId {
        let filename = match &source {
            ChatUploadSource::File { filename, .. } | ChatUploadSource::Bytes { filename, .. } => {
                filename.clone()
            }
        };
        let title = self
            .l10n
            .text_with("task-chat-upload-title", &[("name", filename.as_str())]);
        let detail = self.l10n.text("media-stage-reading");
        let task_id = self.tasks.start(
            StartTask::new(TaskKind::ChatUpload, title)
                .detail(detail)
                .progress(TaskProgress::Fraction(0.05))
                .destination(TaskDestination::Chats)
                .can_cancel(false)
                .can_retry(true),
        );
        self.task_sources.chat_uploads.insert(task_id);
        self.set_task_retry(task_id, move |root| match source {
            ChatUploadSource::File { peer_id, path, .. } => {
                root.spawn_media_pick_read(peer_id, path);
            }
            ChatUploadSource::Bytes {
                peer_id,
                filename,
                mime,
                data,
                duration_ms,
            } => {
                root.prepare_media_async(
                    peer_id,
                    filename,
                    mime,
                    (*data).clone(),
                    duration_ms,
                    None,
                );
            }
        });
        task_id
    }

    pub(crate) fn attach_chat_upload_message(&mut self, task_id: Option<TaskId>, message_id: &str) {
        let Some(task_id) = task_id else {
            return;
        };
        if !self.tasks.active().iter().any(|item| item.id == task_id) {
            return;
        }
        self.task_sources
            .chat_uploads_by_message
            .insert(message_id.to_string(), task_id);
        let detail = self.l10n.text("media-stage-preprocessing");
        let _ = self.tasks.update(task_id, |item| {
            item.detail = Some(detail);
            item.progress = TaskProgress::Fraction(0.15);
        });
    }

    pub(crate) fn finish_chat_upload_on_demo(&mut self, task_id: Option<TaskId>) {
        if let Some(task_id) = task_id {
            self.finish_chat_upload_task(task_id);
        }
    }

    pub(crate) fn fail_chat_upload_prepare(&mut self, task_id: Option<TaskId>, error: &str) {
        if let Some(task_id) = task_id {
            let detail = self
                .l10n
                .text_with("task-upload-failed", &[("error", error)]);
            self.fail_chat_upload_task(task_id, detail);
        }
    }

    pub(crate) fn on_chat_upload_progress(
        &mut self,
        message_id: &str,
        stage: UploadStage,
        done: u64,
        total: u64,
    ) {
        let Some(&task_id) = self.task_sources.chat_uploads_by_message.get(message_id) else {
            return;
        };
        let detail = match stage {
            UploadStage::Reading => self.l10n.text("media-stage-reading"),
            UploadStage::Preprocessing => self.l10n.text("media-stage-preprocessing"),
            UploadStage::Uploading => self.l10n.text("media-stage-uploading"),
            UploadStage::Saving => self.l10n.text("media-stage-saving"),
        };
        let progress = upload_progress(stage, done, total);
        let _ = self.tasks.update(task_id, |item| {
            item.progress = progress;
            item.detail = Some(detail);
        });
    }

    pub(crate) fn on_chat_upload_sent(&mut self, message_id: &str) {
        if let Some(task_id) = self.task_sources.chat_uploads_by_message.remove(message_id) {
            self.finish_chat_upload_task(task_id);
        }
    }

    pub(crate) fn on_chat_upload_failed(&mut self, message_id: &str, error: &str) {
        if let Some(task_id) = self.task_sources.chat_uploads_by_message.remove(message_id) {
            let detail = self
                .l10n
                .text_with("task-upload-failed", &[("error", error)]);
            self.fail_chat_upload_task(task_id, detail);
        }
    }

    pub(crate) fn fail_chat_upload_timeout(&mut self, message_id: &str) {
        if let Some(task_id) = self.task_sources.chat_uploads_by_message.remove(message_id) {
            let detail = self.l10n.text("task-upload-timeout");
            self.fail_chat_upload_task(task_id, detail);
        }
    }

    fn finish_chat_upload_task(&mut self, task_id: TaskId) {
        self.task_sources.chat_uploads.remove(&task_id);
        self.task_sources
            .chat_uploads_by_message
            .retain(|_, id| *id != task_id);
        let _ = self
            .tasks
            .set_progress(task_id, TaskProgress::Fraction(1.0));
        let _ = self.finish_task(task_id);
    }

    fn fail_chat_upload_task(&mut self, task_id: TaskId, error: String) {
        self.task_sources.chat_uploads.remove(&task_id);
        self.task_sources
            .chat_uploads_by_message
            .retain(|_, id| *id != task_id);
        let _ = self.fail_task(task_id, error);
    }

    pub(crate) fn begin_inventory_upload(&mut self, path: String, local: PathBuf) {
        self.inventory_upload = Some(UploadView {
            path: path.clone(),
            stage: UploadStage::Reading,
            done: 0,
            total: 1,
        });
        if self.demo {
            self.net.send(Command::UploadInventory { path, local });
            return;
        }
        let filename = local
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("upload")
            .to_string();
        let title = self.l10n.text_with(
            "task-inventory-upload-title",
            &[("name", filename.as_str())],
        );
        let detail = self.l10n.text("inventory-stage-reading");
        let task_id = self.tasks.start(
            StartTask::new(TaskKind::InventoryUpload, title)
                .detail(detail)
                .progress(TaskProgress::Fraction(0.05))
                .destination(TaskDestination::Inventory)
                .can_cancel(false)
                .can_retry(true),
        );
        self.task_sources
            .inventory_uploads
            .entry(path.clone())
            .or_default()
            .push_back(task_id);
        let retry_path = path.clone();
        let retry_local = local.clone();
        self.net.send(Command::UploadInventory { path, local });
        self.set_task_retry(task_id, move |root| {
            root.begin_inventory_upload(retry_path, retry_local);
        });
    }

    pub(crate) fn on_inventory_upload_progress(
        &mut self,
        path: &str,
        stage: UploadStage,
        done: u64,
        total: u64,
    ) {
        let Some(task_id) = self
            .task_sources
            .inventory_uploads
            .get(path)
            .and_then(|queue| queue.front().copied())
        else {
            return;
        };
        let detail = match stage {
            UploadStage::Reading => self.l10n.text("inventory-stage-reading"),
            UploadStage::Preprocessing => self.l10n.text("inventory-stage-preprocessing"),
            UploadStage::Uploading => {
                let done_text = done.to_string();
                let total_text = total.to_string();
                self.l10n.text_with(
                    "inventory-stage-uploading",
                    &[("done", done_text.as_str()), ("total", total_text.as_str())],
                )
            }
            UploadStage::Saving => self.l10n.text("inventory-stage-saving"),
        };
        let progress = upload_progress(stage, done, total);
        let _ = self.tasks.update(task_id, |item| {
            item.progress = progress;
            item.detail = Some(detail);
        });
    }

    pub(crate) fn finish_inventory_upload_for_path(&mut self, path: &str) {
        let Some(task_id) = self.pop_inventory_upload_task(path) else {
            return;
        };
        let _ = self
            .tasks
            .set_progress(task_id, TaskProgress::Fraction(1.0));
        let _ = self.finish_task(task_id);
    }

    pub(crate) fn fail_inventory_upload_for_path(&mut self, path: &str, error: &str) {
        let Some(task_id) = self.pop_inventory_upload_task(path) else {
            return;
        };
        let detail = self
            .l10n
            .text_with("task-upload-failed", &[("error", error)]);
        let _ = self.fail_task(task_id, detail);
    }

    fn pop_inventory_upload_task(&mut self, path: &str) -> Option<TaskId> {
        let queue = self.task_sources.inventory_uploads.get_mut(path)?;
        let task_id = queue.pop_front();
        if queue.is_empty() {
            self.task_sources.inventory_uploads.remove(path);
        }
        task_id
    }

    fn start_download_task(
        &mut self,
        title_key: &str,
        name: &str,
        destination: TaskDestination,
    ) -> TaskId {
        let title = self.l10n.text_with(title_key, &[("name", name)]);
        let task_id = self.tasks.start(
            StartTask::new(TaskKind::Download, title)
                .progress(TaskProgress::Indeterminate)
                .destination(destination)
                .can_cancel(false)
                .can_retry(true),
        );
        self.task_sources.downloads.insert(task_id);
        task_id
    }

    pub(crate) fn begin_download_picked(&mut self, url: String, name: String, path: PathBuf) {
        let task_id =
            self.start_download_task("task-download-title", &name, TaskDestination::Inventory);
        let retry_url = url.clone();
        let retry_name = name.clone();
        let retry_path = path.clone();
        self.set_task_retry(task_id, move |root| {
            root.begin_download_picked(retry_url, retry_name, retry_path);
        });
        let runtime = self.runtime.clone();
        let tx = self.ui_tx.clone();
        runtime.spawn(async move {
            let result = super::download_asset(&url, &path).await;
            let _ = tx
                .send(UiEvent::DownloadReady {
                    name,
                    path,
                    error: result.err(),
                    task_id: Some(task_id),
                })
                .await;
        });
    }

    pub(crate) fn begin_object_download(
        &mut self,
        source_url: Option<String>,
        download_url: Option<String>,
        title: String,
        dir: PathBuf,
    ) {
        let task_id =
            self.start_download_task("task-download-title", &title, TaskDestination::Chats);
        let retry_source = source_url.clone();
        let retry_download = download_url.clone();
        let retry_title = title.clone();
        let retry_dir = dir.clone();
        self.set_task_retry(task_id, move |root| {
            root.begin_object_download(retry_source, retry_download, retry_title, retry_dir);
        });
        let runtime = self.runtime.clone();
        let tx = self.ui_tx.clone();
        runtime.spawn(async move {
            let result = super::save_object_download(source_url, download_url, &title, &dir).await;
            let (path, error) = match result {
                Ok(path) => (path, None),
                Err(error) => (PathBuf::new(), Some(error)),
            };
            let _ = tx
                .send(UiEvent::DownloadReady {
                    name: title,
                    path,
                    error,
                    task_id: Some(task_id),
                })
                .await;
        });
    }

    pub(crate) fn begin_preview_image_save(
        &mut self,
        source_url: Option<String>,
        original_url: Option<String>,
        download_url: Option<String>,
        dir: PathBuf,
        title: String,
    ) {
        let task_id =
            self.start_download_task("task-download-image-title", &title, TaskDestination::Chats);
        let retry_source = source_url.clone();
        let retry_original = original_url.clone();
        let retry_download = download_url.clone();
        let retry_dir = dir.clone();
        let retry_title = title.clone();
        self.set_task_retry(task_id, move |root| {
            root.begin_preview_image_save(
                retry_source,
                retry_original,
                retry_download,
                retry_dir,
                retry_title,
            );
        });
        let runtime = self.runtime.clone();
        let tx = self.ui_tx.clone();
        runtime.spawn(async move {
            let result = async {
                let image = if let Some(source_url) = source_url {
                    let (_, inspection) = super::read_object_source(&source_url).await?;
                    let media = inspection?;
                    let Some(uri) = media.image_uri else {
                        return Ok(None);
                    };
                    let url = resonite_api::models::asset_url(&uri)
                        .ok_or_else(|| "Invalid image asset URI".to_string())?;
                    let bytes = super::fetch_asset_bytes(&url).await?;
                    Some((uri, bytes))
                } else if let Some(url) = original_url {
                    let bytes = super::fetch_asset_bytes(&url).await?;
                    Some((url, bytes))
                } else if let Some(url) = download_url {
                    let bytes = super::fetch_asset_bytes(&url).await?;
                    Some((url, bytes))
                } else {
                    None
                };
                let Some((uri, bytes)) = image else {
                    return Ok(None);
                };
                let ext = super::image_file_extension(&uri, &bytes, "png");
                let path = super::write_unique_download(&dir, &title, &ext, &bytes).await?;
                Ok(Some(path))
            }
            .await;
            let _ = tx
                .send(UiEvent::PreviewImageSaved {
                    result,
                    task_id: Some(task_id),
                })
                .await;
        });
    }

    pub(crate) fn on_download_ready_task(&mut self, task_id: Option<TaskId>, error: Option<&str>) {
        let Some(task_id) = task_id else {
            return;
        };
        match error {
            Some(error) => {
                let detail = self
                    .l10n
                    .text_with("task-download-failed", &[("error", error)]);
                self.fail_download_task(task_id, detail);
            }
            None => self.finish_download_task(task_id),
        }
    }

    pub(crate) fn on_preview_image_save_task(
        &mut self,
        task_id: Option<TaskId>,
        result: &Result<Option<PathBuf>, String>,
    ) {
        let Some(task_id) = task_id else {
            return;
        };
        match result {
            Ok(Some(_)) => self.finish_download_task(task_id),
            Ok(None) => {
                let detail = self.l10n.text("image-not-image");
                self.fail_download_task(task_id, detail);
            }
            Err(error) => {
                let detail = self
                    .l10n
                    .text_with("image-save-failed", &[("error", error.as_str())]);
                self.fail_download_task(task_id, detail);
            }
        }
    }

    fn finish_download_task(&mut self, task_id: TaskId) {
        self.task_sources.downloads.remove(&task_id);
        let _ = self.finish_task(task_id);
    }

    fn fail_download_task(&mut self, task_id: TaskId, error: String) {
        self.task_sources.downloads.remove(&task_id);
        let _ = self.fail_task(task_id, error);
    }

    fn record_display_name(&self, id: &str) -> String {
        self.record_by_id(id)
            .map(|record| crate::ui::rtf::plain_text(&record.name).trim().to_string())
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| id.to_string())
    }

    pub(crate) fn start_delete_many_task(&mut self, seq: u64, count: u64) {
        let count_text = count.to_string();
        let title = self
            .l10n
            .text_with("task-delete-many-title", &[("count", count_text.as_str())]);
        self.start_record_action_task(seq, TaskKind::Delete, title, count, None);
    }

    pub(crate) fn start_delete_record_task(&mut self, seq: u64, id: &str, total: u64) {
        let name = self.record_display_name(id);
        let title = self
            .l10n
            .text_with("task-delete-title", &[("name", name.as_str())]);
        self.start_record_action_task(seq, TaskKind::Delete, title, total, None);
    }

    pub(crate) fn start_move_record_task(&mut self, seq: u64, id: &str) {
        let name = self.record_display_name(id);
        let title = self
            .l10n
            .text_with("task-move-title", &[("name", name.as_str())]);
        self.start_record_action_task(seq, TaskKind::Move, title, 1, None);
    }

    pub(crate) fn start_repair_record_task(&mut self, seq: u64, id: &str, total: u64) {
        let name = self.record_display_name(id);
        let title = self
            .l10n
            .text_with("task-repair-title", &[("name", name.as_str())]);
        self.start_record_action_task(seq, TaskKind::Repair, title, total, Some(id.to_string()));
    }

    fn start_record_action_task(
        &mut self,
        seq: u64,
        kind: TaskKind,
        title: String,
        total: u64,
        repair_id: Option<String>,
    ) {
        let total = total.max(1);
        let task_id = self.tasks.start(
            StartTask::new(kind, title)
                .progress(TaskProgress::Steps { done: 0, total })
                .destination(TaskDestination::Inventory)
                .can_cancel(false)
                .can_retry(repair_id.is_some()),
        );
        self.task_sources
            .record_actions
            .insert(seq, RecordActionTask { task_id, total });
        if let Some(id) = repair_id {
            self.set_task_retry(task_id, move |root| {
                // A failed action can leave the list refresh marked busy until
                // its result arrives; retrying is safe and starts a fresh action.
                root.all_records_busy = false;
                root.repair_all_record_path(&id);
            });
        }
    }

    pub(crate) fn finish_record_action_task(&mut self, seq: u64) {
        let Some(entry) = self.task_sources.record_actions.remove(&seq) else {
            return;
        };
        let _ = self.tasks.set_progress(
            entry.task_id,
            TaskProgress::Steps {
                done: entry.total,
                total: entry.total,
            },
        );
        let _ = self.finish_task(entry.task_id);
    }

    pub(crate) fn fail_record_action_task(&mut self, seq: u64, error: &str) {
        let Some(entry) = self.task_sources.record_actions.remove(&seq) else {
            return;
        };
        let detail = self
            .l10n
            .text_with("task-action-failed", &[("error", error)]);
        let _ = self.fail_task(entry.task_id, detail);
    }

    pub(crate) fn begin_game_migration(
        &mut self,
        data_from: PathBuf,
        cache_from: PathBuf,
        data_to: PathBuf,
        cache_to: PathBuf,
    ) {
        if self.game_migration.running {
            return;
        }
        if let Err(error) =
            crate::game::validate_migration(&data_from, &data_to, &cache_from, &cache_to)
        {
            self.notify_error(
                self.l10n
                    .text_with("game-migration-failed", &[("error", error.as_str())]),
            );
            return;
        }
        self.game_migration = GameMigration {
            running: true,
            label: String::new(),
            copied: 0,
            total: 0,
            error: None,
        };
        self.start_migration_task(
            data_from.clone(),
            cache_from.clone(),
            data_to.clone(),
            cache_to.clone(),
        );
        let tx = self.ui_tx.clone();
        let data_to_for_task = data_to;
        let cache_to_for_task = cache_to;
        std::thread::spawn(move || {
            let result = crate::game::migrate_directories(
                &data_from,
                &data_to_for_task,
                &cache_from,
                &cache_to_for_task,
                |progress| {
                    let _ = tx.send_blocking(UiEvent::GameMigrationProgress {
                        label: progress.label,
                        copied: progress.copied,
                        total: progress.total,
                    });
                },
            );
            let _ = tx.send_blocking(UiEvent::GameMigrationDone {
                result,
                data_to: data_to_for_task,
                cache_to: cache_to_for_task,
            });
        });
    }

    fn start_migration_task(
        &mut self,
        data_from: PathBuf,
        cache_from: PathBuf,
        data_to: PathBuf,
        cache_to: PathBuf,
    ) -> TaskId {
        let title = self.l10n.text("game-migration-title");
        let detail = self.l10n.text("game-migration-running");
        let task_id = self.tasks.start(
            StartTask::new(TaskKind::Migration, title)
                .detail(detail)
                .progress(TaskProgress::Indeterminate)
                .destination(TaskDestination::SettingsGame)
                .can_cancel(false)
                .can_retry(true),
        );
        self.task_sources.migration = Some(task_id);
        self.set_task_retry(task_id, move |root| {
            root.begin_game_migration(data_from, cache_from, data_to, cache_to);
            // begin_game_migration consumes the captured paths once.
        });
        task_id
    }

    pub(crate) fn on_migration_progress(&mut self, label: &str, copied: u64, total: u64) {
        let Some(task_id) = self.task_sources.migration else {
            return;
        };
        let detail = if label.trim().is_empty() {
            self.l10n.text("game-migration-running")
        } else {
            self.l10n
                .text_with("task-migration-copying", &[("file", label)])
        };
        let progress = if total > 0 {
            TaskProgress::Bytes {
                done: copied,
                total,
            }
        } else {
            TaskProgress::Indeterminate
        };
        let _ = self.tasks.update(task_id, |item| {
            item.progress = progress;
            item.detail = Some(detail);
        });
    }

    pub(crate) fn finish_migration_task(&mut self, bytes: u64) {
        let Some(task_id) = self.task_sources.migration.take() else {
            return;
        };
        let progress = if bytes > 0 {
            TaskProgress::Bytes {
                done: bytes,
                total: bytes,
            }
        } else {
            TaskProgress::Fraction(1.0)
        };
        let _ = self.tasks.set_progress(task_id, progress);
        let _ = self.finish_task(task_id);
    }

    pub(crate) fn fail_migration_task(&mut self, error: &str) {
        let Some(task_id) = self.task_sources.migration.take() else {
            return;
        };
        let detail = self
            .l10n
            .text_with("game-migration-failed", &[("error", error)]);
        let _ = self.fail_task(task_id, detail);
    }

    /// Cancels active source tasks when the account state is reset or logged
    /// out, and drops their stale retry callbacks.
    pub(crate) fn cleanup_media_task_sources(&mut self) {
        let mut ids = Vec::new();
        ids.extend(self.task_sources.chat_uploads.drain());
        ids.extend(
            self.task_sources
                .chat_uploads_by_message
                .drain()
                .map(|(_, task_id)| task_id),
        );
        for (_, queue) in self.task_sources.inventory_uploads.drain() {
            ids.extend(queue);
        }
        ids.extend(
            self.task_sources
                .record_actions
                .drain()
                .map(|(_, entry)| entry.task_id),
        );
        ids.extend(self.task_sources.downloads.drain());
        if let Some(task_id) = self.task_sources.migration.take() {
            ids.push(task_id);
        }
        ids.sort_unstable();
        ids.dedup();
        for task_id in ids {
            if !self.tasks.active().iter().any(|item| item.id == task_id) {
                continue;
            }
            let _ = self.tasks.update(task_id, |item| {
                item.can_cancel = false;
                item.can_retry = false;
            });
            let _ = self.mark_task_cancelled(task_id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prefs::Prefs;
    use crate::tasks::TaskStatus;

    fn runtime() -> tokio::runtime::Runtime {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap()
    }

    fn test_root(runtime: &tokio::runtime::Runtime, demo: bool) -> Root {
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
            demo,
            wake: Arc::new(Mutex::new(None)),
            session_cache: test_session_cache(),
        };
        let mut root = Root::demo(backend);
        root.demo = demo;
        root.l10n = Localizer::new(Language::En);
        root.me_id = "U-me".into();
        root.page = Page::Inventory;
        root.window_hidden = false;
        root
    }

    fn record(id: &str, name: &str, kind: &str, path: Option<&str>) -> Record {
        Record {
            id: id.into(),
            owner_id: Some("U-me".into()),
            owner_name: Some("Me".into()),
            name: name.into(),
            record_type: Some(kind.into()),
            path: path.map(str::to_string),
            ..Record::default()
        }
    }

    fn active_task(root: &Root, kind: TaskKind) -> Option<&crate::tasks::TaskItem> {
        root.tasks().active().iter().find(|item| item.kind == kind)
    }

    #[test]
    fn chat_upload_progress_and_finish_follow_media_events() {
        let runtime = runtime();
        let mut root = test_root(&runtime, false);
        let task_id = root.start_chat_upload_task(ChatUploadSource::Bytes {
            peer_id: "U-peer".into(),
            filename: "note.txt".into(),
            mime: "text/plain".into(),
            data: Arc::new(b"hello".to_vec()),
            duration_ms: None,
        });
        let item = root.tasks().get(task_id).expect("task");
        assert_eq!(item.kind, TaskKind::ChatUpload);
        assert_eq!(item.destination, Some(TaskDestination::Chats));
        assert!(item.can_retry);
        assert!(!item.can_cancel);

        root.attach_chat_upload_message(Some(task_id), "MSG-1");
        root.on_net(net::Event::MediaProgress {
            id: "MSG-1".into(),
            stage: UploadStage::Preprocessing,
            done: 0,
            total: 2,
        });
        assert_eq!(
            root.tasks().get(task_id).unwrap().progress,
            TaskProgress::Fraction(0.15)
        );
        root.on_net(net::Event::MediaProgress {
            id: "MSG-1".into(),
            stage: UploadStage::Uploading,
            done: 1,
            total: 2,
        });
        let item = root.tasks().get(task_id).unwrap();
        assert_eq!(item.progress, TaskProgress::Bytes { done: 1, total: 2 });
        assert_eq!(
            item.detail.as_deref(),
            Some(root.l10n.text("media-stage-uploading").as_str())
        );
        root.on_net(net::Event::MediaSent {
            id: "MSG-1".into(),
            thumbnail: None,
        });
        let item = root.tasks().get(task_id).expect("history");
        assert_eq!(item.status, TaskStatus::Succeeded);
        assert_eq!(item.progress, TaskProgress::Fraction(1.0));
        assert!(!root.tasks().has_active());
    }

    #[test]
    fn chat_upload_failure_is_retryable_and_retry_starts_new_task() {
        let runtime = runtime();
        let mut root = test_root(&runtime, false);
        let task_id = root.start_chat_upload_task(ChatUploadSource::Bytes {
            peer_id: "U-peer".into(),
            filename: "note.txt".into(),
            mime: "text/plain".into(),
            data: Arc::new(b"hello".to_vec()),
            duration_ms: None,
        });
        root.attach_chat_upload_message(Some(task_id), "MSG-fail");
        root.on_net(net::Event::MediaFailed {
            id: "MSG-fail".into(),
            error: "rejected".into(),
        });
        let item = root.tasks().get(task_id).expect("history");
        assert!(matches!(item.status, TaskStatus::Failed(_)));
        assert!(item.can_retry);
        assert!(!item.can_cancel);
        assert!(root.retry_task(task_id));
        assert!(
            root.tasks()
                .active()
                .iter()
                .any(|item| item.kind == TaskKind::ChatUpload)
        );
        root.cleanup_media_task_sources();
        assert!(!root.tasks().has_active());
        assert!(root.tasks().history().iter().any(|item| {
            item.kind == TaskKind::ChatUpload && item.status == TaskStatus::Cancelled
        }));
    }

    #[test]
    fn demo_chat_upload_starts_and_completes_without_stuck_task() {
        let runtime = runtime();
        let mut root = test_root(&runtime, true);
        root.me_id = "U-me".into();
        root.store = Some(Store::in_memory().expect("store"));
        root.selected_peer = Some("U-peer".into());
        root.prepare_media_async(
            "U-peer".into(),
            "note.txt".into(),
            "text/plain".into(),
            b"hello".to_vec(),
            None,
            None,
        );
        assert!(active_task(&root, TaskKind::ChatUpload).is_some());
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        loop {
            root.drain_ui_events(None);
            if !root
                .tasks()
                .active()
                .iter()
                .any(|item| item.kind == TaskKind::ChatUpload)
            {
                break;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "demo chat upload task stayed active"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(root.tasks().history().iter().any(|item| {
            item.kind == TaskKind::ChatUpload && item.status == TaskStatus::Succeeded
        }));
    }

    #[test]
    fn chat_upload_prepare_failure_and_timeout_clear_active_tasks() {
        let runtime = runtime();
        let mut root = test_root(&runtime, false);
        let first = root.start_chat_upload_task(ChatUploadSource::Bytes {
            peer_id: "U-peer".into(),
            filename: "a.txt".into(),
            mime: "text/plain".into(),
            data: Arc::new(b"a".to_vec()),
            duration_ms: None,
        });
        root.fail_chat_upload_prepare(Some(first), "bad data");
        assert!(matches!(
            root.tasks().get(first).map(|item| &item.status),
            Some(TaskStatus::Failed(_))
        ));

        let second = root.start_chat_upload_task(ChatUploadSource::Bytes {
            peer_id: "U-peer".into(),
            filename: "b.txt".into(),
            mime: "text/plain".into(),
            data: Arc::new(b"b".to_vec()),
            duration_ms: None,
        });
        root.attach_chat_upload_message(Some(second), "MSG-timeout");
        root.media_pending_id = Some("MSG-timeout".into());
        root.media_deadline = Some(std::time::Instant::now() - Duration::from_secs(1));
        root.on_ui_event(UiEvent::MediaTimeout("MSG-timeout".into()));
        assert!(matches!(
            root.tasks().get(second).map(|item| &item.status),
            Some(TaskStatus::Failed(_))
        ));
        assert!(!root.tasks().has_active());
    }

    #[test]
    fn inventory_upload_tracks_progress_finish_fail_and_retry() {
        let runtime = runtime();
        let mut root = test_root(&runtime, false);
        root.inventory_path = "Inventory".into();
        root.begin_inventory_upload("Inventory".into(), PathBuf::from("note.txt"));
        let task_id = active_task(&root, TaskKind::InventoryUpload)
            .expect("active upload task")
            .id;
        let item = root.tasks().get(task_id).unwrap();
        assert_eq!(item.destination, Some(TaskDestination::Inventory));
        assert!(item.can_retry);
        root.on_net(net::Event::InventoryProgress {
            path: "Inventory".into(),
            stage: UploadStage::Uploading,
            done: 1,
            total: 3,
        });
        let item = root.tasks().get(task_id).unwrap();
        assert_eq!(item.progress, TaskProgress::Bytes { done: 1, total: 3 });
        assert_eq!(
            item.detail.as_deref(),
            Some(
                root.l10n
                    .text_with(
                        "inventory-stage-uploading",
                        &[("done", "1"), ("total", "3")],
                    )
                    .as_str()
            )
        );
        // An unrelated failure for another path does not affect this upload.
        root.on_net(net::Event::InventoryFailed {
            path: "Other".into(),
            error: ApiError::Local("nope".into()),
        });
        assert!(
            root.tasks()
                .get(task_id)
                .is_some_and(|item| item.status == TaskStatus::Running)
        );
        root.on_net(net::Event::InventoryUploaded {
            path: "Inventory".into(),
            record: record("R-file", "note.txt", "object", Some("Inventory")),
        });
        assert_eq!(
            root.tasks().get(task_id).map(|item| item.status.clone()),
            Some(TaskStatus::Succeeded)
        );

        root.begin_inventory_upload("Inventory".into(), PathBuf::from("fail.txt"));
        let failed = active_task(&root, TaskKind::InventoryUpload)
            .expect("active upload")
            .id;
        root.on_net(net::Event::InventoryFailed {
            path: "Inventory".into(),
            error: ApiError::Local("upload boom".into()),
        });
        let item = root.tasks().get(failed).expect("history");
        assert!(matches!(item.status, TaskStatus::Failed(_)));
        assert!(item.can_retry);
        assert!(root.retry_task(failed));
        assert!(active_task(&root, TaskKind::InventoryUpload).is_some());
        root.cleanup_media_task_sources();
        assert!(!root.tasks().has_active());
    }

    #[test]
    fn inventory_upload_demo_shortcut_does_not_spawn_task() {
        let runtime = runtime();
        let mut root = test_root(&runtime, true);
        root.inventory_path = "Inventory".into();
        root.on_ui_event(UiEvent::UploadPicked(Some(PathBuf::from("note.txt"))));
        assert!(active_task(&root, TaskKind::InventoryUpload).is_none());
        assert!(root.tasks().history().is_empty());
    }

    #[test]
    fn concurrent_downloads_finish_and_fail_independently() {
        let runtime = runtime();
        let mut root = test_root(&runtime, false);
        let first =
            root.start_download_task("task-download-title", "one.bin", TaskDestination::Inventory);
        let second =
            root.start_download_task("task-download-title", "two.bin", TaskDestination::Chats);
        let item = root.tasks().get(first).unwrap();
        assert_eq!(item.kind, TaskKind::Download);
        assert_eq!(item.destination, Some(TaskDestination::Inventory));
        assert!(item.can_retry);
        assert!(!item.can_cancel);
        root.on_download_ready_task(Some(first), Some("network down"));
        assert!(matches!(
            root.tasks().get(first).map(|item| &item.status),
            Some(TaskStatus::Failed(_))
        ));
        assert!(
            root.tasks()
                .get(second)
                .is_some_and(|item| item.status == TaskStatus::Running)
        );
        root.on_download_ready_task(Some(second), None);
        assert_eq!(
            root.tasks().get(second).map(|item| item.status.clone()),
            Some(TaskStatus::Succeeded)
        );
        root.cleanup_media_task_sources();
    }

    #[test]
    fn download_retry_reinvokes_the_same_download() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let mut root = test_root(&runtime, false);
        root.begin_download_picked(
            "not-an-asset-url".into(),
            "file.bin".into(),
            PathBuf::from("file.bin"),
        );
        let task_id = active_task(&root, TaskKind::Download)
            .expect("active download")
            .id;
        root.on_download_ready_task(Some(task_id), Some("failed"));
        assert!(root.tasks().get(task_id).is_some_and(|item| item.can_retry));
        assert!(root.retry_task(task_id));
        let retried = active_task(&root, TaskKind::Download).expect("retried download");
        assert_ne!(retried.id, task_id);
        root.cleanup_media_task_sources();
        assert!(!root.tasks().has_active());
    }

    #[test]
    fn preview_image_save_task_finishes_and_fails() {
        let runtime = runtime();
        let mut root = test_root(&runtime, false);
        let saved =
            root.start_download_task("task-download-image-title", "pic", TaskDestination::Chats);
        root.on_preview_image_save_task(Some(saved), &Ok(Some(PathBuf::from("pic.png"))));
        assert_eq!(
            root.tasks().get(saved).map(|item| item.status.clone()),
            Some(TaskStatus::Succeeded)
        );
        let not_image =
            root.start_download_task("task-download-image-title", "pic2", TaskDestination::Chats);
        root.on_preview_image_save_task(Some(not_image), &Ok(None));
        assert!(matches!(
            root.tasks().get(not_image).map(|item| &item.status),
            Some(TaskStatus::Failed(_))
        ));
        let failed =
            root.start_download_task("task-download-image-title", "pic3", TaskDestination::Chats);
        root.on_preview_image_save_task(Some(failed), &Err("disk full".into()));
        let item = root.tasks().get(failed).expect("history");
        assert!(matches!(item.status, TaskStatus::Failed(_)));
        assert!(item.can_retry);
        root.cleanup_media_task_sources();
    }

    #[test]
    fn record_actions_track_steps_seq_and_failures() {
        let runtime = runtime();
        let mut root = test_root(&runtime, false);
        root.inventory_all_records = true;
        root.all_records = Arc::new(vec![
            record("R-folder", "Folder", "directory", Some("Inventory")),
            record("R-dir", "Sub", "directory", Some("Inventory")),
            record("R-one", "One", "object", Some("Inventory")),
            record("R-two", "Two", "object", Some("Inventory")),
            record("R-broken", "Lost", "object", Some("Inventory\\Missing")),
        ]);

        root.inventory_all_records = true;
        root.all_records_checked.insert("R-one".into());
        root.all_records_checked.insert("R-two".into());
        root.start_delete_selected_many();
        root.delete_stage = 3;
        root.delete_ack = true;
        root.delete_confirm = "DELETE".into();
        root.confirm_delete_many();
        let task_id = active_task(&root, TaskKind::Delete)
            .expect("delete task")
            .id;
        let item = root.tasks().get(task_id).unwrap();
        assert_eq!(item.destination, Some(TaskDestination::Inventory));
        assert_eq!(item.progress, TaskProgress::Steps { done: 0, total: 2 });
        assert!(!item.can_retry);
        let seq = root.all_records_action_seq;
        // Stale sequence completions do not affect the task.
        root.on_net(net::Event::RecordAction {
            seq: seq.wrapping_sub(1),
            kind: net::RecordActionKind::Delete,
            error: None,
        });
        assert!(
            root.tasks()
                .get(task_id)
                .is_some_and(|item| item.status == TaskStatus::Running)
        );
        root.on_net(net::Event::RecordAction {
            seq,
            kind: net::RecordActionKind::Delete,
            error: None,
        });
        assert_eq!(
            root.tasks().get(task_id).map(|item| item.status.clone()),
            Some(TaskStatus::Succeeded)
        );
        assert_eq!(
            root.tasks().get(task_id).unwrap().progress,
            TaskProgress::Steps { done: 2, total: 2 }
        );

        // Move task fails and stays non-retryable.
        root.all_records_busy = false;
        root.inventory_all_records = true;
        root.move_all_record("R-one".into(), "Inventory\\Sub".into());
        let move_task = active_task(&root, TaskKind::Move).expect("move task").id;
        let move_seq = root.all_records_action_seq;
        root.on_net(net::Event::RecordAction {
            seq: move_seq,
            kind: net::RecordActionKind::Move,
            error: Some(ApiError::Local("move failed".into())),
        });
        let item = root.tasks().get(move_task).expect("history");
        assert!(matches!(item.status, TaskStatus::Failed(_)));
        assert!(!item.can_retry);

        // Repair is retryable.
        root.all_records_busy = false;
        root.repair_all_record_path("R-broken");
        let repair_task = active_task(&root, TaskKind::Repair)
            .expect("repair task")
            .id;
        let repair_seq = root.all_records_action_seq;
        root.on_net(net::Event::RecordAction {
            seq: repair_seq,
            kind: net::RecordActionKind::Repair,
            error: Some(ApiError::Local("repair failed".into())),
        });
        let item = root.tasks().get(repair_task).expect("history");
        assert!(matches!(item.status, TaskStatus::Failed(_)));
        assert!(item.can_retry);
        root.all_records_busy = false;
        root.page = Page::Chats;
        assert!(root.retry_task(repair_task));
        assert!(active_task(&root, TaskKind::Repair).is_some());
        root.cleanup_media_task_sources();
        assert!(!root.tasks().has_active());
    }

    #[test]
    fn record_action_demo_shortcuts_do_not_spawn_tasks() {
        let runtime = runtime();
        let mut root = test_root(&runtime, true);
        root.inventory_all_records = true;
        root.all_records = Arc::new(vec![
            record("R-one", "One", "object", Some("Inventory")),
            record("R-folder", "Folder", "directory", Some("Inventory")),
        ]);
        root.move_all_record("R-one".into(), "Inventory\\Folder".into());
        assert!(root.tasks().active().is_empty());
        assert!(root.tasks().history().is_empty());
    }

    #[test]
    fn migration_progress_failure_retry_and_cleanup() {
        let runtime = runtime();
        let base = std::env::temp_dir().join(format!(
            "resonitex-task-migration-test-{}-{}",
            std::process::id(),
            uuid::Uuid::new_v4().simple()
        ));
        let data_from = base.join("data");
        let cache_from = base.join("cache");
        let data_to = base.join("data-new");
        let cache_to = base.join("cache-new");
        std::fs::create_dir_all(&data_from).unwrap();
        std::fs::create_dir_all(&cache_from).unwrap();
        std::fs::write(data_from.join("file.bin"), b"hello").unwrap();
        std::fs::write(cache_from.join("cache.bin"), b"cache").unwrap();

        let mut root = test_root(&runtime, false);
        let task_id = root.start_migration_task(
            data_from.clone(),
            cache_from.clone(),
            data_to.clone(),
            cache_to.clone(),
        );
        let item = root.tasks().get(task_id).expect("task");
        assert_eq!(item.kind, TaskKind::Migration);
        assert_eq!(item.destination, Some(TaskDestination::SettingsGame));
        assert!(item.can_retry);
        assert!(!item.can_cancel);
        root.on_migration_progress("file.bin", 5, 10);
        let item = root.tasks().get(task_id).unwrap();
        assert_eq!(item.progress, TaskProgress::Bytes { done: 5, total: 10 });
        assert_eq!(
            item.detail.as_deref(),
            Some(
                root.l10n
                    .text_with("task-migration-copying", &[("file", "file.bin")])
                    .as_str()
            )
        );
        root.fail_migration_task("boom");
        let item = root.tasks().get(task_id).expect("history");
        assert!(matches!(item.status, TaskStatus::Failed(_)));
        assert!(item.can_retry);

        // Retry re-runs the real migration with the same paths.
        assert!(root.retry_task(task_id));
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        loop {
            root.drain_ui_events(None);
            let finished = root.tasks().history().iter().any(|item| {
                item.kind == TaskKind::Migration
                    && item.id != task_id
                    && matches!(item.status, TaskStatus::Succeeded)
            });
            if finished {
                break;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "migration retry did not finish"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(data_to.join("file.bin").is_file());
        assert!(cache_to.join("cache.bin").is_file());

        // Cleanup cancels an active migration task without hanging.
        root.game_migration.running = false;
        let active = root.start_migration_task(
            data_from,
            cache_from,
            base.join("data-new-2"),
            base.join("cache-new-2"),
        );
        root.cleanup_media_task_sources();
        assert!(matches!(
            root.tasks().get(active).map(|item| &item.status),
            Some(TaskStatus::Cancelled)
        ));
        assert!(!root.tasks().has_active());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn reset_data_clears_active_media_source_tasks() {
        let runtime = runtime();
        let mut root = test_root(&runtime, false);
        let _chat = root.start_chat_upload_task(ChatUploadSource::File {
            peer_id: "U-peer".into(),
            path: PathBuf::from("note.txt"),
            filename: "note.txt".into(),
        });
        let _download = root.start_download_task(
            "task-download-title",
            "file.bin",
            TaskDestination::Inventory,
        );
        root.begin_inventory_upload("Inventory".into(), PathBuf::from("file.txt"));
        root.inventory_all_records = true;
        root.repair_all_record_path("R-missing");
        assert!(!root.tasks().active().is_empty());
        root.reset_data();
        assert!(root.tasks().active().is_empty());
        root.cleanup_media_task_sources();
        assert!(root.tasks().active().is_empty());
    }
}
