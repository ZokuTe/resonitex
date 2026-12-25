use std::path::PathBuf;
use std::sync::Arc;

use resonite_mod::{Mod, unknown_version};
use semver::Version;

use crate::mods::{HARMONY_MOD_ID, ModAction, ModsEvent, PrereqState, RML_MOD_ID, prereq_state};
use crate::state::{Dialog, ModProgressView, ModsFilter, Page, Root};

// ---------------------------------------------------------------- actions

impl Root {
    pub(crate) fn on_mods_event(&mut self, event: ModsEvent) {
        match event {
            ModsEvent::Loaded { seq, result } => {
                if seq != self.mods_seq {
                    return;
                }
                self.mods_loading = false;
                match result {
                    Ok(loaded) => {
                        self.mods_map = loaded.mods;
                        self.invalidate_game_derived();
                        self.mods_revision = self.mods_revision.wrapping_add(1);
                        self.mods_error = None;
                        self.mods_loaded = true;
                        self.drop_stale_mod_selection();
                        if !self.demo
                            && !self.prefs.mods_auto_discovered
                            && !self.mods_discovering
                            && self.mods_effective_path().is_some_and(|path| path.is_dir())
                        {
                            self.prefs.mods_auto_discovered = true;
                            self.prefs.save();
                            self.discover_mods();
                        }
                    }
                    Err(error) => {
                        tracing::warn!(%error, "mod index request failed");
                        self.mods_error = Some(error);
                        self.mods_loaded = true;
                    }
                }
                self.sync_dirty_mods_folder();
            }
            ModsEvent::Discovered { seq, result } => {
                if seq != self.mods_discover_seq {
                    return;
                }
                self.mods_discovering = false;
                match result {
                    Ok(discovered) => {
                        let count = discovered.len().to_string();
                        self.notify_info(
                            self.l10n
                                .text_with("mods-discovered", &[("count", count.as_str())]),
                        );
                        self.reload_mods(false);
                    }
                    Err(error) => {
                        tracing::warn!(%error, "mod discovery failed");
                        self.notify_error(
                            self.l10n
                                .text_with("mods-discover-failed", &[("error", error.as_str())]),
                        );
                    }
                }
                self.sync_dirty_mods_folder();
            }
            ModsEvent::FolderChanged => {
                self.sync_mods_folder();
            }
            ModsEvent::Synced { seq, result } => {
                if seq != self.mods_sync_seq {
                    return;
                }
                self.mods_syncing = false;
                match result {
                    Ok(loaded) => {
                        self.mods_map = loaded.mods;
                        self.invalidate_game_derived();
                        self.mods_revision = self.mods_revision.wrapping_add(1);
                        self.mods_loaded = true;
                        self.mods_error = None;
                        self.drop_stale_mod_selection();
                        self.mods
                            .watch_folder(self.mods_effective_path(), self.demo);
                    }
                    Err(error) => {
                        tracing::warn!(%error, "mod folder sync failed");
                    }
                }
                self.sync_dirty_mods_folder();
            }
            ModsEvent::Progress {
                mod_id,
                name,
                version,
                progress,
            } => {
                self.mods_progress = Some(ModProgressView {
                    mod_id,
                    name,
                    version,
                    progress,
                });
            }
            ModsEvent::Finished {
                mod_id,
                name,
                action,
                version,
                result,
            } => {
                self.mods_operations.remove(&mod_id);
                self.mods_cancelling = false;
                if self
                    .mods_progress
                    .as_ref()
                    .is_some_and(|progress| progress.mod_id == mod_id)
                {
                    self.mods_progress = None;
                }
                let success = result.is_ok();
                match &result {
                    Ok(()) => {
                        let key = match action {
                            ModAction::Install => "mods-installed-done",
                            ModAction::Update => "mods-updated-done",
                            ModAction::Uninstall => "mods-uninstalled-done",
                        };
                        let mut args = vec![("name", name.as_str())];
                        let version_owned = version.clone().unwrap_or_default();
                        if !version_owned.is_empty() {
                            args.push(("version", version_owned.as_str()));
                        }
                        self.notify_info(self.l10n.text_with(key, &args));
                    }
                    Err(error) if error == "operation cancelled" => {
                        self.notify_info(self.l10n.text("mods-cancelled"));
                    }
                    Err(error) => {
                        let action_label = self.l10n.text(match action {
                            ModAction::Install => "mods-action-install",
                            ModAction::Update => "mods-action-update",
                            ModAction::Uninstall => "mods-action-uninstall",
                        });
                        self.notify_error(self.l10n.text_with(
                            "mods-op-failed",
                            &[
                                ("action", action_label.as_str()),
                                ("name", name.as_str()),
                                ("error", error.as_str()),
                            ],
                        ));
                    }
                }
                if self.mods_batch_updating {
                    let _ = success;
                    self.mods_batch_done += 1;
                    if self.mods_batch_done >= self.mods_batch_total {
                        self.mods_batch_updating = false;
                        self.mods_batch_total = 0;
                        self.mods_batch_done = 0;
                        self.reload_mods(false);
                    }
                } else if success {
                    self.reload_mods(false);
                }
                self.sync_dirty_mods_folder();
            }
        }
    }

    pub(crate) fn load_demo_mods(&mut self) {
        self.mods.watch_folder(None, true);
        self.mods_map = crate::mods::demo_mods();
        self.invalidate_game_derived();
        self.mods_revision = self.mods_revision.wrapping_add(1);
        self.mods_loaded = true;
        self.mods_loading = false;
        self.mods_error = None;
    }

