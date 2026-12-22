mod demo;
mod discover;
mod events;
mod format;
mod game;
mod i18n;
mod inventory;
mod mods;
mod net;
mod notify;
mod prefs;
mod state;
mod store;
mod theme;
mod tray;
mod ui;
mod update;
mod views;
mod voice;

use std::sync::{Arc, Mutex};

use cpui::{FontSpec, Options, Waker};
use prefs::Prefs;
use state::{Backend, Root, UiEvent};

pub(crate) fn main_window_options() -> Options {
    let (light, dark) = theme::cpui_themes();
    let appearance = theme::appearance_from_code(Prefs::load().appearance.as_deref());
    Options::new("Resonitex")
        .size(1160, 680)
        .min_size(860, 540)
        .centered()
        .app_id("com.resonitex.Resonitex")
        .decorations(false)
        .font(FontSpec::Name(theme::FONT.to_string()))
        .mono_font(FontSpec::Name(theme::MONO.to_string()))
        .icon(tray::app_icon())
        .themes(light, dark)
        .appearance(appearance)
}

fn main() -> Result<(), cpui::Error> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "resonitex=info,warn".into()),
        )
        .with_target(false)
        .init();

    let demo = std::env::args().any(|a| a == "--demo") || std::env::var("RESONITEX_DEMO").is_ok();

    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .expect("tokio runtime");
    let runtime_handle = runtime.handle().clone();

    let prefs = Prefs::load();

    let uid = resonite_api::device_uid(&prefs.machine_id);
    let (ui_tx, ui_rx) = async_channel::unbounded::<UiEvent>();
    let (raw_tx, raw_rx) = async_channel::unbounded::<UiEvent>();
    let wake: Arc<Mutex<Option<Waker>>> = Arc::new(Mutex::new(None));
    let (net_tx, mut net_rx) = tokio::sync::mpsc::unbounded_channel();
    let net = net::Net::spawn(&runtime_handle, uid, net_tx);
    let mods = mods::ModsHandle::new(runtime_handle.clone(), raw_tx.clone(), demo);
    let net_forward = raw_tx.clone();
    runtime_handle.spawn(async move {
        while let Some(event) = net_rx.recv().await {
            if net_forward.send(UiEvent::Net(event)).await.is_err() {
                break;
            }
        }
    });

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

    let backend = Backend {
        runtime: runtime_handle.clone(),
        net,
        mods,
        tx: raw_tx.clone(),
        rx: Some(ui_rx),
        prefs,
        demo,
        wake,
    };

    let mut root = if demo {
        Root::demo(backend)
    } else {
        Root::new(backend)
    };
    root.start();

    cpui::run(main_window_options(), root)
}
