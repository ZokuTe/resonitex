//! Monoscopic equirectangular panorama projection.
//!
//! World and session thumbnails are monoscopic 360° photographs. CPUI has no
//! GPU layer, so the rectilinear projection runs in Rust and produces a small
//! RGBA [`Bitmap`] that is only recomputed while the pointer is dragging or
//! the selection changes.

use std::f32::consts::PI;

use cpui::Bitmap;

/// Decoded RGBA image, kept around for repeated drag frames.
pub struct Equirect {
    bitmap: Bitmap,
}

impl Equirect {
    pub fn from_bitmap(bitmap: &Bitmap) -> Option<Self> {
        let (width, height) = bitmap.size();
        if width < 2 || height < 2 {
            return None;
        }
        Some(Self {
            bitmap: bitmap.clone(),
        })
    }
}

/// Fast polynomial `atan2` on `f32` (max error about 1e-5 rad). Image
/// sampling at a 512 px equirectangular source needs less than 0.01 rad, so
/// this is visually identical to libm's `atan2` while avoiding two
/// transcendental calls per output pixel.
#[inline(always)]
fn fast_atan2(y: f32, x: f32) -> f32 {
    if x == 0.0 && y == 0.0 {
        return 0.0;
    }
    let ax = x.abs();
    let ay = y.abs();
    let (ratio, swapped) = if ax >= ay {
        (ay / ax, false)
    } else {
        (ax / ay, true)
    };
    let square = ratio * ratio;
    let poly = ((((0.020_835_1 * square - 0.085_133_0) * square + 0.180_141_0) * square
        - 0.330_299_5)
        * square
        + 0.999_866_0)
        * ratio;
    let mut angle = if swapped {
        std::f32::consts::FRAC_PI_2 - poly
    } else {
        poly
    };
    if x < 0.0 {
        angle = std::f32::consts::PI - angle;
    }
    if y < 0.0 { -angle } else { angle }
}

