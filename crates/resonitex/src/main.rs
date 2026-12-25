mod demo;
mod discover;
mod events;
mod format;
mod game;
mod i18n;
mod inventory;
mod media;
mod mods;
mod net;
mod notify;
mod prefs;
mod session_cache;
mod state;
mod store;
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
    }
}

use cpui::{FontSpec, Keymap, Options, Waker};
use prefs::Prefs;
use state::{Backend, Root, UiEvent};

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
        .keymap(
            Keymap::new()
                .bind("f5", AppCommand::Refresh)
                .bind("mod-r", AppCommand::Refresh)
                .bind("alt-left", AppCommand::Back),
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
    // CPUI app is woken exactly once per delivered event.
    let forward_ui = ui_tx.clone();
    let forward_wake = wake.clone();
    runtime_handle.spawn(async move {
        while let Ok(event) = raw_rx.recv().await {
            if forward_ui.send(event).await.is_err() {
                break;
            }
            let waker = forward_wake.lock().unwrap().clone();
            if let Some(waker) = waker {
                waker.wake();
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
