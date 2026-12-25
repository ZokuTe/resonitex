//! Integration tests for the background/tray lifecycle RAM optimization.

use super::*;
use crate::lifecycle::{BackgroundReason, FOCUS_GRACE, Lifecycle, LifecycleInput};
use cpui_test::{Harness, Role, Setup};
use resonite_api::status::{StatusFeed, StatusIncident, StatusPage};

fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap()
}

fn quiet_root() -> (Root, tokio::runtime::Runtime) {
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
    let mut root = Root::demo(backend);
    root.l10n = Localizer::new(Language::En);
    (root, runtime)
}

fn harness_root(setup: Setup) -> (Harness<Root>, tokio::runtime::Runtime) {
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
    let mut root = Root::demo(backend);
    root.l10n = Localizer::new(Language::En);
    root.prefs.window_frame = Some("custom".into());
    root.page = Page::Chats;
    (Harness::with(setup, root), runtime)
}

/// Puts the lifecycle into Active with a focused, visible window.
fn activate(root: &mut Root) {
    root.lifecycle.mark_presented();
    let action = root
        .lifecycle
        .step(LifecycleInput::active(), Instant::now());
    root.apply_lifecycle_action(action);
    root.window_active = true;
    root.window_hidden = false;
    root.background.window_present = true;
    root.background.app_minimized = false;
    root.background.user_minimized = false;
    root.background.pointer_down = false;
    root.dialog = Dialog::None;
    root.file_dialog_active = None;
}

fn lose_focus_to_grace(root: &mut Root) -> u64 {
    root.background.window_present = true;
    root.background.app_minimized = false;
    root.background.user_minimized = false;
    root.background.pointer_down = false;
    root.dialog = Dialog::None;
    root.file_dialog_active = None;
    root.window_active = false;
    let input = root.lifecycle_input(true, true, false, false);
    let action = root.lifecycle.step(input, Instant::now());
    root.apply_lifecycle_action(action);
    match root.lifecycle.state() {
        Lifecycle::Grace { seq } => seq,
        other => panic!("expected grace, got {other:?}"),
    }
}

fn show_from_tray(root: &mut Root) {
    root.begin_show_request();
    let input = root.lifecycle_input(true, true, false, false);
    let action = root.lifecycle.step(input, Instant::now());
    root.apply_lifecycle_action(action);
}

fn message(id: &str, sender: &str, recipient: &str, body: &str, at: DateTime<Utc>) -> Message {
    serde_json::from_value(serde_json::json!({
        "id": id,
        "senderId": sender,
        "recipientId": recipient,
        "messageType": "Text",
        "content": body,
        "sendTime": at.to_rfc3339(),
        "readTime": null,
    }))
    .expect("message")
}

fn bitmap() -> Bitmap {
    Bitmap::from_rgba(2, 2, vec![128; 16]).unwrap()
}

fn asset_entry(variant: AssetVariant) -> crate::media::AssetVariantEntry {
    crate::media::AssetVariantEntry {
        bitmap: bitmap(),
        dims: Some((2, 2)),
        variant,
    }
}

#[test]
fn transition_before_drain_fires_notification_and_keeps_hidden_work_deferred() {
    let (mut root, _runtime) = quiet_root();
    // Notification recording runs for non-demo roots; the test build never
    // opens a real notification worker.
    root.demo = false;
    let me = root.me_id.clone();
    root.page = Page::Chats;
    root.selected_peer = Some("U-peer".into());
    activate(&mut root);
    assert!(root.chats_visible());

    // Queue an incoming message while active, then transition to background
    // BEFORE draining: the drain must process it with background state.
    let incoming = message("MSG-bg", "U-peer", &me, "while background", Utc::now());
    root.ui_tx
        .send_blocking(UiEvent::Net(net::Event::Incoming(incoming)))
        .unwrap();
    assert!(root.enter_background_now(BackgroundReason::Minimized));
    assert!(root.window_hidden);
    assert!(!root.window_active);
    assert!(root.is_backgrounded());

    root.drain_ui_events(None);

    let notifications = root.background.notifications.lock().unwrap().clone();
    assert_eq!(notifications.len(), 1, "background incoming must notify");
    assert_eq!(notifications[0].peer.as_deref(), Some("U-peer"));
    assert!(notifications[0].body.contains("while background"));

    assert!(
        root.store
            .as_ref()
            .unwrap()
            .messages_between("U-peer", 10)
            .iter()
            .any(|message| message.id == "MSG-bg"),
        "incoming must still be written to SQLite"
    );
    assert!(
        root.thread_messages.messages.is_empty(),
        "background incoming must not patch or reload the hidden thread"
    );
    assert!(
        !root
            .store
            .as_ref()
            .unwrap()
            .unread_ids_from("U-peer", &me)
            .is_empty(),
        "background incoming must not be marked read"
    );
    assert!(root.asset_image_pending.is_empty());
    assert!(root.profile_requested.is_empty());
    assert!(
        root.threads_dirty,
        "thread refresh is deferred while hidden"
    );
    root.flush_deferred_work();
    assert!(
        root.threads_dirty,
        "flush_deferred_work must not run while backgrounded"
    );
}