    pub(crate) fn reload_mods(&mut self, bypass_cache: bool) {
        if self.demo {
            self.load_demo_mods();
            return;
        }
        self.mods_seq = self.mods_seq.wrapping_add(1);
        let seq = self.mods_seq;
        self.mods_loading = true;
        self.mods_error = None;
        let base = self.mods_base_dest();
        self.mods.watch_folder(base.clone(), self.demo);
        let manifest = self.mods_manifest_url();
        self.mods.load_all(base, manifest, bypass_cache, seq);
    }

    fn drop_stale_mod_selection(&mut self) {
        if let Some(selected) = self.mods_selected.clone()
            && !self.mods_map.contains_key(&selected)
        {
            self.mods_selected = None;
            self.mods_selected_version = None;
            return;
        }
        if let (Some(selected), Some(version)) = (
            self.mods_selected.as_deref(),
            self.mods_selected_version.as_ref(),
        ) {
            let version_valid = self
                .mods_map
                .get(selected)
                .is_some_and(|rmod| rmod.versions.contains_key(version));
            if !version_valid {
                self.mods_selected_version = None;
            }
        }
    }

    fn sync_mods_folder(&mut self) {
        if self.demo {
            return;
        }
        if self.mods_syncing
            || self.mods_loading
            || self.mods_discovering
            || !self.mods_operations.is_empty()
        {
            self.mods_folder_dirty = true;
            return;
        }
        let Some(base) = self.mods_effective_path().filter(|path| path.is_dir()) else {
            self.mods_folder_dirty = false;
            return;
        };
        self.mods_folder_dirty = false;
        self.mods_syncing = true;
        self.mods_sync_seq = self.mods_sync_seq.wrapping_add(1);
        let seq = self.mods_sync_seq;
        let manifest = self.mods_manifest_url();
        self.mods.sync(Some(base), manifest, seq);
    }

    fn sync_dirty_mods_folder(&mut self) {
        if self.mods_folder_dirty {
            self.sync_mods_folder();
        }
    }

    pub(crate) fn discover_mods(&mut self) {
        if self.demo {
            self.notify_info(self.l10n.text("mods-demo-readonly"));
            return;
        }
        if self.mods_discovering {
            return;
        }
        let Some(base) = self.mods_effective_path().filter(|path| path.is_dir()) else {
            self.notify_error(self.l10n.text("mods-path-missing"));
            return;
        };
        self.mods_discovering = true;
        self.mods_discover_seq = self.mods_discover_seq.wrapping_add(1);
        let seq = self.mods_discover_seq;
        let manifest = self.mods_manifest_url();
        self.mods.discover(Some(base), manifest, seq);
    }

    pub(crate) fn update_all_mods(&mut self) {
        if self.demo {
            self.notify_info(self.l10n.text("mods-demo-readonly"));
            return;
        }
        if self.mods_batch_updating {
            return;
        }
        let Some(base) = self.mods_effective_path().filter(|path| path.is_dir()) else {
            self.notify_error(self.l10n.text("mods-path-missing"));
            return;
        };
        let manifest = self.mods_manifest_url();
        let outdated: Vec<Mod> = self
            .mods_map
            .values()
            .filter(|rmod| rmod.has_update() && !self.mods_operations.contains_key(&rmod.id))
            .cloned()
            .collect();
        if outdated.is_empty() {
            return;
        }
        self.mods_batch_total = outdated.len();
        self.mods_batch_done = 0;
        self.mods_batch_updating = true;
        for rmod in outdated {
            let Some(version) = rmod.latest_semver().cloned() else {
                continue;
            };
            if self.mods_operations.contains_key(&rmod.id) {
                continue;
            }
            self.mods_operations
                .insert(rmod.id.clone(), ModAction::Update);
            self.mods
                .update(Some(base.clone()), manifest.clone(), rmod, version);
        }
    }

    pub(crate) fn mods_request_install(
        &mut self,
        mod_id: impl AsRef<str>,
        version: Option<Version>,
    ) {
        if self.demo {
            self.notify_info(self.l10n.text("mods-demo-readonly"));
            return;
        }
        let mod_id = mod_id.as_ref();
        let Some(rmod) = self.mods_map.get(mod_id).cloned() else {
            self.notify_error(self.l10n.text("mods-not-found"));
            return;
        };
        if rmod.is_unrecognized() {
            self.notify_error(self.l10n.text("mods-unrecognized"));
            return;
        }
        let Some(base) = self.mods_effective_path().filter(|path| path.is_dir()) else {
            self.notify_error(self.l10n.text("mods-path-missing"));
            return;
        };
        if self.mods_operations.contains_key(&rmod.id) {
            self.notify_info(self.l10n.text("mods-busy"));
            return;
        }
        let target = version
            .filter(|version| rmod.versions.contains_key(version))
            .or_else(|| rmod.latest_semver().cloned());
        let Some(target) = target else {
            self.notify_error(self.l10n.text("mods-no-version"));
            return;
        };
        let action = match rmod.installed_version.as_ref() {
            Some(installed) if installed == &target => ModAction::Install,
            Some(_) => ModAction::Update,
            None => ModAction::Install,
        };
        self.mods_operations.insert(rmod.id.clone(), action);
        self.mods_progress = None;
        self.mods_cancelling = false;
        let manifest = self.mods_manifest_url();
        match action {
            ModAction::Install => self.mods.install(Some(base), manifest, rmod, target),
            ModAction::Update => self.mods.update(Some(base), manifest, rmod, target),
            ModAction::Uninstall => unreachable!(),
        }
    }

    #[allow(dead_code)]
    fn request_uninstall_mod(&mut self, mod_id: String) {
        if self.demo {
            self.notify_info(self.l10n.text("mods-demo-readonly"));
            return;
        }
        if self.mods_operations.contains_key(&mod_id) {
            self.notify_info(self.l10n.text("mods-busy"));
            return;
        }
        self.dialog = Dialog::UninstallMod { mod_id };
    }

