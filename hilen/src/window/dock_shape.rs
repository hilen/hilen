//! The icon of the Linux Dock in the shape of the Yaru app icons of Ubuntu,
//! a rounded square with a clear margin. The Dock draws the png as is, a
//! full square icon looks cut there next to the icons of the system. The
//! numbers come from the 256 px `application-x-executable` of Yaru: a 224 px
//! square in the middle whose corners are a superellipse of radius 44.5 and
//! exponent 4.75, fitted to its alpha within 0.3 px a row.

use std::io::Cursor;

use anyhow::Result;
use image::{ImageFormat, RgbaImage, imageops::FilterType, load_from_memory};

use crate::gm::LossyConvert;

pub(super) const CANVAS: u32 = 512;
pub(super) const SIDE: u32 = 448;
const CORNER: f32 = 89.0;
const EXPONENT: f32 = 4.75;
/// Samples per pixel side on the curve, 4 by 4 gives a smooth edge.
const SAMPLES: u32 = 4;

/// The png of the Dock, from encoded image bytes.
pub(super) fn dock_png(icon: &[u8]) -> Result<Vec<u8>> {
    let source = load_from_memory(icon)?
        .resize_exact(SIDE, SIDE, FilterType::Lanczos3)
        .into_rgba8();
    let margin = (CANVAS - SIDE) / 2;
    let mut canvas = RgbaImage::new(CANVAS, CANVAS);
    for (x, y, pixel) in source.enumerate_pixels() {
        let mut pixel = *pixel;
        pixel.0[3] = (f32::from(pixel.0[3]) * coverage(x, y)).round().lossy_convert();
        canvas.put_pixel(x + margin, y + margin, pixel);
    }
    let mut png = Vec::new();
    canvas.write_to(&mut Cursor::new(&mut png), ImageFormat::Png)?;
    Ok(png)
}

/// How much of the pixel at `x`, `y` of the square lies inside the shape.
pub(super) fn coverage(x: u32, y: u32) -> f32 {
    let corner: u32 = CORNER.lossy_convert();
    let straight = corner..SIDE - corner;
    if straight.contains(&x) || straight.contains(&y) {
        return 1.0;
    }
    let step = 1.0 / float(SAMPLES);
    let mut inside = 0u32;
    for sy in 0..SAMPLES {
        for sx in 0..SAMPLES {
            let px = float(x) + (float(sx) + 0.5) * step;
            let py = float(y) + (float(sy) + 0.5) * step;
            if in_shape(px, py) {
                inside += 1;
            }
        }
    }
    float(inside) / float(SAMPLES * SAMPLES)
}

/// A point of the square, 0 to `SIDE`, inside the curve of its corner.
fn in_shape(px: f32, py: f32) -> bool {
    let side = float(SIDE);
    let into = |p: f32| ((CORNER - p).max(p - (side - CORNER)) / CORNER).max(0.0);
    into(px).powf(EXPONENT) + into(py).powf(EXPONENT) <= 1.0
}

fn float(value: u32) -> f32 {
    value.lossy_convert()
}

#[cfg(test)]
#[path = "dock_shape_test.rs"]
mod test;
