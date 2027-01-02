//! A small, entirely fictional dataset for `--demo`.
//!
//! Useful for looking at the interface without a Resonite account. Nothing in
//! here talks to the network, and the data is never written to disk.

use std::collections::HashMap;
use std::sync::Arc;

use chrono::{DateTime, Duration, Utc};
use resonite_api::models::{
    Contact, DBAsset, Message, Record, RecordVersion, Session, Status, User,
};
use resonite_api::session_hash;
use serde_json::json;

use crate::state::Root;

struct Spec {
    id: &'static str,
    username: &'static str,
    display: &'static str,
    status: &'static str,
    accepted: bool,
    online: bool,
    online_status: &'static str,
    world: Option<&'static str>,
    users: u32,
    note: &'static str,
    registered: &'static str,
    tags: &'static [&'static str],
    pinned: bool,
    seen_ago: Option<i64>,
}

pub fn seed(root: &mut Root) {
    let Some(store) = root.store.as_ref() else {
        return;
    };
    let now = Utc::now();
    let me_id = "U-Demo";

    let me: User = serde_json::from_value(json!({
        "id": me_id,
        "username": "you",
        "normalizedUsername": "you",
        "registrationDate": "2024-03-02T18:20:00Z",
        "isVerified": true,
        "isActiveSupporter": true,
        "profile": { "displayName": "You", "description": "Trying out Resonitex." }
    }))
    .expect("demo user");

    let specs = [
        Spec {
            id: "U-DemoMori",
            username: "mori",
            display: "Mori",
            status: "Accepted",
            accepted: true,
            online: true,
            online_status: "Online",
            world: Some("<color=hero.cyan>Neon Conservatory</color>"),
            users: 8,
            note: "Met in the Quiet Archive. Builds light rigs, always up for a late session.",
            registered: "2021-08-14T09:10:00Z",
            tags: &["builder", "night owl"],
            pinned: true,
            seen_ago: None,
        },
        Spec {
            id: "U-DemoAster",
            username: "aster",
            display: "Aster",
            status: "Accepted",
            accepted: true,
            online: true,
            online_status: "Away",
            world: Some("Driftwood Station"),
            users: 4,
            note: "Runs the train world. Sends excellent session invites.",
            registered: "2022-02-27T15:45:00Z",
            tags: &["worlds"],
            pinned: false,
            seen_ago: None,
        },
        Spec {
            id: "U-DemoKite",
            username: "kite",
            display: "Kite",
            status: "Accepted",
            accepted: true,
            online: false,
            online_status: "Offline",
            world: None,
            users: 0,
            note: "",
            registered: "2023-11-03T21:05:00Z",
            tags: &[],
            pinned: false,
            seen_ago: Some(6 * 3600),
        },
        Spec {
            id: "U-DemoNox",
            username: "nox",
            display: "<b>Nox</b>",
            status: "Requested",
            accepted: true,
            online: true,
            online_status: "Online",
            world: Some("The Quiet Archive"),
            users: 2,
            note: "",
            registered: "2020-06-19T12:30:00Z",
            tags: &[],
            pinned: false,
            seen_ago: None,
        },
        Spec {
            id: "U-DemoLin",
            username: "lin",
            display: "Lin",
            status: "Accepted",
            accepted: false,
            online: false,
            online_status: "Offline",
            world: None,
            users: 0,
            note: "",
            registered: "2024-01-08T18:00:00Z",
            tags: &[],
            pinned: false,
            seen_ago: Some(30 * 3600),
        },
        Spec {
            id: "U-DemoVale",
            username: "vale",
            display: "Vale",
            status: "Accepted",
            accepted: true,
            online: false,
            online_status: "Busy",
            world: None,
            users: 0,
            note: "Quiet, but always replies eventually.",
            registered: "2019-09-12T08:15:00Z",
            tags: &["quiet"],
            pinned: false,
            seen_ago: Some(2 * 86_400),
        },
    ];

    let mut contacts = Vec::new();
    let mut statuses: HashMap<String, Status> = HashMap::new();
    let mut sessions: HashMap<String, Session> = HashMap::new();

    for spec in &specs {
        let contact: Contact = serde_json::from_value(json!({
            "id": spec.id,
            "ownerId": me_id,
            "contactUsername": spec.username,
            "contactStatus": spec.status,
            "isAccepted": spec.accepted,
            "latestMessageTime": now.to_rfc3339(),
            "profile": {
                "displayName": spec.display,
                "description": "",
                "iconUrl": null
            }
        }))
        .expect("demo contact");
        contacts.push(contact.clone());
        store.upsert_contacts(std::slice::from_ref(&contact));
        if !spec.note.is_empty() || !spec.tags.is_empty() || spec.pinned {
            let tags: Vec<String> = spec.tags.iter().map(|s| s.to_string()).collect();
            store
                .set_meta_fields(
                    spec.id,
                    (!spec.note.is_empty()).then_some(spec.note),
                    Some(&tags),
                    Some(spec.pinned),
                )
                .expect("demo metadata");
        }
        if let Some(seconds) = spec.seen_ago {
            store.touch_seen_online(spec.id, now - Duration::seconds(seconds));
        }

        if spec.online {
            let salt = format!("demo-salt-{}", spec.id);
            let session_id = format!("S-demo-{}", spec.id);
            let hash = session_hash(&session_id, &salt);
            let session: Session = serde_json::from_value(json!({
                "sessionId": session_id,
                "name": spec.world.unwrap_or("A session"),
                "hostUsername": spec.username,
                "activeUsers": spec.users,
                "maxUsers": 32,
                "accessLevel": "Anyone",
                "hasEnded": false
            }))
            .expect("demo session");
            sessions.insert(session_id, session);
            let status: Status = serde_json::from_value(json!({
                "userId": spec.id,
                "sessionType": "GraphicalClient",
                "isPresent": true,
                "onlineStatus": spec.online_status,
                "hashSalt": salt,
                "appVersion": "2026.10.29.1239",
                "lastStatusChange": now.to_rfc3339(),
                "sessions": [{ "sessionHash": hash, "sessionHidden": false, "isHost": false }],
                "currentSessionIndex": 0
            }))
            .expect("demo status");
            statuses.insert(spec.id.to_string(), status);
        }
    }

    let mut messages: Vec<Message> = Vec::new();
    let text = |id: &str,
                sender: &str,
                recipient: &str,
                body: &str,
                at: DateTime<Utc>,
                read: bool|
     -> Message {
        serde_json::from_value(json!({
            "id": id,
            "senderId": sender,
            "recipientId": recipient,
            "messageType": "Text",
            "content": body,
            "sendTime": at.to_rfc3339(),
            "lastUpdateTime": at.to_rfc3339(),
            "readTime": read.then(|| at.to_rfc3339()),
        }))
        .expect("demo message")
    };

    let mori = "U-DemoMori";
    messages.push(text(
        "MSG-demo-01",
        me_id,
        mori,
        "the light rig you showed me <mark=#e3a35f55>actually worked</mark>",
        now - Duration::minutes(58),
        true,
    ));
    messages.push(text(
        "MSG-demo-02",
        mori,
        me_id,
        "told you. <b>two lamps</b> and a bit of <i>patience</i>",
        now - Duration::minutes(54),
        true,
    ));
    messages.push(text(
        "MSG-demo-03",
        me_id,
        mori,
        "<color=hero.cyan>sending you the prefab</color> in a bit",
        now - Duration::minutes(51),
        true,
    ));
    messages.push(text(
        "MSG-demo-04",
        mori,
        me_id,
        "no rush. i'm in the conservatory<br>if you want to see the new ceiling",
        now - Duration::minutes(44),
        true,
    ));
    messages.push(text(
        "MSG-demo-05",
        mori,
        me_id,
        "<size=120%>今晚八点老地方？</size>",
        now - Duration::minutes(6),
        false,
    ));
    messages.push(text(
        "MSG-demo-06",
        mori,
        me_id,
        "brought the <u>spare controllers</u> <s>too</s>",
        now - Duration::minutes(4),
        false,
    ));

    let aster = "U-DemoAster";
    messages.push(text(
        "MSG-demo-07",
        aster,
        me_id,
        "found a station with a working train timetable",
        now - Duration::days(1) - Duration::hours(3),
        true,
    ));
    let invite: Message = serde_json::from_value(json!({
        "id": "MSG-demo-08",
        "senderId": aster,
        "recipientId": me_id,
        "messageType": "SessionInvite",
        "content": serde_json::to_string(&json!({
            "name": "<color=hero.orange>Driftwood Station</color>",
            "description": "A quiet platform, a <b>working timetable</b>, and too many benches.",
            "sessionId": "S-demo-U-DemoAster",
            "hostUsername": "aster",
            "hostUserId": aster,
            "sessionUrls": ["lnl-nat://demo/session"],
            "accessLevel": "Anyone",
            "activeUsers": 4,
            "maxUsers": 32
        })).expect("invite json"),
        "sendTime": (now - Duration::days(1) - Duration::hours(3)).to_rfc3339(),
        "lastUpdateTime": (now - Duration::days(1) - Duration::hours(3)).to_rfc3339(),
        "readTime": (now - Duration::days(1)).to_rfc3339()
    }))
    .expect("demo invite");
    messages.push(invite);
    messages.push(text(
        "MSG-demo-09",
        me_id,
        aster,
        "that's absurd. joining later",
        now - Duration::days(1) - Duration::hours(2),
        true,
    ));
    messages.push(text(
        "MSG-demo-10",
        aster,
        me_id,
        "it breaks if you look at it too long",
        now - Duration::days(1) - Duration::hours(2) + Duration::minutes(1),
        true,
    ));
    messages.push(text(
        "MSG-demo-15",
        aster,
        me_id,
        "the timetable is broken again, by the way",
        now - Duration::minutes(18),
        false,
    ));

    let kite = "U-DemoKite";
    messages.push(text(
        "MSG-demo-11",
        kite,
        me_id,
        "the archive index is fixed",
        now - Duration::days(3),
        true,
    ));
    messages.push(text(
        "MSG-demo-12",
        me_id,
        kite,
        "you are a lifesaver",
        now - Duration::days(3) + Duration::minutes(2),
        true,
    ));
    messages.push(text(
        "MSG-demo-13",
        kite,
        me_id,
        "i know",
        now - Duration::days(3) + Duration::minutes(3),
        true,
    ));

    messages.push(text(
        "MSG-demo-14",
        me_id,
        "U-DemoVale",
        "did you ever finish that world?",
        now - Duration::weeks(2),
        true,
    ));

    let record = |id: &str, name: &str, kind: &str, size: u64, days: i64| -> Record {
        Record {
            id: id.into(),
            owner_id: Some(me_id.into()),
            owner_name: Some("You".into()),
            asset_uri: (!matches!(kind, "directory" | "link"))
                .then(|| format!("resdb:///{}.brson", "0".repeat(64))),
            thumbnail_uri: None,
            name: name.into(),
            description: None,
            record_type: Some(kind.into()),
            path: Some("Inventory".into()),
            tags: vec![name.to_lowercase()],
            version: Some(RecordVersion {
                global_version: 1,
                local_version: 1,
                last_modifying_user_id: Some(me_id.into()),
                last_modifying_machine_id: None,
            }),
            asset_manifest: if size > 0 {
                vec![DBAsset {
                    hash: "0".repeat(64),
                    bytes: size,
                }]
            } else {
                Vec::new()
            },
            is_public: false,
            is_for_patrons: false,
            is_listed: false,
            is_read_only: false,
            is_deleted: false,
            creation_time: Some(now - Duration::days(days)),
            last_modification_time: Some(now - Duration::days(days)),
            first_publish_time: None,
            visits: 0,
            rating: 0.0,
            random_order: 0,
        }
    };
    let mut inventory = vec![
        record("R-demo-avatars", "Avatars", "directory", 0, 88),
        record("R-demo-tools", "Tools", "directory", 0, 64),
        record("R-demo-shots", "Screenshots", "directory", 0, 21),
        record(
            "R-demo-long",
            "AI Translation Addon For Mute Helper",
            "directory",
            0,
            2,
        ),
        record("R-demo-essentials", "Resonite Essentials", "link", 0, 120),
        record("R-demo-nox", "Nox plush", "object", 2_480_000, 3),
        record("R-demo-rig", "Camera rig", "object", 18_700_000, 12),
        record("R-demo-voice", "Voice memo", "audio", 1_240_000, 1),
        record("R-demo-world", "Quiet Archive orb", "world", 42_000_000, 31),
    ];
    // The shared link gets its group URI and the blue corner; the other folder
    // demonstrates the pale-blue tint for somebody else's inventory.
    if let Some(link) = inventory
        .iter_mut()
        .find(|record| record.id == "R-demo-essentials")
    {
        link.asset_uri = Some("resrec:///G-Resonite/Inventory/Resonite Essentials".into());
    }
    inventory.push(Record {
        id: "R-demo-other".into(),
        owner_id: Some("U-DemoAster".into()),
        owner_name: Some("Aster".into()),
        name: "Shared builds".into(),
        record_type: Some("directory".into()),
        path: Some("Inventory".into()),
        creation_time: Some(now - Duration::days(9)),
        last_modification_time: Some(now - Duration::days(2)),
        ..Record::default()
    });
    let voice_record = inventory
        .iter()
        .find(|record| record.id == "R-demo-voice")
        .cloned()
        .expect("demo voice record");
    let object_record = inventory
        .iter()
        .find(|record| record.id == "R-demo-nox")
        .cloned()
        .expect("demo object record");
    let sound = serde_json::json!({
        "id": "MSG-demo-17",
        "senderId": "U-DemoMori",
        "recipientId": me_id,
        "messageType": "Sound",
        "content": serde_json::to_string(&voice_record).expect("voice record json"),
        "sendTime": (now - Duration::minutes(38)).to_rfc3339(),
        "lastUpdateTime": (now - Duration::minutes(38)).to_rfc3339(),
        "readTime": (now - Duration::minutes(37)).to_rfc3339(),
    });
    messages.push(serde_json::from_value(sound).expect("demo sound message"));
    let object = serde_json::json!({
        "id": "MSG-demo-18",
        "senderId": "U-DemoAster",
        "recipientId": me_id,
        "messageType": "Object",
        "content": serde_json::to_string(&object_record).expect("object record json"),
        "sendTime": (now - Duration::minutes(33)).to_rfc3339(),
        "lastUpdateTime": (now - Duration::minutes(33)).to_rfc3339(),
        "readTime": (now - Duration::minutes(32)).to_rfc3339(),
    });
    messages.push(serde_json::from_value(object).expect("demo object message"));

    store.upsert_messages(me_id, &messages);

    store.log_event_at_localized(
        "contact",
        Some("U-DemoNox"),
        "Nox sent you a contact request",
        "event-contact-request",
        r#"{"name":"Nox"}"#,
        now - Duration::minutes(12),
    );
    store.log_event_at_localized(
        "presence",
        Some("U-DemoMori"),
        "Mori came online",
        "event-online",
        r#"{"name":"Mori"}"#,
        now - Duration::minutes(26),
    );
    store.log_event_at_localized(
        "presence",
        Some("U-DemoAster"),
        "Aster is in Driftwood Station",
        "event-session",
        r#"{"name":"Aster","session":"Driftwood Station"}"#,
        now - Duration::hours(2),
    );
    store.log_event_at_localized(
        "presence",
        Some("U-DemoKite"),
        "Kite went offline",
        "event-offline",
        r#"{"name":"Kite"}"#,
        now - Duration::hours(6),
    );
    store.log_event_at_localized(
        "presence",
        Some("U-DemoMori"),
        "Mori is in <color=hero.cyan>Neon Conservatory</color>",
        "event-session",
        r#"{"name":"Mori","session":"<color=hero.cyan>Neon Conservatory</color>"}"#,
        now - Duration::hours(26),
    );
    store.log_event_at_localized(
        "contact",
        Some("U-DemoMori"),
        "You are now contacts with Mori",
        "event-contact-added",
        r#"{"name":"Mori"}"#,
        now - Duration::days(9),
    );

    root.inventory_path = "Inventory".into();
    root.inventory_records = std::sync::Arc::new(inventory);
    root.inventory_revision = root.inventory_revision.wrapping_add(1);
    root.inventory_selected = Some("R-demo-nox".into());
    root.inventory_storage = Some(resonite_api::models::StorageQuota {
        used_bytes: 172_694_985_6,
        quota_bytes: 5_368_709_120,
        full_quota_bytes: 5_368_709_120,
    });
    root.me = Some(me);
    root.me_id = me_id.to_string();
    root.contacts = contacts.into_iter().map(Arc::new).collect();
    root.statuses = statuses;
    root.sessions = sessions
        .into_iter()
        .map(|(id, session)| (id, Arc::new(session)))
        .collect();

    // Demo profiles are local; surface the registration dates the API would
    // normally return so the details panel has something to show.
    root.rebuild_people();
    for spec in &specs {
        let Ok(at) = DateTime::parse_from_rfc3339(spec.registered) else {
            continue;
        };
        if let Some(person) = root.people.get_mut(spec.id) {
            Arc::make_mut(person).registered_at = Some(at.with_timezone(&Utc));
        }
    }
}

