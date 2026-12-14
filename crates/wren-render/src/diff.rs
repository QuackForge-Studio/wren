use image::RgbaImage;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::path::Path;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum DiffError {
    #[error("image error: {0}")]
    Image(#[from] image::ImageError),
    #[error("dimension mismatch: left {left:?} vs right {right:?}")]
    DimensionMismatch { left: (u32, u32), right: (u32, u32) },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ImageDiffReport {
    pub width: u32,
    pub height: u32,
    pub mean_abs_diff: f64,
    pub changed_pixel_ratio: f64,
    pub max_channel_diff: u8,
}

pub fn compare_images(a: &RgbaImage, b: &RgbaImage) -> Result<ImageDiffReport, DiffError> {
    if a.dimensions() != b.dimensions() {
        return Err(DiffError::DimensionMismatch {
            left: a.dimensions(),
            right: b.dimensions(),
        });
    }

    let (w, h) = a.dimensions();
    let total_pixels = (w as u64) * (h as u64);
    let mut sum_abs: u64 = 0;
    let mut changed_pixels: u64 = 0;
    let mut max_diff: u8 = 0;

    for (pa, pb) in a.pixels().zip(b.pixels()) {
        let mut px_changed = false;
        for c in 0..4 {
            let d = pa.0[c].abs_diff(pb.0[c]);
            if d > 0 {
                px_changed = true;
            }
            if d > max_diff {
                max_diff = d;
            }
            sum_abs += u64::from(d);
        }
        if px_changed {
            changed_pixels += 1;
        }
    }

    Ok(ImageDiffReport {
        width: w,
        height: h,
        mean_abs_diff: if total_pixels == 0 {
            0.0
        } else {
            sum_abs as f64 / (total_pixels as f64 * 4.0)
        },
        changed_pixel_ratio: if total_pixels == 0 {
            0.0
        } else {
            changed_pixels as f64 / total_pixels as f64
        },
        max_channel_diff: max_diff,
    })
}

pub fn compare_png_files(a: &Path, b: &Path) -> Result<ImageDiffReport, DiffError> {
    let img_a = image::open(a)?.to_rgba8();
    let img_b = image::open(b)?.to_rgba8();
    compare_images(&img_a, &img_b)
}
