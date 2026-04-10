use super::Wad;
use super::WadError;
use super::WadLump;

/// Width and height of a Doom flat, in pixels.
pub const FLAT_DIM: usize = 64;
/// Total number of bytes / pixels in a flat lump: `64 × 64 = 4096`.
pub const FLAT_SIZE: usize = FLAT_DIM * FLAT_DIM;

/// A decoded Doom floor/ceiling texture ("flat").
///
/// Flats live between the `F_START`/`F_END` namespace markers and are always
/// exactly 64 × 64 = 4096 raw palette-index bytes — no header, no compression.
/// The pixels are stored in row-major order: `pixels[row * 64 + col]`.
#[derive(Clone)]
pub struct Flat {
    /// Palette indices, row-major: `pixels[row * FLAT_DIM + col]`.
    pub pixels: Box<[u8; FLAT_SIZE]>,
}

impl Flat {
    /// Returns the palette index at `(col, row)`, or `None` for out-of-bounds
    /// coordinates.
    pub fn get(&self, col: usize, row: usize) -> Option<u8> {
        if col >= FLAT_DIM || row >= FLAT_DIM {
            return None;
        }
        Some(self.pixels[row * FLAT_DIM + col])
    }
}

impl std::fmt::Debug for Flat {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Flat").field("dim", &FLAT_DIM).finish()
    }
}

impl Wad {
    /// Decodes a flat lump (from the `F_START`/`F_END` namespace) and returns
    /// a [`Flat`].
    ///
    /// The lump must be exactly 4096 bytes. Returns [`WadError::LumpOutOfBounds`]
    /// if the lump data can't be read, or [`WadError::Parse`] if the lump is
    /// not the expected size.
    pub fn parse_flat(&self, lump: &WadLump) -> Result<Flat, WadError> {
        let data = self.lump_data(lump)?;
        if data.len() != FLAT_SIZE {
            return Err(binrw::Error::AssertFail {
                pos: data.len() as u64,
                message: format!(
                    "flat lump '{}' is {} bytes; expected exactly {FLAT_SIZE}",
                    lump.name_str(),
                    data.len(),
                ),
            }
            .into());
        }
        let mut pixels = Box::new([0u8; FLAT_SIZE]);
        pixels.copy_from_slice(data);
        Ok(Flat { pixels })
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

    #[test]
    fn roundtrip_flat() {
        let mut data = vec![0u8; FLAT_SIZE];
        data[0] = 42;
        data[FLAT_SIZE - 1] = 99;
        // pixel at (col=3, row=2) → index 2*64+3 = 131
        data[131] = 7;

        let mut name = [0u8; 8];
        name[..5].copy_from_slice(b"FLAT1");
        let wad = make_wad_with_lump(&name, &data);
        let flat = wad.parse_flat(&wad.lumps()[0]).expect("parse failed");

        assert_eq!(flat.get(0, 0), Some(42));
        assert_eq!(flat.get(63, 63), Some(99));
        assert_eq!(flat.get(3, 2), Some(7));
        assert_eq!(flat.get(64, 0), None);
    }

    #[test]
    fn rejects_wrong_size() {
        let mut name = [0u8; 8];
        name[..5].copy_from_slice(b"FLAT1");

        let data = vec![0u8; FLAT_SIZE - 1];
        let wad = make_wad_with_lump(&name, &data);
        assert!(wad.parse_flat(&wad.lumps()[0]).is_err());

        let data = vec![0u8; FLAT_SIZE + 1];
        let wad = make_wad_with_lump(&name, &data);
        assert!(wad.parse_flat(&wad.lumps()[0]).is_err());
    }
}
