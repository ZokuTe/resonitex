#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod demo;
mod discover;
mod events;
mod format;
mod game;
mod http;
mod i18n;
mod inventory;
mod lifecycle;
mod media;
mod memory;
mod mods;
mod net;
mod notify;
mod prefs;
mod session_cache;
mod spool;
mod state;
mod store;
mod tasks;
mod theme;
mod tray;
mod ui;
mod update;
mod views;
mod voice;

use std::sync::{Arc, Mutex};
use std::time::Duration;

cpui::actions! {
    pub(crate) enum AppCommand {
        Refresh = "refresh",
        Back = "back",
        CommandPalette = "command-palette",
        FindInChat = "find-in-chat",
    }
}

use cpui::{FontSpec, Keymap, Options, Waker};
use prefs::Prefs;
use state::{Backend, Root, UiEvent};

/// Maximum number of immediately available background events drained and
/// forwarded per wakeup. Matches the UI's 128-event frame drain order of
/// magnitude: large enough to coalesce bursts, small enough that queued events
/// are not held back waiting for a full batch.
const FORWARD_BATCH: usize = 32;

/// Forward `first` plus up to `limit - 1` events already queued in `rx` to `tx`
/// in FIFO order, then invoke `wake` once for the whole batch. Returns `false`
/// when forwarding should stop (source closed or destination gone).
async fn forward_batch<F>(
    rx: &async_channel::Receiver<UiEvent>,
    tx: &async_channel::Sender<UiEvent>,
    first: UiEvent,
    limit: usize,
    mut wake: F,
) -> bool
where
    F: FnMut(),
{
    let limit = limit.max(1);
    if tx.send(first).await.is_err() {
        return false;
    }
    let mut sent = 1usize;
    let mut continue_forwarding = true;
    while sent < limit {
        match rx.try_recv() {
            Ok(event) => {
                if tx.send(event).await.is_err() {
                    return false;
                }
                sent += 1;
            }
            Err(async_channel::TryRecvError::Empty) => break,
            Err(async_channel::TryRecvError::Closed) => {
                continue_forwarding = false;
                break;
            }
        }
    }
    wake();
    continue_forwarding
}

pub(crate) fn main_window_options(prefs: &Prefs) -> Options {
    theme::set_theme(prefs.theme_id());
    let (light, dark) = theme::cpui_themes();
    let appearance = theme::appearance_from_code(prefs.appearance.as_deref());
    let system_decorations = prefs.uses_system_decorations();
    Options::new("Resonitex")
        .size(1160, 680)
        .min_size(860, 540)
        .centered()
        .app_id("com.resonitex.Resonitex")
        .decorations(!system_decorations)
        .transparent(
            !cfg!(target_os = "windows")
                || prefs.window_opacity() < 1.0
                || prefs.panel_opacity() < 1.0,
        )
        .font(FontSpec::Name(theme::FONT.to_string()))
        .mono_font(FontSpec::Name(theme::MONO.to_string()))
        .icon(tray::app_icon())
        .themes(light, dark)
        .appearance(appearance)
        .pause_loading_when_unfocused(true)
        .keymap(
            Keymap::new()
                .bind("f5", AppCommand::Refresh)
                .bind("mod-r", AppCommand::Refresh)
                .bind("alt-left", AppCommand::Back)
                .bind("mod-k", AppCommand::CommandPalette)
                .bind("mod-f", AppCommand::FindInChat),
        )
}

fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "resonitex=info,warn".into()),
        )
        .with_target(false)
        .init();

    let demo = std::env::args().any(|a| a == "--demo") || std::env::var("RESONITEX_DEMO").is_ok();

    let single_instance = if demo {
        None
    } else {
        match cpui_desktop::SingleInstance::acquire("com.resonitex.Resonitex") {
            Ok(cpui_desktop::Acquired::Held(instance)) => Some(instance),
            Ok(cpui_desktop::Acquired::Forwarded) => return Ok(()),
            Err(error) => {
                tracing::warn!(%error, "could not check for a running instance");
                None
            }
        }
    };

    // Network, image fetching and mod tasks share this runtime. Keep a few
    // workers available instead of two so one busy task cannot stall everyone;
    // blocking file/SQLite/decode work is moved to `spawn_blocking`. Demo
    // sessions keep a single worker since they do not fetch anything.
    let worker_threads = if demo {
        1
    } else {
        std::thread::available_parallelism()
            .map(|count| count.get().clamp(2, 8))
            .unwrap_or(4)
    };
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(worker_threads)
        // Cap blocking workers (image decode is separately limited to 2
        // permits by `media::decode_permit`; file/SQLite/allocator work shares
        // the rest) and let idle ones exit quickly so background sessions do
        // not retain their stacks.
        .max_blocking_threads(16)
        .thread_keep_alive(Duration::from_secs(5))
        .thread_name("resonitex-worker")
        .enable_all()
        .build()
        .expect("tokio runtime");
    let runtime_handle = runtime.handle().clone();

    let prefs = if demo {
        Prefs::for_demo()
    } else {
        Prefs::load()
    };

    let uid = resonite_api::device_uid(&prefs.machine_id);
    let (ui_tx, ui_rx) = async_channel::unbounded::<UiEvent>();
    let (raw_tx, raw_rx) = async_channel::unbounded::<UiEvent>();
    let wake: Arc<Mutex<Option<Waker>>> = Arc::new(Mutex::new(None));
    let (net, net_rx) = if demo {
        (net::Net::offline(), None)
    } else {
        let (net_tx, net_rx) = tokio::sync::mpsc::unbounded_channel();
        (net::Net::spawn(&runtime_handle, uid, net_tx)?, Some(net_rx))
    };
    let mods = mods::ModsHandle::new(runtime_handle.clone(), raw_tx.clone(), demo);
    if let Some(mut net_rx) = net_rx {
        let net_forward = raw_tx.clone();
        runtime_handle.spawn(async move {
            while let Some(event) = net_rx.recv().await {
                if net_forward.send(UiEvent::Net(event)).await.is_err() {
                    break;
                }
            }
        });
    }

    // Every background event goes through a single forwarding task so the
    // CPUI app is woken once per batch of queued events instead of once per
    // event, coalescing burst wakeups without bounding the channels.
    let forward_ui = ui_tx.clone();
    let forward_wake = wake.clone();
    runtime_handle.spawn(async move {
        while let Ok(event) = raw_rx.recv().await {
            let continue_forwarding =
                forward_batch(&raw_rx, &forward_ui, event, FORWARD_BATCH, || {
                    let waker = forward_wake.lock().unwrap().clone();
                    if let Some(waker) = waker {
                        waker.wake();
                    }
                })
                .await;
            if !continue_forwarding {
                break;
            }
        }
    });

    let session_cache = Arc::new(session_cache::SessionCache::new());
    let backend = Backend {
        runtime: runtime_handle.clone(),
        net,
        mods,
        tx: raw_tx.clone(),
        rx: Some(ui_rx),
        prefs,
        demo,
        wake,
        session_cache: session_cache.clone(),
    };

    let mut root = if demo {
        Root::demo(backend)
    } else {
        Root::new(backend)
    };
    if let Some(instance) = single_instance {
        root.attach_single_instance(instance);
    }
    root.start();

    let result = cpui::run(main_window_options(&root.prefs), root);
    runtime.shutdown_timeout(Duration::from_millis(1000));
    session_cache.clear();
    let _ = session_cache::wait_for_pending_cleanup(Duration::from_secs(2));
    result?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tick(n: u64) -> UiEvent {
        UiEvent::MediaTimeout(format!("t{n}"))
    }

    fn tick_of(event: UiEvent) -> Option<u64> {
        match event {
            UiEvent::MediaTimeout(label) => label.strip_prefix('t')?.parse().ok(),
            _ => None,
        }
    }

    fn drain(rx: &async_channel::Receiver<UiEvent>) -> Vec<u64> {
        let mut out = Vec::new();
        while let Ok(event) = rx.try_recv() {
            out.push(tick_of(event).expect("test event"));
        }
        out
    }

    #[tokio::test]
    async fn forward_batch_preserves_order_and_wakes_once() {
        let (raw_tx, raw_rx) = async_channel::unbounded::<UiEvent>();
        let (ui_tx, ui_rx) = async_channel::unbounded::<UiEvent>();
        for i in 0..10 {
            raw_tx.send(tick(i)).await.unwrap();
        }
        let first = raw_rx.recv().await.unwrap();
        let wakes = std::cell::Cell::new(0);
        let keep_going = forward_batch(&raw_rx, &ui_tx, first, FORWARD_BATCH, || {
            wakes.set(wakes.get() + 1);
        })
        .await;
        assert!(keep_going);
        assert_eq!(wakes.get(), 1);
        assert_eq!(drain(&ui_rx), (0..10).collect::<Vec<_>>());
        // No event is left behind or delayed in the source channel.
        assert!(raw_rx.try_recv().is_err());
        drop(raw_tx);
        drop(ui_rx);
    }

    #[tokio::test]
    async fn forward_batch_respects_limit_and_wakes_each_batch() {
        let (raw_tx, raw_rx) = async_channel::unbounded::<UiEvent>();
        let (ui_tx, ui_rx) = async_channel::unbounded::<UiEvent>();
        for i in 0..10 {
            raw_tx.send(tick(i)).await.unwrap();
        }
        drop(raw_tx);
        let wakes = std::cell::Cell::new(0);
        let mut expected = 0u64;
        loop {
            let Ok(first) = raw_rx.recv().await else {
                break;
            };
            let keep_going = forward_batch(&raw_rx, &ui_tx, first, 4, || {
                wakes.set(wakes.get() + 1);
            })
            .await;
            let batch = drain(&ui_rx);
            assert!(batch.len() <= 4);
            let want: Vec<u64> = (expected..expected + batch.len() as u64).collect();
            assert_eq!(batch, want);
            expected += batch.len() as u64;
            if !keep_going {
                break;
            }
        }
        assert_eq!(expected, 10);
        assert_eq!(wakes.get(), 3); // 4 + 4 + 2
        drop(ui_rx);
    }

    #[tokio::test]
    async fn forward_batch_single_event_wakes_immediately() {
        let (raw_tx, raw_rx) = async_channel::unbounded::<UiEvent>();
        let (ui_tx, ui_rx) = async_channel::unbounded::<UiEvent>();
        raw_tx.send(tick(7)).await.unwrap();
        let first = raw_rx.recv().await.unwrap();
        let wakes = std::cell::Cell::new(0);
        let keep_going = forward_batch(&raw_rx, &ui_tx, first, FORWARD_BATCH, || {
            wakes.set(wakes.get() + 1);
        })
        .await;
        assert!(keep_going);
        assert_eq!(wakes.get(), 1);
        assert_eq!(drain(&ui_rx), vec![7]);
        drop(raw_tx);
        drop(ui_rx);
    }

    #[tokio::test]
    async fn forward_batch_flushes_then_stops_on_closed() {
        let (raw_tx, raw_rx) = async_channel::unbounded::<UiEvent>();
        let (ui_tx, ui_rx) = async_channel::unbounded::<UiEvent>();
        for i in 0..3 {
            raw_tx.send(tick(i)).await.unwrap();
        }
        drop(raw_tx);
        let first = raw_rx.recv().await.unwrap();
        let wakes = std::cell::Cell::new(0);
        let keep_going = forward_batch(&raw_rx, &ui_tx, first, FORWARD_BATCH, || {
            wakes.set(wakes.get() + 1);
        })
        .await;
        assert!(!keep_going);
        assert_eq!(wakes.get(), 1);
        assert_eq!(drain(&ui_rx), vec![0, 1, 2]);
        drop(ui_rx);
    }

    #[tokio::test]
    async fn forward_batch_stops_on_send_error() {
        let (raw_tx, raw_rx) = async_channel::unbounded::<UiEvent>();
        let (ui_tx, ui_rx) = async_channel::unbounded::<UiEvent>();
        for i in 0..4 {
            raw_tx.send(tick(i)).await.unwrap();
        }
        drop(ui_rx);
        let first = raw_rx.recv().await.unwrap();
        let wakes = std::cell::Cell::new(0);
        let keep_going = forward_batch(&raw_rx, &ui_tx, first, FORWARD_BATCH, || {
            wakes.set(wakes.get() + 1);
        })
        .await;
        assert!(!keep_going);
        assert_eq!(wakes.get(), 0);
        drop(raw_tx);
    }
}
