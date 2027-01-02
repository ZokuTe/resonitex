//! Task-center hooks for media, inventory, download and migration operations.
//!
//! The task model lives in `crate::tasks`; the root wrappers in
//! `state/task_actions.rs` own terminal/action transitions. This module only
//! maps existing media/inventory/download/migration events onto tasks and
//! remembers the small amount of state needed for retry or cleanup.

use super::*;
use crate::net::UploadStage;
use crate::tasks::{StartTask, TaskDestination, TaskId, TaskKind, TaskProgress, TaskStatus};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

#[derive(Default)]
pub(crate) struct MediaTaskSources {
    chat_uploads: HashSet<TaskId>,
    chat_uploads_by_message: HashMap<String, TaskId>,
    chat_failed_message_tasks: HashMap<String, TaskId>,
    inventory_uploads: HashMap<u64, TaskId>,
    next_inventory_upload_id: u64,
    record_actions: HashMap<u64, RecordActionTask>,
    downloads: HashSet<TaskId>,
    migration: Option<TaskId>,
    migration_token_seq: u64,
    migration_active_token: Option<u64>,
    migration_worker_token: Option<u64>,
}

impl MediaTaskSources {
    fn allocate_inventory_upload_id(&mut self) -> u64 {
        self.next_inventory_upload_id = self.next_inventory_upload_id.wrapping_add(1);
        self.next_inventory_upload_id
    }

    pub(crate) fn begin_migration_token(&mut self) -> u64 {
        self.migration_token_seq = self.migration_token_seq.wrapping_add(1);
        let token = self.migration_token_seq;
        self.migration_active_token = Some(token);
        token
    }

    pub(crate) fn migration_token_active(&self, token: u64) -> bool {
        self.migration_active_token == Some(token)
    }

    pub(crate) fn chat_upload_message_known(&self, message_id: &str) -> bool {
        self.chat_uploads_by_message.contains_key(message_id)
    }

    pub(crate) fn record_action_active(&self) -> bool {
        !self.record_actions.is_empty()
    }

    pub(crate) fn inventory_upload_known(&self, upload_id: u64) -> bool {
        self.inventory_uploads.contains_key(&upload_id)
    }

    pub(crate) fn migration_worker_alive(&self) -> bool {
        self.migration_worker_token.is_some()
    }

    pub(crate) fn finish_migration_worker(&mut self, token: u64) {
        if self.migration_worker_token == Some(token) {
            self.migration_worker_token = None;
        }
    }

    fn clear_migration_token(&mut self) -> bool {
        self.migration_active_token.take().is_some()
    }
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
        UploadStage::Uploading => {
            let ratio = if total > 0 {
                done.min(total) as f32 / total as f32
            } else {
                0.0
            };
            // Keep uploading inside a stage band above preprocessing and below
            // saving so done=0 never dips below the preprocessing floor.
            TaskProgress::Fraction(0.15 + ratio * 0.75)
        }
        UploadStage::Saving => TaskProgress::Fraction(0.95),
    }
}

fn display_name(raw: &str, fallback: &str) -> String {
    let cleaned: String = raw.chars().filter(|ch| !ch.is_control()).collect();
    let cleaned = cleaned.trim();
    if cleaned.is_empty() {
        fallback.to_string()
    } else {
        cleaned.to_string()
    }
}

