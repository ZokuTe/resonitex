//! Animated Resonitex logomark used for loading states.
//!
//! The path data is converted from `assets/icons/RSN_Logomark_White.svg`
//! (1080 × 1080 view box) into vector operations, so the mark stays sharp at
//! any size and picks up the active theme's foreground colour.

use std::cell::RefCell;
use std::f32::consts::TAU;
use std::time::{Duration, Instant};

use cpui::{Color, FillRule, Frame, MotionEffect, Path, Rect, Ui};

/// Stable key for the custom painted logomark area.
pub(crate) const LOGO_TAG: u32 = 0x5253_4e4c; // "RSNL"
/// Seconds for one full wave around the six petals.
const WAVE_PERIOD: f32 = 1.25;
const LOGO_PATH_SIZES: usize = 16;
/// View box centre for the converted path coordinates.
const CENTRE: f32 = 540.0;
const VIEW_BOX: f32 = 1080.0;
const PETALS: usize = 6;

fn wave_seconds(elapsed: Duration) -> f32 {
    (elapsed.as_secs_f64() % f64::from(WAVE_PERIOD)) as f32
}

#[derive(Clone, Copy)]
struct LogoState {
    started: Instant,
    color: Color,
    animate: bool,
}

thread_local! {
    static LOGO_STATE: RefCell<Option<LogoState>> = const { RefCell::new(None) };
}

/// Declares the animated logomark area, sized `size` logical pixels square.
///
/// Painting is handled by [`paint_logo`] through `App::paint`, so CPUI only
/// repaints the logo area itself while the mark is animating. The animation
/// keeps running while the window is visible but unfocused; CPUI stops frames
/// on its own when the window is minimized or hidden.
pub fn loading_logo(ui: &mut Ui<'_>, size: f32) {
    let theme = ui.theme();
    let color = theme.foreground;
    let animate = theme.motion_enabled(MotionEffect::Feedback);
    LOGO_STATE.with(|state| {
        let mut state = state.borrow_mut();
        match state.as_mut() {
            Some(current) => {
                current.color = color;
                current.animate = animate;
            }
            None => {
                *state = Some(LogoState {
                    started: Instant::now(),
                    color,
                    animate,
                });
            }
        }
    });
    let canvas = size.max(1.0);
    let area = ui
        .custom_area(LOGO_TAG, canvas, canvas)
        .pointer_events_none();
    if animate {
        area.animated();
    } else {
        area.revision(0);
    }
}

/// Draws the logomark for a custom area identified by `tag`.
pub(crate) fn paint_logo(tag: u32, frame: &mut Frame<'_>, rect: Rect) {
    if tag != LOGO_TAG {
        return;
    }
    let (color, animate, started) = LOGO_STATE.with(|state| match *state.borrow() {
        Some(state) => (state.color, state.animate, state.started),
        None => (Color::hex(0xffffff), false, Instant::now()),
    });
    let seconds = if animate {
        wave_seconds(started.elapsed())
    } else {
        0.0
    };
    paint_logo_at(frame, rect, color, seconds);
}

/// Draws the logomark at an explicit animation clock, for `App::paint` and
/// deterministic tests/screenshots.
pub(crate) fn paint_logo_at(frame: &mut Frame<'_>, rect: Rect, color: Color, seconds: f32) {
    let side = rect.w.min(rect.h).max(1.0);
    let cx = rect.x + rect.w * 0.5;
    let cy = rect.y + rect.h * 0.5;
    let phase = (seconds / WAVE_PERIOD).fract() * TAU;
    let clip = frame.bounds();
    with_logo_paths(side, cx, cy, |paths| {
        for index in 0..PETALS {
            let offset = index as f32 / PETALS as f32 * TAU;
            let wave = 0.5 + 0.5 * (phase - offset).cos();
            let alpha = 0.18 + 0.82 * wave.powf(1.35);
            frame.fill_path(&paths[index], FillRule::NonZero, color.alpha(alpha), clip);
        }
    });
}

