use image::{Rgba, RgbaImage};
use std::collections::BTreeMap;
use std::path::Path;

/// Deterministic multi-texture shelf packer producing a single GPU/CPU RGBA atlas and UV lookup table.
#[derive(Clone, Debug, Default)]
pub struct TextureManager {
    entries: BTreeMap<String, RgbaImage>,
}

impl TextureManager {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert(&mut self, name: impl Into<String>, img: RgbaImage) {
        self.entries.insert(name.into(), img);
    }

    pub fn load_file(&mut self, name: impl Into<String>, path: &Path) -> Result<(), image::ImageError> {
        let img = image::open(path)?.to_rgba8();
        self.insert(name, img);
        Ok(())
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Deterministically packs all registered textures into one RGBA atlas with normalized `[u0, v0, u1, v1]` UVs.
    pub fn pack_atlas(&self) -> Option<(RgbaImage, BTreeMap<String, [f32; 4]>)> {
        if self.entries.is_empty() {
            return None;
        }
        let max_row_w = self
            .entries
            .values()
            .map(|i| i.width().max(1))
            .max()
            .unwrap_or(1)
            .max(512);
        let pad = 2u32;

        let mut placements: Vec<(&str, &RgbaImage, u32, u32)> = Vec::new();
        let mut cur_x = 0u32;
        let mut cur_y = 0u32;
        let mut row_h = 0u32;
        let mut atlas_w = 1u32;

        for (name, img) in &self.entries {
            let iw = img.width().max(1);
            let ih = img.height().max(1);
            if cur_x > 0 && cur_x + iw > max_row_w {
                cur_x = 0;
                cur_y += row_h + pad;
                row_h = 0;
            }
            placements.push((name.as_str(), img, cur_x, cur_y));
            cur_x += iw + pad;
            atlas_w = atlas_w.max(cur_x);
            row_h = row_h.max(ih);
        }
        let atlas_h = (cur_y + row_h).max(1);
        let mut atlas = RgbaImage::from_pixel(atlas_w, atlas_h, Rgba([0, 0, 0, 0]));
        let mut uvs = BTreeMap::new();

        for (name, img, ox, oy) in placements {
            for y in 0..img.height() {
                for x in 0..img.width() {
                    atlas.put_pixel(ox + x, oy + y, *img.get_pixel(x, y));
                }
            }
            let u0 = ox as f32 / atlas_w as f32;
            let v0 = oy as f32 / atlas_h as f32;
            let u1 = (ox + img.width().max(1)) as f32 / atlas_w as f32;
            let v1 = (oy + img.height().max(1)) as f32 / atlas_h as f32;
            uvs.insert(name.to_string(), [u0, v0, u1, v1]);
        }

        Some((atlas, uvs))
    }
}
