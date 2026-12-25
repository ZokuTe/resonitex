use super::*;
use resonite_api::models::Record;
use std::sync::atomic::AtomicU64;
use std::time::Duration;

static NEXT_TEMP: AtomicU64 = AtomicU64::new(0);

fn temp_cache(tag: &str, ttl: Option<Duration>) -> (Arc<SessionCache>, PathBuf) {
    let base = std::env::temp_dir().join(format!(
        "resonitex-ram-secondary-{}-{}-{tag}",
        std::process::id(),
        NEXT_TEMP.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::remove_dir_all(&base);
    let cache = match ttl {
        Some(ttl) => SessionCache::new_at_with_page_policy(
            &base,
            [crate::session_cache::KindLimit::new(1024 * 1024, 256); 3],
            crate::session_cache::PagePolicy {
                max_bytes: 8 * 1024 * 1024,
                max_entries: 64,
                max_item_bytes: 1024 * 1024,
                ttl,
            },
        ),
        None => SessionCache::new_at(&base),
    };
    (Arc::new(cache), base)
}

fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap()
}

fn backend(runtime: &tokio::runtime::Runtime, cache: Arc<SessionCache>, demo: bool) -> Backend {
    let handle = runtime.handle().clone();
    let (raw_tx, raw_rx) = async_channel::unbounded::<UiEvent>();
    let mods = ModsHandle::new(handle.clone(), raw_tx.clone(), true);
    Backend {
        runtime: handle,
        net: Net::offline(),
        mods,
        tx: raw_tx,
        rx: Some(raw_rx),
        prefs: Prefs::for_demo(),
        demo,
        wake: Arc::new(Mutex::new(None)),
        session_cache: cache,
    }
}

fn real_root(cache: Arc<SessionCache>) -> (Root, tokio::runtime::Runtime) {
    let runtime = runtime();
    let backend = backend(&runtime, cache, false);
    let _ = backend.prefs.try_save();
    let mut root = Root::with_backend(
        backend,
        Some(Store::in_memory().unwrap()),
        "U-test".into(),
        Screen::Main,
    );
    root.l10n = Localizer::new(Language::En);
    root.me_id = "U-test".into();
    root.inventory_owner = root.me_id.clone();
    root.window_hidden = false;
    (root, runtime)
}

fn demo_root(cache: Arc<SessionCache>) -> (Root, tokio::runtime::Runtime) {
    let runtime = runtime();
    let backend = backend(&runtime, cache, true);
    let mut root = Root::demo(backend);
    root.l10n = Localizer::new(Language::En);
    (root, runtime)
}

fn wait_until(root: &mut Root, done: impl Fn(&Root) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        root.drain_ui_events(None);
        if done(root) {
            return;
        }
        assert!(Instant::now() < deadline, "timed out waiting for restore");
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn cleanup(root: Root, base: PathBuf) {
    root.session_cache.close();
    drop(root);
    let _ = std::fs::remove_dir_all(base);
}

fn inv_record(id: &str, name: &str, kind: &str, tags: &[&str]) -> Record {
    serde_json::from_value(serde_json::json!({
        "id": id,
        "ownerId": "U-test",
        "ownerName": "Tester",
        "name": name,
        "recordType": kind,
        "tags": tags,
    }))
    .unwrap()
}

fn fill_inventory(root: &mut Root) {
    root.page = Page::Inventory;
    root.inventory_owner = root.me_id.clone();
    root.inventory_owner_name = Some("Tester".into());
    root.inventory_root_path = "Inventory".into();
    root.inventory_root_label = "Inventory".into();
    root.inventory_path = "Inventory\\Sub".into();
    root.inventory_read_only = false;
    root.inventory_search = "alpha".into();
    root.inventory_view = InventoryView::Details;
    root.sync_inventory_trail();
    root.inventory_records = Arc::new(vec![
        inv_record("R-dir", "Alpha Folder", "directory", &[]),
        inv_record("R-file", "Alpha Object", "object", &["alpha"]),
    ]);
    root.inventory_revision = root.inventory_revision.wrapping_add(1);
}

#[test]
fn inventory_spill_roundtrip_restores_first_and_refreshes_once() {
    let (cache, base) = temp_cache("inv-roundtrip", None);
    let (mut root, _rt) = real_root(cache);
    fill_inventory(&mut root);
    let namespace = root.inventory_spill_namespace();
    let scope = root.inventory_scope_key();
    let trail = root.inventory_trail.clone();
    let seq_before = root.inventory_seq;
    root.clear_inventory_caches();
    assert!(root.inventory_records.is_empty());
    assert!(root.inventory_list_view.is_none());
    assert!(root.inventory_seq > seq_before);
    assert!(root.session_cache.has_temp(&namespace, &scope));

    root.page = Page::Inventory;
    let seq_before_restore = root.inventory_seq;
    root.ensure_inventory_loaded();
    assert!(root.inventory_loading);
    wait_until(&mut root, |root| !root.inventory_records.is_empty());
    assert_eq!(
        root.inventory_records
            .iter()
            .map(|record| record.id.as_str())
            .collect::<Vec<_>>(),
        ["R-dir", "R-file"]
    );
    assert_eq!(root.inventory_owner_name.as_deref(), Some("Tester"));
    assert_eq!(root.inventory_path, "Inventory\\Sub");
    assert_eq!(root.inventory_search, "alpha");
    assert_eq!(root.inventory_view, InventoryView::Details);
    assert_eq!(root.inventory_trail, trail);
    assert!(!root.session_cache.has_temp(&namespace, &scope));
    assert!(
        root.inventory_seq >= seq_before_restore.wrapping_add(2),
        "restore must not start the network load until after applying the snapshot"
    );
    assert!(
        root.inventory_loading,
        "the background refresh should be in flight while restored rows are shown"
    );
    cleanup(root, base);
}

#[test]
fn inventory_spill_respects_ttl_scope_and_falls_back_on_miss() {
    let (cache, base) = temp_cache("inv-ttl", Some(Duration::from_millis(40)));
    let (mut root, _rt) = real_root(cache);
    fill_inventory(&mut root);
    let namespace = root.inventory_spill_namespace();
    let scope = root.inventory_scope_key();
    root.clear_inventory_caches();
    assert!(root.session_cache.has_temp(&namespace, &scope));
    std::thread::sleep(Duration::from_millis(90));
    assert!(!root.session_cache.has_temp(&namespace, &scope));
    root.page = Page::Inventory;
    let seq = root.inventory_seq;
    root.ensure_inventory_loaded();
    assert!(root.inventory_records.is_empty());
    assert_eq!(root.inventory_seq, seq.wrapping_add(1));
    assert!(root.inventory_loading);
    cleanup(root, base);

    let (cache, base) = temp_cache("inv-scope", None);
    let (mut root, _rt) = real_root(cache);
    fill_inventory(&mut root);
    let namespace = root.inventory_spill_namespace();
    let old_scope = root.inventory_scope_key();
    root.clear_inventory_caches();
    root.inventory_search = "different".into();
    let new_scope = root.inventory_scope_key();
    assert_ne!(old_scope, new_scope);
    root.page = Page::Inventory;
    let seq = root.inventory_seq;
    root.ensure_inventory_loaded();
    assert!(root.inventory_records.is_empty());
    assert_eq!(root.inventory_seq, seq.wrapping_add(1));
    assert!(root.session_cache.has_temp(&namespace, &old_scope));
    assert!(!root.session_cache.has_temp(&namespace, &new_scope));
    cleanup(root, base);
}

#[test]
fn inventory_restore_ignores_stale_generation_and_seq_and_falls_back_on_bad_payload() {
    let (cache, base) = temp_cache("inv-stale", None);
    let (mut root, _rt) = real_root(cache);
    fill_inventory(&mut root);
    let namespace = root.inventory_spill_namespace();
    let scope = root.inventory_scope_key();
    root.spill_real_inventory();
    fn read_snapshot(cache: &SessionCache, namespace: &str, scope: &str) -> InventorySpill {
        let bytes = cache.read_temp(namespace, scope).expect("spilled bytes");
        serde_json::from_slice::<InventorySpill>(&bytes).expect("snapshot")
    }
    let generation = root.data_generation;
    root.inventory_records = Arc::new(Vec::new());
    root.inventory_list_view = None;
    root.inventory_loading = true;
    root.inventory_seq = 10;
    root.page = Page::Inventory;

    root.on_ui_event(UiEvent::PageRestored {
        generation: generation.wrapping_sub(1),
        seq: 10,
        page: Page::Inventory,
        scope_key: scope.clone(),
        result: Ok(RestoredPage::Inventory(read_snapshot(
            &root.session_cache,
            &namespace,
            &scope,
        ))),
    });
    assert!(root.inventory_records.is_empty());
    assert!(root.inventory_loading);

    root.on_ui_event(UiEvent::PageRestored {
        generation,
        seq: 9,
        page: Page::Inventory,
        scope_key: scope.clone(),
        result: Ok(RestoredPage::Inventory(read_snapshot(
            &root.session_cache,
            &namespace,
            &scope,
        ))),
    });
    assert!(root.inventory_records.is_empty());
    assert!(root.inventory_loading);

    root.on_ui_event(UiEvent::PageRestored {
        generation,
        seq: 10,
        page: Page::Inventory,
        scope_key: scope.clone(),
        result: Ok(RestoredPage::Inventory(read_snapshot(
            &root.session_cache,
            &namespace,
            &scope,
        ))),
    });
    assert_eq!(root.inventory_records.len(), 2);
    assert_eq!(root.inventory_seq, 11);
    assert!(root.inventory_loading);
    root.session_cache.remove_temp(&namespace, &scope);
    cleanup(root, base);

    let (cache, base) = temp_cache("inv-bad", None);
    let (mut root, _rt) = real_root(cache);
    fill_inventory(&mut root);
    let namespace = root.inventory_spill_namespace();
    let scope = root.inventory_scope_key();
    root.inventory_records = Arc::new(Vec::new());
    root.inventory_list_view = None;
    root.inventory_loading = false;
    root.inventory_error = None;
    root.inventory_revision = root.inventory_revision.wrapping_add(1);
    root.inventory_seq = root.inventory_seq.wrapping_add(1);
    root.page = Page::Inventory;
    root.session_cache
        .write_temp(&namespace, &scope, b"not json at all")
        .unwrap();
    let seq = root.inventory_seq;
    root.ensure_inventory_loaded();
    wait_until(&mut root, |root| root.inventory_seq == seq.wrapping_add(2));
    assert!(root.inventory_records.is_empty());
    assert!(root.inventory_loading);
    assert!(!root.session_cache.has_temp(&namespace, &scope));
    cleanup(root, base);
}

#[test]
fn demo_inventory_spill_path_is_unchanged_by_real_spill() {
    let (cache, base) = temp_cache("inv-demo", None);
    let (mut root, _rt) = demo_root(cache);
    root.page = Page::Inventory;
    root.inventory_records = Arc::new(vec![inv_record("R-demo", "Demo", "object", &[])]);
    root.inventory_revision = root.inventory_revision.wrapping_add(1);
    let real_namespace = format!("account:{}", root.me_id);
    let real_scope = root.inventory_scope_key();
    root.clear_inventory_caches();
    assert!(
        !root.session_cache.has_temp(&real_namespace, &real_scope),
        "demo must use the existing demo spill namespace"
    );
    assert!(root.session_cache.has_temp("demo-inventory", "Inventory"));
    root.page = Page::Inventory;
    root.ensure_inventory_loaded();
    assert_eq!(root.inventory_records.len(), 1);
    assert_eq!(root.inventory_records[0].id, "R-demo");
    assert!(!root.inventory_loading);
    cleanup(root, base);
}

#[test]
fn inventory_index_view_matches_old_filter_sort_and_layout() {
    let (cache, base) = temp_cache("inv-parity", None);
    let (mut root, _rt) = demo_root(cache);
    root.inventory_records = Arc::new(vec![
        inv_record("R-dir-b", "Beta Folder", "directory", &["alpha"]),
        inv_record("R-file-a", "Alpha File", "object", &[]),
        inv_record("R-link", "Link Thing", "link", &["alpha"]),
        inv_record("R-dir-a", "alpha Folder", "directory", &[]),
        inv_record("R-image", "Image", "texture", &["tag"]),
    ]);
    root.inventory_revision = root.inventory_revision.wrapping_add(1);

    fn old_view(records: &[Record], search: &str) -> (Vec<String>, Vec<String>, Vec<String>) {
        let query = search.trim().to_lowercase();
        let mut filtered: Vec<Record> = records
            .iter()
            .filter(|record| {
                query.is_empty()
                    || record.name.to_lowercase().contains(&query)
                    || record
                        .tags
                        .iter()
                        .any(|tag| tag.to_lowercase().contains(&query))
            })
            .cloned()
            .collect();
        filtered.sort_by_cached_key(|record| (!record.is_directory(), record.name.to_lowercase()));
        let order = filtered.iter().map(|record| record.id.clone()).collect();
        let folders = filtered
            .iter()
            .filter(|record| record.is_directory() || record.is_link())
            .map(|record| record.id.clone())
            .collect();
        let files = filtered
            .iter()
            .filter(|record| !record.is_directory() && !record.is_link())
            .map(|record| record.id.clone())
            .collect();
        (order, folders, files)
    }

    for query in ["", "alpha", "TAG", "zzz"] {
        root.inventory_search = query.into();
        let (order, folders, files) = root.inventory_list_view();
        let records = root.inventory_records.clone();
        let order_ids: Vec<String> = order
            .iter()
            .map(|&index| records[index].id.clone())
            .collect();
        let folder_ids: Vec<String> = folders
            .iter()
            .map(|&index| records[index].id.clone())
            .collect();
        let file_ids: Vec<String> = files
            .iter()
            .map(|&index| records[index].id.clone())
            .collect();
        let (expected_order, expected_folders, expected_files) =
            old_view(records.as_slice(), query);
        assert_eq!(order_ids, expected_order, "query={query:?}");
        assert_eq!(folder_ids, expected_folders, "query={query:?}");
        assert_eq!(file_ids, expected_files, "query={query:?}");
        let (order2, folders2, files2) = root.inventory_list_view();
        assert!(Arc::ptr_eq(&order, &order2));
        assert!(Arc::ptr_eq(&folders, &folders2));
        assert!(Arc::ptr_eq(&files, &files2));
    }
    cleanup(root, base);
}

#[test]
fn discover_spill_roundtrip_and_scope_guard() {
    let (cache, base) = temp_cache("discover-spill", None);
    let (mut root, _rt) = real_root(cache);
    root.l10n = Localizer::new(Language::En);
    root.discover_query = "query".into();
    root.discover_source = DiscoverSource::UniPocket;
    root.discover_category = DiscoverCategory::Models;
    root.discover_items = Arc::new(vec![DiscoverItem {
        owner_id: "U-1".into(),
        record_id: Some("R-1".into()),
        title: "Item".into(),
        owner_name: "Owner".into(),
        source_unipocket: true,
        ..Default::default()
    }]);
    let namespace = format!("account:{}", root.me_id);
    let scope = root.discover_scope_key();
    root.clear_discover_caches();
    assert!(root.discover_items.is_empty());
    assert!(root.session_cache.has_temp(&namespace, &scope));

    root.page = Page::Discover;
    assert!(root.start_discover_restore());
    wait_until(&mut root, |root| !root.discover_items.is_empty());
    assert_eq!(root.discover_items[0].title, "Item");
    assert_eq!(root.discover_items[0].owner_name, "Owner");
    assert!(!root.discover_loading);
    assert!(!root.session_cache.has_temp(&namespace, &scope));
    cleanup(root, base);

    let (cache, base) = temp_cache("discover-scope", None);
    let (mut root, _rt) = real_root(cache);
    root.discover_query = "one".into();
    root.discover_items = Arc::new(vec![DiscoverItem {
        title: "One".into(),
        ..Default::default()
    }]);
    root.clear_discover_caches();
    let old_scope = {
        root.discover_query = "one".into();
        root.discover_scope_key()
    };
    root.discover_query = "two".into();
    assert_ne!(old_scope, root.discover_scope_key());
    root.page = Page::Discover;
    assert!(!root.start_discover_restore());
    cleanup(root, base);
}

#[test]
fn theme_options_start_without_custom_scan_and_fallback_resets_loaded_flag() {
    let (cache, base) = temp_cache("theme", None);
    let (mut root, _rt) = demo_root(cache);
    let builtin_ids: Vec<String> = theme::builtin_theme_choices()
        .into_iter()
        .map(|choice| choice.id)
        .collect();
    let initial_ids: Vec<String> = root
        .theme_options
        .iter()
        .map(|(id, _)| id.clone())
        .collect();
    assert_eq!(initial_ids, builtin_ids);
    assert!(!root.theme_choices_loaded);

    let dirs = std::env::temp_dir().join(format!(
        "resonitex-ram-secondary-themes-{}-{}",
        std::process::id(),
        NEXT_TEMP.fetch_add(1, Ordering::Relaxed)
    ));
    let themes_dir = dirs.join("themes");
    let config_dir = dirs.join("config");
    std::fs::create_dir_all(&themes_dir).unwrap();
    std::fs::create_dir_all(&config_dir).unwrap();
    std::fs::write(
        themes_dir.join("custom.json"),
        r##"{"name":"Custom","dark":{"background":"#101010","foreground":"#f0f0f0"}}"##,
    )
    .unwrap();
    let choices = theme::available_theme_choices_in(&themes_dir, &config_dir);
    assert!(choices.iter().any(|choice| choice.id == "custom:custom"));
    root.prefs.theme = Some("custom:custom".into());
    root.apply_theme_choices(choices);
    assert!(root.theme_choices_loaded);
    assert!(
        root.theme_options
            .iter()
            .any(|(id, name)| id == "custom:custom" && name == "Custom")
    );
    assert!(root.theme_options.iter().any(|(id, _)| id == "flexoki"));

    root.prefs.theme = Some("custom:missing".into());
    root.apply_theme_choices(theme::builtin_theme_choices());
    assert!(root.prefs.theme.is_none());
    assert!(root.theme_choices_loaded);
    let fallback_ids: Vec<String> = root
        .theme_options
        .iter()
        .map(|(id, _)| id.clone())
        .collect();
    assert_eq!(fallback_ids, builtin_ids);

    root.theme_choices_loaded = true;
    root.set_theme("custom:missing");
    assert!(
        !root.theme_choices_loaded,
        "fallback rebuild must rescan lazily next time"
    );
    let rebuilt_ids: Vec<String> = root
        .theme_options
        .iter()
        .map(|(id, _)| id.clone())
        .collect();
    assert_eq!(rebuilt_ids, builtin_ids);
    let _ = std::fs::remove_dir_all(&dirs);
    cleanup(root, base);
}

#[test]
fn activity_cache_stores_indices_and_respects_tab_and_locale() {
    let (cache, base) = temp_cache("activity", None);
    let (mut root, _rt) = demo_root(cache);
    root.page = Page::Activity;
    root.activity_tab = ActivityTab::Feed;
    root.activity_filter = ActivityFilter::Presence;
    root.events = vec![
        EventRow {
            id: 1,
            at: Utc::now(),
            kind: "presence".into(),
            user_id: None,
            detail: "first".into(),
            i18n_key: None,
            i18n_args: None,
        },
        EventRow {
            id: 2,
            at: Utc::now(),
            kind: "contact".into(),
            user_id: None,
            detail: "second".into(),
            i18n_key: None,
            i18n_args: None,
        },
        EventRow {
            id: 3,
            at: Utc::now(),
            kind: "presence".into(),
            user_id: None,
            detail: "third".into(),
            i18n_key: None,
            i18n_args: None,
        },
    ];
    root.activity_revision = root.activity_revision.wrapping_add(1);
    let (indices, localized, feed) = root.activity_feed_rows();
    assert_eq!(indices.as_slice(), &[0, 2]);
    assert_eq!(
        localized.as_slice(),
        &["first".to_string(), "third".to_string()]
    );
    let old_rows: Vec<(EventRow, String)> = indices
        .iter()
        .enumerate()
        .map(|(position, &index)| (root.events[index].clone(), localized[position].to_string()))
        .collect();
    let old_feed =
        crate::views::activity::group_activity_rows(&old_rows, format::local_offset_seconds());
    assert_eq!(feed.len(), old_feed.len());
    for (actual, expected) in feed.iter().zip(old_feed.iter()) {
        match (actual, expected) {
            (
                crate::views::activity::ActivityFeedRow::Day(a),
                crate::views::activity::ActivityFeedRow::Day(b),
            ) => assert_eq!(a, b),
            (
                crate::views::activity::ActivityFeedRow::Event(a),
                crate::views::activity::ActivityFeedRow::Event(b),
            ) => assert_eq!(a, b),
            _ => panic!("feed marker mismatch"),
        }
    }
    let cache_ref = root.activity_view_cache.as_ref().unwrap();
    assert!(Arc::ptr_eq(&cache_ref.indices, &indices));
    assert!(Arc::ptr_eq(&cache_ref.localized, &localized));
    assert!(Arc::ptr_eq(&cache_ref.feed, &feed));

    root.activity_filter = ActivityFilter::Contacts;
    root.activity_revision = root.activity_revision.wrapping_add(1);
    let (indices, localized, _) = root.activity_feed_rows();
    assert_eq!(indices.as_slice(), &[1]);
    assert_eq!(localized.as_slice(), &["second".to_string()]);

    let community_seq = root.community_events_seq;
    root.community_events_cache = Some(crate::views::activity::CommunityEventsCache {
        language: Language::En,
        offset_seconds: 0,
        cards: Arc::new(Vec::new()),
    });
    root.set_activity_tab(ActivityTab::Events);
    assert!(root.events.is_empty());
    assert!(root.activity_view_cache.is_none());
    assert!(root.community_events_seq > community_seq);
    root.activity_tab = ActivityTab::Events;
    let offset = format::local_offset_seconds();
    root.community_events_cache = Some(crate::views::activity::CommunityEventsCache {
        language: Language::En,
        offset_seconds: offset,
        cards: Arc::new(Vec::new()),
    });
    root.community_events_request = Some((Language::En, offset.wrapping_add(1)));
    let cards = root.community_event_cards();
    assert!(!cards.is_empty());
    let cache_ref = root.community_events_cache.as_ref().unwrap();
    assert_eq!(cache_ref.language, Language::En);
    assert_eq!(cache_ref.offset_seconds, offset);

    root.l10n = Localizer::new(Language::Ja);
    let _ = root.community_event_cards();
    assert_eq!(
        root.community_events_cache.as_ref().unwrap().language,
        Language::Ja
    );

    // UiEvent::Events validates sequence, generation, language and offset.
    root.page = Page::Activity;
    root.activity_tab = ActivityTab::Events;
    root.community_events_seq = 7;
    root.community_events_loading = true;
    root.community_events_cache = None;
    root.on_ui_event(UiEvent::Events {
        seq: 6,
        generation: root.data_generation,
        language: Language::Ja,
        offset_seconds: offset,
        result: Ok(Vec::new()),
    });
    assert!(root.community_events_loading);
    root.on_ui_event(UiEvent::Events {
        seq: 7,
        generation: root.data_generation.wrapping_sub(1),
        language: Language::Ja,
        offset_seconds: offset,
        result: Ok(Vec::new()),
    });
    assert!(root.community_events_loading);
    root.on_ui_event(UiEvent::Events {
        seq: 7,
        generation: root.data_generation,
        language: Language::En,
        offset_seconds: offset,
        result: Ok(Vec::new()),
    });
    assert!(!root.community_events_loading);
    assert!(root.community_events_cache.is_none());
    root.community_events_loading = true;
    root.on_ui_event(UiEvent::Events {
        seq: 7,
        generation: root.data_generation,
        language: Language::Ja,
        offset_seconds: offset.wrapping_add(1),
        result: Ok(Vec::new()),
    });
    assert!(!root.community_events_loading);
    assert!(root.community_events_cache.is_none());
    root.community_events_loading = true;
    root.on_ui_event(UiEvent::Events {
        seq: 7,
        generation: root.data_generation,
        language: Language::Ja,
        offset_seconds: offset,
        result: Ok(Vec::new()),
    });
    assert!(!root.community_events_loading);
    assert!(root.community_events_cache.is_some());
    cleanup(root, base);
}