#[test]
fn drafts_spill_roundtrip_excludes_secrets_and_restores() {
    let (mut root, _runtime) = quiet_root();
    root.selected_peer = Some("U-peer".into());
    root.composer = "hello draft".into();
    root.composer_drafts
        .insert("U-old".into(), "old draft".into());
    root.note_input = "note draft".into();
    root.tag_input = "tag draft".into();
    root.profile_tagline = "tagline draft".into();
    root.profile_bio = "bio draft".into();
    root.mods_manifest_input = "https://example.invalid/manifest.json".into();
    root.game_extra_args = "-ExtraArg".into();
    root.username_input = "alice".into();
    root.password_input = "hunter2-secret".into();
    root.totp_input = "654321".into();

    assert!(root.save_background_drafts());

    // Successful spill releases the in-memory draft fields (but never the
    // password/TOTP fields, which are simply not part of the draft blob).
    assert!(root.composer.is_empty());
    assert!(root.composer_drafts.is_empty());
    assert!(root.note_input.is_empty());
    assert!(root.tag_input.is_empty());
    assert!(root.profile_tagline.is_empty());
    assert!(root.profile_bio.is_empty());
    assert!(root.mods_manifest_input.is_empty());
    assert!(root.game_extra_args.is_empty());
    assert!(root.username_input.is_empty());
    assert_eq!(root.password_input, "hunter2-secret");
    assert_eq!(root.totp_input, "654321");

    let bytes = root
        .session_cache
        .read_private_state("drafts")
        .expect("draft blob");
    let text = String::from_utf8(bytes).unwrap();
    assert!(text.contains("hello draft"));
    assert!(text.contains("alice"));
    assert!(!text.contains("hunter2-secret"));
    assert!(!text.contains("654321"));
    assert!(!text.contains("password"));
    assert!(!text.contains("totp"));

    // A repeated empty save must not erase the already-spilled blob.
    assert!(root.save_background_drafts());
    assert!(root.session_cache.read_private_state("drafts").is_some());

    assert!(root.restore_background_drafts());
    assert_eq!(root.composer, "hello draft");
    assert_eq!(
        root.composer_drafts.get("U-old").map(String::as_str),
        Some("old draft")
    );
    assert_eq!(root.note_input, "note draft");
    assert_eq!(root.tag_input, "tag draft");
    assert_eq!(root.profile_tagline, "tagline draft");
    assert_eq!(root.profile_bio, "bio draft");
    assert_eq!(
        root.mods_manifest_input,
        "https://example.invalid/manifest.json"
    );
    assert_eq!(root.game_extra_args, "-ExtraArg");
    assert_eq!(root.username_input, "alice");
    assert!(
        root.session_cache.read_private_state("drafts").is_none(),
        "restoring deletes the private draft state"
    );
}

