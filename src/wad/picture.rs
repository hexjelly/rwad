use super::Wad;
use super::WadError;
use super::WadLump;

/// A decoded Doom picture (patch, sprite, or HUD graphic).
///
/// Doom's picture format is column-major run-length encoded. Each column is
/// stored as a sequence of *posts*: a starting row (`top_delta`), a pixel
/// count (`length`), and `length` palette index bytes. Gaps between posts
/// (and the regions above/below every post) are transparent.
///
/// After decoding, pixels are stored in **row-major** order so callers can
/// index them as `pixels[row * width as usize + col]`.
#[derive(Debug, Clone)]
pub struct DoomPicture {
    /// Canvas width in pixels.
    pub width: u16,
    /// Canvas height in pixels.
    pub height: u16,
    /// Horizontal draw origin relative to the screen position (used by the
    /// engine for weapon/item sprites to align them correctly).
    pub left_offset: i16,
    /// Vertical draw origin (same purpose as `left_offset`).
    pub top_offset: i16,
    /// Row-major pixel data: `pixels[row * width as usize + col]`.
    ///
    /// `None` = transparent; `Some(i)` = palette index `i`.
    pub pixels: Vec<Option<u8>>,
}

impl DoomPicture {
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
    /// Decodes a lump in the Doom picture format and returns a [`DoomPicture`].
    ///
    /// This function handles patches (lumps between `P_START`/`P_END`),
    /// sprites (`S_START`/`S_END`), and any other lump that uses the picture
    /// format (menu graphics, HUD elements, title screens, etc.).
    ///
    /// Returns [`WadError::LumpOutOfBounds`] if the lump data can't be read,
    /// or [`WadError::Parse`] if the lump is structurally malformed.
    pub fn parse_picture(&self, lump: &WadLump) -> Result<DoomPicture, WadError> {
        let data = self.lump_data(lump)?;

        // Minimum: 8-byte header.
        if data.len() < 8 {
            return Err(binrw::Error::AssertFail {
                pos: 0,
                message: format!(
                    "picture lump '{}' is only {} bytes; need at least 8 for the header",
                    lump.name_str(),
                    data.len(),
                ),
            }
            .into());
        }

        let width = u16::from_le_bytes([data[0], data[1]]) as usize;
        let height = u16::from_le_bytes([data[2], data[3]]) as usize;
        let left_offset = i16::from_le_bytes([data[4], data[5]]);
        let top_offset = i16::from_le_bytes([data[6], data[7]]);

        // Validate the column-offset table fits.
        let offset_table_end = 8 + width * 4;
        if data.len() < offset_table_end {
            return Err(binrw::Error::AssertFail {
                pos: 8,
                message: format!(
                    "picture lump '{}' ({} bytes) too small for {width}-column offset table ({offset_table_end} bytes needed)",
                    lump.name_str(),
                    data.len(),
                ),
            }
            .into());
        }

        let mut pixels = vec![None; width * height];

        for col in 0..width {
            let col_offset = u32::from_le_bytes([
                data[8 + col * 4],
                data[8 + col * 4 + 1],
                data[8 + col * 4 + 2],
                data[8 + col * 4 + 3],
            ]) as usize;

            let mut pos = col_offset;

            loop {
                // Need at least 1 byte for top_delta.
                if pos >= data.len() {
                    return Err(binrw::Error::AssertFail {
                        pos: pos as u64,
                        message: format!(
                            "picture lump '{}': column {col} post list ran past end of lump",
                            lump.name_str(),
                        ),
                    }
                    .into());
                }

                let top_delta = data[pos];
                pos += 1;

                if top_delta == 0xFF {
                    break; // end of column
                }

                // Need length, skip byte, pixels, skip byte.
                if pos >= data.len() {
                    return Err(binrw::Error::AssertFail {
                        pos: pos as u64,
                        message: format!(
                            "picture lump '{}': column {col} post truncated before length byte",
                            lump.name_str(),
                        ),
                    }
                    .into());
                }
                let length = data[pos] as usize;
                pos += 1;

                // Skip the leading unused byte.
                if pos >= data.len() {
                    return Err(binrw::Error::AssertFail {
                        pos: pos as u64,
                        message: format!(
                            "picture lump '{}': column {col} post truncated before leading skip byte",
                            lump.name_str(),
                        ),
                    }
                    .into());
                }
                pos += 1; // skip

                // Pixel bytes.
                if pos + length > data.len() {
                    return Err(binrw::Error::AssertFail {
                        pos: pos as u64,
                        message: format!(
                            "picture lump '{}': column {col} post at top_delta={top_delta} claims {length} pixels but only {} bytes remain",
                            lump.name_str(),
                            data.len() - pos,
                        ),
                    }
                    .into());
                }
                for i in 0..length {
                    let row = top_delta as usize + i;
                    // Pixels that land outside the declared canvas are silently
                    // discarded — some custom WADs produce out-of-bounds posts.
                    if row < height {
                        pixels[row * width + col] = Some(data[pos + i]);
                    }
                }
                pos += length;

                // Skip the trailing unused byte.
                if pos >= data.len() {
                    return Err(binrw::Error::AssertFail {
                        pos: pos as u64,
                        message: format!(
                            "picture lump '{}': column {col} post truncated before trailing skip byte",
                            lump.name_str(),
                        ),
                    }
                    .into());
                }
                pos += 1; // skip
            }
        }

        Ok(DoomPicture {
            width: width as u16,
            height: height as u16,
            left_offset,
            top_offset,
            pixels,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_wad_with_lump(name: &[u8; 8], data: &[u8]) -> Wad {
        let mut raw = Vec::new();
        raw.extend_from_slice(b"IWAD");
        raw.extend_from_slice(&1u32.to_le_bytes());
        let dir_offset = 12u32 + data.len() as u32;
        raw.extend_from_slice(&dir_offset.to_le_bytes());
        raw.extend_from_slice(data);
        raw.extend_from_slice(&12u32.to_le_bytes());
        raw.extend_from_slice(&(data.len() as u32).to_le_bytes());
        raw.extend_from_slice(name);
        Wad::from_bytes(raw).expect("valid test WAD")
    }

    /// Builds the bytes for a minimal 2×2 picture:
    /// - Column 0: one post at row 0 containing pixels [10, 20]
    /// - Column 1: empty (immediate 0xFF terminator)
    fn make_2x2_picture() -> Vec<u8> {
        // Header: width=2, height=2, left_offset=0, top_offset=0
        // Offset table: 2 × u32
        //   col 0 offset → after header + offset table = 8 + 8 = 16
        //   col 1 offset → 16 + (1 + 1 + 1 + 2 + 1) = 22  (post bytes + terminator)
        //
        // Col 0 post: top_delta=0, length=2, skip, 10, 20, skip, 0xFF
        // Col 1 post: 0xFF
        let col0_offset: u32 = 16;
        let col1_offset: u32 = 16 + 1 + 1 + 1 + 2 + 1 + 1; // 23

        let mut v = Vec::new();
        // Header
        v.extend_from_slice(&2u16.to_le_bytes()); // width
        v.extend_from_slice(&2u16.to_le_bytes()); // height
        v.extend_from_slice(&0i16.to_le_bytes()); // left_offset
        v.extend_from_slice(&0i16.to_le_bytes()); // top_offset
        // Offset table
        v.extend_from_slice(&col0_offset.to_le_bytes());
        v.extend_from_slice(&col1_offset.to_le_bytes());
        // Col 0 post
        v.push(0);  // top_delta
        v.push(2);  // length
        v.push(0);  // skip
        v.push(10); // pixel 0
        v.push(20); // pixel 1
        v.push(0);  // skip
        v.push(0xFF); // end of column
        // Col 1 — immediately terminated
        v.push(0xFF);
        v
    }

    #[test]
    fn roundtrip_2x2_picture() {
        let data = make_2x2_picture();
        let mut name = [0u8; 8];
        name[..4].copy_from_slice(b"TEST");
        let wad = make_wad_with_lump(&name, &data);
        let pic = wad.parse_picture(&wad.lumps()[0]).expect("parse failed");

        assert_eq!(pic.width, 2);
        assert_eq!(pic.height, 2);
        assert_eq!(pic.pixels.len(), 4);
        // col 0, row 0 → pixel 10
        assert_eq!(pic.get(0, 0), Some(10));
        // col 0, row 1 → pixel 20
        assert_eq!(pic.get(0, 1), Some(20));
        // col 1 → both transparent
        assert_eq!(pic.get(1, 0), None);
        assert_eq!(pic.get(1, 1), None);
    }

    #[test]
    fn transparent_rows_in_middle() {
        // 1×3 picture: only row 1 is filled (top_delta=1, length=1).
        let col0_offset: u32 = 8 + 4; // after header + 1 column offset
        let mut v = Vec::new();
        v.extend_from_slice(&1u16.to_le_bytes()); // width=1
        v.extend_from_slice(&3u16.to_le_bytes()); // height=3
        v.extend_from_slice(&0i16.to_le_bytes());
        v.extend_from_slice(&0i16.to_le_bytes());
        v.extend_from_slice(&col0_offset.to_le_bytes());
        v.push(1);   // top_delta = 1
        v.push(1);   // length = 1
        v.push(0);   // skip
        v.push(77);  // pixel at row 1
        v.push(0);   // skip
        v.push(0xFF);

        let mut name = [0u8; 8];
        name[..4].copy_from_slice(b"TEST");
        let wad = make_wad_with_lump(&name, &v);
        let pic = wad.parse_picture(&wad.lumps()[0]).expect("parse failed");

        assert_eq!(pic.get(0, 0), None);
        assert_eq!(pic.get(0, 1), Some(77));
        assert_eq!(pic.get(0, 2), None);
    }

    #[test]
    fn empty_picture_zero_width_height() {
        let mut v = Vec::new();
        v.extend_from_slice(&0u16.to_le_bytes()); // width=0
        v.extend_from_slice(&0u16.to_le_bytes()); // height=0
        v.extend_from_slice(&0i16.to_le_bytes());
        v.extend_from_slice(&0i16.to_le_bytes());
        let mut name = [0u8; 8];
        name[..4].copy_from_slice(b"ZERO");
        let wad = make_wad_with_lump(&name, &v);
        let pic = wad.parse_picture(&wad.lumps()[0]).expect("parse failed");
        assert_eq!(pic.pixels.len(), 0);
    }

    #[test]
    fn rejects_truncated_header() {
        let v = vec![0u8; 4]; // only 4 bytes, need 8
        let mut name = [0u8; 8];
        name[..3].copy_from_slice(b"BAD");
        let wad = make_wad_with_lump(&name, &v);
        assert!(wad.parse_picture(&wad.lumps()[0]).is_err());
    }

    #[test]
    fn rejects_truncated_offset_table() {
        let mut v = Vec::new();
        v.extend_from_slice(&2u16.to_le_bytes()); // width=2 — needs 8 bytes of offsets
        v.extend_from_slice(&1u16.to_le_bytes());
        v.extend_from_slice(&0i16.to_le_bytes());
        v.extend_from_slice(&0i16.to_le_bytes());
        // only provide 4 bytes of offset table instead of 8
        v.extend_from_slice(&0u32.to_le_bytes());
        let mut name = [0u8; 8];
        name[..3].copy_from_slice(b"BAD");
        let wad = make_wad_with_lump(&name, &v);
        assert!(wad.parse_picture(&wad.lumps()[0]).is_err());
    }
}