    pub(crate) fn uninstall_mod(&mut self, mod_id: &str) {
        self.confirm_uninstall_mod(mod_id.to_string());
    }

    fn confirm_uninstall_mod(&mut self, mod_id: String) {
        self.dialog = Dialog::None;
        let Some(rmod) = self.mods_map.get(&mod_id).cloned() else {
            return;
        };
        let Some(base) = self.mods_effective_path().filter(|path| path.is_dir()) else {
            self.notify_error(self.l10n.text("mods-path-missing"));
            return;
        };
        if self.mods_operations.contains_key(&rmod.id) {
            self.notify_info(self.l10n.text("mods-busy"));
            return;
        }
        self.mods_operations
            .insert(rmod.id.clone(), ModAction::Uninstall);
        self.mods_progress = None;
        self.mods_cancelling = false;
        let manifest = self.mods_manifest_url();
        self.mods.uninstall(Some(base), manifest, rmod);
    }

    pub(crate) fn cancel_mods_operation(&mut self) {
        if self.mods_cancelling {
            return;
        }
        self.mods_cancelling = true;
        self.mods.cancel();
    }

    fn select_mod(&mut self, id: String) {
        if self.mods_selected.as_deref() != Some(id.as_str()) {
            self.mods_selected_version = None;
        }
        self.mods_selected = Some(id);
    }

    fn close_mod_detail(&mut self) {
        self.mods_selected = None;
        self.mods_selected_version = None;
    }

    fn select_mod_version(&mut self, version: Version) {
        self.mods_selected_version = Some(version);
    }

    fn set_mods_filter(&mut self, filter: ModsFilter) {
        self.mods_filter = filter;
    }

    fn set_mods_category(&mut self, category: Option<String>) {
        self.mods_category = category;
    }

    fn toggle_mods_deprecated(&mut self) {
        self.prefs.mods_show_deprecated = !self.prefs.mods_show_deprecated;
        self.prefs.save();
    }

    pub(crate) fn mods_effective_path(&self) -> Option<PathBuf> {
        if let Some(path) = self
            .prefs
            .mods_path
            .as_deref()
            .map(str::trim)
            .filter(|path| !path.is_empty())
        {
            return Some(PathBuf::from(path));
        }
        self.game.game_dir.clone()
    }

    pub(crate) fn rml_installed(&mut self) -> bool {
        if let Some(cached) = self.rml_installed_cache {
            return cached;
        }
        let installed = (if let Some(base) = self.mods_effective_path() {
            base.join("Libraries")
                .join("ResoniteModLoader.dll")
                .is_file()
        } else {
            false
        }) || self
            .mods_map
            .get(RML_MOD_ID)
            .is_some_and(|rmod| rmod.is_installed());
        self.rml_installed_cache = Some(installed);
        installed
    }

    pub(crate) fn rml_launch_enabled(&mut self) -> bool {
        self.prefs
            .mods_rml_launch
            .unwrap_or_else(|| self.rml_installed())
    }

    pub(crate) fn mods_base_dest(&self) -> Option<PathBuf> {
        self.mods_effective_path()
    }

    pub(crate) fn mods_manifest_url(&self) -> Option<String> {
        self.prefs
            .mods_manifest_url
            .as_deref()
            .map(str::trim)
            .filter(|url| !url.is_empty())
            .map(str::to_owned)
    }

    pub(crate) fn save_mods_manifest(&mut self) {
        let raw = self.mods_manifest_input.trim().to_string();
        if raw.is_empty() {
            self.prefs.mods_manifest_url = None;
            self.prefs.save();
            self.mods_loaded = false;
            self.notify_info(self.l10n.text("mods-manifest-reset-done"));
            if self.page == Page::Mods {
                self.reload_mods(false);
            }
            return;
        }
        let parsed = reqwest::Url::parse(&raw);
        let valid = parsed
            .as_ref()
            .is_ok_and(|url| matches!(url.scheme(), "http" | "https"));
        if !valid {
            self.notify_error(self.l10n.text("mods-manifest-invalid"));
            return;
        }
        self.prefs.mods_manifest_url = Some(raw);
        self.prefs.save();
        self.mods_loaded = false;
        self.notify_info(self.l10n.text("mods-manifest-saved"));
        if self.page == Page::Mods {
            self.reload_mods(false);
        }
    }

    pub(crate) fn pick_mods_folder(&mut self) {
        self.file_dialog_request = Some(crate::state::FileDialogRequest::ModsPath);
    }

    pub(crate) fn detect_mods_path(&mut self) {
        let previous = self.prefs.mods_path.clone();
        self.game.refresh();
        self.invalidate_game_derived();
        if let Some(path) = self.game.game_dir.clone() {
            self.prefs.mods_path = None;
            self.prefs.mods_auto_discovered = false;
            self.prefs.save();
            self.invalidate_game_derived();
            self.notify_info(self.l10n.text_with(
                "mods-path-detected",
                &[("path", path.display().to_string().as_str())],
            ));
            self.mods_loaded = false;
            if self.page == Page::Mods {
                self.reload_mods(false);
            }
        } else {
            self.prefs.mods_path = previous;
            self.invalidate_game_derived();
            self.notify_error(self.l10n.text("mods-path-not-detected"));
        }
    }

    pub(crate) fn clear_mods_path_override(&mut self) {
        self.prefs.mods_path = None;
        self.prefs.mods_auto_discovered = false;
        self.prefs.save();
        self.invalidate_game_derived();
        self.mods_loaded = false;
        if self.page == Page::Mods {
            self.reload_mods(false);
        }
    }