#[test]
fn drafts_restore_does_not_overwrite_newer_edits() {
    let (mut root, _runtime) = quiet_root();
    root.selected_peer = Some("U-peer".into());
    root.composer = "saved composer".into();
    root.composer_drafts.insert("U-old".into(), "old".into());
    root.note_input = "saved note".into();
    root.tag_input = "saved tag".into();
    root.profile_tagline = "saved tagline".into();
    root.profile_bio = "saved bio".into();
    root.mods_manifest_input = "https://example.invalid/saved".into();
    root.game_extra_args = "-Saved".into();
    root.username_input = "saved-user".into();
    assert!(root.save_background_drafts());

    // Changes made while backgrounded (e.g. a server Me update or a state
    // transition) must win over the spilled snapshot.
    root.composer = "typed meanwhile".into();
    root.composer_drafts.insert("U-old".into(), "edited".into());
    root.note_input = "newer note".into();
    root.tag_input = String::new();
    root.profile_tagline = "newer tagline".into();
    root.profile_bio = "newer bio".into();
    root.mods_manifest_input = "https://example.invalid/newer".into();
    root.game_extra_args = "-Newer".into();
    root.username_input = "newer-user".into();
    assert!(root.restore_background_drafts());

    assert_eq!(root.composer, "typed meanwhile");
    assert_eq!(
        root.composer_drafts.get("U-old").map(String::as_str),
        Some("edited")
    );
    assert_eq!(root.note_input, "newer note");
    assert_eq!(root.tag_input, "saved tag", "empty field restores snapshot");
    assert_eq!(root.profile_tagline, "newer tagline");
    assert_eq!(root.profile_bio, "newer bio");
    assert_eq!(root.mods_manifest_input, "https://example.invalid/newer");
    assert_eq!(root.game_extra_args, "-Newer");
    assert_eq!(root.username_input, "newer-user");
    assert!(root.session_cache.read_private_state("drafts").is_none());
}

#[test]
fn drafts_restore_merges_missing_keys_and_keeps_saved_composer_for_other_peer() {
    let (mut root, _runtime) = quiet_root();
    root.selected_peer = Some("U-peer".into());
    root.composer = "for peer".into();
    root.composer_drafts.insert("U-old".into(), "old".into());
    root.note_input = "note".into();
    assert!(root.save_background_drafts());

    root.selected_peer = Some("U-other".into());
    root.composer_drafts.insert("U-kept".into(), "kept".into());
    assert!(root.restore_background_drafts());
    assert!(root.composer.is_empty());
    assert_eq!(
        root.composer_drafts.get("U-peer").map(String::as_str),
        Some("for peer")
    );
    assert_eq!(
        root.composer_drafts.get("U-old").map(String::as_str),
        Some("old")
    );
    assert_eq!(
        root.composer_drafts.get("U-kept").map(String::as_str),
        Some("kept")
    );
    assert_eq!(root.note_input, "note");
}

#[test]
fn drafts_write_failure_retains_fields_in_memory() {
    let max = crate::session_cache::PRIVATE_STATE_MAX_BYTES;
    let (mut root, _runtime) = quiet_root();
    root.composer = "kept composer".into();
    root.note_input = "kept note".into();
    root.profile_bio = "x".repeat(max + 64);

    assert!(!root.save_background_drafts());
    assert_eq!(root.composer, "kept composer");
    assert_eq!(root.note_input, "kept note");
    assert_eq!(root.profile_bio.len(), max + 64);
    assert!(root.session_cache.read_private_state("drafts").is_none());

    // A closed session cache fails the write too; fields stay untouched.
    root.profile_bio.clear();
    root.session_cache.close();
    assert!(!root.save_background_drafts());
    assert_eq!(root.composer, "kept composer");
    assert_eq!(root.note_input, "kept note");
}

#[test]
fn drafts_cleared_on_reset_logout_and_quit() {
    let (mut root, _runtime) = quiet_root();
    root.composer = "draft".into();
    root.note_input = "note".into();
    root.profile_bio = "bio".into();
    assert!(root.save_background_drafts());
    assert!(root.session_cache.read_private_state("drafts").is_some());
    root.reset_data();
    assert!(root.session_cache.read_private_state("drafts").is_none());
    assert!(root.composer.is_empty());
    assert!(root.composer_drafts.is_empty());
    assert!(root.note_input.is_empty());
    assert!(root.tag_input.is_empty());
    assert!(root.profile_bio.is_empty());

    root.composer = "logout draft".into();
    assert!(root.save_background_drafts());
    assert!(root.session_cache.read_private_state("drafts").is_some());
    root.logout_stored();
    assert!(root.session_cache.read_private_state("drafts").is_none());
    assert!(root.composer.is_empty());

    root.composer = "quit draft".into();
    assert!(root.save_background_drafts());
    assert!(root.session_cache.read_private_state("drafts").is_some());
    root.cleanup_on_quit();
    assert!(root.session_cache.read_private_state("drafts").is_none());
    assert!(root.composer.is_empty());
}