/// World cards for the demo explorer. None of these records are real; they
/// only exercise the grid, filtering and detail pane without a network.
pub fn worlds() -> Vec<Record> {
    let now = Utc::now();
    let specs = [
        (
            "R-demo-neon",
            "U-DemoMori",
            "Mori",
            "Neon Conservatory",
            "A quiet glasshouse of light, rain and overgrown cables.",
            &["social", "art", "featured"][..],
            8,
            1240,
        ),
        (
            "R-demo-station",
            "U-DemoAster",
            "Aster",
            "Driftwood Station",
            "A coastal station held together by warm lamps and timetables.",
            &["social", "world"][..],
            4,
            832,
        ),
        (
            "R-demo-archive",
            "U-DemoNox",
            "Nox",
            "Quiet Archive",
            "A library for things that were almost forgotten.",
            &["art", "education"][..],
            0,
            318,
        ),
        (
            "R-demo-forest",
            "U-DemoKite",
            "Kite",
            "Essentially a Forest",
            "Moss, distant bells, and a path that keeps folding back.",
            &["social", "game", "featured"][..],
            2,
            901,
        ),
    ];
    specs
        .iter()
        .map(
            |(id, owner, owner_name, name, description, tags, users, visits)| {
                let _ = users;
                serde_json::from_value(json!({
                    "id": id,
                    "ownerId": owner,
                    "ownerName": owner_name,
                    "name": name,
                    "description": description,
                    "recordType": "world",
                    "tags": tags,
                    "isPublic": true,
                    "isListed": true,
                    "creationTime": now - Duration::days(38),
                    "lastModificationTime": now - Duration::days(2),
                    "visits": visits,
                    "rating": 0
                }))
                .expect("demo world")
            },
        )
        .collect()
}