    pub(crate) fn open_mods_folder(&mut self, child: Option<&str>) {
        let Some(base) = self.mods_effective_path().filter(|path| path.is_dir()) else {
            self.notify_error(self.l10n.text("mods-path-missing"));
            return;
        };
        let path = child.map(|child| base.join(child)).unwrap_or(base);
        if child.is_some() {
            let _ = std::fs::create_dir_all(&path);
            self.mods
                .watch_folder(self.mods_effective_path(), self.demo);
        }
        crate::state::open_external(path);
    }

    fn ensure_mods_view(&mut self) {
        let revision = self.mods_revision;
        let fresh = self.mods_view_cache.as_ref().is_some_and(|cache| {
            cache.revision == revision
                && cache.filter == self.mods_filter
                && cache.category == self.mods_category
                && cache.show_deprecated == self.prefs.mods_show_deprecated
                && cache.query == self.mods_query
        });
        if fresh {
            return;
        }
        let query = self.mods_query.trim().to_lowercase();
        let visible_count = self
            .mods_map
            .values()
            .filter(|m| self.prefs.mods_show_deprecated || !m.is_deprecated() || m.is_installed())
            .count();
        let installed_count = self
            .mods_map
            .values()
            .filter(|m| self.prefs.mods_show_deprecated || !m.is_deprecated() || m.is_installed())
            .filter(|m| m.is_installed())
            .count();
        let updates_count = self
            .mods_map
            .values()
            .filter(|m| self.prefs.mods_show_deprecated || !m.is_deprecated() || m.is_installed())
            .filter(|m| m.has_update())
            .count();
        let mut mods: Vec<Mod> = self
            .mods_map
            .values()
            .filter(|rmod| {
                if !self.prefs.mods_show_deprecated && rmod.is_deprecated() && !rmod.is_installed()
                {
                    return false;
                }
                match self.mods_filter {
                    ModsFilter::All => true,
                    ModsFilter::Installed => rmod.is_installed(),
                    ModsFilter::Updates => rmod.has_update(),
                }
            })
            .filter(|rmod| {
                self.mods_category
                    .as_deref()
                    .is_none_or(|category| rmod.category == category)
            })
            .filter(|rmod| mod_matches_query(rmod, &query))
            .cloned()
            .collect();
        mods.sort_by_cached_key(|rmod| {
            (
                if rmod.has_update() {
                    0
                } else if rmod.is_installed() {
                    1
                } else {
                    2
                },
                rmod.name.to_lowercase(),
            )
        });
        let mut categories: Vec<String> =
            self.mods_map.values().map(|m| m.category.clone()).collect();
        categories.sort();
        categories.dedup();
        self.mods_view_cache = Some(crate::state::ModsViewCache {
            query: self.mods_query.clone(),
            filter: self.mods_filter,
            category: self.mods_category.clone(),
            show_deprecated: self.prefs.mods_show_deprecated,
            revision,
            mods: Arc::new(mods),
            categories: Arc::new(categories),
            visible_count,
            installed_count,
            updates_count,
        });
    }

    fn mods_filtered(&mut self) -> Arc<Vec<Mod>> {
        self.ensure_mods_view();
        self.mods_view_cache
            .as_ref()
            .map(|cache| cache.mods.clone())
            .unwrap_or_default()
    }

    fn mods_categories(&mut self) -> Arc<Vec<String>> {
        self.ensure_mods_view();
        self.mods_view_cache
            .as_ref()
            .map(|cache| cache.categories.clone())
            .unwrap_or_default()
    }

    fn mods_counts(&mut self) -> (usize, usize, usize) {
        self.ensure_mods_view();
        self.mods_view_cache.as_ref().map_or((0, 0, 0), |cache| {
            (
                cache.visible_count,
                cache.installed_count,
                cache.updates_count,
            )
        })
    }
}

fn mod_matches_query(rmod: &Mod, query: &str) -> bool {
    if query.is_empty() {
        return true;
    }
    [
        rmod.id.as_str(),
        rmod.name.as_str(),
        rmod.description.as_str(),
        rmod.category.as_str(),
    ]
    .iter()
    .any(|value| value.to_lowercase().contains(query))
        || rmod
            .authors
            .iter()
            .any(|author| author.name.to_lowercase().contains(query))
        || rmod
            .tags
            .as_ref()
            .is_some_and(|tags| tags.iter().any(|tag| tag.to_lowercase().contains(query)))
}

struct PrereqIssue {
    mod_id: &'static str,
    label_key: &'static str,
    state: PrereqState,
    latest: Version,
}

use cpui::{FontWeight, Style, Ui};

use crate::theme;
use crate::ui::rtf::{RtfOptions, rtf_label};
use crate::ui::widgets::{icon_button, pane_frame_style, pane_style, section_label};

impl Root {
    fn mods_prereq_issues(&self) -> Vec<PrereqIssue> {
        [(RML_MOD_ID, "mods-rlm"), (HARMONY_MOD_ID, "mods-harmony")]
            .into_iter()
            .filter_map(|(mod_id, label_key)| {
                let rmod = self.mods_map.get(mod_id)?;
                let latest = rmod.latest_semver()?.clone();
                let state = prereq_state(rmod)?;
                Some(PrereqIssue {
                    mod_id,
                    label_key,
                    state,
                    latest,
                })
            })
            .collect()
    }

    pub(crate) fn mods_prereq_alert_count(&self) -> u32 {
        self.mods_prereq_issues().len() as u32
    }

