use super::*;
use crate::views::contacts::ContactListRow;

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

fn contact(id: &str, username: &str, display_name: &str) -> Contact {
    serde_json::from_value(serde_json::json!({
        "id": id,
        "ownerId": "U-Demo",
        "contactUsername": username,
        "contactStatus": "Accepted",
        "isAccepted": true,
        "profile": { "displayName": display_name },
    }))
    .expect("contact")
}

fn status(user_id: &str, online: &str, salt: &str, hashes: &[&str], current: i32) -> Status {
    serde_json::from_value(serde_json::json!({
        "userId": user_id,
        "onlineStatus": online,
        "sessionType": "GraphicalClient",
        "hashSalt": salt,
        "currentSessionIndex": current,
        "sessions": hashes
            .iter()
            .map(|hash| serde_json::json!({ "sessionHash": hash }))
            .collect::<Vec<_>>(),
    }))
    .expect("status")
}

fn session(id: &str, host: &str, name: &str) -> Session {
    serde_json::from_value(serde_json::json!({
        "sessionId": id,
        "name": name,
        "hostUserId": host,
        "hostUsername": host,
        "hasEnded": false,
        "isValid": true,
    }))
    .expect("session")
}

fn session_for_world(id: &str, host: &str, owner: &str, record: &str, name: &str) -> Session {
    serde_json::from_value(serde_json::json!({
        "sessionId": id,
        "name": name,
        "hostUserId": host,
        "hostUsername": host,
        "hasEnded": false,
        "isValid": true,
        "correspondingWorldId": { "ownerId": owner, "recordId": record },
    }))
    .expect("session")
}

fn world(id: &str, owner: &str, name: &str) -> Record {
    serde_json::from_value(serde_json::json!({
        "id": id,
        "ownerId": owner,
        "name": name,
        "recordType": "world",
    }))
    .expect("world")
}

