mod assets;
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

use std::time::Duration;

use gpui::{
    App, AppContext, BorrowAppContext, Bounds, QuitMode, Render, SharedString, TaskExt,
    TitlebarOptions, WindowBackgroundAppearance, WindowBounds, WindowOptions, px, size,
};
use gpui_platform::application;
use i18n::{Language, Localizer};
use prefs::Prefs;
use state::{Backend, Root, UiEvent};

/// Platform services that outlive a window. The tray keeps the process alive
/// after the window closes, so these cannot live inside `Root`.
struct Services {
    runtime: tokio::runtime::Handle,
    demo: bool,
}

impl gpui::Global for Services {}

impl Render for Root {
    fn render(
        &mut self,
        window: &mut gpui::Window,
        cx: &mut gpui::Context<Self>,
    ) -> impl gpui::IntoElement {
        self.render_root(window, cx)
    }
}

fn window_options(cx: &App) -> WindowOptions {
    let bounds = Bounds::centered(None, size(px(1180.0), px(768.0)), cx);
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        window_min_size: Some(size(px(760.0), px(600.0))),
        titlebar: Some(TitlebarOptions {
            title: Some(SharedString::from("Resonitex")),
            appears_transparent: false,
            traffic_light_position: None,
        }),
        app_id: Some("resonitex".into()),
        window_background: WindowBackgroundAppearance::Transparent,
        ..Default::default()
    }
}

fn open_main_window(cx: &mut App) {
    // Closing to the tray keeps the old view (and its network actor) alive.
    // Reopening reuses it instead of building a second session.
    let hidden = cx.update_global::<state::HiddenRoot, _>(|hidden, _| hidden.0.take());
    if let Some(root) = hidden {
        cx.open_window(window_options(cx), move |window, cx| {
            root.update(cx, |root, cx| root.attach_window(window, cx));
            root
        })
        .detach_and_log_err(cx);
        cx.activate(true);
        return;
    }

    let Some((runtime, demo)) = cx
        .try_global::<Services>()
        .map(|services| (services.runtime.clone(), services.demo))
    else {
        return;
    };

    let prefs = Prefs::load();
    let uid = resonite_api::device_uid(&prefs.machine_id);
    let (ui_tx, ui_rx) = async_channel::unbounded();
    let (net_tx, mut net_rx) = tokio::sync::mpsc::unbounded_channel();
    let net = net::Net::spawn(&runtime, uid, net_tx);
    let mods = mods::ModsHandle::new(runtime.clone(), ui_tx.clone(), demo);
    let forward = ui_tx.clone();
    runtime.spawn(async move {
        while let Some(event) = net_rx.recv().await {
            if forward.send(UiEvent::Net(event)).await.is_err() {
                break;
            }
        }
    });

    let backend = Backend {
        runtime: runtime.clone(),
        net,
        mods,
        tx: ui_tx,
        rx: Some(ui_rx),
        prefs,
        demo,
    };

    cx.open_window(window_options(cx), move |window, cx| {
        cx.new(move |cx| {
            let mut root = if demo {
                Root::demo(cx, backend)
            } else {
                Root::new(cx, backend)
            };
            root.start(window, cx);
            root
        })
    })
    .detach_and_log_err(cx);
    cx.activate(true);
}

fn show_main_window(cx: &mut App) {
    if let Some(handle) = cx.windows().into_iter().next() {
        let _ = handle.update(cx, |_, window, _| window.activate_window());
        cx.activate(true);
        return;
    }
    open_main_window(cx);
}

fn main() {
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

    application()
        .with_assets(assets::Assets)
        .with_quit_mode(QuitMode::Explicit)
        .run(move |cx: &mut App| {
            cx.bind_keys(ui::input::bindings());

            let prefs = Prefs::load();
            let language = prefs
                .language
                .as_deref()
                .and_then(Language::from_code)
                .unwrap_or_else(Language::detect);
            let l10n = Localizer::new(language);
            cx.set_global(tray::TrayState::new(
                l10n.text("tray-show"),
                l10n.text("tray-quit"),
            ));
            cx.set_global(Services {
                runtime: runtime_handle.clone(),
                demo,
            });
            cx.set_global(state::HiddenRoot(None));

            open_main_window(cx);

            // The tray outlives windows, so its poll loop belongs to the app
            // rather than to any particular `Root`.
            cx.spawn(async move |cx: &mut gpui::AsyncApp| {
                loop {
                    cx.background_executor()
                        .timer(Duration::from_millis(180))
                        .await;
                    let commands = cx.update(|app| {
                        let mut commands = Vec::new();
                        if let Some(tray) = app.try_global::<tray::TrayState>() {
                            while let Some(command) = tray.poll() {
                                commands.push(command);
                            }
                        }
                        commands
                    });
                    for command in commands {
                        match command {
                            tray::TrayCommand::Show => {
                                cx.update(show_main_window);
                            }
                            tray::TrayCommand::Quit => {
                                cx.update(|app| app.quit());
                                return;
                            }
                        }
                    }
                }
            })
            .detach();
        });
}