impl Root {
    /// Reads a picked attachment on a worker thread and feeds it into the
    /// regular media preparation/upload flow. Also used by chat-upload retry.
    pub(crate) fn spawn_media_pick_read(&mut self, peer_id: String, path: PathBuf) {
        let generation = self.data_generation;
        let fallback = self.l10n.text("inventory-type-file");
        let tx = self.ui_tx.clone();
        std::thread::spawn(move || {
            let raw_filename = path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or(fallback.as_str());
            let filename = display_name(raw_filename, &fallback);
            let mime = crate::inventory::mime_for(&filename).to_string();
            if let Ok(metadata) = std::fs::metadata(&path)
                && metadata.len() > 25 * 1024 * 1024
            {
                tracing::warn!(path = %path.display(), "attachment is too large");
                let _ = tx.send_blocking(UiEvent::MediaPickFailed {
                    generation,
                    peer_id,
                    path,
                    filename,
                    too_large: true,
                    error: String::new(),
                });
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
                    let _ = tx.send_blocking(UiEvent::MediaPickFailed {
                        generation,
                        peer_id,
                        path,
                        filename,
                        too_large: false,
                        error: error.to_string(),
                    });
                }
            }
        });
    }

    pub(crate) fn start_chat_upload_task(&mut self, source: ChatUploadSource) -> TaskId {
        let fallback = self.l10n.text("inventory-type-file");
        let filename = match &source {
            ChatUploadSource::File { filename, .. } | ChatUploadSource::Bytes { filename, .. } => {
                display_name(filename, &fallback)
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
            .chat_failed_message_tasks
            .remove(message_id);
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
        let active = self.task_sources.chat_uploads_by_message.remove(message_id);
        let failed = self
            .task_sources
            .chat_failed_message_tasks
            .remove(message_id);
        if let Some(task_id) = active {
            self.finish_chat_upload_task(task_id);
        } else if let Some(task_id) = failed {
            self.reconcile_failed_chat_upload_sent(task_id);
        }
    }

    pub(crate) fn on_chat_upload_failed(&mut self, message_id: &str, error: &str) {
        if let Some(task_id) = self.task_sources.chat_uploads_by_message.remove(message_id) {
            self.task_sources
                .chat_failed_message_tasks
                .insert(message_id.to_string(), task_id);
            let detail = self
                .l10n
                .text_with("task-upload-failed", &[("error", error)]);
            self.fail_chat_upload_task(task_id, detail);
        }
    }

    pub(crate) fn fail_chat_upload_timeout(&mut self, message_id: &str) {
        if let Some(task_id) = self.task_sources.chat_uploads_by_message.remove(message_id) {
            self.task_sources
                .chat_failed_message_tasks
                .insert(message_id.to_string(), task_id);
            let detail = self.l10n.text("task-upload-timeout");
            self.fail_chat_upload_task(task_id, detail);
        }
    }

    fn reconcile_failed_chat_upload_sent(&mut self, task_id: TaskId) {
        let Some(item) = self.tasks.get(task_id).cloned() else {
            return;
        };
        if self
            .tasks
            .active()
            .iter()
            .any(|active| active.id == task_id)
        {
            self.finish_chat_upload_task(task_id);
            return;
        }
        if !matches!(item.status, TaskStatus::Failed(_) | TaskStatus::Cancelled) {
            return;
        }
        let _ = self.dismiss_task(task_id);
        // Replace the timed-out/failed entry with a clean success row: do not
        // carry the old failure/timeout detail onto a succeeded task.
        let replacement = self.tasks.start(
            StartTask::new(TaskKind::ChatUpload, item.title)
                .progress(TaskProgress::Fraction(1.0))
                .destination(item.destination.unwrap_or(TaskDestination::Chats))
                .can_cancel(false)
                .can_retry(false),
        );
        let _ = self.finish_task(replacement);
    }

    /// Records a chat upload failure that has no useful retry payload, so no
    /// large captured buffer is retained by a retry callback.
    pub(crate) fn fail_chat_upload_without_retry(&mut self, filename: &str, error: &str) {
        let fallback = self.l10n.text("inventory-type-file");
        let filename = display_name(filename, &fallback);
        let title = self
            .l10n
            .text_with("task-chat-upload-title", &[("name", filename.as_str())]);
        let detail = self
            .l10n
            .text_with("task-upload-failed", &[("error", error)]);
        let task_id = self.tasks.start(
            StartTask::new(TaskKind::ChatUpload, title)
                .detail(detail.clone())
                .progress(TaskProgress::Fraction(0.05))
                .destination(TaskDestination::Chats)
                .can_cancel(false)
                .can_retry(false),
        );
        let _ = self.fail_task(task_id, detail);
    }

    fn finish_chat_upload_task(&mut self, task_id: TaskId) {
        self.task_sources.chat_uploads.remove(&task_id);
        self.task_sources
            .chat_uploads_by_message
            .retain(|_, id| *id != task_id);
        self.task_sources
            .chat_failed_message_tasks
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
        let upload_id = self.task_sources.allocate_inventory_upload_id();
        if self.demo {
            self.net.send(Command::UploadInventory {
                upload_id,
                path,
                local,
            });
            return;
        }
        let fallback = self.l10n.text("inventory-type-file");
        let raw_filename = local
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or(fallback.as_str());
        let filename = display_name(raw_filename, &fallback);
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
            .insert(upload_id, task_id);
        let retry_path = path.clone();
        let retry_local = local.clone();
        self.net.send(Command::UploadInventory {
            upload_id,
            path,
            local,
        });
        self.set_task_retry(task_id, move |root| {
            root.begin_inventory_upload(retry_path, retry_local);
        });
    }

    pub(crate) fn on_inventory_upload_progress(
        &mut self,
        upload_id: u64,
        stage: UploadStage,
        done: u64,
        total: u64,
    ) {
        let Some(&task_id) = self.task_sources.inventory_uploads.get(&upload_id) else {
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

    pub(crate) fn finish_inventory_upload(&mut self, upload_id: u64) {
        let Some(task_id) = self.task_sources.inventory_uploads.remove(&upload_id) else {
            return;
        };
        let _ = self
            .tasks
            .set_progress(task_id, TaskProgress::Fraction(1.0));
        let _ = self.finish_task(task_id);
    }

    pub(crate) fn fail_inventory_upload(&mut self, upload_id: u64, error: &str) {
        let Some(task_id) = self.task_sources.inventory_uploads.remove(&upload_id) else {
            return;
        };
        let detail = self
            .l10n
            .text_with("task-upload-failed", &[("error", error)]);
        let _ = self.fail_task(task_id, detail);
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

    #[cfg(test)]
    pub(crate) fn start_repair_record_task(&mut self, seq: u64, id: &str, total: u64) {
        let folders = self.repair_folders_for(id).unwrap_or_default();
        self.start_repair_record_task_with_folders(seq, id, total, folders);
    }

    pub(crate) fn start_repair_record_task_with_folders(
        &mut self,
        seq: u64,
        id: &str,
        total: u64,
        folders: Vec<(String, String)>,
    ) {
        let name = self.record_display_name(id);
        let title = self
            .l10n
            .text_with("task-repair-title", &[("name", name.as_str())]);
        self.start_record_action_task(
            seq,
            TaskKind::Repair,
            title,
            total,
            Some((id.to_string(), folders)),
        );
    }

    fn start_record_action_task(
        &mut self,
        seq: u64,
        kind: TaskKind,
        title: String,
        total: u64,
        repair: Option<(String, Vec<(String, String)>)>,
    ) {
        let total = total.max(1);
        let task_id = self.tasks.start(
            StartTask::new(kind, title)
                .progress(TaskProgress::Steps { done: 0, total })
                .destination(TaskDestination::Inventory)
                .can_cancel(false)
                .can_retry(repair.is_some()),
        );
        self.task_sources
            .record_actions
            .insert(seq, RecordActionTask { task_id, total });
        if let Some((id, folders)) = repair {
            self.set_repair_retry(task_id, id, folders);
        }
    }

    fn set_repair_retry(&mut self, task_id: TaskId, id: String, folders: Vec<(String, String)>) {
        self.set_task_retry(task_id, move |root| {
            root.retry_repair_record_path(&id, &folders);
        });
    }

    /// Starts a fresh repair task that immediately fails visibly. Used when
    /// retry validation or a busy guard rejects the retried attempt.
    pub(crate) fn start_failed_repair_retry_task(
        &mut self,
        id: &str,
        folders: Vec<(String, String)>,
        error: &str,
    ) {
        let name = self.record_display_name(id);
        let title = self
            .l10n
            .text_with("task-repair-title", &[("name", name.as_str())]);
        let detail = self
            .l10n
            .text_with("task-action-failed", &[("error", error)]);
        let task_id = self.tasks.start(
            StartTask::new(TaskKind::Repair, title)
                .detail(detail.clone())
                .progress(TaskProgress::Steps { done: 0, total: 1 })
                .destination(TaskDestination::Inventory)
                .can_cancel(false)
                .can_retry(true),
        );
        self.set_repair_retry(task_id, id.to_string(), folders);
        let _ = self.fail_task(task_id, detail);
    }

    pub(crate) fn cancel_record_action_task(&mut self, seq: u64) {
        let Some(entry) = self.task_sources.record_actions.remove(&seq) else {
            return;
        };
        let _ = self.tasks.update(entry.task_id, |item| {
            item.can_cancel = false;
            item.can_retry = false;
        });
        let _ = self.mark_task_cancelled(entry.task_id);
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
        if self.task_sources.migration_worker_alive() {
            self.notify_error(self.l10n.text("game-migration-running-reason"));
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
        self.start_game_migration_run(data_from, cache_from, data_to, cache_to);
    }

    fn start_game_migration_run(
        &mut self,
        data_from: PathBuf,
        cache_from: PathBuf,
        data_to: PathBuf,
        cache_to: PathBuf,
    ) {
        if self.task_sources.migration_worker_alive() {
            return;
        }
        self.game_migration = GameMigration {
            running: true,
            label: String::new(),
            copied: 0,
            total: 0,
            error: None,
        };
        let token = self.task_sources.begin_migration_token();
        self.task_sources.migration_worker_token = Some(token);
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
                        token,
                        label: progress.label,
                        copied: progress.copied,
                        total: progress.total,
                    });
                },
            );
            let _ = tx.send_blocking(UiEvent::GameMigrationDone {
                token,
                result,
                data_to: data_to_for_task,
                cache_to: cache_to_for_task,
            });
        });
    }

    /// Retries a failed migration through validation. Validation/running
    /// failures create a fresh failed task instead of silently consuming the
    /// retry history entry.
    pub(crate) fn retry_game_migration(
        &mut self,
        data_from: PathBuf,
        cache_from: PathBuf,
        data_to: PathBuf,
        cache_to: PathBuf,
    ) {
        if self.game_migration.running || self.task_sources.migration_worker_alive() {
            let error = self.l10n.text("game-migration-running-reason");
            self.start_failed_migration_retry_task(
                &error, data_from, cache_from, data_to, cache_to,
            );
            return;
        }
        if let Err(error) =
            crate::game::validate_migration(&data_from, &data_to, &cache_from, &cache_to)
        {
            self.notify_error(
                self.l10n
                    .text_with("game-migration-failed", &[("error", error.as_str())]),
            );
            self.start_failed_migration_retry_task(
                &error, data_from, cache_from, data_to, cache_to,
            );
            return;
        }
        self.start_game_migration_run(data_from, cache_from, data_to, cache_to);
    }

    fn start_failed_migration_retry_task(
        &mut self,
        error: &str,
        data_from: PathBuf,
        cache_from: PathBuf,
        data_to: PathBuf,
        cache_to: PathBuf,
    ) {
        let title = self.l10n.text("game-migration-title");
        let detail = self
            .l10n
            .text_with("game-migration-failed", &[("error", error)]);
        let task_id = self.tasks.start(
            StartTask::new(TaskKind::Migration, title)
                .detail(detail.clone())
                .progress(TaskProgress::Indeterminate)
                .destination(TaskDestination::SettingsGame)
                .can_cancel(false)
                .can_retry(true),
        );
        self.set_task_retry(task_id, move |root| {
            root.retry_game_migration(data_from, cache_from, data_to, cache_to);
        });
        let _ = self.fail_task(task_id, detail);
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
            root.retry_game_migration(data_from, cache_from, data_to, cache_to);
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
        self.task_sources.clear_migration_token();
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
        self.task_sources.clear_migration_token();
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
        ids.extend(
            self.task_sources
                .chat_failed_message_tasks
                .drain()
                .map(|(_, task_id)| task_id),
        );
        ids.extend(
            self.task_sources
                .inventory_uploads
                .drain()
                .map(|(_, id)| id),
        );
        ids.extend(
            self.task_sources
                .record_actions
                .drain()
                .map(|(_, entry)| entry.task_id),
        );
        ids.extend(self.task_sources.downloads.drain());
        let had_active_migration = self.task_sources.clear_migration_token();
        if let Some(task_id) = self.task_sources.migration.take() {
            ids.push(task_id);
        }
        if had_active_migration {
            self.game_migration = GameMigration::default();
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

    /// Central reset/logout cleanup: cancel active source tasks and disable all
    /// retry actions (dropping captured payloads) while preserving finished
    /// entries in the recent history for context.
    pub(crate) fn cleanup_task_sources_on_reset(&mut self) {
        self.cleanup_media_task_sources();
        self.disable_task_retries();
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
        let progress = item.progress.fraction().expect("fraction");
        assert!((progress - 0.525).abs() < 1e-6, "got {progress}");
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
        root.media_pending.insert(
            "MSG-timeout".into(),
            std::time::Instant::now() - Duration::from_secs(1),
        );
        root.on_ui_event(UiEvent::MediaTimeout("MSG-timeout".into()));
        assert!(matches!(
            root.tasks().get(second).map(|item| &item.status),
            Some(TaskStatus::Failed(_))
        ));
        assert!(!root.tasks().has_active());
    }

    fn inventory_upload_id_for(root: &Root, task_id: TaskId) -> u64 {
        root.task_sources
            .inventory_uploads
            .iter()
            .find_map(|(upload_id, id)| (*id == task_id).then_some(*upload_id))
            .expect("upload id for task")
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
        let upload_id = inventory_upload_id_for(&root, task_id);
        let item = root.tasks().get(task_id).unwrap();
        assert_eq!(item.destination, Some(TaskDestination::Inventory));
        assert!(item.can_retry);
        root.on_net(net::Event::InventoryProgress {
            upload_id: Some(upload_id),
            path: "Inventory".into(),
            stage: UploadStage::Uploading,
            done: 0,
            total: 3,
        });
        let item = root.tasks().get(task_id).unwrap();
        assert_eq!(item.progress, TaskProgress::Fraction(0.15));
        root.on_net(net::Event::InventoryProgress {
            upload_id: Some(upload_id),
            path: "Inventory".into(),
            stage: UploadStage::Uploading,
            done: 1,
            total: 3,
        });
        let item = root.tasks().get(task_id).unwrap();
        let progress = item.progress.fraction().expect("fraction");
        assert!((progress - 0.4).abs() < 1e-6, "got {progress}");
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
        // Folder/link failures (no upload id) and failures for another upload
        // id never affect this upload task.
        root.on_net(net::Event::InventoryFailed {
            upload_id: None,
            path: "Inventory".into(),
            error: ApiError::Local("folder failed".into()),
        });
        root.on_net(net::Event::InventoryFailed {
            upload_id: Some(upload_id.wrapping_add(99)),
            path: "Inventory".into(),
            error: ApiError::Local("nope".into()),
        });
        assert!(
            root.tasks()
                .get(task_id)
                .is_some_and(|item| item.status == TaskStatus::Running)
        );
        root.on_net(net::Event::InventoryUploaded {
            upload_id: None,
            path: "Inventory".into(),
            record: record("R-folder", "Folder", "directory", Some("Inventory")),
        });
        assert!(
            root.tasks()
                .get(task_id)
                .is_some_and(|item| item.status == TaskStatus::Running)
        );
        root.on_net(net::Event::InventoryUploaded {
            upload_id: Some(upload_id),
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
        let failed_upload = inventory_upload_id_for(&root, failed);
        root.on_net(net::Event::InventoryFailed {
            upload_id: Some(failed_upload),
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
    fn concurrent_same_path_inventory_uploads_are_independent() {
        let runtime = runtime();
        let mut root = test_root(&runtime, false);
        root.inventory_path = "Inventory".into();
        root.begin_inventory_upload("Inventory".into(), PathBuf::from("a.txt"));
        let first = active_task(&root, TaskKind::InventoryUpload)
            .expect("first upload")
            .id;
        let first_upload = inventory_upload_id_for(&root, first);
        root.begin_inventory_upload("Inventory".into(), PathBuf::from("b.txt"));
        let second = active_task(&root, TaskKind::InventoryUpload)
            .expect("second upload")
            .id;
        let second_upload = inventory_upload_id_for(&root, second);
        assert_ne!(first_upload, second_upload);

        root.on_net(net::Event::InventoryProgress {
            upload_id: Some(second_upload),
            path: "Inventory".into(),
            stage: UploadStage::Saving,
            done: 1,
            total: 1,
        });
        assert_eq!(
            root.tasks().get(second).unwrap().progress,
            TaskProgress::Fraction(0.95)
        );
        assert_eq!(
            root.tasks().get(first).unwrap().progress,
            TaskProgress::Fraction(0.05)
        );
        root.on_net(net::Event::InventoryUploaded {
            upload_id: Some(first_upload),
            path: "Inventory".into(),
            record: record("R-a", "a.txt", "object", Some("Inventory")),
        });
        assert_eq!(
            root.tasks().get(first).map(|item| item.status.clone()),
            Some(TaskStatus::Succeeded)
        );
        assert!(
            root.tasks()
                .get(second)
                .is_some_and(|item| item.status == TaskStatus::Running)
        );
        root.on_net(net::Event::InventoryFailed {
            upload_id: Some(second_upload),
            path: "Inventory".into(),
            error: ApiError::Local("boom".into()),
        });
        assert!(matches!(
            root.tasks().get(second).map(|item| &item.status),
            Some(TaskStatus::Failed(_))
        ));
    }

    #[test]
    fn concurrent_chat_uploads_track_each_message_and_timeouts() {
        let runtime = runtime();
        let mut root = test_root(&runtime, false);
        let a = root.start_chat_upload_task(ChatUploadSource::Bytes {
            peer_id: "U-peer".into(),
            filename: "a.txt".into(),
            mime: "text/plain".into(),
            data: Arc::new(b"a".to_vec()),
            duration_ms: None,
        });
        let b = root.start_chat_upload_task(ChatUploadSource::Bytes {
            peer_id: "U-peer".into(),
            filename: "b.txt".into(),
            mime: "text/plain".into(),
            data: Arc::new(b"b".to_vec()),
            duration_ms: None,
        });
        root.attach_chat_upload_message(Some(a), "MSG-A");
        root.attach_chat_upload_message(Some(b), "MSG-B");
        root.media_pending.insert(
            "MSG-A".into(),
            std::time::Instant::now() + Duration::from_secs(120),
        );
        root.media_pending.insert(
            "MSG-B".into(),
            std::time::Instant::now() + Duration::from_secs(120),
        );

        // Out-of-order progress stays per message and per task.
        root.on_net(net::Event::MediaProgress {
            id: "MSG-B".into(),
            stage: UploadStage::Uploading,
            done: 1,
            total: 2,
        });
        root.on_net(net::Event::MediaProgress {
            id: "MSG-A".into(),
            stage: UploadStage::Uploading,
            done: 0,
            total: 2,
        });
        assert_eq!(
            root.tasks().get(a).unwrap().progress,
            TaskProgress::Fraction(0.15)
        );
        assert!(
            root.tasks().get(b).unwrap().progress.fraction().unwrap() > 0.15,
            "B progress was overwritten"
        );
        assert!(
            root.media_progress_by_id.contains_key("MSG-A")
                && root.media_progress_by_id.contains_key("MSG-B")
        );
        assert!(root.media_progress.is_some());

        // Failing B leaves A running with its progress visible.
        root.on_net(net::Event::MediaFailed {
            id: "MSG-B".into(),
            error: "rejected".into(),
        });
        assert!(matches!(
            root.tasks().get(b).map(|item| &item.status),
            Some(TaskStatus::Failed(_))
        ));
        assert!(
            root.tasks()
                .get(a)
                .is_some_and(|item| item.status == TaskStatus::Running)
        );
        assert!(!root.media_pending.contains_key("MSG-B"));
        assert!(root.media_pending.contains_key("MSG-A"));
        assert!(!root.media_progress_by_id.contains_key("MSG-B"));
        assert!(root.media_progress.is_some());

        // Stale timeout for the failed message does not touch A.
        root.on_ui_event(UiEvent::MediaTimeout("MSG-B".into()));
        assert!(
            root.tasks()
                .get(a)
                .is_some_and(|item| item.status == TaskStatus::Running)
        );
        assert!(root.media_pending.contains_key("MSG-A"));
        assert!(root.media_progress.is_some());

        root.on_net(net::Event::MediaSent {
            id: "MSG-A".into(),
            thumbnail: None,
        });
        assert_eq!(
            root.tasks().get(a).map(|item| item.status.clone()),
            Some(TaskStatus::Succeeded)
        );
        assert!(root.media_pending.is_empty());
        assert!(root.media_progress_by_id.is_empty());
        assert!(root.media_progress.is_none());

        // A stale queued timeout for the sent message is ignored.
        let c = root.start_chat_upload_task(ChatUploadSource::Bytes {
            peer_id: "U-peer".into(),
            filename: "c.txt".into(),
            mime: "text/plain".into(),
            data: Arc::new(b"c".to_vec()),
            duration_ms: None,
        });
        root.attach_chat_upload_message(Some(c), "MSG-C");
        root.media_pending.insert(
            "MSG-C".into(),
            std::time::Instant::now() + Duration::from_secs(120),
        );
        root.on_ui_event(UiEvent::MediaTimeout("MSG-A".into()));
        assert!(
            root.tasks()
                .get(c)
                .is_some_and(|item| item.status == TaskStatus::Running)
        );
        assert!(root.media_pending.contains_key("MSG-C"));

        // Progress refreshes only the matching message deadline.
        root.media_pending.insert(
            "MSG-C".into(),
            std::time::Instant::now() - Duration::from_secs(1),
        );
        root.on_net(net::Event::MediaProgress {
            id: "MSG-C".into(),
            stage: UploadStage::Uploading,
            done: 1,
            total: 2,
        });
        assert!(
            root.media_pending
                .get("MSG-C")
                .is_some_and(|deadline| *deadline > std::time::Instant::now())
        );
        root.on_ui_event(UiEvent::MediaTimeout("MSG-C".into()));
        assert!(
            root.tasks()
                .get(c)
                .is_some_and(|item| item.status == TaskStatus::Running)
        );
        assert!(root.media_progress.is_some());

        // Expiring the deadline fails C and clears its progress.
        root.media_pending.insert(
            "MSG-C".into(),
            std::time::Instant::now() - Duration::from_secs(1),
        );
        root.on_ui_event(UiEvent::MediaTimeout("MSG-C".into()));
        assert!(matches!(
            root.tasks().get(c).map(|item| &item.status),
            Some(TaskStatus::Failed(_))
        ));
        assert!(root.media_pending.is_empty());
        assert!(root.media_progress.is_none());
        assert!(!root.tasks().has_active());
    }

    #[test]
    fn chat_file_pick_read_failure_is_visible_and_retry_fails_visibly() {
        let runtime = runtime();
        let mut root = test_root(&runtime, false);
        let base = std::env::temp_dir().join(format!(
            "resonitex-chat-pick-test-{}-{}",
            std::process::id(),
            uuid::Uuid::new_v4().simple()
        ));
        std::fs::create_dir_all(&base).unwrap();
        let missing = base.join("deleted.txt");
        root.spawn_media_pick_read("U-peer".into(), missing);
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        let failed_id = loop {
            root.drain_ui_events(None);
            if let Some(item) = root.tasks().history().iter().find(|item| {
                item.kind == TaskKind::ChatUpload && matches!(item.status, TaskStatus::Failed(_))
            }) {
                break item.id;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "deleted file pick did not fail visibly"
            );
            std::thread::sleep(Duration::from_millis(5));
        };
        let item = root.tasks().get(failed_id).expect("failed task");
        assert!(item.can_retry);
        assert!(!root.tasks().has_active());

        assert!(root.retry_task(failed_id));
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        let retried_id = loop {
            root.drain_ui_events(None);
            if let Some(item) = root.tasks().history().iter().find(|item| {
                item.kind == TaskKind::ChatUpload
                    && item.id != failed_id
                    && matches!(item.status, TaskStatus::Failed(_))
            }) {
                break item.id;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "retry of deleted file produced no visible failure"
            );
            std::thread::sleep(Duration::from_millis(5));
        };
        assert!(root.tasks().get(failed_id).is_none());
        assert!(
            root.tasks()
                .get(retried_id)
                .is_some_and(|item| matches!(item.status, TaskStatus::Failed(_)) && item.can_retry)
        );

        // Too-large files fail visibly as well.
        let large = base.join("too-large.bin");
        let file = std::fs::File::create(&large).unwrap();
        file.set_len(25 * 1024 * 1024 + 1).unwrap();
        drop(file);
        root.spawn_media_pick_read("U-peer".into(), large);
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        loop {
            root.drain_ui_events(None);
            if let Some(item) = root.tasks().history().iter().find(|item| {
                item.kind == TaskKind::ChatUpload
                    && item.id != retried_id
                    && matches!(&item.status, TaskStatus::Failed(error) if error.contains(&root.l10n.text("media-too-large")))
            }) {
                assert!(item.can_retry);
                break;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "too-large file pick did not fail visibly"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn late_media_sent_after_timeout_reconciles_store_and_tasks() {
        let runtime = runtime();
        let mut root = test_root(&runtime, false);
        root.store = Some(Store::in_memory().expect("store"));
        let me = root.me_id.clone();
        let id = "MSG-late-sent";
        root.store.as_ref().expect("store").insert_outgoing_kind(
            &me,
            "U-peer",
            "body",
            id,
            Utc::now(),
            Delivery::Pending,
            "Object",
        );
        let task_id = root.start_chat_upload_task(ChatUploadSource::Bytes {
            peer_id: "U-peer".into(),
            filename: "note.txt".into(),
            mime: "text/plain".into(),
            data: Arc::new(b"hello".to_vec()),
            duration_ms: None,
        });
        root.attach_chat_upload_message(Some(task_id), id);
        root.media_pending.insert(
            id.into(),
            std::time::Instant::now() - Duration::from_secs(1),
        );
        root.on_ui_event(UiEvent::MediaTimeout(id.into()));
        assert!(matches!(
            root.tasks().get(task_id).map(|item| &item.status),
            Some(TaskStatus::Failed(_))
        ));
        let messages = root
            .store
            .as_ref()
            .expect("store")
            .messages_between("U-peer", 10);
        assert_eq!(messages[0].delivery, Delivery::Failed);
        assert!(root.task_sources.chat_uploads_by_message.is_empty());
        assert!(root.task_sources.chat_failed_message_tasks.contains_key(id));

        // A late MediaSent must still reconcile delivery, history, and UI.
        root.on_net(net::Event::MediaSent {
            id: id.into(),
            thumbnail: None,
        });
        let messages = root
            .store
            .as_ref()
            .expect("store")
            .messages_between("U-peer", 10);
        assert_eq!(messages[0].delivery, Delivery::Sent);
        assert!(root.tasks().get(task_id).is_none());
        assert!(!root.retry_task(task_id));
        assert!(root.tasks().active().is_empty());
        assert!(root.tasks().history().iter().any(|item| {
            item.kind == TaskKind::ChatUpload
                && item.status == TaskStatus::Succeeded
                && !item.can_retry
        }));
        assert!(!root.tasks().history().iter().any(|item| {
            item.kind == TaskKind::ChatUpload && matches!(item.status, TaskStatus::Failed(_))
        }));
        assert!(root.task_sources.chat_failed_message_tasks.is_empty());
        assert!(root.media_pending.is_empty());
        assert!(root.media_progress.is_none());

        // Even with no pending/task tracking at all, MediaSent updates store.
        let orphan = "MSG-orphan-sent";
        root.store.as_ref().expect("store").insert_outgoing_kind(
            &me,
            "U-peer",
            "body",
            orphan,
            Utc::now(),
            Delivery::Pending,
            "Object",
        );
        root.on_net(net::Event::MediaSent {
            id: orphan.into(),
            thumbnail: None,
        });
        let messages = root
            .store
            .as_ref()
            .expect("store")
            .messages_between("U-peer", 10);
        assert_eq!(
            messages
                .iter()
                .find(|message| message.id == orphan)
                .expect("orphan message")
                .delivery,
            Delivery::Sent
        );
    }

    #[test]
    fn too_large_byte_upload_fails_without_retaining_retry_payload() {
        let runtime = runtime();
        let mut root = test_root(&runtime, false);
        let data = vec![0u8; crate::voice::MAX_VOICE_WAV_BYTES + 1];
        root.prepare_media_async(
            "U-peer".into(),
            "voice.wav".into(),
            "audio/wav".into(),
            data,
            Some(1),
            None,
        );
        let item = root
            .tasks()
            .history()
            .iter()
            .find(|item| item.kind == TaskKind::ChatUpload)
            .expect("failed chat upload task");
        assert!(matches!(item.status, TaskStatus::Failed(_)));
        assert!(!item.can_retry);
        assert!(!root.task_actions.contains_key(&item.id));
        assert!(!root.retry_task(item.id));
        assert!(root.tasks().active().is_empty());
        assert!(root.task_sources.chat_uploads.is_empty());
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
        // The failure handler leaves a post-action refresh in flight and busy;
        // retrying supersedes that refresh and starts a fresh guarded repair.
        let stale_refresh_seq = root.all_records_seq;
        assert!(root.all_records_busy);
        assert!(root.retry_task(repair_task));
        let active_repair = active_task(&root, TaskKind::Repair)
            .expect("retried repair")
            .id;
        assert!(root.all_records_busy);
        // A stale AllRecords response must not clear busy for the new action.
        root.on_net(net::Event::AllRecords {
            seq: stale_refresh_seq,
            records: Vec::new(),
        });
        assert!(root.all_records_busy);
        assert!(
            root.tasks()
                .get(active_repair)
                .is_some_and(|item| item.status == TaskStatus::Running)
        );
        root.cleanup_media_task_sources();
        assert!(!root.tasks().has_active());
    }

    #[test]
    fn repair_retry_after_leaving_inventory_uses_captured_folders() {
        let runtime = runtime();
        let mut root = test_root(&runtime, false);
        root.inventory_all_records = true;
        root.all_records = Arc::new(vec![record(
            "R-broken",
            "Lost",
            "object",
            Some("Inventory\\Missing"),
        )]);
        root.repair_all_record_path("R-broken");
        let failed = active_task(&root, TaskKind::Repair)
            .expect("repair task")
            .id;
        let seq = root.all_records_action_seq;
        root.on_net(net::Event::RecordAction {
            seq,
            kind: net::RecordActionKind::Repair,
            error: Some(ApiError::Local("repair failed".into())),
        });
        assert!(root.tasks().get(failed).is_some_and(|item| item.can_retry));

        // Leaving Inventory clears all_records; the captured missing-folder
        // snapshot still lets Retry start the repair from the drawer.
        root.clear_inventory_caches();
        root.page = Page::Chats;
        assert!(root.all_records.is_empty());
        assert!(root.retry_task(failed));
        assert!(root.tasks().get(failed).is_none());
        let active = active_task(&root, TaskKind::Repair).expect("retried repair");
        assert_eq!(active.status, TaskStatus::Running);
        assert!(root.all_records_busy);
        assert!(root.task_sources.record_action_active());
        root.cleanup_media_task_sources();
    }

    #[test]
    fn repair_retry_without_loaded_record_does_not_replay_stale_snapshot() {
        let runtime = runtime();
        let mut root = test_root(&runtime, false);
        root.inventory_all_records = true;
        let error = root.l10n.text("all-records-repair-unavailable");
        root.start_failed_repair_retry_task(
            "R-missing",
            vec![("Inventory".into(), "Missing".into())],
            &error,
        );
        let failed = root.tasks().history().front().expect("failed task").id;
        assert!(root.tasks().get(failed).is_some_and(|item| item.can_retry));
        assert!(root.retry_task(failed));
        assert!(root.tasks().get(failed).is_none());
        let visible = active_task(&root, TaskKind::Repair);
        assert!(visible.is_none());
        let failed_retry = root
            .tasks()
            .history()
            .iter()
            .find(|item| item.id != failed && item.kind == TaskKind::Repair)
            .expect("visible failed retry task");
        assert!(matches!(failed_retry.status, TaskStatus::Failed(_)));
        assert!(failed_retry.can_retry);
        assert!(
            failed_retry.detail.as_deref().is_some_and(
                |detail| detail.contains(&root.l10n.text("all-records-repair-unavailable"))
            ),
            "unexpected detail: {:?}",
            failed_retry.detail
        );
        assert!(!root.all_records_busy);
    }

    #[test]
    fn superseded_record_action_completion_cancels_old_task() {
        let runtime = runtime();
        let mut root = test_root(&runtime, false);
        root.start_repair_record_task(1, "R-old", 1);
        let old_task = active_task(&root, TaskKind::Repair).expect("old repair").id;
        root.start_repair_record_task(2, "R-new", 1);
        let new_task = root
            .tasks()
            .active()
            .iter()
            .find(|item| item.kind == TaskKind::Repair && item.id != old_task)
            .expect("new repair")
            .id;
        root.all_records_action_seq = 2;
        root.on_net(net::Event::RecordAction {
            seq: 1,
            kind: net::RecordActionKind::Repair,
            error: None,
        });
        assert!(matches!(
            root.tasks().get(old_task).map(|item| &item.status),
            Some(TaskStatus::Cancelled)
        ));
        assert!(
            root.tasks()
                .get(old_task)
                .is_some_and(|item| !item.can_retry)
        );
        assert!(
            root.tasks()
                .get(new_task)
                .is_some_and(|item| item.status == TaskStatus::Running)
        );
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
    fn migration_retry_validation_failure_is_visible() {
        let runtime = runtime();
        let base = std::env::temp_dir().join(format!(
            "resonitex-task-migration-invalid-{}-{}",
            std::process::id(),
            uuid::Uuid::new_v4().simple()
        ));
        let data_from = base.join("data");
        let cache_from = base.join("cache");
        let data_to = base.join("data-new");
        let cache_to = base.join("cache-new");
        std::fs::create_dir_all(&data_from).unwrap();
        std::fs::create_dir_all(&cache_from).unwrap();

        let mut root = test_root(&runtime, false);
        let failed = root.start_migration_task(
            data_from.clone(),
            cache_from.clone(),
            data_to.clone(),
            cache_to.clone(),
        );
        root.fail_migration_task("boom");
        assert!(root.tasks().get(failed).is_some_and(|item| item.can_retry));
        // Remove the source so retry validation fails.
        std::fs::remove_dir_all(&data_from).unwrap();
        assert!(root.retry_task(failed));
        assert!(root.tasks().get(failed).is_none());
        let visible = root
            .tasks()
            .history()
            .iter()
            .find(|item| item.id != failed && item.kind == TaskKind::Migration)
            .expect("visible failed migration retry");
        assert!(matches!(visible.status, TaskStatus::Failed(_)));
        assert!(visible.can_retry);
        let prefix = root
            .l10n
            .text_with("game-migration-failed", &[("error", "")]);
        assert!(
            visible
                .detail
                .as_deref()
                .is_some_and(|detail| detail.starts_with(prefix.trim_end()))
        );
        assert!(!root.game_migration.running);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn late_migration_events_after_reset_are_ignored() {
        let runtime = runtime();
        let mut root = test_root(&runtime, false);
        let base = std::env::temp_dir().join(format!(
            "resonitex-task-migration-late-{}-{}",
            std::process::id(),
            uuid::Uuid::new_v4().simple()
        ));
        let data_from = base.join("data");
        let cache_from = base.join("cache");
        std::fs::create_dir_all(&data_from).unwrap();
        std::fs::create_dir_all(&cache_from).unwrap();
        let token = root.task_sources.begin_migration_token();
        let _task = root.start_migration_task(
            data_from.clone(),
            cache_from.clone(),
            base.join("data-new"),
            base.join("cache-new"),
        );
        root.game_migration.running = true;
        root.game_migration.label = "Copying".into();
        root.game_migration.copied = 3;
        root.game_migration.total = 10;
        let data_before = root.game_data_path.clone();
        let cache_before = root.game_cache_path.clone();
        root.reset_data();
        assert!(!root.task_sources.migration_token_active(token));
        assert!(!root.game_migration.running);
        assert!(root.game_migration.label.is_empty());
        assert!(root.tasks().active().is_empty());
        assert!(root.tasks().history().iter().all(|item| !item.can_retry));
        let history_len = root.tasks().history().len();

        root.banner = None;
        root.on_ui_event(UiEvent::GameMigrationProgress {
            token,
            label: "late.bin".into(),
            copied: 9,
            total: 10,
        });
        root.on_ui_event(UiEvent::GameMigrationDone {
            token,
            result: Ok(crate::game::MigrationReport {
                files: 2,
                bytes: 20,
            }),
            data_to: base.join("late-data"),
            cache_to: base.join("late-cache"),
        });
        assert!(!root.game_migration.running);
        assert!(root.game_migration.label.is_empty());
        assert_eq!(root.game_migration.copied, 0);
        assert_eq!(root.game_migration.total, 0);
        assert_eq!(root.game_data_path, data_before);
        assert_eq!(root.game_cache_path, cache_before);
        assert!(root.banner.is_none());
        assert!(root.tasks().active().is_empty());
        assert_eq!(root.tasks().history().len(), history_len);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn old_migration_worker_blocks_new_run_until_late_done() {
        let runtime = runtime();
        let base = std::env::temp_dir().join(format!(
            "resonitex-task-migration-worker-{}-{}",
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
        let old_token = root.task_sources.begin_migration_token();
        let _old_task = root.start_migration_task(
            data_from.clone(),
            cache_from.clone(),
            data_to.clone(),
            cache_to.clone(),
        );
        root.task_sources.migration_worker_token = Some(old_token);
        root.game_migration.running = true;
        root.game_migration.label = "Copying".into();
        root.game_migration.copied = 3;
        root.game_migration.total = 10;
        let data_before = root.game_data_path.clone();
        let cache_before = root.game_cache_path.clone();
        root.reset_data();
        assert!(!root.game_migration.running);
        assert!(root.task_sources.migration_worker_alive());
        assert!(!root.task_sources.migration_token_active(old_token));
        assert!(root.tasks().active().is_empty());
        assert!(root.tasks().history().iter().all(|item| !item.can_retry));
        let reset_history_len = root.tasks().history().len();

        // New migration start is blocked while the old worker is still alive.
        root.banner = None;
        root.begin_game_migration(
            data_from.clone(),
            cache_from.clone(),
            data_to.clone(),
            cache_to.clone(),
        );
        assert!(!root.game_migration.running);
        assert!(root.tasks().active().is_empty());
        assert_eq!(root.tasks().history().len(), reset_history_len);
        assert!(root.banner.is_some());

        // Retry is blocked too, leaving a visible failed task but no worker.
        root.retry_game_migration(
            data_from.clone(),
            cache_from.clone(),
            data_to.clone(),
            cache_to.clone(),
        );
        assert!(root.tasks().active().is_empty());
        assert!(root.tasks().history().iter().any(|item| {
            item.kind == TaskKind::Migration && matches!(item.status, TaskStatus::Failed(_))
        }));
        assert!(root.task_sources.migration_worker_alive());

        // The old worker's Done clears the guard without applying results.
        root.banner = None;
        root.on_ui_event(UiEvent::GameMigrationDone {
            token: old_token,
            result: Ok(crate::game::MigrationReport {
                files: 7,
                bytes: 99,
            }),
            data_to: base.join("late-data"),
            cache_to: base.join("late-cache"),
        });
        assert!(!root.task_sources.migration_worker_alive());
        assert!(!root.game_migration.running);
        assert!(root.game_migration.label.is_empty());
        assert_eq!(root.game_migration.copied, 0);
        assert_eq!(root.game_migration.total, 0);
        assert_eq!(root.game_data_path, data_before);
        assert_eq!(root.game_cache_path, cache_before);
        assert!(root.banner.is_none());
        assert!(!root.tasks().history().iter().any(|item| {
            item.kind == TaskKind::Migration && item.status == TaskStatus::Succeeded
        }));

        // A new migration can now start and finish normally.
        root.begin_game_migration(
            data_from.clone(),
            cache_from.clone(),
            data_to.clone(),
            cache_to.clone(),
        );
        assert!(root.game_migration.running);
        assert!(root.task_sources.migration_worker_alive());
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        loop {
            root.drain_ui_events(None);
            if root.tasks().history().iter().any(|item| {
                item.kind == TaskKind::Migration && item.status == TaskStatus::Succeeded
            }) {
                break;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "new migration after late done did not finish"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(!root.task_sources.migration_worker_alive());
        assert!(data_to.join("file.bin").is_file());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn reset_data_cancels_active_tasks_and_disables_failed_retry_callbacks() {
        let runtime = runtime();
        let mut root = test_root(&runtime, false);
        root.inventory_path = "Inventory".into();
        root.inventory_all_records = true;
        root.all_records = Arc::new(vec![
            record("R-broken", "Lost", "object", Some("Inventory\\Missing")),
            record("R-one", "One", "object", Some("Inventory")),
        ]);

        // Failed chat upload holding captured bytes.
        let data = Arc::new(b"secret attachment bytes".to_vec());
        let chat = root.start_chat_upload_task(ChatUploadSource::Bytes {
            peer_id: "U-peer".into(),
            filename: "secret.txt".into(),
            mime: "text/plain".into(),
            data: Arc::clone(&data),
            duration_ms: None,
        });
        root.attach_chat_upload_message(Some(chat), "MSG-failed");
        root.on_net(net::Event::MediaFailed {
            id: "MSG-failed".into(),
            error: "rejected".into(),
        });
        assert_eq!(Arc::strong_count(&data), 2);
        assert!(root.tasks().get(chat).is_some_and(|item| item.can_retry));

        // Failed download with a retry callback.
        let download = root.start_download_task(
            "task-download-title",
            "file.bin",
            TaskDestination::Inventory,
        );
        root.set_task_retry(download, |root| {
            root.start_download_task(
                "task-download-title",
                "again.bin",
                TaskDestination::Inventory,
            );
        });
        root.on_download_ready_task(Some(download), Some("network down"));
        assert!(
            root.tasks()
                .get(download)
                .is_some_and(|item| item.can_retry)
        );

        // Failed inventory upload.
        root.begin_inventory_upload("Inventory".into(), PathBuf::from("failed.txt"));
        let failed_upload = active_task(&root, TaskKind::InventoryUpload)
            .expect("upload task")
            .id;
        let failed_upload_id = inventory_upload_id_for(&root, failed_upload);
        root.on_net(net::Event::InventoryFailed {
            upload_id: Some(failed_upload_id),
            path: "Inventory".into(),
            error: ApiError::Local("upload failed".into()),
        });
        assert!(
            root.tasks()
                .get(failed_upload)
                .is_some_and(|item| item.can_retry)
        );

        // Failed repair.
        root.repair_all_record_path("R-broken");
        let repair = active_task(&root, TaskKind::Repair)
            .expect("repair task")
            .id;
        let seq = root.all_records_action_seq;
        root.on_net(net::Event::RecordAction {
            seq,
            kind: net::RecordActionKind::Repair,
            error: Some(ApiError::Local("repair failed".into())),
        });
        assert!(root.tasks().get(repair).is_some_and(|item| item.can_retry));

        // Active inventory upload and active chat upload too.
        root.begin_inventory_upload("Inventory".into(), PathBuf::from("file.txt"));
        let upload = root.start_chat_upload_task(ChatUploadSource::File {
            peer_id: "U-peer".into(),
            path: PathBuf::from("note.txt"),
            filename: "note.txt".into(),
        });
        root.attach_chat_upload_message(Some(upload), "MSG-active");
        root.media_pending.insert(
            "MSG-active".into(),
            std::time::Instant::now() + Duration::from_secs(120),
        );
        assert!(!root.tasks().active().is_empty());

        root.reset_data();
        assert!(root.tasks().active().is_empty());
        assert!(!root.tasks().history().is_empty());
        assert!(root.tasks().history().iter().all(|item| !item.can_retry));
        let history_len = root.tasks().history().len();
        assert_eq!(Arc::strong_count(&data), 1);
        assert!(!root.retry_task(chat));
        assert!(!root.retry_task(download));
        assert!(!root.retry_task(failed_upload));
        assert!(!root.retry_task(repair));
        assert!(root.task_sources.chat_uploads.is_empty());
        assert!(root.task_sources.chat_uploads_by_message.is_empty());
        assert!(root.task_sources.inventory_uploads.is_empty());
        assert!(root.task_sources.record_actions.is_empty());
        assert!(root.task_sources.downloads.is_empty());
        assert!(root.task_sources.migration.is_none());
        assert!(root.media_pending.is_empty());
        assert!(root.media_progress_by_id.is_empty());
        assert!(root.media_progress.is_none());

        // Late events for old jobs are ignored and do not create/fail tasks.
        root.on_net(net::Event::MediaFailed {
            id: "MSG-active".into(),
            error: "late".into(),
        });
        root.on_ui_event(UiEvent::MediaTimeout("MSG-active".into()));
        root.on_net(net::Event::InventoryFailed {
            upload_id: Some(1),
            path: "Inventory".into(),
            error: ApiError::Local("late upload".into()),
        });
        assert!(root.tasks().active().is_empty());
        assert_eq!(root.tasks().history().len(), history_len);
        assert!(root.inventory_upload.is_none());
        assert!(root.inventory_error.is_none());
        assert!(root.media_progress.is_none());
    }
}