fn logo_path(canvas: f32, cx: f32, cy: f32, ops: &[LogoOp]) -> Path {
    // A small margin keeps the antialiased edge of the path off the canvas border.
    let scale = canvas * 0.96 / VIEW_BOX;
    let mut path = Path::new();
    for op in ops {
        match *op {
            LogoOp::Move(x, y) => {
                path.move_to(cx + (x - CENTRE) * scale, cy + (y - CENTRE) * scale);
            }
            LogoOp::Line(x, y) => {
                path.line_to(cx + (x - CENTRE) * scale, cy + (y - CENTRE) * scale);
            }
            LogoOp::Cubic(x1, y1, x2, y2, x, y) => {
                path.cubic_to(
                    cx + (x1 - CENTRE) * scale,
                    cy + (y1 - CENTRE) * scale,
                    cx + (x2 - CENTRE) * scale,
                    cy + (y2 - CENTRE) * scale,
                    cx + (x - CENTRE) * scale,
                    cy + (y - CENTRE) * scale,
                );
            }
            LogoOp::Close => {
                path.close();
            }
        }
    }
    path
}

fn logo_paths(canvas: f32, cx: f32, cy: f32) -> [Path; PETALS] {
    std::array::from_fn(|index| logo_path(canvas, cx, cy, LOGOMARK[index]))
}

thread_local! {
    static LOGO_PATHS: RefCell<Vec<((u32, u32, u32), [Path; PETALS])>> = const { RefCell::new(Vec::new()) };
}

fn with_logo_paths<R>(
    canvas: f32,
    cx: f32,
    cy: f32,
    render: impl FnOnce(&[Path; PETALS]) -> R,
) -> R {
    let key = (canvas.to_bits(), cx.to_bits(), cy.to_bits());
    LOGO_PATHS.with(|cache| {
        let mut cache = cache.borrow_mut();
        let index = match cache.iter().position(|(stored, _)| *stored == key) {
            Some(index) => index,
            None => {
                if cache.len() >= LOGO_PATH_SIZES {
                    cache.remove(0);
                }
                cache.push((key, logo_paths(canvas, cx, cy)));
                cache.len() - 1
            }
        };
        render(&cache[index].1)
    })
}

#[derive(Debug, Clone, Copy)]
pub(crate) enum LogoOp {
    Move(f32, f32),
    Line(f32, f32),
    Cubic(f32, f32, f32, f32, f32, f32),
    Close,
}