/// Render a rectilinear view into the source as an RGBA bitmap.
///
/// The inner loop keeps the inverse projection as a handful of linear
/// operations per pixel and samples the equirectangular source with fixed
/// point bilinear weights. That cuts the drag preview cost to ~1 ms and the
/// full-resolution frame to a few milliseconds on a CPU renderer.
pub fn render(
    source: &Equirect,
    yaw_degrees: f32,
    pitch_degrees: f32,
    fov_degrees: f32,
    width: u32,
    height: u32,
) -> Bitmap {
    let width = width.clamp(2, 4096);
    let height = height.clamp(2, 4096);
    let mut output = vec![0u8; width as usize * height as usize * 4];
    let (source_width, source_height) = source.bitmap.size();
    let sw = source_width as usize;
    let sh = source_height as usize;
    let source_pixels = source.bitmap.rgba();
    if sw < 2 || sh < 2 || source_pixels.len() < sw * sh * 4 {
        return Bitmap::from_rgba(width, height, output).expect("panorama buffer");
    }

    let yaw_degrees = if yaw_degrees.is_finite() {
        yaw_degrees
    } else {
        0.0
    };
    let pitch_degrees = if pitch_degrees.is_finite() {
        pitch_degrees.clamp(-89.0, 89.0)
    } else {
        0.0
    };
    let fov_degrees = if fov_degrees.is_finite() {
        fov_degrees.clamp(1.0, 179.0)
    } else {
        82.0
    };
    let yaw = yaw_degrees.to_radians();
    let pitch = pitch_degrees.to_radians();
    let fov = fov_degrees.to_radians();
    let tan_half = (fov * 0.5).tan();
    let aspect = width as f32 / height as f32;
    let (sin_yaw, cos_yaw) = yaw.sin_cos();
    let (sin_pitch, cos_pitch) = pitch.sin_cos();
    let sw_f = sw as f32;
    let sh_f = sh as f32;
    let inv_two_pi = 1.0 / (2.0 * PI);
    let inv_pi = 1.0 / PI;
    let aspect_th = aspect * tan_half;
    let col_step = 2.0 * aspect_th / width as f32;
    let row_step = -2.0 * tan_half / height as f32;
    let y_max_f = (sh - 1) as f32;
    let row_bytes = width as usize * 4;

    let mut by = tan_half + 0.5 * row_step;
    for y in 0..height as usize {
        // Combined pitch/yaw for the current row: the horizontal rotation
        // leaves the vertical ray component unchanged.
        let k = by * sin_pitch - cos_pitch;
        let x_row = -k * sin_yaw;
        let z_row = k * cos_yaw;
        let y_dir = by * cos_pitch + sin_pitch;
        let row_out = &mut output[y * row_bytes..(y + 1) * row_bytes];
        let mut ax = -aspect_th + 0.5 * col_step;

        for chunk in row_out.chunks_exact_mut(4) {
            let x_dir = ax * cos_yaw + x_row;
            let z_dir = ax * sin_yaw + z_row;
            let horizontal = (x_dir * x_dir + z_dir * z_dir).sqrt();
            let lat = fast_atan2(y_dir, horizontal);
            let lon = fast_atan2(x_dir, -z_dir);
            let mut u = (lon * inv_two_pi + 0.5) * sw_f;
            if u >= sw_f {
                u -= sw_f;
            } else if u < 0.0 {
                u = 0.0;
            }
            let v = ((0.5 - lat * inv_pi) * sh_f).clamp(0.0, y_max_f);
            let x0 = (u as usize).min(sw - 1);
            let tx = u - x0 as f32;
            let x1 = if x0 + 1 == sw { 0 } else { x0 + 1 };
            let y0 = (v as usize).min(sh - 1);
            let ty = v - y0 as f32;
            let y1 = (y0 + 1).min(sh - 1);

            let wx = (tx * 256.0) as u32;
            let wy = (ty * 256.0) as u32;
            let wx0 = 256 - wx;
            let wy0 = 256 - wy;
            let w00 = wx0 * wy0;
            let w10 = wx * wy0;
            let w01 = wx0 * wy;
            let w11 = wx * wy;
            let row0 = &source_pixels[y0 * sw * 4..];
            let row1 = &source_pixels[y1 * sw * 4..];
            let i00 = x0 * 4;
            let i10 = x1 * 4;
            let p00 = &row0[i00..i00 + 4];
            let p10 = &row0[i10..i10 + 4];
            let p01 = &row1[i00..i00 + 4];
            let p11 = &row1[i10..i10 + 4];
            for channel in 0..4 {
                let value = p00[channel] as u32 * w00
                    + p10[channel] as u32 * w10
                    + p01[channel] as u32 * w01
                    + p11[channel] as u32 * w11;
                chunk[channel] = ((value + 32_768) >> 16) as u8;
            }
            ax += col_step;
        }
        by += row_step;
    }

    Bitmap::from_rgba(width, height, output).expect("panorama buffer")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn equirect(width: u32, height: u32, pixels: Vec<u8>) -> Equirect {
        Equirect {
            bitmap: Bitmap::from_rgba(width, height, pixels).expect("test bitmap"),
        }
    }

    #[test]
    fn equirect_shares_bitmap_pixels() {
        let bitmap = Bitmap::from_rgba(4, 2, vec![150u8; 4 * 2 * 4]).unwrap();
        let source = Equirect::from_bitmap(&bitmap).unwrap();
        assert_eq!(source.bitmap.size(), (4, 2));
        assert_eq!(source.bitmap.rgba().as_ptr(), bitmap.rgba().as_ptr());
        let tiny = Bitmap::from_rgba(1, 2, vec![0u8; 8]).unwrap();
        assert!(Equirect::from_bitmap(&tiny).is_none());
    }

    #[test]
    #[ignore = "performance benchmark; run with --release --ignored --nocapture"]
    fn benchmark_render() {
        let (width, height) = (512u32, 256u32);
        let mut pixels = vec![0u8; (width * height * 4) as usize];
        for y in 0..height {
            for x in 0..width {
                let i = ((y * width + x) * 4) as usize;
                pixels[i] = (x * 255 / width) as u8;
                pixels[i + 1] = (y * 255 / height) as u8;
                pixels[i + 2] = ((x + y) % 256) as u8;
                pixels[i + 3] = 255;
            }
        }
        let source = equirect(width, height, pixels);
        for (out_w, out_h, iterations) in [(256u32, 138u32, 120usize), (640, 345, 40)] {
            let _ = render(&source, 10.0, 5.0, 82.0, out_w, out_h);
            let mut samples = Vec::with_capacity(iterations);
            for i in 0..iterations {
                let yaw = (i as f32 * 3.7) % 360.0;
                let pitch = ((i as f32 * 1.3) % 80.0) - 40.0;
                let start = std::time::Instant::now();
                let frame = render(&source, yaw, pitch, 82.0, out_w, out_h);
                let elapsed = start.elapsed();
                assert_eq!(frame.size(), (out_w, out_h));
                samples.push(elapsed.as_secs_f64() * 1000.0);
            }
            samples.sort_by(|a, b| a.partial_cmp(b).unwrap());
            let min = samples[0];
            let max = samples[samples.len() - 1];
            let avg = samples.iter().sum::<f64>() / samples.len() as f64;
            let p95 = samples[(samples.len() as f64 * 0.95) as usize];
            println!(
                "{out_w}x{out_h}: avg {avg:.3} ms, p95 {p95:.3} ms, min {min:.3} ms, max {max:.3} ms ({iterations} frames)"
            );
        }
    }

    fn reference_render(
        source: &Equirect,
        yaw_degrees: f32,
        pitch_degrees: f32,
        fov_degrees: f32,
        width: u32,
        height: u32,
    ) -> Vec<u8> {
        let yaw = yaw_degrees.to_radians();
        let pitch = pitch_degrees.to_radians();
        let fov = fov_degrees.to_radians();
        let tan_half = (fov * 0.5).tan();
        let aspect = width as f32 / height as f32;
        let (sin_yaw, cos_yaw) = yaw.sin_cos();
        let (sin_pitch, cos_pitch) = pitch.sin_cos();
        let (source_width, source_height) = source.bitmap.size();
        let pixels = source.bitmap.rgba();
        let sw = source_width as f32;
        let sh = source_height as f32;
        let mut output = vec![0u8; (width * height * 4) as usize];
        for y in 0..height {
            let ndc_y = 1.0 - 2.0 * (y as f32 + 0.5) / height as f32;
            for x in 0..width {
                let ndc_x = 2.0 * (x as f32 + 0.5) / width as f32 - 1.0;
                let mut dx = ndc_x * aspect * tan_half;
                let mut dy = ndc_y * tan_half;
                let mut dz = -1.0;
                let pitched_y = dy * cos_pitch - dz * sin_pitch;
                let pitched_z = dy * sin_pitch + dz * cos_pitch;
                dy = pitched_y;
                dz = pitched_z;
                let yawed_x = dx * cos_yaw - dz * sin_yaw;
                let yawed_z = dx * sin_yaw + dz * cos_yaw;
                dx = yawed_x;
                dz = yawed_z;
                let len = (dx * dx + dy * dy + dz * dz).sqrt().max(1e-6);
                dx /= len;
                dy /= len;
                dz /= len;
                let lon = dx.atan2(-dz);
                let lat = (dy.clamp(-1.0, 1.0)).asin();
                let mut u = (lon / (2.0 * PI) + 0.5) * sw;
                let v = (0.5 - lat / PI) * sh;
                u = u.rem_euclid(sw);
                let fx = u.floor() as i64;
                let fy = v.floor() as i64;
                let tx = u - fx as f32;
                let ty = v - fy as f32;
                let x0 = fx.rem_euclid(source_width as i64) as usize;
                let x1 = (fx + 1).rem_euclid(source_width as i64) as usize;
                let y0 = fy.clamp(0, source_height as i64 - 1) as usize;
                let y1 = (fy + 1).clamp(0, source_height as i64 - 1) as usize;
                let at = |x: usize, y: usize| -> [u8; 4] {
                    let i = (y * source_width as usize + x) * 4;
                    [pixels[i], pixels[i + 1], pixels[i + 2], pixels[i + 3]]
                };
                let p00 = at(x0, y0);
                let p10 = at(x1, y0);
                let p01 = at(x0, y1);
                let p11 = at(x1, y1);
                let i = ((y * width + x) * 4) as usize;
                for c in 0..4 {
                    let top = p00[c] as f32 * (1.0 - tx) + p10[c] as f32 * tx;
                    let bottom = p01[c] as f32 * (1.0 - tx) + p11[c] as f32 * tx;
                    output[i + c] = (top * (1.0 - ty) + bottom * ty).round() as u8;
                }
            }
        }
        output
    }

    #[test]
    fn fast_atan2_matches_libm_closely() {
        let mut max_error = 0.0f32;
        for yi in -20..=20 {
            for xi in -20..=20 {
                let y = yi as f32 * 0.37;
                let x = xi as f32 * 0.41;
                let error = (fast_atan2(y, x) - y.atan2(x)).abs();
                max_error = max_error.max(error);
            }
        }
        assert!(max_error < 1e-4, "fast_atan2 max error was {max_error}");
    }

    #[test]
    fn optimized_render_matches_reference_projection() {
        let (width, height) = (64u32, 32u32);
        let mut pixels = vec![0u8; (width * height * 4) as usize];
        for y in 0..height {
            for x in 0..width {
                let i = ((y * width + x) * 4) as usize;
                pixels[i] = (x * 255 / width) as u8;
                pixels[i + 1] = (y * 255 / height) as u8;
                pixels[i + 2] = ((x * 3 + y * 5) % 256) as u8;
                pixels[i + 3] = 255;
            }
        }
        let source = equirect(width, height, pixels);
        for (yaw, pitch) in [(0.0, 0.0), (37.0, 12.0), (180.0, -30.0), (359.0, 50.0)] {
            let optimized = render(&source, yaw, pitch, 82.0, 96, 52);
            let reference = reference_render(&source, yaw, pitch, 82.0, 96, 52);
            let mut max_diff = 0i32;
            for (a, b) in optimized.rgba().iter().zip(reference.iter()) {
                max_diff = max_diff.max((*a as i32 - *b as i32).abs());
            }
            assert!(
                max_diff <= 2,
                "projection differs at yaw {yaw}, pitch {pitch}: max diff {max_diff}"
            );
        }
    }

    #[test]
    fn render_handles_degenerate_inputs() {
        let small = equirect(2, 2, vec![200u8; 2 * 2 * 4]);
        let frame = render(&small, f32::NAN, f32::INFINITY, 82.0, 0, 0);
        assert_eq!(frame.size(), (2, 2));
        let empty = equirect(0, 0, Vec::new());
        let frame = render(&empty, 0.0, 0.0, 82.0, 8, 4);
        assert_eq!(frame.size(), (8, 4));
        assert!(frame.rgba().iter().all(|&value| value == 0));
    }

    #[test]
    fn projects_a_full_equirectangular_image() {
        let source = equirect(8, 4, vec![120u8; 8 * 4 * 4]);
        for (yaw, pitch) in [(0.0, 0.0), (90.0, 20.0), (355.0, -20.0)] {
            let frame = render(&source, yaw, pitch, 82.0, 64, 34);
            assert_eq!(frame.size(), (64, 34));
            assert_eq!(frame.rgba().len(), 64 * 34 * 4);
        }
    }
}
