use super::Wad;
use super::WadError;
use super::pnames::Pnames;
use super::textures::WadTexture;

/// A fully rendered Doom wall texture.
///
/// Produced by [`Wad::render_texture`], which composites all patches defined
/// in a [`WadTexture`] onto a `width × height` canvas.
///
/// Pixels are stored in **row-major** order: `pixels[row * width as usize + col]`.
/// `None` = transparent (no patch covered that texel); `Some(i)` = palette index `i`.
#[derive(Debug, Clone)]
pub struct RenderedTexture {
    /// Canvas width in pixels (matches `WadTexture::width`).
    pub width: u16,
    /// Canvas height in pixels (matches `WadTexture::height`).
    pub height: u16,
    /// Row-major pixel data.  `None` = transparent; `Some(i)` = palette index.
    pub pixels: Vec<Option<u8>>,
}

impl RenderedTexture {
    /// Returns the palette index at `(col, row)`, or `None` for transparent /
    /// out-of-bounds pixels.
    pub fn get(&self, col: u16, row: u16) -> Option<u8> {
        if col >= self.width || row >= self.height {
            return None;
        }
        self.pixels[row as usize * self.width as usize + col as usize]
    }
}

impl Wad {
    /// Composites all patches of `texture` onto a canvas and returns the
    /// resulting [`RenderedTexture`].
    ///
    /// `pnames` must be the parsed `PNAMES` lump from the same WAD.  Each
    /// patch in `texture.patches` is looked up via its `pname_index`, decoded
    /// as a Doom picture, and blitted at its declared `(origin_x, origin_y)`
    /// offset.  Transparent pixels in a patch do not overwrite already-painted
    /// canvas texels; opaque pixels always overwrite.
    ///
    /// Returns [`WadError::Parse`] if a patch name index is out of range in
    /// `pnames`, the patch lump cannot be found in the WAD, or the patch data
    /// is malformed.
    pub fn render_texture(
        &self,
        texture: &WadTexture,
        pnames: &Pnames,
    ) -> Result<RenderedTexture, WadError> {
        let width = texture.width as usize;
        let height = texture.height as usize;
        let mut canvas = vec![None; width * height];

        for patch_def in &texture.patches {
            let pname_idx = patch_def.pname_index as usize;
            let patch_name = pnames.name_str(pname_idx).ok_or_else(|| {
                binrw::Error::AssertFail {
                    pos: 0,
                    message: format!(
                        "texture '{}': patch pname_index {pname_idx} is out of range (PNAMES has {} entries)",
                        texture.name_str(),
                        pnames.len(),
                    ),
                }
            })?;

            let patch_lump = self.find_lump(patch_name).ok_or_else(|| {
                binrw::Error::AssertFail {
                    pos: 0,
                    message: format!(
                        "texture '{}': patch lump '{patch_name}' not found in WAD",
                        texture.name_str(),
                    ),
                }
            })?;

            let picture = self.parse_picture(patch_lump)?;

            let ox = patch_def.origin_x as isize;
            let oy = patch_def.origin_y as isize;

            for row in 0..picture.height as isize {
                for col in 0..picture.width as isize {
                    let canvas_x = ox + col;
                    let canvas_y = oy + row;

                    // Silently clip patches that extend outside the canvas —
                    // vanilla BSP tools sometimes produce this for wide textures.
                    if canvas_x < 0
                        || canvas_x >= width as isize
                        || canvas_y < 0
                        || canvas_y >= height as isize
                    {
                        continue;
                    }

                    let src_idx = row as usize * picture.width as usize + col as usize;
                    if let Some(palette_idx) = picture.pixels[src_idx] {
                        let dst_idx = canvas_y as usize * width + canvas_x as usize;
                        canvas[dst_idx] = Some(palette_idx);
                    }
                }
            }
        }

        Ok(RenderedTexture {
            width: texture.width,
            height: texture.height,
            pixels: canvas,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wad::{PatchDef, WadTexture};

    /// Builds a minimal WAD containing a single named lump.
    fn make_wad_with_lumps(lumps: &[(&[u8; 8], &[u8])]) -> Wad {
        let mut raw = Vec::new();
        raw.extend_from_slice(b"IWAD");
        raw.extend_from_slice(&(lumps.len() as u32).to_le_bytes());

        let total_data: usize = lumps.iter().map(|(_, d)| d.len()).sum();
        let dir_offset = 12u32 + total_data as u32;
        raw.extend_from_slice(&dir_offset.to_le_bytes());

        for (_, data) in lumps {
            raw.extend_from_slice(data);
        }
        let mut file_pos = 12u32;
        for (name, data) in lumps {
            raw.extend_from_slice(&file_pos.to_le_bytes());
            raw.extend_from_slice(&(data.len() as u32).to_le_bytes());
            raw.extend_from_slice(*name);
            file_pos += data.len() as u32;
        }
        Wad::from_bytes(raw).expect("valid test WAD")
    }

    /// Builds a 1×1 opaque picture with the given palette index.
    fn make_1x1_picture(palette_idx: u8) -> Vec<u8> {
        // Header (8) + 1 column offset (4) + post (1+1+1+1+1) + terminator (1) = 16
        let col_offset: u32 = 8 + 4; // right after header + offset table
        let mut v = Vec::new();
        v.extend_from_slice(&1u16.to_le_bytes()); // width
        v.extend_from_slice(&1u16.to_le_bytes()); // height
        v.extend_from_slice(&0i16.to_le_bytes());
        v.extend_from_slice(&0i16.to_le_bytes());
        v.extend_from_slice(&col_offset.to_le_bytes());
        v.push(0);           // top_delta = 0
        v.push(1);           // length = 1
        v.push(0);           // skip
        v.push(palette_idx); // pixel
        v.push(0);           // skip
        v.push(0xFF);        // end of column
        v
    }

    fn pnames_for(names: &[&[u8; 8]]) -> Pnames {
        // Build a minimal PNAMES lump and parse it through WadBuilder.
        let mut data = Vec::new();
        data.extend_from_slice(&(names.len() as u32).to_le_bytes());
        for n in names {
            data.extend_from_slice(*n);
        }
        let pnames_name = b"PNAMES\0\0";
        let wad = make_wad_with_lumps(&[(pnames_name, &data)]);
        wad.parse_pnames(&wad.lumps()[0]).expect("pnames parse")
    }

    #[test]
    fn render_single_opaque_patch() {
        let patch_data = make_1x1_picture(42);
        let mut patch_name = [0u8; 8];
        patch_name[..6].copy_from_slice(b"PATCH1");

        let wad = make_wad_with_lumps(&[(&patch_name, &patch_data)]);
        let pnames = pnames_for(&[&patch_name]);

        let texture = WadTexture {
            name: *b"TESTWALL",
            masked: false,
            width: 1,
            height: 1,
            patches: vec![PatchDef {
                origin_x: 0,
                origin_y: 0,
                pname_index: 0,
                step_dir: 1,
                colormap: 0,
            }],
        };

        let rt = wad.render_texture(&texture, &pnames).expect("render failed");
        assert_eq!(rt.width, 1);
        assert_eq!(rt.height, 1);
        assert_eq!(rt.get(0, 0), Some(42));
    }

    #[test]
    fn later_patch_overwrites_earlier() {
        // Two 1×1 patches at (0,0): first gives palette 10, second gives 20.
        let patch_a = make_1x1_picture(10);
        let patch_b = make_1x1_picture(20);
        let mut name_a = [0u8; 8];
        name_a[..7].copy_from_slice(b"PATCHA1");
        let mut name_b = [0u8; 8];
        name_b[..7].copy_from_slice(b"PATCHB1");

        let wad = make_wad_with_lumps(&[(&name_a, &patch_a), (&name_b, &patch_b)]);
        let pnames = pnames_for(&[&name_a, &name_b]);

        let texture = WadTexture {
            name: *b"TESTWALL",
            masked: false,
            width: 1,
            height: 1,
            patches: vec![
                PatchDef { origin_x: 0, origin_y: 0, pname_index: 0, step_dir: 1, colormap: 0 },
                PatchDef { origin_x: 0, origin_y: 0, pname_index: 1, step_dir: 1, colormap: 0 },
            ],
        };

        let rt = wad.render_texture(&texture, &pnames).expect("render failed");
        // Second patch overwrites the first.
        assert_eq!(rt.get(0, 0), Some(20));
    }

    #[test]
    fn patch_clipped_outside_canvas() {
        // A 2×2 canvas but the patch's origin pushes it entirely outside.
        let patch_data = make_1x1_picture(77);
        let mut patch_name = [0u8; 8];
        patch_name[..6].copy_from_slice(b"CLIP01");

        let wad = make_wad_with_lumps(&[(&patch_name, &patch_data)]);
        let pnames = pnames_for(&[&patch_name]);

        let texture = WadTexture {
            name: *b"TESTWALL",
            masked: false,
            width: 2,
            height: 2,
            patches: vec![PatchDef {
                origin_x: 5,  // completely outside 2-wide canvas
                origin_y: 0,
                pname_index: 0,
                step_dir: 1,
                colormap: 0,
            }],
        };

        let rt = wad.render_texture(&texture, &pnames).expect("render failed");
        // All pixels should remain transparent.
        assert!(rt.pixels.iter().all(|p| p.is_none()));
    }

    #[test]
    fn missing_patch_lump_returns_error() {
        let pnames = pnames_for(&[b"MISSING\0"]);
        let _wad = make_wad_with_lumps(&[]);

        let texture = WadTexture {
            name: *b"TESTWALL",
            masked: false,
            width: 8,
            height: 8,
            patches: vec![PatchDef {
                origin_x: 0,
                origin_y: 0,
                pname_index: 0,
                step_dir: 1,
                colormap: 0,
            }],
        };

        // We need a wad that has no lumps but still parses — build a minimal empty IWAD.
        let mut raw = Vec::new();
        raw.extend_from_slice(b"IWAD");
        raw.extend_from_slice(&0u32.to_le_bytes()); // 0 lumps
        raw.extend_from_slice(&12u32.to_le_bytes());
        let empty_wad = Wad::from_bytes(raw).unwrap();
        assert!(empty_wad.render_texture(&texture, &pnames).is_err());
    }
}
