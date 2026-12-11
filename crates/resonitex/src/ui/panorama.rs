//! Monoscopic equirectangular panorama projection.
//!
//! GPUI 0.2.2 does not expose its GPU device on Linux (the window renderer is
//! Blade and private), so a custom wgpu pass cannot be inserted into the
//! existing surface. This module performs the same perspective projection the
//! shader would, into a small `RenderImage`; the preview is a few hundred
//! pixels, and only updates while the pointer is actually dragging.

use std::f32::consts::PI;
use std::sync::Arc;

use gpui::{Image, RenderImage};
use image::{Frame, ImageBuffer, Rgba};
use smallvec::smallvec;

/// Decoded RGBA image, kept around for repeated drag frames.
pub struct Equirect {
    width: u32,
    height: u32,
    pixels: Vec<u8>,
}

impl Equirect {
    pub fn from_image(image: &Image) -> Option<Self> {
        let decoded = image::load_from_memory(&image.bytes).ok()?.into_rgba8();
        let (width, height) = decoded.dimensions();
        if width < 2 || height < 2 {
            return None;
        }
        Some(Self {
            width,
            height,
            pixels: decoded.into_raw(),
        })
    }
}

/// Render a rectilinear view into the source. Output is BGRA, as expected by
/// GPUI's `RenderImage`.
pub fn render(
    source: &Equirect,
    yaw_degrees: f32,
    pitch_degrees: f32,
    fov_degrees: f32,
    width: u32,
    height: u32,
) -> Arc<RenderImage> {
    let width = width.max(2);
    let height = height.max(2);
    let mut output = vec![0u8; width as usize * height as usize * 4];

    let yaw = yaw_degrees.to_radians();
    let pitch = pitch_degrees.to_radians();
    let fov = fov_degrees.to_radians();
    let tan_half = (fov * 0.5).tan();
    let aspect = width as f32 / height as f32;
    let (sin_yaw, cos_yaw) = yaw.sin_cos();
    let (sin_pitch, cos_pitch) = pitch.sin_cos();
    let source_width = source.width as f32;
    let source_height = source.height as f32;

    for y in 0..height {
        let ndc_y = 1.0 - 2.0 * (y as f32 + 0.5) / height as f32;
        for x in 0..width {
            let ndc_x = 2.0 * (x as f32 + 0.5) / width as f32 - 1.0;
            let mut dx = ndc_x * aspect * tan_half;
            let mut dy = ndc_y * tan_half;
            let mut dz = -1.0;

            // Pitch around X.
            let pitched_y = dy * cos_pitch - dz * sin_pitch;
            let pitched_z = dy * sin_pitch + dz * cos_pitch;
            dy = pitched_y;
            dz = pitched_z;

            // Yaw around Y.
            let yawed_x = dx * cos_yaw - dz * sin_yaw;
            let yawed_z = dx * sin_yaw + dz * cos_yaw;
            dx = yawed_x;
            dz = yawed_z;

            let len = (dx * dx + dy * dy + dz * dz).sqrt().max(1e-6);
            dx /= len;
            dy /= len;
            dz /= len;

            let lon = dx.atan2(-dz);
            let lat = dy.clamp(-1.0, 1.0).asin();
            let mut u = (lon / (2.0 * PI) + 0.5) * source_width;
            let v = (0.5 - lat / PI) * source_height;
            u = u.rem_euclid(source_width);

            let sample = bilinear(source, u, v);
            let index = ((y * width + x) * 4) as usize;
            // GPUI's RenderImage is BGRA.
            output[index] = sample[2];
            output[index + 1] = sample[1];
            output[index + 2] = sample[0];
            output[index + 3] = sample[3];
        }
    }

    let buffer: ImageBuffer<Rgba<u8>, Vec<u8>> =
        ImageBuffer::from_raw(width, height, output).expect("panorama buffer");
    Arc::new(RenderImage::new(smallvec![Frame::new(buffer)]))
}

fn bilinear(source: &Equirect, x: f32, y: f32) -> [u8; 4] {
    let width = source.width;
    let height = source.height;
    let x0 = x.floor() as i64;
    let y0 = y.floor() as i64;
    let tx = x - x0 as f32;
    let ty = y - y0 as f32;
    let x1 = (x0 + 1).rem_euclid(width as i64);
    let y1 = (y0 + 1).clamp(0, height as i64 - 1);
    let x0 = x0.rem_euclid(width as i64);
    let y0 = y0.clamp(0, height as i64 - 1);

    let at = |x: i64, y: i64| -> [u8; 4] {
        let index = ((y as usize * width as usize) + x as usize) * 4;
        [
            source.pixels[index],
            source.pixels[index + 1],
            source.pixels[index + 2],
            source.pixels[index + 3],
        ]
    };
    let p00 = at(x0, y0);
    let p10 = at(x1, y0);
    let p01 = at(x0, y1);
    let p11 = at(x1, y1);
    let mut out = [0u8; 4];
    for channel in 0..4 {
        let top = p00[channel] as f32 * (1.0 - tx) + p10[channel] as f32 * tx;
        let bottom = p01[channel] as f32 * (1.0 - tx) + p11[channel] as f32 * tx;
        out[channel] = (top * (1.0 - ty) + bottom * ty).round() as u8;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn projects_a_full_equirectangular_image() {
        let source = Equirect {
            width: 8,
            height: 4,
            pixels: vec![120u8; 8 * 4 * 4],
        };
        for (yaw, pitch) in [(0.0, 0.0), (90.0, 20.0), (355.0, -20.0)] {
            let frame = render(&source, yaw, pitch, 82.0, 64, 34);
            assert_eq!(frame.size(0).width.0, 64);
            assert_eq!(frame.size(0).height.0, 34);
            assert_eq!(frame.as_bytes(0).map(<[u8]>::len), Some(64 * 34 * 4));
        }
    }
}
