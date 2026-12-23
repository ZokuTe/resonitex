//! System tray icon and its tiny menu, using CPUI's desktop integration.

use cpui::Bitmap;
use cpui_desktop::{Tray, TrayEvent, TrayItem, TrayMenu};

use crate::theme;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TrayCommand {
    Show,
    Quit,
}

pub(crate) fn new_tray(show: String, quit: String) -> Result<Tray, cpui_desktop::Error> {
    let tray = Tray::new("com.resonitex.Resonitex", &app_icon())?;
    tray.set_tooltip("Resonitex");
    tray.set_menu(&menu(show, quit));
    Ok(tray)
}

fn menu(show: String, quit: String) -> TrayMenu {
    TrayMenu::new()
        .item(TrayItem::new("resonitex-show", show))
        .separator()
        .item(TrayItem::new("resonitex-quit", quit))
}

pub(crate) fn poll(tray: &Tray) -> Option<TrayCommand> {
    for event in tray.events() {
        match event {
            TrayEvent::Clicked => return Some(TrayCommand::Show),
            TrayEvent::Menu(id) if id == "resonitex-show" => return Some(TrayCommand::Show),
            TrayEvent::Menu(id) if id == "resonitex-quit" => return Some(TrayCommand::Quit),
            _ => {}
        }
    }
    None
}

pub(crate) fn set_accent(tray: Option<&Tray>) {
    if let Some(tray) = tray {
        tray.set_icon(&app_icon());
    }
}

pub(crate) fn set_labels(tray: Option<&Tray>, show: &str, quit: &str) {
    if let Some(tray) = tray {
        tray.set_menu(&menu(show.to_string(), quit.to_string()));
    }
}

/// A small speech bubble on an accent rounded square.
pub(crate) fn app_icon() -> Bitmap {
    const SIZE: usize = 32;
    const SAMPLES: usize = 4;
    let accent = unpack(theme::accent());
    let glyph = unpack(theme::rail());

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

    Bitmap::from_rgba(SIZE as u32, SIZE as u32, rgba).expect("tray icon dimensions")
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
