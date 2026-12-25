use std::path::PathBuf;
use std::sync::Arc;

use resonite_mod::{Mod, ModVersion, unknown_version};
use semver::Version;

use crate::mods::{HARMONY_MOD_ID, ModAction, ModsEvent, PrereqState, RML_MOD_ID, prereq_state};
use crate::state::{
    Dialog, ModProgressView, ModSearchEntry, ModsDetailCache, ModsDetailPrepared, ModsFilter,
    ModsPathCache, ModsSnapshot, ModsViewCache, Page, Root,
};

// ---------------------------------------------------------------- actions

impl Root {
    pub(crate) fn on_mods_event(&mut self, event: ModsEvent) {
        match event {
            ModsEvent::Loaded { seq, result } => {
                if seq != self.mods_seq {
                    return;
                }
                self.mods_loading = false;
                if self.window_hidden || self.page != Page::Mods {
                    self.mods_map = resonite_mod::ModIndex::new();
                    self.mods_view_cache = None;
                    self.mods_detail_cache = None;
                    self.mods_path_cache = None;
                    self.mods_loaded = false;
                    self.mods_error = None;
                    return;
                }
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
                if self.window_hidden || self.page != Page::Mods {
                    self.mods_map = resonite_mod::ModIndex::new();
                    self.mods_view_cache = None;
                    self.mods_detail_cache = None;
                    self.mods_path_cache = None;
                    self.mods_loaded = false;
                    return;
                }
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
                self.mods_path_cache = None;
                if self.window_hidden || self.page != Page::Mods {
                    self.mods_folder_dirty = true;
                    return;
                }
                self.sync_mods_folder();
            }
            ModsEvent::Synced { seq, result } => {
                if seq != self.mods_sync_seq {
                    return;
                }
                self.mods_syncing = false;
                if self.window_hidden || self.page != Page::Mods {
                    self.mods_map = resonite_mod::ModIndex::new();
                    self.mods_view_cache = None;
                    self.mods_detail_cache = None;
                    self.mods_path_cache = None;
                    self.mods_loaded = false;
                    if result.is_ok() {
                        self.mods_folder_dirty = true;
                    } else if let Err(error) = result {
                        tracing::warn!(%error, "mod folder sync failed");
                    }
                    return;
                }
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
                let visible = !self.window_hidden && self.page == Page::Mods;
                if self.mods_batch_updating {
                    if self.mods_batch_ids.remove(&mod_id) && self.mods_batch_ids.is_empty() {
                        self.mods_batch_updating = false;
                        if visible {
                            self.reload_mods(false);
                        } else {
                            self.mods_loaded = false;
                            self.mods_folder_dirty = true;
                        }
                    }
                } else if success {
                    if visible {
                        self.reload_mods(false);
                    } else {
                        self.mods_loaded = false;
                        self.mods_folder_dirty = true;
                    }
                }
                if visible {
                    self.sync_dirty_mods_folder();
                }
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
        self.mods_path_cache = None;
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
        self.mods_batch_ids.clear();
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
            self.mods_batch_ids.insert(rmod.id.clone());
            self.mods
                .update(Some(base.clone()), manifest.clone(), rmod, version);
        }
        if self.mods_batch_ids.is_empty() {
            self.mods_batch_updating = false;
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
        self.mods_path_cache = None;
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
        self.mods_path_cache = None;
        self.prefs.mods_path = None;
        self.prefs.mods_auto_discovered = false;
        self.prefs.save();
        self.invalidate_game_derived();
        self.mods_loaded = false;
        if self.page == Page::Mods {
            self.reload_mods(false);
        }
    }

    fn ensure_mods_path_cache(&mut self) {
        if self.mods_path_cache.is_some() {
            return;
        }
        let effective = self.mods_effective_path();
        let valid = effective.as_ref().is_some_and(|path| path.is_dir());
        self.mods_path_cache = Some(ModsPathCache { effective, valid });
    }

    pub(crate) fn open_mods_folder(&mut self, child: Option<&str>) {
        self.mods_path_cache = None;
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
        let filter = self.mods_filter;
        let show_deprecated = self.prefs.mods_show_deprecated;
        let normalized_query;
        if let Some(cache) = self.mods_view_cache.as_mut()
            && cache.revision == revision
            && cache.filter == filter
            && cache.show_deprecated == show_deprecated
            && cache.category == self.mods_category
        {
            if cache.raw_query == self.mods_query {
                return;
            }
            normalized_query = self.mods_query.trim().to_lowercase();
            if cache.query == normalized_query {
                cache.raw_query = self.mods_query.clone();
                return;
            }
        } else {
            normalized_query = self.mods_query.trim().to_lowercase();
        }

        let snapshot = match self.mods_view_cache.as_ref() {
            Some(cache) if cache.revision == revision => cache.snapshot.clone(),
            _ => Arc::new(build_mods_snapshot(&self.mods_map)),
        };
        let category = self.mods_category.as_deref();
        let mut filtered = Vec::new();
        let mut visible_count = 0;
        let mut installed_count = 0;
        let mut updates_count = 0;
        for (index, rmod) in snapshot.mods.iter().enumerate() {
            if !show_deprecated && rmod.is_deprecated() && !rmod.is_installed() {
                continue;
            }
            visible_count += 1;
            if rmod.is_installed() {
                installed_count += 1;
            }
            if rmod.has_update() {
                updates_count += 1;
            }
            let matches_filter = match filter {
                ModsFilter::All => true,
                ModsFilter::Installed => rmod.is_installed(),
                ModsFilter::Updates => rmod.has_update(),
            };
            if !matches_filter {
                continue;
            }
            if category.is_some_and(|category| rmod.category != category) {
                continue;
            }
            if !normalized_query.is_empty()
                && !snapshot.search[index]
                    .fields
                    .iter()
                    .any(|field| field.contains(normalized_query.as_str()))
            {
                continue;
            }
            filtered.push(index);
        }
        filtered.sort_by(|&a, &b| {
            let a = &snapshot.search[a];
            let b = &snapshot.search[b];
            (a.rank, a.sort_name.as_str()).cmp(&(b.rank, b.sort_name.as_str()))
        });
        self.mods_view_cache = Some(ModsViewCache {
            raw_query: self.mods_query.clone(),
            query: normalized_query,
            filter,
            category: self.mods_category.clone(),
            show_deprecated,
            revision,
            snapshot,
            filtered: Arc::new(filtered),
            visible_count,
            installed_count,
            updates_count,
        });
    }

    fn mods_view(&mut self) -> (Arc<ModsSnapshot>, Arc<Vec<usize>>) {
        self.ensure_mods_view();
        let cache = self
            .mods_view_cache
            .as_ref()
            .expect("mods view cache is initialized");
        (cache.snapshot.clone(), cache.filtered.clone())
    }

    fn mods_categories(&mut self) -> Arc<Vec<String>> {
        self.ensure_mods_view();
        self.mods_view_cache
            .as_ref()
            .map(|cache| cache.snapshot.categories.clone())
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

    fn ensure_mods_detail(&mut self, rmod: &Mod) -> Arc<ModsDetailPrepared> {
        let revision = self.mods_revision;
        let language = self.l10n.language();
        if let Some(cache) = &self.mods_detail_cache
            && cache.revision == revision
            && cache.selected_id == rmod.id
            && cache.language == language
        {
            return cache.prepared.clone();
        }
        let version_choices = rmod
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
        let authors = rmod
            .authors
            .iter()
            .map(|author| {
                if let Some(url) = &author.url {
                    format!("{} <{}>", author.name, url)
                } else {
                    author.name.clone()
                }
            })
            .collect::<Vec<_>>()
            .join(", ");
        let mut tags_platforms = Vec::new();
        if let Some(tags) = &rmod.tags {
            tags_platforms.extend(tags.iter().cloned());
        }
        if let Some(platforms) = &rmod.platforms {
            tags_platforms.extend(platforms.iter().cloned());
        }
        let prepared = Arc::new(ModsDetailPrepared {
            version_choices,
            authors,
            tags_platforms,
        });
        self.mods_detail_cache = Some(ModsDetailCache {
            revision,
            selected_id: rmod.id.clone(),
            language,
            prepared: prepared.clone(),
        });
        prepared
    }
}

fn build_mods_snapshot(mods_map: &resonite_mod::ModIndex) -> ModsSnapshot {
    let mut mods = Vec::with_capacity(mods_map.len());
    let mut by_id = std::collections::HashMap::with_capacity(mods_map.len());
    let mut search = Vec::with_capacity(mods_map.len());
    let mut categories = Vec::with_capacity(mods_map.len());
    for rmod in mods_map.values() {
        let index = mods.len();
        by_id.insert(rmod.id.clone(), index);
        let mut fields =
            Vec::with_capacity(4 + rmod.authors.len() + rmod.tags.as_ref().map_or(0, Vec::len));
        fields.push(rmod.id.to_lowercase());
        fields.push(rmod.name.to_lowercase());
        fields.push(rmod.description.to_lowercase());
        fields.push(rmod.category.to_lowercase());
        fields.extend(rmod.authors.iter().map(|author| author.name.to_lowercase()));
        if let Some(tags) = &rmod.tags {
            fields.extend(tags.iter().map(|tag| tag.to_lowercase()));
        }
        let sort_name = rmod.name.to_lowercase();
        let rank = if rmod.has_update() {
            0
        } else if rmod.is_installed() {
            1
        } else {
            2
        };
        search.push(ModSearchEntry {
            fields,
            sort_name,
            rank,
        });
        categories.push(rmod.category.clone());
        mods.push(rmod.clone());
    }
    categories.sort();
    categories.dedup();
    ModsSnapshot {
        mods,
        by_id,
        search,
        categories: Arc::new(categories),
    }
}

#[cfg(test)]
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
        let (snapshot, filtered) = self.mods_view();
        let selected_index = self
            .mods_selected
            .as_ref()
            .and_then(|id| snapshot.by_id.get(id).copied());
        let selected = selected_index.map(|index| &snapshot.mods[index]);
        let selected_prepared =
            selected_index.map(|index| self.ensure_mods_detail(&snapshot.mods[index]));
        let compact = ui.available_width() < 1000.0;
        ui.container(pane_frame_style(&t)).children(|ui| {
            if compact && let Some(rmod) = selected {
                ui.container(pane_style(&t).w_fill().min_w(0))
                    .children(|ui| {
                        self.render_mod_detail(
                            ui,
                            rmod,
                            selected_prepared.as_deref().expect("selected prepared"),
                        );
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
                                    self.render_mods_header(ui);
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
                                        ui.container(
                                            Style::column()
                                                .w_fill()
                                                .h_fill()
                                                .min_h(0)
                                                .px(18)
                                                .pb(14),
                                        )
                                        .children(|ui| {
                                            ui.list(filtered.len())
                                                .estimated_row_height(76)
                                                .fill()
                                                .show(|ui, index| {
                                                    let mod_index = filtered[index];
                                                    let rmod = &snapshot.mods[mod_index];
                                                    self.render_mod_row(
                                                        ui,
                                                        rmod,
                                                        selected_index == Some(mod_index),
                                                    );
                                                });
                                        });
                                    }
                                });
                        });
                });
            if let Some(rmod) = selected
                && !compact
            {
                ui.container(pane_style(&t).w(390)).children(|ui| {
                    self.render_mod_detail(
                        ui,
                        rmod,
                        selected_prepared.as_deref().expect("selected prepared"),
                    );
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

    fn render_mods_header(&mut self, ui: &mut Ui<'_>) {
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
        let (title, body) = {
            self.ensure_mods_path_cache();
            let Some(cache) = self.mods_path_cache.as_ref() else {
                return;
            };
            if cache.valid {
                return;
            }
            match cache.effective.as_ref() {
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
            }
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

    fn render_mod_row(&mut self, ui: &mut Ui<'_>, rmod: &Mod, is_selected: bool) {
        let id = rmod.id.clone();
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

    fn render_mod_detail(&mut self, ui: &mut Ui<'_>, rmod: &Mod, prepared: &ModsDetailPrepared) {
        let installed = rmod.installed_version.as_ref();
        let selected_version = rmod.selected_version(self.mods_selected_version.as_ref());
        let version_data: Option<&ModVersion> =
            selected_version.and_then(|version| rmod.versions.get(version));
        let busy = self.mods_operations.get(&rmod.id).copied();
        let demo = self.demo;
        let mut choice = selected_version.cloned().unwrap_or_else(|| {
            rmod.latest_semver()
                .cloned()
                .unwrap_or_else(unknown_version)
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
                    if !prepared.version_choices.is_empty()
                        && ui.select(&mut choice, &prepared.version_choices).changed()
                    {
                        self.select_mod_version(choice.clone());
                    }
                    if let Some(version) = selected_version {
                        let installed_text = match installed {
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
                            } else if !rmod.is_unrecognized()
                                && let Some(version) = selected_version
                            {
                                let is_downgrade =
                                    installed.is_some_and(|current| version < current);
                                let label = if installed.is_none() {
                                    self.l10n.text("mods-install")
                                } else if is_downgrade {
                                    self.l10n.text_with(
                                        "mods-downgrade-to",
                                        &[("version", version.to_string().as_str())],
                                    )
                                } else if installed == Some(version) {
                                    self.l10n.text("mods-reinstall")
                                } else {
                                    self.l10n.text_with(
                                        "mods-update-to",
                                        &[("version", version.to_string().as_str())],
                                    )
                                };
                                if ui.button(label).primary().small().clicked() {
                                    self.mods_request_install(
                                        rmod.id.clone(),
                                        Some(version.clone()),
                                    );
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
                                self.dialog = Dialog::UninstallMod {
                                    mod_id: rmod.id.clone(),
                                };
                            }
                        });
                    }
                    if !rmod.description.trim().is_empty() {
                        section_label(ui, &self.l10n.text("mods-description"));
                        rtf_label(
                            ui,
                            &rmod.description,
                            RtfOptions::new(theme::FS_SMALL, 18.0, theme::TEXT_DIM)
                                .message()
                                .selectable(true),
                        );
                    }
                    if !prepared.authors.is_empty() {
                        section_label(ui, &self.l10n.text("mods-authors"));
                        ui.text(&prepared.authors).text_sm().muted();
                    }
                    if let Some(url) = rmod.website.as_deref() {
                        if ui
                            .button(self.l10n.text("mods-website"))
                            .link()
                            .small()
                            .clicked()
                        {
                            crate::state::open_external(url.to_string());
                        }
                    }
                    if let Some(url) = rmod.source_location.as_deref() {
                        if ui
                            .button(self.l10n.text("mods-source"))
                            .link()
                            .small()
                            .clicked()
                        {
                            crate::state::open_external(url.to_string());
                        }
                    }
                    if !prepared.tags_platforms.is_empty() {
                        section_label(ui, &self.l10n.text("mods-tags"));
                        ui.row().w_fill().flex_wrap().gap(4).children(|ui| {
                            for tag in &prepared.tags_platforms {
                                ui.badge(tag.as_str());
                            }
                        });
                    }
                    if let Some(version) = version_data {
                        if !version.artifacts.is_empty() {
                            section_label(ui, &self.l10n.text("mods-artifacts"));
                            for artifact in &version.artifacts {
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
                                            self.copy_to_clipboard(artifact.sha256.clone());
                                        }
                                    });
                                    if let Some(location) = &artifact.install_location {
                                        ui.text(location).text_size(10.5).muted();
                                    }
                                    ui.text(&artifact.sha256).mono().text_size(9.5).muted();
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
                        if let Some(changelog) = version
                            .changelog
                            .as_deref()
                            .filter(|c| !c.trim().is_empty())
                        {
                            section_label(ui, &self.l10n.text("mods-changelog"));
                            ui.text(changelog).text_sm().muted();
                        }
                        if let Some(url) = version.release_url.as_deref() {
                            if ui
                                .button(self.l10n.text("mods-release"))
                                .link()
                                .small()
                                .clicked()
                            {
                                crate::state::open_external(url.to_string());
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{BTreeMap, HashSet};
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicU64, Ordering};

    use resonite_mod::{ModAuthor, ModIndex};

    use crate::i18n::{Language, Localizer};
    use crate::mods::ModsHandle;
    use crate::net::Net;
    use crate::prefs::Prefs;
    use crate::state::{Backend, UiEvent};

    fn demo_root() -> (Root, tokio::runtime::Runtime) {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        let handle = runtime.handle().clone();
        let (raw_tx, raw_rx) = async_channel::unbounded::<UiEvent>();
        let (net_tx, _net_rx) = tokio::sync::mpsc::unbounded_channel();
        let net = Net::spawn(&handle, "U-test".into(), net_tx).expect("net");
        let mods = ModsHandle::new(handle.clone(), raw_tx.clone(), true);
        let backend = Backend {
            runtime: handle,
            net,
            mods,
            tx: raw_tx,
            rx: Some(raw_rx),
            prefs: Prefs::for_demo(),
            demo: true,
            wake: Arc::new(Mutex::new(None)),
            session_cache: crate::state::test_session_cache(),
        };
        (Root::demo(backend), runtime)
    }

    fn temp_mods_dir(tag: &str) -> PathBuf {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let dir = std::env::temp_dir().join(format!(
            "resonitex-mods-test-{}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed),
            tag
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn v(text: &str) -> Version {
        Version::parse(text).unwrap()
    }

    fn versions(list: &[&str]) -> BTreeMap<Version, ModVersion> {
        list.iter()
            .map(|text| {
                let semver = v(text);
                (
                    semver.clone(),
                    ModVersion {
                        semver,
                        ..Default::default()
                    },
                )
            })
            .collect()
    }

    fn author(name: &str, url: Option<&str>) -> ModAuthor {
        ModAuthor {
            name: name.into(),
            url: url.map(str::to_owned),
            ..Default::default()
        }
    }

    fn search_fixture() -> ModIndex {
        let mut mods = ModIndex::new();
        mods.insert(
            "alpha".into(),
            Mod {
                id: "alpha".into(),
                name: "Alpha".into(),
                description: "Bright Light".into(),
                category: "Tools".into(),
                authors: vec![
                    author("Alice", Some("https://alice.example")),
                    author("Bob", None),
                ],
                website: Some("https://alpha.example".into()),
                source_location: Some("https://github.com/alpha".into()),
                tags: Some(vec!["shader".into()]),
                platforms: Some(vec!["windows".into()]),
                versions: versions(&["1.0.0", "2.0.0"]),
                installed_version: Some(v("1.0.0")),
                ..Default::default()
            },
        );
        mods.insert(
            "beta".into(),
            Mod {
                id: "beta".into(),
                name: "Beta".into(),
                description: "Dark".into(),
                category: "Tools".into(),
                authors: vec![author("Bob", None)],
                versions: versions(&["1.0.0"]),
                installed_version: Some(v("1.0.0")),
                ..Default::default()
            },
        );
        mods.insert(
            "beta2".into(),
            Mod {
                id: "beta2".into(),
                name: "Beta".into(),
                description: "Second Beta".into(),
                category: "Avatars".into(),
                authors: vec![author("Carol", None)],
                versions: versions(&["1.0.0"]),
                installed_version: Some(v("1.0.0")),
                ..Default::default()
            },
        );
        mods.insert(
            "delta".into(),
            Mod {
                id: "delta".into(),
                name: "Delta".into(),
                description: "Old".into(),
                category: "Worlds".into(),
                authors: vec![author("Dana", None)],
                flags: Some(vec!["deprecated".into()]),
                versions: versions(&["1.0.0"]),
                ..Default::default()
            },
        );
        mods.insert(
            "epsilon".into(),
            Mod {
                id: "epsilon".into(),
                name: "Epsilon".into(),
                description: "Old but installed".into(),
                category: "Tools".into(),
                authors: vec![author("Eve", None)],
                flags: Some(vec!["deprecated".into()]),
                versions: versions(&["1.0.0"]),
                installed_version: Some(v("1.0.0")),
                ..Default::default()
            },
        );
        mods.insert(
            "gamma".into(),
            Mod {
                id: "gamma".into(),
                name: "Gamma".into(),
                description: "Light Beam".into(),
                category: "Avatars".into(),
                authors: vec![author("Alice", None)],
                tags: Some(vec!["tool".into()]),
                versions: versions(&["1.0.0"]),
                ..Default::default()
            },
        );
        let omega = Mod::new_unrecognized("LegacyShader.dll", "rml_mods", &"d".repeat(64));
        mods.insert(omega.id.clone(), omega);
        mods
    }

    fn oracle_ids(root: &Root) -> Vec<String> {
        let query = root.mods_query.trim().to_lowercase();
        let mut mods: Vec<Mod> = root
            .mods_map
            .values()
            .filter(|rmod| {
                root.prefs.mods_show_deprecated || !rmod.is_deprecated() || rmod.is_installed()
            })
            .filter(|rmod| match root.mods_filter {
                ModsFilter::All => true,
                ModsFilter::Installed => rmod.is_installed(),
                ModsFilter::Updates => rmod.has_update(),
            })
            .filter(|rmod| {
                root.mods_category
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
        mods.into_iter().map(|rmod| rmod.id).collect()
    }

    fn oracle_counts(root: &Root) -> (usize, usize, usize) {
        let visible: Vec<&Mod> = root
            .mods_map
            .values()
            .filter(|rmod| {
                root.prefs.mods_show_deprecated || !rmod.is_deprecated() || rmod.is_installed()
            })
            .collect();
        (
            visible.len(),
            visible.iter().filter(|rmod| rmod.is_installed()).count(),
            visible.iter().filter(|rmod| rmod.has_update()).count(),
        )
    }

    fn cache_ids(root: &mut Root) -> Vec<String> {
        root.ensure_mods_view();
        let cache = root.mods_view_cache.as_ref().unwrap();
        cache
            .filtered
            .iter()
            .map(|&index| cache.snapshot.mods[index].id.clone())
            .collect()
    }

    #[test]
    fn mods_search_cache_preserves_filter_search_sort_and_counts() {
        let (mut root, _runtime) = demo_root();
        root.mods_map = search_fixture();
        root.mods_revision = 3;
        let queries = [
            "", " light ", "ALICE", "shader", "tool", "beta", "old", "zeta",
        ];
        for show in [false, true] {
            root.prefs.mods_show_deprecated = show;
            for filter in ModsFilter::ALL {
                root.mods_filter = filter;
                for category in [None, Some("Tools".to_string()), Some("Avatars".to_string())] {
                    root.mods_category = category;
                    for raw in queries {
                        root.mods_query = raw.into();
                        let expected = oracle_ids(&root);
                        let counts = oracle_counts(&root);
                        let actual = cache_ids(&mut root);
                        assert_eq!(
                            actual, expected,
                            "query={raw:?} filter={filter:?} show={show} category={:?}",
                            root.mods_category
                        );
                        let cache = root.mods_view_cache.as_ref().unwrap();
                        assert_eq!(
                            (
                                cache.visible_count,
                                cache.installed_count,
                                cache.updates_count
                            ),
                            counts
                        );
                        assert_eq!(cache.raw_query, raw);
                        assert_eq!(cache.query, raw.trim().to_lowercase());
                    }
                }
            }
        }
        root.mods_query.clear();
        root.mods_filter = ModsFilter::All;
        root.mods_category = None;
        root.prefs.mods_show_deprecated = false;
        assert_eq!(
            root.mods_categories().as_slice(),
            &["Avatars", "Tools", "Unrecognized", "Worlds"]
        );
    }

    #[test]
    fn mods_view_cache_reuses_snapshot_and_normalizes_queries() {
        let (mut root, _runtime) = demo_root();
        root.mods_map = search_fixture();
        root.mods_revision = 1;
        root.mods_query = "  Light ".into();
        root.ensure_mods_view();
        let cache = root.mods_view_cache.as_ref().unwrap();
        let snapshot_ptr = Arc::as_ptr(&cache.snapshot);
        let filtered_ptr = Arc::as_ptr(&cache.filtered);
        assert_eq!(cache.raw_query, "  Light ");
        assert_eq!(cache.query, "light");

        root.mods_query = "LIGHT".into();
        root.ensure_mods_view();
        let cache = root.mods_view_cache.as_ref().unwrap();
        assert_eq!(Arc::as_ptr(&cache.snapshot), snapshot_ptr);
        assert_eq!(Arc::as_ptr(&cache.filtered), filtered_ptr);
        assert_eq!(cache.raw_query, "LIGHT");
        assert_eq!(cache.query, "light");

        root.mods_query = "beam".into();
        root.ensure_mods_view();
        let cache = root.mods_view_cache.as_ref().unwrap();
        assert_eq!(Arc::as_ptr(&cache.snapshot), snapshot_ptr);
        assert_ne!(Arc::as_ptr(&cache.filtered), filtered_ptr);
        let filtered_ptr = Arc::as_ptr(&cache.filtered);

        root.mods_filter = ModsFilter::Installed;
        root.ensure_mods_view();
        let cache = root.mods_view_cache.as_ref().unwrap();
        assert_eq!(Arc::as_ptr(&cache.snapshot), snapshot_ptr);
        assert_ne!(Arc::as_ptr(&cache.filtered), filtered_ptr);
        let filtered_ptr = Arc::as_ptr(&cache.filtered);

        root.mods_category = Some("Tools".into());
        root.ensure_mods_view();
        let cache = root.mods_view_cache.as_ref().unwrap();
        assert_eq!(Arc::as_ptr(&cache.snapshot), snapshot_ptr);
        assert_ne!(Arc::as_ptr(&cache.filtered), filtered_ptr);

        root.mods_revision += 1;
        root.ensure_mods_view();
        let cache = root.mods_view_cache.as_ref().unwrap();
        assert_ne!(Arc::as_ptr(&cache.snapshot), snapshot_ptr);
    }

    #[test]
    fn mods_detail_cache_reuses_prepared_and_checks_revision_id_language() {
        let (mut root, _runtime) = demo_root();
        root.l10n = Localizer::new(Language::En);
        root.mods_map = search_fixture();
        root.mods_revision = 1;
        let (snapshot, _) = root.mods_view();
        let alpha = snapshot
            .mods
            .iter()
            .find(|rmod| rmod.id == "alpha")
            .unwrap();
        let prepared = root.ensure_mods_detail(alpha);
        assert_eq!(
            prepared
                .version_choices
                .iter()
                .map(|(version, label)| (version.to_string(), label.clone()))
                .collect::<Vec<_>>(),
            vec![
                ("2.0.0".to_string(), "2.0.0".to_string()),
                ("1.0.0".to_string(), "1.0.0".to_string())
            ]
        );
        assert_eq!(prepared.authors, "Alice <https://alice.example>, Bob");
        assert_eq!(
            prepared.tags_platforms,
            vec!["shader".to_string(), "windows".to_string()]
        );

        root.mods_selected_version = Some(v("1.0.0"));
        let again = root.ensure_mods_detail(alpha);
        assert!(Arc::ptr_eq(&prepared, &again));
        let cache = root.mods_detail_cache.as_ref().unwrap();
        assert_eq!(cache.revision, 1);
        assert_eq!(cache.selected_id, "alpha");
        assert_eq!(cache.language, Language::En);

        let beta = snapshot.mods.iter().find(|rmod| rmod.id == "beta").unwrap();
        let beta_prepared = root.ensure_mods_detail(beta);
        assert!(!Arc::ptr_eq(&prepared, &beta_prepared));
        assert_eq!(root.mods_detail_cache.as_ref().unwrap().selected_id, "beta");

        root.mods_revision += 1;
        let alpha_again = root.ensure_mods_detail(alpha);
        assert!(!Arc::ptr_eq(&prepared, &alpha_again));
        assert_eq!(root.mods_detail_cache.as_ref().unwrap().revision, 2);

        let omega = snapshot
            .mods
            .iter()
            .find(|rmod| rmod.is_unrecognized())
            .unwrap();
        let english = root.ensure_mods_detail(omega);
        assert_eq!(
            english.version_choices[0].1,
            root.l10n.text("mods-unknown-version")
        );
        root.l10n = Localizer::new(Language::Ja);
        let japanese = root.ensure_mods_detail(omega);
        assert!(!Arc::ptr_eq(&english, &japanese));
        assert_eq!(
            japanese.version_choices[0].1,
            root.l10n.text("mods-unknown-version")
        );
        assert_ne!(english.version_choices[0].1, japanese.version_choices[0].1);
        assert_eq!(
            root.mods_detail_cache.as_ref().unwrap().language,
            Language::Ja
        );
    }

    fn batch_mod(id: &str) -> Mod {
        let installed = v("0.0.0-a");
        let latest = unknown_version();
        let mut versions = BTreeMap::new();
        versions.insert(
            installed.clone(),
            ModVersion {
                semver: installed.clone(),
                ..Default::default()
            },
        );
        versions.insert(
            latest.clone(),
            ModVersion {
                semver: latest,
                ..Default::default()
            },
        );
        Mod {
            id: id.into(),
            name: id.into(),
            versions,
            installed_version: Some(installed),
            ..Default::default()
        }
    }

    #[test]
    fn update_all_mods_tracks_started_membership() {
        let (mut root, _runtime) = demo_root();
        root.demo = false;
        let dir = temp_mods_dir("batch");
        root.prefs.mods_path = Some(dir.display().to_string());
        root.mods_path_cache = None;
        let mut mods = ModIndex::new();
        mods.insert("a".into(), batch_mod("a"));
        mods.insert("b".into(), batch_mod("b"));
        root.mods_map = mods;
        root.mods_batch_ids.clear();
        root.mods_batch_updating = false;
        root.mods_operations.clear();
        root.mods_operations.insert("b".into(), ModAction::Update);
        root.update_all_mods();
        assert!(root.mods_batch_updating);
        assert_eq!(
            root.mods_batch_ids.iter().cloned().collect::<HashSet<_>>(),
            HashSet::from(["a".to_string()])
        );
        assert!(root.mods_operations.contains_key("a"));
        assert!(root.mods_operations.contains_key("b"));

        root.mods_batch_updating = false;
        root.mods_batch_ids = HashSet::from(["stale".to_string()]);
        root.update_all_mods();
        assert!(!root.mods_batch_updating);
        assert!(root.mods_batch_ids.is_empty());

        root.mods_operations.clear();
        root.mods_map.clear();
        root.mods_batch_updating = false;
        root.mods_batch_ids = HashSet::from(["stale".to_string()]);
        root.update_all_mods();
        assert!(!root.mods_batch_updating);
        assert!(root.mods_batch_ids.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn finished_events_only_complete_matching_batch_members() {
        let (mut root, _runtime) = demo_root();
        root.demo = false;
        root.page = Page::Mods;
        root.mods_loaded = true;
        root.mods_map = ModIndex::new();
        root.mods_folder_dirty = false;
        root.mods_batch_updating = true;
        root.mods_batch_ids = HashSet::from(["a".to_string(), "b".to_string()]);
        root.mods_operations.clear();
        root.mods_operations.insert("a".into(), ModAction::Update);
        root.mods_operations.insert("b".into(), ModAction::Update);
        root.mods_operations.insert("x".into(), ModAction::Install);
        let seq_before = root.mods_seq;

        root.on_mods_event(ModsEvent::Finished {
            mod_id: "x".into(),
            name: "X".into(),
            action: ModAction::Install,
            version: None,
            result: Ok(()),
        });
        assert!(root.mods_batch_updating);
        assert_eq!(root.mods_batch_ids.len(), 2);
        assert_eq!(root.mods_seq, seq_before);
        assert!(!root.mods_operations.contains_key("x"));

        root.on_mods_event(ModsEvent::Finished {
            mod_id: "a".into(),
            name: "A".into(),
            action: ModAction::Update,
            version: Some("2.0.0".into()),
            result: Ok(()),
        });
        assert!(root.mods_batch_updating);
        assert!(root.mods_batch_ids.contains("b"));
        assert_eq!(root.mods_seq, seq_before);

        root.on_mods_event(ModsEvent::Finished {
            mod_id: "b".into(),
            name: "B".into(),
            action: ModAction::Update,
            version: Some("2.0.0".into()),
            result: Ok(()),
        });
        assert!(!root.mods_batch_updating);
        assert!(root.mods_batch_ids.is_empty());
        assert_eq!(root.mods_seq, seq_before + 1);
        assert!(root.mods_loading);

        root.mods_batch_updating = true;
        root.mods_batch_ids = HashSet::from(["c".to_string()]);
        root.mods_operations.insert("c".into(), ModAction::Install);
        root.mods_cancelling = true;
        root.mods_progress = Some(ModProgressView {
            mod_id: "c".into(),
            name: "C".into(),
            version: "1.0.0".into(),
            progress: resonite_mod::InstallProgress {
                artifact_index: 0,
                artifact_count: 0,
                filename: "file".into(),
                downloaded: 0,
                total: None,
            },
        });
        let seq_before = root.mods_seq;
        root.on_mods_event(ModsEvent::Finished {
            mod_id: "c".into(),
            name: "C".into(),
            action: ModAction::Install,
            version: None,
            result: Err("operation cancelled".into()),
        });
        assert!(!root.mods_batch_updating);
        assert!(!root.mods_cancelling);
        assert!(root.mods_progress.is_none());
        assert_eq!(root.mods_seq, seq_before + 1);
        let cancelled = root.l10n.text("mods-cancelled");
        assert_eq!(
            root.banner.as_ref().map(|banner| banner.text.as_str()),
            Some(cancelled.as_str())
        );
    }

    #[test]
    fn mods_path_cache_skips_per_frame_stats_until_invalidated() {
        let (mut root, _runtime) = demo_root();
        let dir = temp_mods_dir("path-cache");
        root.prefs.mods_path = Some(dir.display().to_string());
        root.mods_path_cache = None;
        root.ensure_mods_path_cache();
        let cached = root.mods_path_cache.as_ref().unwrap();
        assert!(cached.valid);
        assert_eq!(cached.effective.as_deref(), Some(dir.as_path()));

        std::fs::remove_dir_all(&dir).unwrap();
        root.ensure_mods_path_cache();
        assert!(root.mods_path_cache.as_ref().unwrap().valid);

        root.on_mods_event(ModsEvent::FolderChanged);
        assert!(root.mods_path_cache.is_none());
        root.ensure_mods_path_cache();
        assert!(!root.mods_path_cache.as_ref().unwrap().valid);

        root.mods_path_cache = Some(ModsPathCache {
            effective: Some(dir.clone()),
            valid: true,
        });
        root.demo = true;
        root.reload_mods(false);
        assert!(root.mods_path_cache.is_none());

        root.mods_path_cache = Some(ModsPathCache {
            effective: Some(dir.clone()),
            valid: true,
        });
        root.prefs.mods_path = Some(dir.join("missing").display().to_string());
        root.open_mods_folder(None);
        assert!(root.mods_path_cache.is_none());

        let dir2 = temp_mods_dir("path-cache-valid");
        root.prefs.mods_path = Some(dir2.display().to_string());
        root.mods_path_cache = None;
        root.ensure_mods_path_cache();
        assert!(root.mods_path_cache.as_ref().unwrap().valid);
        std::fs::remove_dir_all(&dir2).unwrap();
        root.mods_path_cache = None;
        root.ensure_mods_path_cache();
        assert!(!root.mods_path_cache.as_ref().unwrap().valid);
    }
}