pub fn sessions() -> Vec<Session> {
    let specs = [
        (
            "S-demo-mori",
            "Neon Conservatory",
            "U-DemoMori",
            "Mori",
            8,
            false,
            "Anyone",
        ),
        (
            "S-demo-aster",
            "Driftwood Station",
            "U-DemoAster",
            "Aster",
            4,
            false,
            "Anyone",
        ),
        (
            "S-demo-kite",
            "Essentially a Forest",
            "U-DemoKite",
            "Kite",
            2,
            false,
            "Contacts",
        ),
        (
            "S-demo-headless",
            "Metaverse Academia",
            "U-DemoNox",
            "Nox",
            0,
            true,
            "Anyone",
        ),
    ];
    specs
        .iter()
        .map(|(id, name, host_id, host, users, headless, access)| {
            serde_json::from_value(json!({
                "sessionId": id,
                "name": name,
                "hostUserId": host_id,
                "hostUsername": host,
                "activeUsers": users,
                "joinedUsers": users,
                "totalJoinedUsers": users,
                "totalActiveUsers": users,
                "maxUsers": 32,
                "accessLevel": access,
                "hasEnded": false,
                "isValid": true,
                "headlessHost": headless,
                "tags": ["social", "demo"],
                "sessionUsers": [],
                "sessionURLs": [format!("lnl-nat://demo/{id}")]
            }))
            .expect("demo session")
        })
        .collect()
}