fn stored(id: &str, kind: &str, body: &str) -> StoredMessage {
    StoredMessage {
        id: id.into(),
        sender_id: "U-peer".into(),
        kind: kind.into(),
        body: body.into(),
        sent_at: Utc::now(),
        read_at: None,
        delivery: Delivery::Sent,
    }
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

fn row(peer_id: &str, body: &str, at: DateTime<Utc>) -> ThreadRow {
    ThreadRow {
        peer_id: peer_id.into(),
        last_body: body.into(),
        last_kind: "Text".into(),
        last_sender: peer_id.into(),
        last_at: at,
        unread: 0,
    }
}

#[test]
fn contacts_people_rows_and_updates_share_arcs() {
    let (mut root, _runtime) = quiet_root();
    root.page = Page::Contacts;
    root.on_net(net::Event::Contacts(vec![contact("U-A", "ada", "Ada")]));

    let contact_arc = root.contacts[0].clone();
    let person_arc = root.people["U-A"].clone();
    assert!(Arc::ptr_eq(
        &contact_arc,
        person_arc.contact.as_ref().unwrap()
    ));

    let (rows, _) = root.cached_contact_rows();
    let row_person = rows
        .iter()
        .find_map(|row| match row {
            ContactListRow::Person(person) => Some(person),
            _ => None,
        })
        .expect("contact row");
    assert!(Arc::ptr_eq(row_person, &person_arc));

    root.rebuild_people();
    let rebuilt_person = root.people["U-A"].clone();
    assert!(!Arc::ptr_eq(&person_arc, &rebuilt_person));
    assert!(Arc::ptr_eq(
        &contact_arc,
        rebuilt_person.contact.as_ref().unwrap()
    ));

    root.on_net(net::Event::ContactUpdated(contact(
        "U-A",
        "ada",
        "Ada Updated",
    )));
    let updated_contact = root.contacts[0].clone();
    assert!(!Arc::ptr_eq(&contact_arc, &updated_contact));
    let updated_person = root.people["U-A"].clone();
    assert!(Arc::ptr_eq(
        &updated_contact,
        updated_person.contact.as_ref().unwrap()
    ));
    let (rows, _) = root.cached_contact_rows();
    let row_person = rows
        .iter()
        .find_map(|row| match row {
            ContactListRow::Person(person) => Some(person),
            _ => None,
        })
        .expect("updated contact row");
    assert!(Arc::ptr_eq(row_person, &updated_person));
}

#[test]
fn rebuild_people_prunes_inactive_placeholders_and_keeps_context() {
    let (mut root, _runtime) = quiet_root();
    root.page = Page::Contacts;
    root.page_contact = Some("U-A".into());
    root.on_net(net::Event::Contacts(vec![
        contact("U-A", "ada", "Ada"),
        contact("U-B", "bob", "Bob"),
    ]));
    let me_id = root.me_id.clone();
    root.ensure_person(&me_id);
    root.ensure_person("U-C");
    root.ensure_person("U-D");
    root.threads = vec![Arc::new(ThreadView {
        peer_id: "U-D".into(),
        name: "Dee".into(),
        preview: String::new(),
        at: Utc::now(),
        unread: 0,
        pinned: false,
    })];
    root.selected_peer = Some("U-B".into());
    root.on_net(net::Event::Status(status("U-A", "Online", "", &[], -1)));
    root.on_net(net::Event::Status(status("U-B", "Online", "", &[], -1)));
    let b_name = root.people["U-B"].display_name.clone();

    root.on_net(net::Event::Contacts(vec![contact("U-A", "ada", "Ada")]));

    assert_eq!(root.contacts.len(), 1);
    let contact_arc = root.contacts[0].clone();
    assert!(Arc::ptr_eq(
        &contact_arc,
        root.people["U-A"].contact.as_ref().unwrap()
    ));
    assert!(root.people.contains_key(&me_id));
    assert!(root.people.contains_key("U-A"));
    let b = root
        .people
        .get("U-B")
        .expect("selected peer placeholder kept");
    assert!(b.contact.is_none());
    assert_eq!(b.display_name, b_name);
    assert!(b.presence.is_none());
    assert!(root.people.contains_key("U-D"));
    assert!(root.people["U-D"].contact.is_none());
    assert!(!root.people.contains_key("U-C"));
    assert!(root.statuses.contains_key("U-A"));
    assert!(!root.statuses.contains_key("U-B"));
    assert!(!root.presence_session_cache.contains_key("U-B"));
}

#[test]
fn sessions_share_arcs_across_views_caches_and_presence() {
    let (mut root, _runtime) = quiet_root();
    root.on_net(net::Event::Contacts(vec![
        contact("U-friend", "friend", "Friend"),
        contact("U-other", "other", "Other"),
    ]));
    let salt = "salt";
    let hash_one = session_hash("S-1", salt);
    let hash_two = session_hash("S-2", salt);
    root.on_net(net::Event::Status(status(
        "U-friend",
        "Online",
        salt,
        &[&hash_one],
        0,
    )));
    root.on_net(net::Event::Status(status(
        "U-other",
        "Online",
        salt,
        &[&hash_two],
        0,
    )));
    root.on_net(net::Event::Session(session_for_world(
        "S-1", "U-friend", "U-owner", "R-w", "One",
    )));
    root.on_net(net::Event::Session(session_for_world(
        "S-2", "U-other", "U-owner", "R-other", "Two",
    )));

    let map_arc = root.sessions["S-1"].clone();
    assert!(Arc::ptr_eq(&map_arc, &root.sessions_list[0]));
    let presence_arc = root.people["U-friend"]
        .presence
        .as_ref()
        .unwrap()
        .session
        .as_ref()
        .unwrap()
        .clone();
    assert!(Arc::ptr_eq(&map_arc, &presence_arc));
    let resolved = root.resolve_presence("U-friend").unwrap();
    assert!(Arc::ptr_eq(&map_arc, resolved.session.as_ref().unwrap()));
    assert!(Arc::ptr_eq(
        &map_arc,
        root.presence_session_cache["U-friend"]
            .session
            .as_ref()
            .unwrap()
    ));

    root.world_category = WorldCategory::FriendSessions;
    let visible = root.visible_sessions();
    let visible_friend = visible
        .iter()
        .find(|session| session.session_id.as_deref() == Some("S-1"))
        .expect("visible friend session");
    assert!(Arc::ptr_eq(&map_arc, visible_friend));
    let visible_again = root.visible_sessions();
    assert!(Arc::ptr_eq(&visible, &visible_again));

    let target_world = world("R-w", "U-owner", "World");
    let for_world = root.sessions_for_world(&target_world);
    assert_eq!(for_world.len(), 1);
    assert!(Arc::ptr_eq(&map_arc, &for_world[0]));
    let world_cache = root.world_sessions_cache.as_ref().unwrap();
    assert!(Arc::ptr_eq(&map_arc, &world_cache.sessions[0]));

    root.open_session(Arc::clone(&map_arc));
    assert!(Arc::ptr_eq(
        root.selected_session.as_ref().unwrap(),
        &map_arc
    ));

    // Offline status prunes the presence session cache entry even if the
    // stale status still names a session hash.
    root.on_net(net::Event::Status(status(
        "U-friend",
        "Offline",
        salt,
        &[&hash_one],
        0,
    )));
    assert!(!root.presence_session_cache.contains_key("U-friend"));
    let offline = root.people["U-friend"].presence.as_ref().unwrap();
    assert!(!offline.online);
    assert!(offline.session.is_none());
    root.on_net(net::Event::Status(status(
        "U-friend",
        "Online",
        salt,
        &[&hash_one],
        0,
    )));
    assert!(root.presence_session_cache.contains_key("U-friend"));

    // Removing a contact prunes its person, status, and presence cache entry.
    assert!(root.presence_session_cache.contains_key("U-other"));
    root.on_net(net::Event::Contacts(vec![contact(
        "U-friend", "friend", "Friend",
    )]));
    assert!(!root.people.contains_key("U-other"));
    assert!(!root.statuses.contains_key("U-other"));
    assert!(!root.presence_session_cache.contains_key("U-other"));
    assert!(root.people.contains_key("U-friend"));

    // Event::Sessions wraps once and shares the same Arc between the map,
    // list, and derived caches.
    root.page = Page::Worlds;
    root.window_hidden = false;
    root.world_category = WorldCategory::All;
    root.selected_world = None;
    root.selected_session = None;
    root.sessions_seq = 42;
    root.on_net(net::Event::Sessions {
        seq: 42,
        sessions: vec![session_for_world(
            "S-3", "U-host", "U-owner", "R-w", "Three",
        )],
    });
    assert!(!root.sessions.contains_key("S-1"));
    let list_arc = root.sessions_list[0].clone();
    assert!(Arc::ptr_eq(&list_arc, &root.sessions["S-3"]));
    let visible = root.visible_sessions();
    assert!(Arc::ptr_eq(&list_arc, &visible[0]));
    let for_world = root.sessions_for_world(&target_world);
    assert!(Arc::ptr_eq(&list_arc, &for_world[0]));
}

#[test]
fn selected_world_and_detail_use_arcs() {
    let (mut root, _runtime) = quiet_root();
    root.page = Page::Worlds;
    root.window_hidden = false;
    root.open_world(world("R-1", "U-owner", "One"));
    assert_eq!(
        root.selected_world.as_ref().map(|world| world.id.as_str()),
        Some("R-1")
    );
    root.world_detail_seq = 7;
    root.world_detail_loading = true;
    root.on_net(net::Event::WorldDetail {
        seq: 7,
        record: world("R-1", "U-owner", "One Detailed"),
    });
    assert_eq!(
        root.selected_world
            .as_ref()
            .map(|world| world.name.as_str()),
        Some("One Detailed")
    );
    root.session_detail_seq = 8;
    root.session_detail_loading = true;
    root.on_net(net::Event::SessionDetail {
        seq: 8,
        session: session("S-1", "U-host", "One"),
    });
    assert_eq!(
        root.selected_session
            .as_ref()
            .and_then(|session| session.session_id.as_deref()),
        Some("S-1")
    );
}

#[test]
fn thread_previews_and_names_are_capped_at_char_boundaries() {
    let (mut root, _runtime) = quiet_root();
    let long_name = "名".repeat(300);
    let long_body = "é".repeat(400);
    root.on_net(net::Event::Contacts(vec![contact(
        "U-peer", "peer", &long_name,
    )]));
    let now = Utc::now();
    root.refresh_threads_from(vec![
        row("U-peer", &long_body, now),
        row("U-multi", "first line\nsecond line", now),
    ]);

    let long_thread = root
        .threads
        .iter()
        .find(|thread| thread.peer_id == "U-peer")
        .expect("long thread");
    assert_eq!(long_thread.name.chars().count(), THREAD_NAME_MAX_CHARS);
    assert!(long_thread.name.ends_with('…'));
    assert_eq!(
        long_thread.preview.chars().count(),
        THREAD_PREVIEW_MAX_CHARS
    );
    assert!(long_thread.preview.ends_with('…'));

    let multi = root
        .threads
        .iter()
        .find(|thread| thread.peer_id == "U-multi")
        .expect("multiline thread");
    assert_eq!(multi.preview, "first line");

    root.refresh_threads_from(vec![row("U-short", "short message", now)]);
    assert_eq!(root.threads[0].preview, "short message");
}

#[test]
fn thread_rows_reuse_thread_view_arcs() {
    let (mut root, _runtime) = quiet_root();
    root.refresh_threads_from(vec![row("U-peer", "hello", Utc::now())]);
    let thread_arc = root.threads[0].clone();
    let rows = root.filtered_threads();
    assert_eq!(rows.len(), 1);
    assert!(Arc::ptr_eq(&thread_arc, &rows[0]));
    assert!(Arc::ptr_eq(&thread_arc, &root.thread_view_rows[0]));
    let cached = root.filtered_threads();
    assert!(Arc::ptr_eq(&rows, &cached));
}

#[test]
fn thread_payloads_are_lazy_and_match_eager_parsing() {
    let invite = serde_json::json!({
        "name": "Driftwood Station",
        "description": "A quiet platform",
        "hostUsername": "aster",
        "activeUsers": 4,
        "maxUsers": 32,
        "accessLevel": "Anyone",
        "sessionUrls": ["lnl-nat://demo/session"]
    });
    let sound = serde_json::json!({
        "id": "R-sound",
        "name": "Voice memo",
        "recordType": "audio"
    });
    let object = serde_json::json!({
        "id": "R-object",
        "name": "Nox plush",
        "recordType": "object"
    });
    let messages = vec![
        stored("m-text", "Text", "hello"),
        stored("m-invite", "SessionInvite", &invite.to_string()),
        stored("m-invite-bad", "SessionInvite", "{not json"),
        stored("m-sound", "Sound", &sound.to_string()),
        stored("m-sound-bad", "Sound", "{"),
        stored("m-object", "Object", &object.to_string()),
        stored("m-object-bad", "Object", "{"),
        stored("m-join", "InviteRequest", ""),
        stored("m-credit", "CreditTransfer", ""),
        stored("m-other", "FutureKind", ""),
    ];
    let thread = ThreadMessages::new(messages.clone());
    assert_eq!(thread.payloads.len(), messages.len());
    assert!(thread.payloads.iter().all(|slot| slot.get().is_none()));

    for (index, message) in messages.iter().enumerate() {
        let expected = ThreadMessages::payload_for(message);
        let actual = thread.payload(index);
        assert_eq!(format!("{expected:?}"), format!("{actual:?}"));
        assert!(thread.payloads[index].get().is_some());
    }

    let mut cloned = thread.clone();
    assert!(cloned.payloads.iter().all(|slot| slot.get().is_some()));
    cloned.upsert(stored("m-invite", "Text", "plain"));
    let index = cloned
        .messages
        .iter()
        .position(|message| message.id == "m-invite")
        .unwrap();
    assert!(cloned.payloads[index].get().is_none());
    assert!(matches!(cloned.payload(index), MessagePayload::Other));
    assert!(cloned.payloads[index].get().is_some());
}

#[test]
fn hidden_and_off_page_thread_events_persist_but_defer_reload_and_read() {
    let (mut root, _runtime) = quiet_root();
    let me = root.me_id.clone();
    let base = Utc::now() - chrono::Duration::seconds(10);
    root.store.as_ref().unwrap().insert_outgoing_kind(
        &me,
        "U-peer",
        "old message",
        "MSG-old",
        base,
        Delivery::Sent,
        "Text",
    );
    root.page = Page::Chats;
    root.selected_peer = Some("U-peer".into());
    root.window_active = true;
    root.reload_thread();
    assert_eq!(root.thread_messages.messages.len(), 1);

    root.window_hidden = true;
    root.on_net(net::Event::Thread {
        peer_id: "U-peer".into(),
        messages: vec![message(
            "MSG-hidden",
            "U-peer",
            &me,
            "while hidden",
            Utc::now(),
        )],
    });
    assert!(
        root.store
            .as_ref()
            .unwrap()
            .messages_between("U-peer", 10)
            .iter()
            .any(|message| message.id == "MSG-hidden")
    );
    assert!(
        !root
            .thread_messages
            .messages
            .iter()
            .any(|message| message.id == "MSG-hidden"),
        "hidden thread results must not reload the open thread"
    );
    assert!(
        !root
            .store
            .as_ref()
            .unwrap()
            .unread_ids_from("U-peer", &me)
            .is_empty(),
        "hidden thread results must not be marked read"
    );
    assert!(root.threads_dirty);

    root.window_hidden = false;
    root.resume_session();
    assert!(
        root.thread_messages
            .messages
            .iter()
            .any(|message| message.id == "MSG-hidden")
    );
    assert!(
        root.store
            .as_ref()
            .unwrap()
            .unread_ids_from("U-peer", &me)
            .is_empty()
    );
    assert!(!root.threads_dirty);

    root.set_page(Page::Contacts);
    assert!(root.thread_messages.messages.is_empty());
    root.on_net(net::Event::Thread {
        peer_id: "U-peer".into(),
        messages: vec![message(
            "MSG-offpage",
            "U-peer",
            &me,
            "while away",
            Utc::now(),
        )],
    });
    assert!(
        root.store
            .as_ref()
            .unwrap()
            .messages_between("U-peer", 10)
            .iter()
            .any(|message| message.id == "MSG-offpage")
    );
    assert!(root.thread_messages.messages.is_empty());
    assert!(
        !root
            .store
            .as_ref()
            .unwrap()
            .unread_ids_from("U-peer", &me)
            .is_empty()
    );
    root.set_page(Page::Chats);
    assert!(
        root.thread_messages
            .messages
            .iter()
            .any(|message| message.id == "MSG-offpage")
    );
    assert!(
        root.store
            .as_ref()
            .unwrap()
            .unread_ids_from("U-peer", &me)
            .is_empty()
    );
}

#[test]
fn profile_worlds_are_scoped_to_the_visible_active_profile() {
    let (mut root, _runtime) = quiet_root();
    root.page = Page::Contacts;
    root.page_contact = Some("U-A".into());
    root.window_hidden = false;
    let before = root.profile_worlds_seq;
    root.ensure_profile_worlds("U-A");
    assert_eq!(root.profile_worlds_for.as_deref(), Some("U-A"));
    assert_eq!(root.profile_worlds_seq, before.wrapping_add(1));
    assert!(!root.profile_worlds_loading);
    let loaded_seq = root.profile_worlds_seq;
    root.ensure_profile_worlds("U-A");
    assert_eq!(root.profile_worlds_seq, loaded_seq);
    root.ensure_profile_worlds("U-B");
    assert_eq!(root.profile_worlds_for.as_deref(), Some("U-A"));
    assert_eq!(root.profile_worlds_seq, loaded_seq);

    root.window_hidden = true;
    root.ensure_profile_worlds("U-B");
    assert_eq!(root.profile_worlds_for.as_deref(), Some("U-A"));
    assert_eq!(root.profile_worlds_seq, loaded_seq);
    root.window_hidden = false;

    root.page = Page::Chats;
    root.selected_peer = Some("U-B".into());
    root.detail_open = false;
    root.ensure_profile_worlds("U-B");
    assert_eq!(root.profile_worlds_for.as_deref(), Some("U-A"));
    root.detail_open = true;
    root.ensure_profile_worlds("U-B");
    assert_eq!(root.profile_worlds_for.as_deref(), Some("U-B"));
    assert!(root.profile_worlds_seq > loaded_seq);

    let mut record = world("R-1", "U-owner", "World One");
    record.thumbnail_uri = Some("resdb:///thumb.png".into());
    record.description = Some("Large description kept out of state".into());
    let seq = root.profile_worlds_seq;
    root.profile_worlds_loading = true;
    root.on_net(net::Event::UserWorlds {
        seq,
        user_id: "U-B".into(),
        records: vec![record],
    });
    assert_eq!(
        root.profile_worlds,
        vec![ProfileWorldLink {
            id: "R-1".into(),
            name: "World One".into(),
            owner_id: Some("U-owner".into()),
        }]
    );
    assert!(!root.profile_worlds_loading);

    let stale_seq = root.profile_worlds_seq;
    root.detail_open = false;
    root.clear_profile_worlds();
    assert_eq!(root.profile_worlds_seq, stale_seq.wrapping_add(1));
    assert!(root.profile_worlds.is_empty());
    assert!(root.profile_worlds_for.is_none());
    root.profile_worlds_loading = true;
    root.on_net(net::Event::UserWorlds {
        seq: stale_seq,
        user_id: "U-B".into(),
        records: vec![world("R-stale", "U-owner", "Stale")],
    });
    assert!(root.profile_worlds.is_empty());
    assert!(
        root.profile_worlds_loading,
        "stale responses must not reset the newer loading flag"
    );

    root.detail_open = true;
    root.profile_worlds_for = Some("U-A".into());
    root.profile_worlds_seq = root.profile_worlds_seq.wrapping_add(1);
    let seq = root.profile_worlds_seq;
    root.profile_worlds_loading = true;
    root.on_net(net::Event::UserWorlds {
        seq,
        user_id: "U-A".into(),
        records: vec![world("R-wrong", "U-owner", "Wrong Peer")],
    });
    assert!(root.profile_worlds.is_empty());
    assert!(!root.profile_worlds_loading);

    root.profile_worlds_for = Some("U-B".into());
    root.profile_worlds_seq = root.profile_worlds_seq.wrapping_add(1);
    let seq = root.profile_worlds_seq;
    root.window_hidden = true;
    root.profile_worlds_loading = true;
    root.on_net(net::Event::UserWorlds {
        seq,
        user_id: "U-B".into(),
        records: vec![world("R-hidden", "U-owner", "Hidden")],
    });
    assert!(root.profile_worlds.is_empty());
    assert!(!root.profile_worlds_loading);
    root.window_hidden = false;

    root.profile_worlds_error = None;
    root.profile_worlds_loading = true;
    root.on_net(net::Event::UserWorldsFailed {
        seq,
        user_id: "U-B".into(),
        error: resonite_api::Error::Local("profile worlds failed".into()),
    });
    assert!(root.profile_worlds_error.is_some());
    assert!(!root.profile_worlds_loading);
}