    pub(crate) fn render_mods(&mut self, ui: &mut Ui<'_>) {
        let t = ui.theme();
        let filtered = self.mods_filtered();
        let selected = self
            .mods_selected
            .as_ref()
            .and_then(|id| self.mods_map.get(id))
            .cloned();
        let compact = ui.available_width() < 1000.0;
        ui.container(pane_frame_style(&t)).children(|ui| {
            if compact && selected.is_some() {
                ui.container(pane_style(&t).w_fill().min_w(0))
                    .children(|ui| {
                        self.render_mod_detail(ui, selected.as_ref().unwrap());
                    });
                return;
            }
            ui.container(pane_style(&t).w_fill().min_w(0))
                .children(|ui| {
                    ui.row()
                        .w_fill()
                        .h_fill()
                        .min_h(0)
                        .justify_center()
                        .children(|ui| {
                            ui.column()
                                .w_fill()
                                .max_w(1000)
                                .h_fill()
                                .min_h(0)
                                .children(|ui| {
                                    self.render_mods_header(ui, &filtered);
                                    self.render_mods_path_warning(ui);
                                    self.render_mods_prereq(ui);
                                    self.render_mods_progress(ui);
                                    if self.mods_loading && self.mods_map.is_empty() {
                                        ui.column()
                                            .fill()
                                            .justify_center()
                                            .items_center()
                                            .gap(8)
                                            .children(|ui| {
                                                crate::ui::loading::loading_logo(ui, 56.0);
                                                ui.heading(self.l10n.text("mods-loading"));
                                                ui.text(self.l10n.text("mods-loading-body"))
                                                    .muted();
                                            });
                                    } else if self.mods_error.is_some() && self.mods_map.is_empty()
                                    {
                                        ui.empty(self.l10n.text("mods-error-body")).children(
                                            |ui| {
                                                if ui
                                                    .button(self.l10n.text("common-retry"))
                                                    .clicked()
                                                {
                                                    self.reload_mods(false);
                                                }
                                            },
                                        );
                                    } else if filtered.is_empty() {
                                        ui.empty(self.l10n.text("mods-empty"))
                                            .icon(cpui::IconName::Package)
                                            .description(self.l10n.text("mods-empty-body"));
                                    } else {
                                        let items = filtered.clone();
                                        let selected_id = self.mods_selected.clone();
                                        ui.container(
                                            Style::column()
                                                .w_fill()
                                                .h_fill()
                                                .min_h(0)
                                                .px(18)
                                                .pb(14),
                                        )
                                        .children(|ui| {
                                            ui.list(items.len())
                                                .estimated_row_height(76)
                                                .fill()
                                                .show(|ui, index| {
                                                    self.render_mod_row(
                                                        ui,
                                                        &items[index],
                                                        selected_id.as_deref(),
                                                    );
                                                });
                                        });
                                    }
                                });
                        });
                });
            if selected.is_some() && !compact {
                ui.container(pane_style(&t).w(390)).children(|ui| {
                    self.render_mod_detail(ui, selected.as_ref().unwrap());
                });
            }
        });
    }

    fn render_mods_filter_bar(&mut self, ui: &mut Ui<'_>) {
        let categories = self.mods_categories();
        let filters_label = self.l10n.text("mods-filters");
        let categories_label = self.l10n.text("mods-categories");
        let all_label = self.l10n.text("mods-category-all");
        let deprecated_label = self.l10n.text("mods-show-deprecated");
        let filter_labels: Vec<String> = ModsFilter::ALL
            .iter()
            .map(|filter| self.l10n.text(filter.label_key()))
            .collect();
        let mut category_options: Vec<(Option<String>, String)> =
            Vec::with_capacity(categories.len() + 1);
        category_options.push((None, all_label));
        for category in categories.iter() {
            category_options.push((Some(category.clone()), category.clone()));
        }
        let mut selected_filter = self.mods_filter;
        let mut selected_category = self.mods_category.clone();
        let mut show_deprecated = self.prefs.mods_show_deprecated;
        ui.row()
            .w_fill()
            .gap(8)
            .items_center()
            .flex_wrap()
            .children(|ui| {
                let filter_changed = ui
                    .segmented(&mut selected_filter)
                    .small()
                    .aria_label(filters_label)
                    .children(|group| {
                        for (filter, label) in ModsFilter::ALL.iter().zip(filter_labels.iter()) {
                            group.item(*filter, label.as_str());
                        }
                    });
                let category_changed = ui
                    .select(&mut selected_category, &category_options)
                    .small()
                    .w(180)
                    .aria_label(categories_label)
                    .changed();
                let deprecated_changed = ui
                    .checkbox(&mut show_deprecated, deprecated_label)
                    .changed();
                if filter_changed {
                    self.set_mods_filter(selected_filter);
                }
                if category_changed {
                    self.set_mods_category(selected_category);
                }
                if deprecated_changed {
                    self.toggle_mods_deprecated();
                }
            });
    }

    fn render_mods_header(&mut self, ui: &mut Ui<'_>, _filtered: &[Mod]) {
        let (visible_count, installed, updates) = self.mods_counts();
        let subtitle = if self.demo {
            self.l10n.text("mods-subtitle-demo")
        } else if self.mods_loading {
            self.l10n.text("mods-subtitle-loading")
        } else if self.mods_error.is_some() && self.mods_map.is_empty() {
            self.l10n.text("mods-subtitle-error")
        } else {
            self.l10n.text_with(
                "mods-subtitle-count",
                &[
                    ("total", visible_count.to_string().as_str()),
                    ("installed", installed.to_string().as_str()),
                    ("updates", updates.to_string().as_str()),
                ],
            )
        };
        let title = self.l10n.text("mods-title");
        ui.column()
            .w_fill()
            .px(18)
            .pt(14)
            .pb(10)
            .gap(8)
            .children(|ui| {
                ui.row().w_fill().items_center().gap(10).children(|ui| {
                    ui.column().w_fill().gap(1).children(|ui| {
                        ui.text(title.clone()).text_size(20.0).font_semibold();
                        ui.text(subtitle.clone()).text_size(12.2).muted();
                    });
                    if icon_button(ui, "refresh", self.l10n.text("mods-refresh")) {
                        self.reload_mods(true);
                    }
                    if icon_button(ui, "search", self.l10n.text("mods-discover")) {
                        self.discover_mods();
                    }
                    if icon_button(ui, "download", self.l10n.text("mods-update-all")) {
                        self.update_all_mods();
                    }
                    if icon_button(ui, "folder", self.l10n.text("mods-open-folder")) {
                        self.open_mods_folder(Some("rml_mods"));
                    }
                });
                ui.row().w_fill().gap(8).items_center().children(|ui| {
                    let search_label = self.l10n.text("mods-search-placeholder");
                    ui.text_input(&mut self.mods_query)
                        .placeholder(search_label.clone())
                        .aria_label(search_label)
                        .w_fill();
                });
                self.render_mods_filter_bar(ui);
            });
    }