/// Fictional community events for the demo activity feed. They are local
/// only: no image, web session or community URLs are attached.
pub fn community_events() -> Vec<crate::events::Event> {
    let now = Utc::now();
    let event = |id: &str,
                 name: &str,
                 description: &str,
                 location: &str,
                 community: &str,
                 start_hours: i64,
                 length_hours: i64|
     -> crate::events::Event {
        crate::events::Event {
            id: id.to_string(),
            name: name.to_string(),
            description: description.to_string(),
            session_image: None,
            location_str: Some(format!("Demo world: {location}")),
            location_web_session_url: None,
            start_time: (now + Duration::hours(start_hours)).to_rfc3339(),
            end_time: Some((now + Duration::hours(start_hours + length_hours)).to_rfc3339()),
            community_name: community.to_string(),
            community_url: None,
            tags: "social, demo".to_string(),
        }
    };
    vec![
        event(
            "demo-event-1",
            "Neon Conservatory Open Studio",
            "A relaxed evening of light rigs and glasshouse building.",
            "Neon Conservatory",
            "Demo Builders",
            3,
            2,
        ),
        event(
            "demo-event-2",
            "Driftwood Station Timetable Run",
            "Ride the timetable line and help tidy up the platforms.",
            "Driftwood Station",
            "Demo Builders",
            27,
            2,
        ),
        event(
            "demo-event-3",
            "Quiet Archive Repair Night",
            "Bring a broken prefab and sort through the card catalogue.",
            "Quiet Archive",
            "Demo Archivists",
            51,
            3,
        ),
        event(
            "demo-event-4",
            "Essentially a Forest Lantern Walk",
            "Follow the folding path with lanterns and distant bells.",
            "Essentially a Forest",
            "Demo Builders",
            99,
            2,
        ),
    ]
}