#[test]
fn grace_timer_stale_valid_and_dialog_retry() {
    let (mut root, _runtime) = quiet_root();
    activate(&mut root);
    root.asset_cache.insert(
        "https://example.invalid/a.png",
        asset_entry(AssetVariant::Original),
    );
    let seq = lose_focus_to_grace(&mut root);
    assert!(!root.window_active);
    let future = Instant::now() + FOCUS_GRACE + Duration::from_millis(20);

    // Stale sequence is ignored.
    root.handle_lifecycle_wake_at(seq.wrapping_add(1), future);
    assert!(matches!(root.lifecycle.state(), Lifecycle::Grace { seq: s } if s == seq));
    assert!(!root.window_hidden);

    // A modal dialog at the deadline resets grace with a fresh sequence.
    root.dialog = Dialog::NewFolder;
    root.handle_lifecycle_wake_at(seq, future);
    let new_seq = match root.lifecycle.state() {
        Lifecycle::Grace { seq } => seq,
        other => panic!("expected retried grace, got {other:?}"),
    };
    assert_ne!(new_seq, seq);
    assert!(!root.window_hidden);
    assert!(!root.asset_cache.is_empty());

    // Once the dialog closes, the new deadline backgrounds and suspends.
    root.dialog = Dialog::None;
    root.handle_lifecycle_wake_at(new_seq, future + FOCUS_GRACE);
    assert_eq!(
        root.lifecycle.state(),
        Lifecycle::Background(BackgroundReason::FocusGrace)
    );
    assert!(root.window_hidden);
    assert!(root.asset_cache.is_empty());

    // A stale wake after backgrounding does nothing.
    root.handle_lifecycle_wake_at(new_seq, future + FOCUS_GRACE * 2);
    assert_eq!(
        root.lifecycle.state(),
        Lifecycle::Background(BackgroundReason::FocusGrace)
    );

    // Cancelling grace (focus/show) makes the pending timer stale too.
    let (mut root, _runtime) = quiet_root();
    activate(&mut root);
    let seq = lose_focus_to_grace(&mut root);
    show_from_tray(&mut root);
    assert!(root.lifecycle.is_active());
    assert!(!root.window_hidden);
    root.handle_lifecycle_wake_at(seq, Instant::now() + FOCUS_GRACE * 2);
    assert!(root.lifecycle.is_active());
    assert!(!root.window_hidden);
}

#[test]
fn alloc_trim_hook_coalesces_and_skips_after_resume_and_quit() {
    let (mut root, _runtime) = quiet_root();
    activate(&mut root);
    assert!(root.enter_background_now(BackgroundReason::Minimized));
    let seq = root.background.alloc_trim_pending.expect("trim scheduled");
    assert_eq!(root.background.alloc_trim_runs, 0);

    // Re-entering background with another reason does not schedule a second trim.
    assert!(!root.enter_background_now(BackgroundReason::Occluded));
    assert_eq!(root.background.alloc_trim_pending, Some(seq));
    root.schedule_alloc_trim();
    assert_eq!(root.background.alloc_trim_pending, Some(seq));
    assert_eq!(root.background.alloc_trim_seq, seq);

    // Wrong sequence is ignored; valid sequence runs exactly once.
    root.on_ui_event(UiEvent::AllocTrim {
        seq: seq.wrapping_add(1),
    });
    assert_eq!(root.background.alloc_trim_runs, 0);
    assert_eq!(root.background.alloc_trim_pending, Some(seq));
    root.on_ui_event(UiEvent::AllocTrim { seq });
    assert_eq!(root.background.alloc_trim_runs, 1);
    assert_eq!(root.background.alloc_trim_pending, None);
    root.on_ui_event(UiEvent::AllocTrim { seq });
    assert_eq!(root.background.alloc_trim_runs, 1);

    // Resume invalidates the pending trim, so its event is skipped.
    let (mut root, _runtime) = quiet_root();
    activate(&mut root);
    assert!(root.enter_background_now(BackgroundReason::Minimized));
    let seq = root.background.alloc_trim_pending.expect("trim scheduled");
    show_from_tray(&mut root);
    assert!(root.lifecycle.is_active());
    assert_eq!(root.background.alloc_trim_pending, None);
    root.on_ui_event(UiEvent::AllocTrim { seq });
    assert_eq!(root.background.alloc_trim_runs, 0);

    // Quit also invalidates the trim.
    let (mut root, _runtime) = quiet_root();
    activate(&mut root);
    assert!(root.enter_background_now(BackgroundReason::Minimized));
    let seq = root.background.alloc_trim_pending.expect("trim scheduled");
    root.cleanup_on_quit();
    assert_eq!(root.background.alloc_trim_pending, None);
    root.on_ui_event(UiEvent::AllocTrim { seq });
    assert_eq!(root.background.alloc_trim_runs, 0);
}