/// Six petals ordered clockwise around the centre so the highlight wave
/// travels smoothly around the mark.
pub(crate) static LOGOMARK: &[&[LogoOp]] = &[
    &[
        LogoOp::Move(460.0, 515.3),
        LogoOp::Cubic(460.0, 515.4, 460.0, 515.5, 459.9, 515.5),
        LogoOp::Cubic(455.7, 528.7, 443.7, 537.7, 429.9, 538.0),
        LogoOp::Line(227.1, 547.3),
        LogoOp::Cubic(215.3, 547.8, 203.5, 546.3, 192.1, 542.8),
        LogoOp::Cubic(165.4, 534.6, 143.4, 516.6, 130.3, 491.9),
        LogoOp::Cubic(130.0, 491.3, 129.7, 490.8, 129.4, 490.2),
        LogoOp::Cubic(117.0, 466.0, 114.6, 438.4, 122.6, 412.3),
        LogoOp::Cubic(127.3, 397.0, 135.2, 383.2, 145.8, 371.8),
        LogoOp::Cubic(153.7, 363.3, 163.0, 356.1, 173.5, 350.5),
        LogoOp::Cubic(188.8, 342.4, 205.6, 338.2, 222.5, 338.2),
        LogoOp::Cubic(232.8, 338.2, 243.1, 339.7, 253.2, 342.8),
        LogoOp::Cubic(264.6, 346.3, 275.2, 351.6, 284.7, 358.6),
        LogoOp::Line(447.6, 479.7),
        LogoOp::Cubic(454.4, 484.5, 458.9, 491.5, 460.6, 499.3),
        LogoOp::Cubic(461.8, 504.4, 461.6, 509.9, 460.0, 515.3),
        LogoOp::Line(460.0, 515.3),
        LogoOp::Close,
    ],
    &[
        LogoOp::Move(358.5, 284.9),
        LogoOp::Line(479.6, 447.8),
        LogoOp::Cubic(487.6, 459.2, 501.9, 464.1, 515.2, 460.0),
        LogoOp::Cubic(515.5, 459.9, 515.7, 459.8, 515.9, 459.8),
        LogoOp::Cubic(521.6, 457.9, 526.6, 454.5, 530.3, 450.1),
        LogoOp::Cubic(535.0, 444.6, 537.7, 437.6, 537.9, 430.0),
        LogoOp::Line(547.2, 227.2),
        LogoOp::Cubic(547.7, 215.4, 546.2, 203.6, 542.7, 192.2),
        LogoOp::Cubic(534.5, 165.5, 516.5, 143.5, 491.8, 130.4),
        LogoOp::Cubic(481.5, 124.9, 470.5, 121.3, 459.3, 119.5),
        LogoOp::Cubic(443.7, 117.0, 427.7, 118.0, 412.1, 122.8),
        LogoOp::Cubic(385.1, 131.1, 363.8, 149.3, 351.1, 172.4),
        LogoOp::Cubic(337.9, 196.3, 334.0, 225.3, 342.6, 253.4),
        LogoOp::Cubic(346.2, 264.8, 351.6, 275.4, 358.5, 284.9),
        LogoOp::Line(358.5, 284.9),
        LogoOp::Close,
    ],
    &[
        LogoOp::Move(586.5, 411.4),
        LogoOp::Line(727.1, 114.9),
        LogoOp::Cubic(745.3, 77.0, 776.6, 46.3, 818.2, 27.2),
        LogoOp::Cubic(840.1, 18.9, 862.2, 14.7, 883.7, 14.3),
        LogoOp::Cubic(884.6, 14.3, 885.5, 14.3, 886.4, 14.3),
        LogoOp::Cubic(933.9, 14.2, 978.6, 32.6, 1012.2, 66.2),
        LogoOp::Cubic(1029.2, 83.2, 1042.3, 103.1, 1051.1, 124.8),
        LogoOp::Cubic(1052.9, 129.1, 1054.4, 133.5, 1055.9, 137.9),
        LogoOp::Cubic(1067.9, 176.0, 1067.1, 218.6, 1051.1, 260.3),
        LogoOp::Cubic(1032.1, 301.7, 1001.3, 333.1, 963.5, 351.2),
        LogoOp::Line(666.8, 491.7),
        LogoOp::Cubic(651.7, 499.4, 634.5, 500.2, 619.3, 494.6),
        LogoOp::Cubic(611.3, 491.7, 603.8, 487.0, 597.5, 480.7),
        LogoOp::Cubic(597.5, 480.7, 597.5, 480.7, 597.4, 480.6),
        LogoOp::Cubic(579.1, 462.4, 574.7, 434.5, 586.5, 411.4),
        LogoOp::Line(586.5, 411.4),
        LogoOp::Close,
    ],
    &[
        LogoOp::Move(956.4, 667.0),
        LogoOp::Cubic(951.5, 683.1, 943.0, 697.2, 932.1, 708.6),
        LogoOp::Cubic(905.6, 736.3, 864.9, 748.4, 825.8, 736.4),
        LogoOp::Cubic(814.4, 732.9, 803.8, 727.6, 794.3, 720.6),
        LogoOp::Line(699.0, 649.8),
        LogoOp::Line(631.5, 599.6),
        LogoOp::Cubic(625.2, 595.2, 620.9, 588.9, 619.0, 581.9),
        LogoOp::Cubic(617.5, 576.4, 617.4, 570.4, 619.1, 564.6),
        LogoOp::Cubic(619.1, 564.4, 619.2, 564.2, 619.3, 564.0),
        LogoOp::Cubic(623.4, 550.7, 635.5, 541.6, 649.4, 541.3),
        LogoOp::Line(697.0, 539.1),
        LogoOp::Line(852.1, 532.0),
        LogoOp::Cubic(863.9, 531.5, 875.7, 533.0, 887.1, 536.5),
        LogoOp::Cubic(913.8, 544.7, 935.7, 562.7, 948.9, 587.4),
        LogoOp::Cubic(949.2, 587.9, 949.5, 588.5, 949.7, 589.0),
        LogoOp::Cubic(962.0, 613.3, 964.4, 640.9, 956.4, 667.0),
        LogoOp::Line(956.4, 667.0),
        LogoOp::Close,
    ],
    &[
        LogoOp::Move(587.4, 948.8),
        LogoOp::Cubic(597.7, 954.3, 608.6, 957.9, 619.7, 959.7),
        LogoOp::Cubic(635.3, 962.2, 651.4, 961.2, 667.0, 956.4),
        LogoOp::Cubic(677.1, 953.3, 686.5, 948.8, 694.9, 943.1),
        LogoOp::Cubic(708.6, 933.9, 719.7, 921.6, 727.6, 907.5),
        LogoOp::Cubic(730.1, 903.1, 732.3, 898.4, 734.1, 893.7),
        LogoOp::Cubic(742.1, 872.7, 743.5, 849.0, 736.4, 825.8),
        LogoOp::Cubic(732.9, 814.4, 727.6, 803.8, 720.6, 794.3),
        LogoOp::Line(599.5, 631.4),
        LogoOp::Cubic(591.6, 620.1, 577.5, 615.2, 564.3, 619.0),
        LogoOp::Cubic(564.2, 619.0, 564.0, 619.1, 563.9, 619.1),
        LogoOp::Cubic(558.7, 620.7, 554.1, 623.5, 550.4, 627.2),
        LogoOp::Cubic(544.7, 632.9, 541.4, 640.7, 541.2, 649.1),
        LogoOp::Line(536.0, 763.9),
        LogoOp::Line(531.9, 852.0),
        LogoOp::Cubic(531.4, 863.8, 532.9, 875.6, 536.4, 887.0),
        LogoOp::Cubic(544.6, 913.7, 562.7, 935.6, 587.4, 948.8),
        LogoOp::Line(587.4, 948.8),
        LogoOp::Close,
    ],
    &[
        LogoOp::Move(491.7, 667.8),
        LogoOp::Line(351.1, 964.4),
        LogoOp::Cubic(332.9, 1002.3, 301.6, 1033.0, 260.0, 1052.1),
        LogoOp::Cubic(238.1, 1060.4, 216.0, 1064.6, 194.5, 1065.0),
        LogoOp::Cubic(193.6, 1065.0, 192.7, 1065.0, 191.8, 1065.0),
        LogoOp::Cubic(144.3, 1065.1, 99.6, 1046.7, 66.0, 1013.1),
        LogoOp::Cubic(49.0, 996.1, 35.9, 976.2, 27.1, 954.6),
        LogoOp::Cubic(25.3, 950.3, 23.8, 945.9, 22.3, 941.5),
        LogoOp::Cubic(10.3, 903.4, 11.1, 860.8, 27.1, 819.0),
        LogoOp::Cubic(46.1, 777.6, 76.9, 746.2, 114.7, 728.1),
        LogoOp::Line(411.3, 587.5),
        LogoOp::Cubic(426.4, 579.8, 443.6, 579.0, 458.8, 584.6),
        LogoOp::Cubic(466.8, 587.5, 474.3, 592.2, 480.6, 598.5),
        LogoOp::Cubic(480.6, 598.5, 480.6, 598.5, 480.7, 598.6),
        LogoOp::Cubic(499.1, 616.8, 503.5, 644.7, 491.7, 667.8),
        LogoOp::Line(491.7, 667.8),
        LogoOp::Close,
    ],
];

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn logomark_data_covers_the_view_box() {
        let mut min = (f32::MAX, f32::MAX);
        let mut max = (f32::MIN, f32::MIN);
        for subpath in LOGOMARK {
            for op in *subpath {
                let points = match *op {
                    LogoOp::Move(x, y) | LogoOp::Line(x, y) => vec![(x, y)],
                    LogoOp::Cubic(x1, y1, x2, y2, x, y) => vec![(x1, y1), (x2, y2), (x, y)],
                    LogoOp::Close => Vec::new(),
                };
                for (x, y) in points {
                    min.0 = min.0.min(x);
                    min.1 = min.1.min(y);
                    max.0 = max.0.max(x);
                    max.1 = max.1.max(y);
                }
            }
        }
        assert!(min.0 > 0.0 && min.1 > 0.0);
        assert!(max.0 < VIEW_BOX && max.1 < VIEW_BOX);
        assert_eq!(LOGOMARK.len(), PETALS);
    }

    #[test]
    fn renders_logomark_offscreen_without_clipping() {
        struct Loader;
        impl cpui::App for Loader {
            fn ui(&mut self, ui: &mut cpui::Ui<'_>) {
                ui.custom_area(LOGO_TAG, 64.0, 64.0).revision(0);
            }
            fn paint(&mut self, tag: u32, frame: &mut cpui::Frame<'_>, rect: Rect) {
                if tag == LOGO_TAG {
                    paint_logo_at(frame, rect, cpui::Theme::dark().foreground, 0.25);
                }
            }
        }
        let side = 64.0;
        let Ok(mut target) = cpui::Offscreen::new(side, side, 1.0) else {
            return;
        };
        let mut ctx = cpui::Context::new(cpui::Theme::dark());
        ctx.frame(&mut target, &mut Loader);
        let snapshot = target.snapshot();
        let background = snapshot.pixels[0];
        let painted = snapshot.pixels.iter().filter(|&&p| p != background).count();
        assert!(
            painted > 500,
            "expected a visible logomark, got {painted} pixels"
        );
        // Pixels along all four edges must stay background: the mark is never
        // clipped by its square layout box.
        let width = snapshot.width as usize;
        let height = snapshot.height as usize;
        for x in 0..width {
            assert_eq!(snapshot.pixels[x], background);
            assert_eq!(snapshot.pixels[(height - 1) * width + x], background);
        }
        for y in 0..height {
            assert_eq!(snapshot.pixels[y * width], background);
            assert_eq!(snapshot.pixels[y * width + width - 1], background);
        }
    }

    #[test]
    fn wave_clock_wraps_with_subsecond_precision() {
        let day = Duration::from_secs(24 * 60 * 60);
        let far = day * 200 + Duration::from_millis(250);
        assert!((wave_seconds(far) - 0.25).abs() < 1e-4);
        let wrapped = wave_seconds(Duration::from_millis(1875));
        assert!((wrapped - 0.625).abs() < 1e-4);
        assert!((wave_seconds(Duration::from_millis(1250)) - 0.0).abs() < 1e-6);
    }

    #[test]
    fn logo_path_cache_is_bounded_and_evicts_oldest() {
        LOGO_PATHS.with(|cache| cache.borrow_mut().clear());
        for index in 0..LOGO_PATH_SIZES + 4 {
            let canvas = 40.0 + index as f32;
            with_logo_paths(canvas, 10.0, 20.0, |paths| assert_eq!(paths.len(), PETALS));
        }
        LOGO_PATHS.with(|cache| {
            let cache = cache.borrow();
            assert_eq!(cache.len(), LOGO_PATH_SIZES);
            assert_eq!(
                cache.iter().map(|(key, _)| *key).collect::<Vec<_>>(),
                (4..LOGO_PATH_SIZES + 4)
                    .map(|index| {
                        (
                            (40.0 + index as f32).to_bits(),
                            10.0_f32.to_bits(),
                            20.0_f32.to_bits(),
                        )
                    })
                    .collect::<Vec<_>>()
            );
        });
    }

    struct FrameLogger {
        seconds: f32,
    }

    impl cpui::App for FrameLogger {
        fn ui(&mut self, ui: &mut cpui::Ui<'_>) {
            ui.custom_area(LOGO_TAG, 64.0, 64.0).revision(0);
        }
        fn paint(&mut self, tag: u32, frame: &mut cpui::Frame<'_>, rect: Rect) {
            if tag == LOGO_TAG {
                paint_logo_at(frame, rect, cpui::Theme::dark().foreground, self.seconds);
            }
        }
    }

    fn render_loading(seconds: f32) -> Option<Vec<u32>> {
        let mut target = cpui::Offscreen::new(64.0, 64.0, 1.0).ok()?;
        let mut ctx = cpui::Context::new(cpui::Theme::dark());
        let mut app = FrameLogger { seconds };
        ctx.frame(&mut target, &mut app);
        Some(target.snapshot().pixels.clone())
    }

    #[test]
    fn cached_logo_paths_render_identical_frames() {
        LOGO_PATHS.with(|cache| cache.borrow_mut().clear());
        let Some(first) = render_loading(0.25) else {
            return;
        };
        let second = render_loading(0.25).expect("offscreen target");
        assert_eq!(first, second);
        let other = render_loading(0.75).expect("offscreen target");
        assert_ne!(first, other);
        LOGO_PATHS.with(|cache| cache.borrow_mut().clear());
        let rebuilt = render_loading(0.25).expect("offscreen target");
        assert_eq!(first, rebuilt);
    }

    struct LogoApp;

    impl cpui::App for LogoApp {
        fn ui(&mut self, ui: &mut cpui::Ui<'_>) {
            loading_logo(ui, 64.0);
        }
        fn paint(&mut self, tag: u32, frame: &mut cpui::Frame<'_>, rect: Rect) {
            paint_logo(tag, frame, rect);
        }
    }

    #[test]
    fn loading_logo_animates_without_timer_wake() {
        let harness = cpui_test::Harness::with(cpui_test::Setup::new().motion(true), LogoApp);
        let output = harness.output();
        assert!(output.repaint);
        assert!(output.wake.is_none());
    }

    #[test]
    fn loading_logo_keeps_animating_while_window_is_unfocused() {
        let mut harness = cpui_test::Harness::with(cpui_test::Setup::new().motion(true), LogoApp);
        harness.ctx.set_window_focused(false);
        harness.ctx.set_pause_loading_when_unfocused(true);
        harness.frame();
        let output = harness.output();
        assert!(output.repaint);
        assert!(output.wake.is_none());
    }

    #[test]
    fn loading_logo_does_not_schedule_frames_when_motion_is_disabled() {
        let harness = cpui_test::Harness::with(cpui_test::Setup::new(), LogoApp);
        let output = harness.output();
        assert!(!output.repaint);
        assert!(output.wake.is_none());
    }

    #[test]
    fn loading_logo_with_motion_disabled_still_paints_static_logo() {
        struct StaticLogo;
        impl cpui::App for StaticLogo {
            fn ui(&mut self, ui: &mut cpui::Ui<'_>) {
                loading_logo(ui, 64.0);
            }
            fn paint(&mut self, tag: u32, frame: &mut cpui::Frame<'_>, rect: Rect) {
                paint_logo(tag, frame, rect);
            }
        }
        let Ok(mut target) = cpui::Offscreen::new(64.0, 64.0, 1.0) else {
            return;
        };
        let theme = cpui::Theme {
            motion: 0.0,
            ..cpui::Theme::dark()
        };
        let mut ctx = cpui::Context::new(theme);
        let output = ctx.frame(&mut target, &mut StaticLogo);
        assert!(!output.repaint);
        assert!(output.wake.is_none());
        let snapshot = target.snapshot();
        let background = snapshot.pixels[0];
        let painted = snapshot.pixels.iter().filter(|&&p| p != background).count();
        assert!(
            painted > 500,
            "expected a visible static logomark, got {painted} pixels"
        );
    }

    #[test]
    fn loading_logo_animates_only_its_own_area() {
        struct FrameApp;
        impl cpui::App for FrameApp {
            fn ui(&mut self, ui: &mut cpui::Ui<'_>) {
                ui.container(
                    cpui::Style::default()
                        .fill()
                        .bg(cpui::Theme::dark().background),
                )
                .children(|ui| {
                    loading_logo(ui, 64.0);
                });
            }
            fn paint(&mut self, tag: u32, frame: &mut cpui::Frame<'_>, rect: Rect) {
                paint_logo(tag, frame, rect);
            }
        }
        let Ok(mut target) = cpui::Offscreen::new(400.0, 300.0, 1.0) else {
            return;
        };
        let mut ctx = cpui::Context::new(cpui::Theme::dark());
        let first = ctx.frame(&mut target, &mut FrameApp);
        assert!(first.repaint);
        let second = ctx.frame(&mut target, &mut FrameApp);
        assert!(second.repaint);
        assert!(second.wake.is_none());
        let rects = second.damaged_rects();
        assert!(!rects.is_empty(), "expected the animated logo to damage");
        for rect in rects {
            let right = rect.x + rect.width;
            let bottom = rect.y + rect.height;
            // Logo occupies a 64 px square at the parent's origin; the damage
            // includes CPUI's 2 px ink halo.
            assert!(
                right <= 64 + 2 + 2 && bottom <= 64 + 2 + 2,
                "damage rect {rect:?} escapes the logo area"
            );
        }
        assert!(second.damaged > 0.0);
        assert!(
            second.damaged < 400.0 * 300.0 / 10.0,
            "unexpected whole-window damage: {}",
            second.damaged
        );
    }
}