    fn render_mods_path_warning(&mut self, ui: &mut Ui<'_>) {
        if self.demo {
            return;
        }
        let effective = self.mods_effective_path();
        if effective.as_ref().is_some_and(|path| path.is_dir()) {
            return;
        }
        let (title, body) = match effective.as_ref() {
            Some(path) => (
                self.l10n.text("mods-path-invalid"),
                self.l10n.text_with(
                    "mods-path-invalid-body",
                    &[("path", path.display().to_string().as_str())],
                ),
            ),
            None => (
                self.l10n.text("mods-path-missing"),
                self.l10n.text("mods-path-missing-body"),
            ),
        };
        ui.container(Style::column().w_fill().mx(18).my(4).gap(6))
            .children(|ui| {
                ui.alert(body.clone()).title(title.clone()).warning();
                ui.row().w_fill().gap(6).flex_wrap().children(|ui| {
                    if ui
                        .button(self.l10n.text("mods-path-detect"))
                        .small()
                        .clicked()
                    {
                        self.detect_mods_path();
                    }
                    if ui
                        .button(self.l10n.text("mods-path-choose"))
                        .small()
                        .clicked()
                    {
                        self.pick_mods_folder();
                    }
                    if self.prefs.mods_path.is_some()
                        && ui
                            .button(self.l10n.text("mods-path-use-detected"))
                            .small()
                            .clicked()
                    {
                        self.clear_mods_path_override();
                    }
                });
            });
    }

    fn render_mods_prereq(&mut self, ui: &mut Ui<'_>) {
        let issues = self.mods_prereq_issues();
        if issues.is_empty() {
            return;
        }
        let warn = theme::c(theme::YELLOW);
        for issue in issues {
            let name = self.l10n.text(issue.label_key);
            let latest = issue.latest.to_string();
            let (text, action_key) = match &issue.state {
                PrereqState::Missing => (
                    self.l10n.text_with(
                        "mods-prereq-missing",
                        &[("name", name.as_str()), ("latest", latest.as_str())],
                    ),
                    "mods-install",
                ),
                PrereqState::Unknown { .. } => (
                    self.l10n.text_with(
                        "mods-prereq-unknown",
                        &[("name", name.as_str()), ("latest", latest.as_str())],
                    ),
                    "mods-install",
                ),
                PrereqState::Outdated { installed, .. } => (
                    self.l10n.text_with(
                        "mods-prereq-outdated",
                        &[
                            ("name", name.as_str()),
                            ("installed", installed.to_string().as_str()),
                            ("latest", latest.as_str()),
                        ],
                    ),
                    "mods-update",
                ),
            };
            let mod_id = issue.mod_id.to_string();
            let version = issue.latest.clone();
            ui.container(
                Style::row()
                    .w_fill()
                    .mx(18)
                    .my(4)
                    .p(10)
                    .gap(8)
                    .items_center()
                    .rounded(8.0)
                    .bg(warn.alpha(0.12))
                    .border(1, warn.alpha(0.3)),
            )
            .children(|ui| {
                ui.text(text.clone()).text_sm().w_fill();
                if ui
                    .button(self.l10n.text(action_key))
                    .small()
                    .primary()
                    .clicked()
                {
                    self.mods_request_install(mod_id.clone(), Some(version.clone()));
                }
            });
        }
    }

    fn render_mods_progress(&mut self, ui: &mut Ui<'_>) {
        let Some(progress) = &self.mods_progress else {
            return;
        };
        let label = format!(
            "{} {} — {}",
            progress.name, progress.version, progress.progress.filename
        );
        let fraction = progress.progress.total.map(|total| {
            if total == 0 {
                0.0
            } else {
                progress.progress.downloaded as f64 / total as f64
            }
        });
        let cancelling = self.mods_cancelling;
        let accent = ui.theme().accent;
        ui.row()
            .w_fill()
            .px(18)
            .py(8)
            .gap(10)
            .items_center()
            .children(|ui| {
                ui.text(label)
                    .text_size(10.5)
                    .text_color(accent)
                    .w_fill()
                    .truncate();
                ui.progress(fraction).w(160);
                if ui
                    .button(self.l10n.text("mods-cancel"))
                    .small()
                    .disabled(cancelling)
                    .clicked()
                {
                    self.cancel_mods_operation();
                }
            });
    }