#[test]
fn custom_minimize_suspends_and_user_minimized_clears_on_focus_and_show() {
    let (mut harness, _runtime) = harness_root(Setup::new().size(1280.0, 800.0));
    harness.app.selected_peer = Some("U-peer".into());
    harness.app.composer = "draft while minimized".into();
    harness.frame();
    assert!(harness.app.lifecycle.is_active());
    harness.app.asset_cache.insert(
        "https://example.invalid/a.png",
        asset_entry(AssetVariant::Original),
    );

    let label = harness.app.l10n.text("window-minimize");
    let output = harness.click(Role::Button, &label);
    assert!(
        output.minimize_window,
        "custom minimize asks CPUI to minimize"
    );
    assert!(harness.app.background.user_minimized);
    assert_eq!(
        harness.app.lifecycle.state(),
        Lifecycle::Background(BackgroundReason::Minimized)
    );
    assert!(harness.app.window_hidden);
    assert!(!harness.app.window_active);
    assert!(harness.app.asset_cache.is_empty());
    assert_eq!(harness.app.composer, "");
    assert!(
        harness
            .app
            .session_cache
            .read_private_state("drafts")
            .is_some()
    );

    // An unfocused frame keeps the app-tracked minimized state.
    harness.ctx.set_window_focused(false);
    harness.frame();
    assert!(harness.app.background.user_minimized);
    assert!(harness.app.lifecycle.is_background());

    // Focus gain restores drafts and clears the minimize flag.
    harness.ctx.set_window_focused(true);
    harness.frame();
    assert!(!harness.app.background.user_minimized);
    assert!(harness.app.lifecycle.is_active());
    assert!(!harness.app.window_hidden);
    assert_eq!(harness.app.composer, "draft while minimized");
    assert!(
        harness
            .app
            .session_cache
            .read_private_state("drafts")
            .is_none()
    );

    // Minimize again, then simulate tray Show: the explicit show request clears
    // user_minimized and leaves background even without focus yet.
    let output = harness.click(Role::Button, &label);
    assert!(output.minimize_window);
    assert!(harness.app.background.user_minimized);
    show_from_tray(&mut harness.app);
    assert!(!harness.app.background.user_minimized);
    assert!(harness.app.lifecycle.is_active());
    assert!(!harness.app.window_hidden);
    assert_eq!(harness.app.composer, "draft while minimized");
}

#[test]
fn hidden_flush_deferred_work_is_pending_until_show_restores() {
    let (mut root, _runtime) = quiet_root();
    activate(&mut root);
    assert!(root.enter_background_now(BackgroundReason::Hidden));
    // suspend_session clears activity_dirty; set deferred flags afterwards to
    // prove flush_deferred_work itself respects the hidden state.
    root.threads_dirty = true;
    root.activity_dirty = true;
    root.flush_deferred_work();
    assert!(root.threads_dirty);
    assert!(root.activity_dirty);

    show_from_tray(&mut root);
    assert!(root.lifecycle.is_active());
    assert!(!root.window_hidden);
    assert!(!root.threads_dirty);
    root.flush_deferred_work();
    assert!(!root.activity_dirty);
}

#[test]
fn tray_show_restores_current_page() {
    let (mut root, _runtime) = quiet_root();
    root.page = Page::Discover;
    activate(&mut root);
    assert!(root.enter_background_now(BackgroundReason::CloseToTray));
    assert!(root.discover_items.is_empty());
    assert!(root.window_hidden);

    show_from_tray(&mut root);
    assert_eq!(root.page, Page::Discover);
    assert!(root.lifecycle.is_active());
    assert!(!root.window_hidden);
    assert!(
        !root.discover_items.is_empty(),
        "resuming reloads the current page lazily"
    );
}

