//! Animated Resonitex logomark used for loading states.
//!
//! The path data is converted from `assets/icons/RSN_Logomark_White.svg`
//! (1080 × 1080 view box) into vector operations, so the mark stays sharp at
//! any size and picks up the active theme's foreground colour.

use std::cell::RefCell;
use std::f32::consts::TAU;
use std::time::Duration;

use cpui::{FillRule, MotionEffect, Path, Ui};

/// Seconds for one full wave around the six petals.
const WAVE_PERIOD: f32 = 1.25;
const FRAME_INTERVAL: Duration = Duration::from_millis(16);
const LOGO_PATH_SIZES: usize = 8;
/// View box centre for the converted path coordinates.
const CENTRE: f32 = 540.0;
const VIEW_BOX: f32 = 1080.0;
const PETALS: usize = 6;

fn wave_seconds(elapsed: Duration) -> f32 {
    (elapsed.as_secs_f64() % f64::from(WAVE_PERIOD)) as f32
}

/// Draws an animated logomark whose unrotated side is `size` logical pixels.
/// The canvas itself is square with a side equal to the image diagonal, so
/// the mark can never be clipped by its layout box. Loading screens keep
/// repainting only while the mark is visible.
pub fn loading_logo(ui: &mut Ui<'_>, size: f32) {
    // Match CPUI's own loading animations: pause while another window has the
    // keyboard so an occluded window does not keep scheduling frames.
    let animate = ui.theme().motion_enabled(MotionEffect::Feedback) && ui.window_focused();
    if !animate {
        loading_logo_at(ui, size, 0.0);
        return;
    }
    loading_logo_at(ui, size, wave_seconds(ui.elapsed()));
    ui.request_repaint_after(FRAME_INTERVAL);
}

/// Same as [`loading_logo`] with an explicit animation clock, for tests and
/// screenshots.
pub(crate) fn loading_logo_at(ui: &mut Ui<'_>, size: f32, seconds: f32) {
    let color = ui.theme().foreground;
    let canvas = size.max(1.0);
    let phase = (seconds / WAVE_PERIOD).fract() * TAU;
    with_logo_paths(canvas, |paths| {
        ui.canvas(canvas, canvas)
            .pointer_events_none()
            .paint(move |painter| {
                for index in 0..PETALS {
                    let offset = index as f32 / PETALS as f32 * TAU;
                    let wave = 0.5 + 0.5 * (phase - offset).cos();
                    let alpha = 0.18 + 0.82 * wave.powf(1.35);
                    painter.fill_path(&paths[index], FillRule::NonZero, color.alpha(alpha));
                }
            });
    });
}

fn logo_path(canvas: f32, ops: &[LogoOp]) -> Path {
    // A small margin keeps the antialiased edge of the path off the canvas border.
    let scale = canvas * 0.96 / VIEW_BOX;
    let half = canvas * 0.5;
    let mut path = Path::new();
    for op in ops {
        match *op {
            LogoOp::Move(x, y) => {
                path.move_to(half + (x - CENTRE) * scale, half + (y - CENTRE) * scale);
            }
            LogoOp::Line(x, y) => {
                path.line_to(half + (x - CENTRE) * scale, half + (y - CENTRE) * scale);
            }
            LogoOp::Cubic(x1, y1, x2, y2, x, y) => {
                path.cubic_to(
                    half + (x1 - CENTRE) * scale,
                    half + (y1 - CENTRE) * scale,
                    half + (x2 - CENTRE) * scale,
                    half + (y2 - CENTRE) * scale,
                    half + (x - CENTRE) * scale,
                    half + (y - CENTRE) * scale,
                );
            }
            LogoOp::Close => {
                path.close();
            }
        }
    }
    path
}

fn logo_paths(canvas: f32) -> [Path; PETALS] {
    std::array::from_fn(|index| logo_path(canvas, LOGOMARK[index]))
}

thread_local! {
    static LOGO_PATHS: RefCell<Vec<(u32, [Path; PETALS])>> = const { RefCell::new(Vec::new()) };
}

fn with_logo_paths<R>(canvas: f32, render: impl FnOnce(&[Path; PETALS]) -> R) -> R {
    let key = canvas.to_bits();
    LOGO_PATHS.with(|cache| {
        let mut cache = cache.borrow_mut();
        let index = match cache.iter().position(|(stored, _)| *stored == key) {
            Some(index) => index,
            None => {
                if cache.len() >= LOGO_PATH_SIZES {
                    cache.remove(0);
                }
                cache.push((key, logo_paths(canvas)));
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
                loading_logo_at(ui, 64.0, 0.25);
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
        // clipped by its rotating-safe square.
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
            with_logo_paths(canvas, |paths| assert_eq!(paths.len(), PETALS));
        }
        LOGO_PATHS.with(|cache| {
            let cache = cache.borrow();
            assert_eq!(cache.len(), LOGO_PATH_SIZES);
            assert_eq!(
                cache.iter().map(|(key, _)| *key).collect::<Vec<_>>(),
                (4..LOGO_PATH_SIZES + 4)
                    .map(|index| (40.0 + index as f32).to_bits())
                    .collect::<Vec<_>>()
            );
        });
    }

    struct FrameLogger {
        seconds: f32,
    }

    impl cpui::App for FrameLogger {
        fn ui(&mut self, ui: &mut cpui::Ui<'_>) {
            loading_logo_at(ui, 64.0, self.seconds);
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
    }

    #[test]
    fn loading_logo_schedules_frames_without_busy_repaint() {
        let harness = cpui_test::Harness::with(cpui_test::Setup::new().motion(true), LogoApp);
        let output = harness.output();
        assert!(!output.repaint);
        let wake = output.wake.expect("animated logo schedules a wake");
        let delay = wake.saturating_duration_since(harness.now());
        assert!(
            delay >= Duration::from_millis(15) && delay <= Duration::from_millis(17),
            "unexpected wake delay: {delay:?}"
        );
    }

    #[test]
    fn loading_logo_does_not_schedule_frames_when_motion_is_disabled() {
        let harness = cpui_test::Harness::with(cpui_test::Setup::new(), LogoApp);
        let output = harness.output();
        assert!(!output.repaint);
        assert!(output.wake.is_none());
    }

    #[test]
    fn loading_logo_pauses_while_the_window_is_unfocused() {
        let mut harness = cpui_test::Harness::with(cpui_test::Setup::new().motion(true), LogoApp);
        harness.ctx.set_window_focused(false);
        harness.frame();
        let output = harness.output();
        assert!(!output.repaint);
        assert!(output.wake.is_none());
    }
}