/// A small snapshot for the demo status page. The times and service names are
/// intentionally generic; the shape is the same as the live aggregation.
pub fn server_status() -> crate::net::ServerStatusData {
    use resonite_api::http::OnlineStats;
    use resonite_api::models::PlatformInfo;
    use resonite_api::status::{
        Heartbeat, StatusConfig, StatusFeed, StatusGroup, StatusMonitor, StatusPage, SteamNewsItem,
    };

    let mut stats = OnlineStats::default();
    stats.users = 412;
    stats.sessions = 503;
    stats.registered_users = 412;
    stats.present_users = 254;
    stats.away_users = 158;
    stats.visible_sessions = 381;
    stats.hidden_sessions = 122;
    stats.active_sessions = 29;
    stats.instance_count = 503;
    stats.users_in_vr = 142;
    stats.users_in_screen = 112;
    stats.users_on_desktop = 158;
    stats.users_in_visible_public_sessions = 53;
    stats.active_sessions = 29;

    let mut feed = StatusFeed::default();
    feed.page = StatusPage {
        config: StatusConfig {
            title: "Resonite".into(),
            ..Default::default()
        },
        public_group_list: vec![
            StatusGroup {
                id: 1,
                name: "Services".into(),
                monitor_list: vec![
                    StatusMonitor {
                        id: 1,
                        name: "API".into(),
                        kind: Some("http".into()),
                        ..Default::default()
                    },
                    StatusMonitor {
                        id: 2,
                        name: "Website".into(),
                        kind: Some("http".into()),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            },
            StatusGroup {
                id: 2,
                name: "Networking".into(),
                monitor_list: vec![StatusMonitor {
                    id: 3,
                    name: "Relay EU".into(),
                    kind: Some("json-query".into()),
                    ..Default::default()
                }],
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    for id in 1..=3 {
        feed.heartbeat_list.insert(
            id,
            vec![Heartbeat {
                status: 1,
                time: Some("2026-12-10 02:30:02".into()),
                ping: Some(104),
                ..Default::default()
            }],
        );
        feed.uptime_list.insert(id, 1.0);
    }

    crate::net::ServerStatusData {
        platform: Some(PlatformInfo {
            name: Some("Resonite".into()),
            steam_app_id: Some("2519830".into()),
            studio_name_short: Some("YDMS".into()),
            ..Default::default()
        }),
        stats: Some(stats),
        feed: Some(feed),
        news: vec![SteamNewsItem {
            gid: "demo".into(),
            title: "2026.11.30.1384 - Video privacy, vertical videos, Snapper multi-item support"
                .into(),
            url: "https://store.steampowered.com/app/2519830/Resonite/".into(),
            contents: "A demo update entry for the status page.".into(),
            date: Utc::now().timestamp(),
            ..Default::default()
        }],
        fetched_at: Utc::now(),
    }
}

/// Every record shown by the "All records" view in demo mode: the account's
/// own visible inventory records plus examples of each hidden category.
pub fn all_records(inventory: &[Record], me: &str) -> Vec<Record> {
    let now = Utc::now();
    let mut records: Vec<Record> = inventory
        .iter()
        .filter(|record| record.owner_id.as_deref() == Some(me))
        .cloned()
        .collect();
    let base = |id: &str,
                name: &str,
                kind: &str,
                path: Option<&str>,
                tags: &[&str],
                size: u64,
                deleted: bool|
     -> Record {
        Record {
            id: id.into(),
            owner_id: Some(me.into()),
            owner_name: Some("You".into()),
            asset_uri: (!matches!(kind, "directory" | "link"))
                .then(|| format!("resdb:///{}.brson", "a".repeat(64))),
            thumbnail_uri: None,
            name: name.into(),
            description: None,
            record_type: Some(kind.into()),
            path: path.map(str::to_string),
            tags: tags.iter().map(|tag| (*tag).to_string()).collect(),
            version: Some(RecordVersion {
                global_version: 1,
                local_version: 1,
                last_modifying_user_id: Some(me.into()),
                last_modifying_machine_id: None,
            }),
            asset_manifest: if size > 0 {
                vec![DBAsset {
                    hash: "a".repeat(64),
                    bytes: size,
                }]
            } else {
                Vec::new()
            },
            is_public: false,
            is_for_patrons: false,
            is_listed: false,
            is_read_only: false,
            is_deleted: deleted,
            creation_time: Some(now - Duration::days(14)),
            last_modification_time: Some(now - Duration::days(3)),
            first_publish_time: None,
            visits: 0,
            rating: 0.0,
            random_order: 0,
        }
    };
    records.push(base(
        "R-demo-orphan",
        "Orphaned lamp",
        "object",
        Some("Inventory\\Lost Folder\\Lamps"),
        &["lamp", "resonitex_file_size:1240000"],
        1_240_000,
        false,
    ));
    records.push(base(
        "R-demo-orphan-dir",
        "Old Projects",
        "directory",
        Some("Inventory\\Archive"),
        &["archive"],
        0,
        false,
    ));
    records.push(base(
        "R-demo-orphan-child",
        "Old poster",
        "object",
        Some("Inventory\\Archive\\Old Projects"),
        &["poster", "resonitex_file_size:860000"],
        860_000,
        false,
    ));
    records.push(base(
        "R-demo-attachment",
        "screenshot.png",
        "object",
        None,
        &[
            "message_item",
            "message_id:MSG-demo-1",
            "image",
            "resonitex_file_size:340000",
        ],
        340_000,
        false,
    ));
    records.push(base(
        "R-demo-voice-msg",
        "Voice Message",
        "audio",
        None,
        &[
            "message_item",
            "message_id:MSG-demo-17",
            "voice",
            "message",
            "resonitex_file_size:84000",
        ],
        84_000,
        false,
    ));
    records.push(base(
        "R-demo-icon",
        "Profile icon",
        "texture",
        None,
        &["icon", "resonitex_file_size:48000"],
        48_000,
        false,
    ));
    records.push(base(
        "R-demo-deleted",
        "Old draft",
        "object",
        Some("Inventory\\Tools"),
        &["draft", "resonitex_file_size:60000"],
        60_000,
        true,
    ));
    records
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn community_events_are_sorted_future_and_self_contained() {
        let events = community_events();
        assert!((3..=4).contains(&events.len()));
        let now = Utc::now();
        let mut ids = HashSet::new();
        let mut previous = None;
        for event in &events {
            assert!(ids.insert(event.id.clone()), "duplicate id {}", event.id);
            assert!(event.id.starts_with("demo-event-"));
            assert!(!event.name.trim().is_empty());
            let start = event.start().expect("valid event start");
            assert!(start > now);
            if let Some(previous) = previous {
                assert!(start >= previous);
            }
            previous = Some(start);
            assert!(event.end().is_some());
            assert!(event.session_image.is_none());
            assert!(event.location_web_session_url.is_none());
            assert!(event.community_url.is_none());
            assert!(event.image_url().is_none());
            assert!(event.web_url().is_none());
            let tags = event.tags();
            assert!(tags.iter().any(|tag| tag == "social"));
            assert!(tags.iter().any(|tag| tag == "demo"));
        }
    }
}
