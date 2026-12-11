//! System tray icon and its tiny menu.
//!
//! The KSNI backend runs its own D-Bus worker, so the GPUI thread only polls
//! the process-wide menu/icon receivers. Keeping the backend out of the main
//! loop also means the tray survives while the main window is minimized.

use tray_icon::{
    Icon, TrayIcon, TrayIconBuilder, TrayIconEvent,
    menu::{Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem},
};

use crate::theme;

/// App-level owner for the tray icon. It must outlive a closed window so the
/// tray can open the window again; the KSNI backend itself runs on a worker.
pub(crate) struct TrayState {
    tray: Option<Tray>,
}

impl gpui::Global for TrayState {}

impl TrayState {
    pub(crate) fn new(show: String, quit: String) -> Self {
        match Tray::new(show, quit) {
            Ok(tray) => Self { tray: Some(tray) },
            Err(error) => {
                tracing::warn!(%error, "could not create the system tray icon");
                Self { tray: None }
            }
        }
    }

    pub(crate) fn available(&self) -> bool {
        self.tray.is_some()
    }

    pub(crate) fn poll(&self) -> Option<TrayCommand> {
        self.tray.as_ref().and_then(Tray::poll)
    }

    pub(crate) fn set_labels(&self, show: String, quit: String) {
        if let Some(tray) = &self.tray {
            tray.set_labels(show, quit);
        }
    }

    pub(crate) fn set_accent(&self) {
        if let Some(tray) = &self.tray {
            tray.set_accent();
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TrayCommand {
    Show,
    Quit,
}

pub(crate) struct Tray {
    _icon: TrayIcon,
    icon_id: tray_icon::TrayIconId,
    show_id: MenuId,
    quit_id: MenuId,
    show_item: MenuItem,
    quit_item: MenuItem,
}

impl Tray {
    pub(crate) fn new(
        show_label: impl Into<String>,
        quit_label: impl Into<String>,
    ) -> anyhow::Result<Self> {
        let show_item = MenuItem::with_id("resonitex-show", show_label.into(), true, None);
        let quit_item = MenuItem::with_id("resonitex-quit", quit_label.into(), true, None);
        let separator = PredefinedMenuItem::separator();
        let menu = Menu::new();
        menu.append_items(&[&show_item, &separator, &quit_item])?;

        let icon = TrayIconBuilder::new()
            .with_id("resonitex-tray")
            .with_menu(Box::new(menu))
            .with_tooltip("Resonitex")
            .with_title("Resonitex")
            .with_icon(app_icon())
            .build()?;

        Ok(Self {
            icon_id: icon.id().clone(),
            show_id: show_item.id().clone(),
            quit_id: quit_item.id().clone(),
            show_item,
            quit_item,
            _icon: icon,
        })
    }

    pub(crate) fn set_labels(&self, show: impl Into<String>, quit: impl Into<String>) {
        self.show_item.set_text(show.into());
        self.quit_item.set_text(quit.into());
    }

    pub(crate) fn set_accent(&self) {
        let _ = self._icon.set_icon(Some(app_icon()));
    }

    pub(crate) fn poll(&self) -> Option<TrayCommand> {
        while let Ok(event) = MenuEvent::receiver().try_recv() {
            if event.id == self.show_id {
                return Some(TrayCommand::Show);
            }
            if event.id == self.quit_id {
                return Some(TrayCommand::Quit);
            }
        }

        while let Ok(event) = TrayIconEvent::receiver().try_recv() {
            if let TrayIconEvent::Click {
                id,
                button: tray_icon::MouseButton::Left,
                button_state: tray_icon::MouseButtonState::Up,
                ..
            } = event
            {
                if id == self.icon_id {
                    return Some(TrayCommand::Show);
                }
            }
        }
        None
    }
}

/// A small speech bubble on an accent rounded square. Drawing it here keeps
/// the app a single binary and lets the tray follow the selected accent.
fn app_icon() -> Icon {
    const SIZE: usize = 32;
    const SAMPLES: usize = 4;
    let accent = unpack(theme::accent());
    let glyph = unpack(theme::RAIL);

    let mut rgba = vec![0u8; SIZE * SIZE * 4];
    for y in 0..SIZE {
        for x in 0..SIZE {
            let mut r = 0.0f32;
            let mut g = 0.0f32;
            let mut b = 0.0f32;
            let mut alpha = 0.0f32;
            for sy in 0..SAMPLES {
                for sx in 0..SAMPLES {
                    let px = x as f32 + (sx as f32 + 0.5) / SAMPLES as f32;
                    let py = y as f32 + (sy as f32 + 0.5) / SAMPLES as f32;
                    let inside_tile = rounded_rect(px, py, 16.0, 16.0, 13.5, 13.5, 7.0);
                    let inside_glyph = rounded_rect(px, py, 16.0, 14.5, 8.0, 6.0, 3.0)
                        || triangle(px, py, (10.0, 20.0), (9.0, 26.5), (17.5, 20.0));
                    if !inside_tile && !inside_glyph {
                        continue;
                    }
                    let color = if inside_glyph { glyph } else { accent };
                    r += color.0;
                    g += color.1;
                    b += color.2;
                    alpha += 1.0;
                }
            }
            let samples = (SAMPLES * SAMPLES) as f32;
            let index = (y * SIZE + x) * 4;
            if alpha > 0.0 {
                rgba[index] = (r / alpha) as u8;
                rgba[index + 1] = (g / alpha) as u8;
                rgba[index + 2] = (b / alpha) as u8;
                rgba[index + 3] = (alpha / samples * 255.0) as u8;
            }
        }
    }

    Icon::from_rgba(rgba, SIZE as u32, SIZE as u32).expect("tray icon dimensions")
}

fn unpack(hex: u32) -> (f32, f32, f32) {
    (
        ((hex >> 16) & 0xff) as f32,
        ((hex >> 8) & 0xff) as f32,
        (hex & 0xff) as f32,
    )
}

fn rounded_rect(x: f32, y: f32, cx: f32, cy: f32, hw: f32, hh: f32, radius: f32) -> bool {
    let qx = (x - cx).abs() - (hw - radius);
    let qy = (y - cy).abs() - (hh - radius);
    let outside = qx.max(0.0).hypot(qy.max(0.0));
    outside + qx.max(qy).min(0.0) - radius <= 0.0
}

fn triangle(x: f32, y: f32, a: (f32, f32), b: (f32, f32), c: (f32, f32)) -> bool {
    let side = |p: (f32, f32), q: (f32, f32)| (x - q.0) * (p.1 - q.1) - (p.0 - q.0) * (y - q.1);
    let d1 = side(a, b);
    let d2 = side(b, c);
    let d3 = side(c, a);
    let has_negative = d1 < 0.0 || d2 < 0.0 || d3 < 0.0;
    let has_positive = d1 > 0.0 || d2 > 0.0 || d3 > 0.0;
    !(has_negative && has_positive)
}