    fn render_mod_row(&mut self, ui: &mut Ui<'_>, rmod: &Mod, selected_id: Option<&str>) {
        let id = rmod.id.clone();
        let is_selected = selected_id == Some(id.as_str());
        let busy = self.mods_operations.get(&id).copied();
        let demo = self.demo;
        let installed = rmod.is_installed();
        let has_update = rmod.has_update();
        let status = mod_status_label(rmod, &self.l10n);
        let status_color = mod_status_color(rmod);
        let tags = rmod
            .tags
            .clone()
            .unwrap_or_default()
            .into_iter()
            .take(2)
            .collect::<Vec<_>>();
        let t = ui.theme();
        let selected_bg = t.accent.alpha(0.10);
        let hover_bg = t.muted;
        let row = ui
            .container(Style::default().w_fill().pb(6))
            .children(|ui| {
                let (_, row) = ui
                    .row()
                    .w_fill()
                    .min_h(68)
                    .px(10)
                    .gap(10)
                    .items_center()
                    .rounded(8.0)
                    .when(is_selected, move |c| c.bg(selected_bg))
                    .hover(move |s| s.bg(hover_bg))
                    .children_with_response(|ui| {
                        ui.column().w_fill().gap(2).children(|ui| {
                            ui.row().gap(6).items_center().children(|ui| {
                                ui.text(rmod.name.clone())
                                    .font_medium()
                                    .text_size(13.0)
                                    .truncate();
                                if rmod.is_unrecognized() {
                                    ui.badge(status.clone()).danger();
                                } else if rmod.has_update() {
                                    ui.badge(status.clone()).warning();
                                } else if rmod.is_installed() {
                                    ui.badge(status.clone()).success();
                                } else {
                                    ui.badge(status.clone());
                                }
                            });
                            ui.text(rmod.description.lines().next().unwrap_or("").to_string())
                                .text_size(12.0)
                                .muted()
                                .truncate();
                            ui.row().gap(4).items_center().children(|ui| {
                                ui.text(format!(
                                    "@{}",
                                    rmod.authors.first().map(|a| a.name.as_str()).unwrap_or("?")
                                ))
                                .text_size(11.5)
                                .muted();
                                for tag in tags {
                                    ui.badge(tag);
                                }
                            });
                        });
                        let _ = status_color;
                        if let Some(action) = busy {
                            let label_key = match action {
                                ModAction::Install => "mods-action-install",
                                ModAction::Update => "mods-action-update",
                                ModAction::Uninstall => "mods-action-uninstall",
                            };
                            ui.button(self.l10n.text(label_key))
                                .small()
                                .primary()
                                .loading(true);
                        } else if !demo {
                            if !installed {
                                let latest = rmod.latest_semver().cloned();
                                if ui
                                    .button(self.l10n.text("mods-install"))
                                    .small()
                                    .primary()
                                    .clicked()
                                {
                                    self.mods_request_install(id.clone(), latest);
                                }
                            } else if has_update {
                                let latest = rmod.latest_semver().cloned();
                                if ui
                                    .button(self.l10n.text("mods-update"))
                                    .small()
                                    .primary()
                                    .clicked()
                                {
                                    self.mods_request_install(id.clone(), latest);
                                }
                            }
                            if installed {
                                if ui
                                    .button(self.l10n.text("mods-uninstall"))
                                    .small()
                                    .ghost()
                                    .clicked()
                                {
                                    self.dialog = Dialog::UninstallMod { mod_id: id.clone() };
                                }
                            }
                        }
                    });
                row
            });
        if row.clicked() {
            self.select_mod(id);
        }
    }