#[test]
fn notification_click_restores_background_and_spilled_draft() {
    let (mut root, _runtime) = quiet_root();
    root.page = Page::Contacts;
    root.selected_peer = Some("U-peer".into());
    root.composer = "draft for peer".into();
    activate(&mut root);
    assert!(root.enter_background_now(BackgroundReason::Minimized));
    assert!(root.window_hidden);
    assert!(root.session_cache.read_private_state("drafts").is_some());

    root.on_ui_event(UiEvent::NotificationClicked {
        peer_id: "U-peer".into(),
    });
    assert!(root.lifecycle.is_active());
    assert!(!root.window_hidden);
    assert!(!root.background.user_minimized);
    assert!(root.focus_window_requested);
    assert_eq!(root.page, Page::Chats);
    assert_eq!(root.selected_peer.as_deref(), Some("U-peer"));
    assert_eq!(root.composer, "draft for peer");
    assert!(root.session_cache.read_private_state("drafts").is_none());
}

#[test]
fn tray_quit_cleanup_stops_workers_and_clears_cache() {
    let (mut root, _runtime) = quiet_root();
    activate(&mut root);
    root.game_extra_args = "-QuitArg".into();
    root.game_launch.extra = "-QuitArg".into();
    root.mark_game_options_changed();
    root.selected_peer = Some("U-peer".into());
    root.composer = "draft at quit".into();
    assert!(root.enter_background_now(BackgroundReason::Minimized));
    assert!(root.background.alloc_trim_pending.is_some());
    assert!(root.session_cache.read_private_state("drafts").is_some());

    let (tx, rx) = std::sync::mpsc::channel::<AudioCommand>();
    root.audio.worker = Some(tx);
    root.audio.request = 9;
    root.audio.playing = Some("MSG-audio".into());
    root.voice_seq = 5;
    root.voice_pending = Some(5);
    root.voice_peer = Some("U-peer".into());
    root.asset_cache.insert(
        "https://example.invalid/a.png",
        asset_entry(AssetVariant::Original),
    );

    root.cleanup_on_quit();

    assert!(matches!(rx.try_recv().unwrap(), AudioCommand::Stop));
    assert!(matches!(rx.try_recv().unwrap(), AudioCommand::Shutdown));
    assert!(root.audio.playing.is_none());
    assert!(root.voice_pending.is_none());
    assert!(root.voice_peer.is_none());
    assert!(root.asset_cache.is_empty());
    assert!(root.session_cache.read_private_state("drafts").is_none());
    assert!(root.composer.is_empty());
    assert!(root.composer_drafts.is_empty());
    assert_eq!(root.background.alloc_trim_pending, None);
    assert!(!root.game_save.dirty);
    assert_eq!(root.prefs.game_launch.extra, "-QuitArg");
}

#[test]
fn background_status_incident_notifies_but_drops_raw_status() {
    let (mut root, _runtime) = quiet_root();
    root.demo = false;
    root.prefs.notifications.status_incidents = true;
    root.page = Page::Status;
    root.status_incidents_seen = Some(HashSet::new());
    activate(&mut root);
    assert!(root.enter_background_now(BackgroundReason::Minimized));
    let seq = root.status_seq;
    root.status_loading = true;

    let mut feed = StatusFeed::default();
    feed.page = StatusPage {
        incidents: vec![StatusIncident {
            id: Some(9),
            title: "Outage".into(),
            content: Some("Details".into()),
            active: true,
            ..Default::default()
        }],
        ..Default::default()
    };
    let data = net::ServerStatusData {
        platform: None,
        stats: None,
        feed: Some(feed),
        news: Vec::new(),
        fetched_at: Utc::now(),
    };
    root.ui_tx
        .send_blocking(UiEvent::Net(net::Event::ServerStatus { seq, status: data }))
        .unwrap();
    root.drain_ui_events(None);

    let notifications = root.background.notifications.lock().unwrap().clone();
    assert_eq!(notifications.len(), 1);
    assert!(notifications[0].body.contains("Outage"));
    assert!(notifications[0].body.contains("Details"));
    assert!(
        root.status_data.is_none(),
        "background Status must drop the raw payload after notifying"
    );
    assert!(!root.status_loading);
}