    fn render_mod_detail(&mut self, ui: &mut Ui<'_>, rmod: &Mod) {
        let id = rmod.id.clone();
        let installed = rmod.installed_version.clone();
        let selected_version = rmod
            .selected_version(self.mods_selected_version.as_ref())
            .cloned();
        let version_data = selected_version
            .as_ref()
            .and_then(|version| rmod.versions.get(version))
            .cloned();
        let busy = self.mods_operations.get(&id).copied();
        let demo = self.demo;
        let description = rmod.description.clone();
        let authors: Vec<String> = rmod
            .authors
            .iter()
            .map(|a| {
                if let Some(url) = &a.url {
                    format!("{} <{}>", a.name, url)
                } else {
                    a.name.clone()
                }
            })
            .collect();
        let website = rmod.website.clone();
        let source = rmod.source_location.clone();
        let tags = rmod.tags.clone().unwrap_or_default();
        let platforms = rmod.platforms.clone().unwrap_or_default();
        let version_choices: Vec<(Version, String)> = rmod
            .versions
            .keys()
            .rev()
            .map(|v| {
                let label = if v == &unknown_version() {
                    self.l10n.text("mods-unknown-version")
                } else {
                    v.to_string()
                };
                (v.clone(), label)
            })
            .collect();
        let mut choice = selected_version.clone().unwrap_or_else(|| {
            rmod.latest_semver()
                .cloned()
                .unwrap_or_else(|| unknown_version())
        });
        ui.column().w_fill().h_fill().children(|ui| {
            ui.row().w_fill().p(8).gap(6).items_center().children(|ui| {
                ui.text(self.l10n.text("mods-details")).font_medium();
                ui.spacer();
                if icon_button(ui, "x", self.l10n.text("mods-detail-close")) {
                    self.close_mod_detail();
                }
            });
            ui.scroll().fill().children(|ui| {
                ui.column().w_fill().p(14).gap(10).children(|ui| {
                    rtf_label(
                        ui,
                        &rmod.name,
                        RtfOptions::new(19.0, 25.0, theme::TEXT).weight(FontWeight::SEMIBOLD),
                    );
                    if !version_choices.is_empty()
                        && ui.select(&mut choice, &version_choices).changed()
                    {
                        self.select_mod_version(choice.clone());
                    }
                    if let Some(version) = &selected_version {
                        let installed_text = match &installed {
                            Some(v) => self.l10n.text_with(
                                "mods-installed-version",
                                &[("version", v.to_string().as_str())],
                            ),
                            None => self.l10n.text("mods-not-installed"),
                        };
                        ui.row().w_fill().gap(6).children(|ui| {
                            ui.text(format!("{} {version}", self.l10n.text("mods-version")))
                                .text_sm()
                                .muted();
                            ui.spacer();
                            ui.text(installed_text).text_sm().muted();
                        });
                    }
                    if !demo {
                        ui.row().w_fill().gap(6).flex_wrap().children(|ui| {
                            if let Some(action) = busy {
                                let label_key = match action {
                                    ModAction::Install => "mods-action-install",
                                    ModAction::Update => "mods-action-update",
                                    ModAction::Uninstall => "mods-action-uninstall",
                                };
                                ui.button(self.l10n.text(label_key))
                                    .primary()
                                    .small()
                                    .loading(true);
                            } else if let Some(version) = &selected_version {
                                let is_downgrade =
                                    installed.as_ref().is_some_and(|current| version < current);
                                let label = if installed.is_none() {
                                    self.l10n.text("mods-install")
                                } else if is_downgrade {
                                    self.l10n.text_with(
                                        "mods-downgrade-to",
                                        &[("version", version.to_string().as_str())],
                                    )
                                } else if installed.as_ref() == Some(version) {
                                    self.l10n.text("mods-reinstall")
                                } else {
                                    self.l10n.text_with(
                                        "mods-update-to",
                                        &[("version", version.to_string().as_str())],
                                    )
                                };
                                if ui.button(label).primary().small().clicked() {
                                    self.mods_request_install(id.clone(), Some(version.clone()));
                                }
                            }
                            if installed.is_some()
                                && ui
                                    .button(self.l10n.text("mods-uninstall"))
                                    .small()
                                    .danger()
                                    .disabled(busy.is_some())
                                    .clicked()
                            {
                                self.dialog = Dialog::UninstallMod { mod_id: id.clone() };
                            }
                        });
                    }
                    if !description.trim().is_empty() {
                        section_label(ui, &self.l10n.text("mods-description"));
                        rtf_label(
                            ui,
                            &description,
                            RtfOptions::new(theme::FS_SMALL, 18.0, theme::TEXT_DIM)
                                .message()
                                .selectable(true),
                        );
                    }
                    if !authors.is_empty() {
                        section_label(ui, &self.l10n.text("mods-authors"));
                        ui.text(authors.join(", ")).text_sm().muted();
                    }
                    if let Some(url) = website {
                        if ui
                            .button(self.l10n.text("mods-website"))
                            .link()
                            .small()
                            .clicked()
                        {
                            crate::state::open_external(url);
                        }
                    }
                    if let Some(url) = source {
                        if ui
                            .button(self.l10n.text("mods-source"))
                            .link()
                            .small()
                            .clicked()
                        {
                            crate::state::open_external(url);
                        }
                    }
                    if !tags.is_empty() || !platforms.is_empty() {
                        section_label(ui, &self.l10n.text("mods-tags"));
                        ui.row().w_fill().flex_wrap().gap(4).children(|ui| {
                            for tag in tags.into_iter().chain(platforms) {
                                ui.badge(tag);
                            }
                        });
                    }
                    if let Some(version) = version_data.clone() {
                        if !version.artifacts.is_empty() {
                            section_label(ui, &self.l10n.text("mods-artifacts"));
                            for artifact in &version.artifacts {
                                let sha = artifact.sha256.clone();
                                ui.container(
                                    Style::column()
                                        .w_fill()
                                        .p(8)
                                        .gap(2)
                                        .rounded(6.0)
                                        .bg(ui.theme().background),
                                )
                                .children(|ui| {
                                    ui.row().w_fill().gap(6).items_center().children(|ui| {
                                        ui.text(artifact.display_name()).text_sm().truncate();
                                        ui.spacer();
                                        let copy_label = self.l10n.text("mods-copy-id");
                                        if ui
                                            .button(copy_label.clone())
                                            .ghost()
                                            .small()
                                            .icon(crate::ui::widgets::map_icon("copy"))
                                            .icon_only()
                                            .tooltip(copy_label)
                                            .clicked()
                                        {
                                            self.copy_to_clipboard(sha.clone());
                                        }
                                    });
                                    if let Some(location) = &artifact.install_location {
                                        ui.text(location.clone()).text_size(10.5).muted();
                                    }
                                    ui.text(sha.clone()).mono().text_size(9.5).muted();
                                });
                            }
                        }
                        if !version.dependencies.is_empty() {
                            section_label(ui, &self.l10n.text("mods-dependencies"));
                            for (dep, req) in &version.dependencies {
                                ui.text(format!("{dep} {req}")).text_sm().muted();
                            }
                        }
                        if !version.conflicts.is_empty() {
                            section_label(ui, &self.l10n.text("mods-conflicts"));
                            for (dep, req) in &version.conflicts {
                                ui.text(format!("{dep} {req}")).text_sm().muted();
                            }
                        }
                        if let Some(changelog) =
                            version.changelog.clone().filter(|c| !c.trim().is_empty())
                        {
                            section_label(ui, &self.l10n.text("mods-changelog"));
                            ui.text(changelog).text_sm().muted();
                        }
                        if let Some(url) = version.release_url.clone() {
                            if ui
                                .button(self.l10n.text("mods-release"))
                                .link()
                                .small()
                                .clicked()
                            {
                                crate::state::open_external(url);
                            }
                        }
                    }
                });
            });
        });
    }
}

fn mod_status_label(rmod: &Mod, l10n: &crate::i18n::Localizer) -> String {
    if rmod.is_unrecognized() {
        l10n.text("mods-unrecognized-status")
    } else if rmod.has_update() {
        l10n.text("mods-update-available")
    } else if rmod.is_installed() {
        l10n.text("mods-installed")
    } else {
        l10n.text("mods-not-installed")
    }
}

fn mod_status_color(rmod: &Mod) -> u32 {
    if rmod.is_unrecognized() {
        theme::YELLOW
    } else if rmod.has_update() {
        theme::accent()
    } else if rmod.is_installed() {
        theme::GREEN
    } else {
        theme::TEXT_MUTED
    }
}
