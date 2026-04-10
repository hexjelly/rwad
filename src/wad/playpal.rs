use super::Wad;
use super::WadError;
use super::WadLump;

/// Number of palettes stored in the PLAYPAL lump.
pub const PALETTE_COUNT: usize = 14;
/// Number of colours per palette.
pub const COLORS_PER_PALETTE: usize = 256;
/// Total byte size of the PLAYPAL lump.
pub const PLAYPAL_SIZE: usize = PALETTE_COUNT * COLORS_PER_PALETTE * 3;

/// All 14 Doom palettes, each containing 256 RGB triples.
///
/// The PLAYPAL lump is exactly `14 × 256 × 3 = 10 752` bytes.
/// Palettes are indexed 0–13:
/// - 0: normal game palette
/// - 1–8: increasingly red (damage flash, eight steps)
/// - 9–12: yellow tint (item pickup flash, four steps)
/// - 13: green tint (radiation suit)
///
/// Each colour is stored as three bytes: red, green, blue (0–255 each).
#[derive(Clone)]
pub struct Playpal {
    /// `palettes[p][c]` is the RGB triple for colour index `c` in palette `p`.
    palettes: Box<[[[u8; 3]; COLORS_PER_PALETTE]; PALETTE_COUNT]>,
}

impl Playpal {
    /// Returns the RGB triple at colour index `color` in `palette`.
    ///
    /// Both arguments are bounds-checked and returned as `None` when
    /// `palette >= 14` or `color >= 256`.
    pub fn get(&self, palette: usize, color: usize) -> Option<[u8; 3]> {
        self.palettes.get(palette)?.get(color).copied()
    }

    /// Returns the full 256-colour slice for `palette` (0–13).
    pub fn palette(&self, palette: usize) -> Option<&[[u8; 3]; COLORS_PER_PALETTE]> {
        self.palettes.get(palette)
    }

    /// Returns a reference to all 14 palettes.
    pub fn palettes(&self) -> &[[[u8; 3]; COLORS_PER_PALETTE]; PALETTE_COUNT] {
        &self.palettes
    }
}

impl std::fmt::Debug for Playpal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Playpal")
            .field("palette_count", &PALETTE_COUNT)
            .field("colors_per_palette", &COLORS_PER_PALETTE)
            .finish()
    }
}

impl Wad {
    /// Parses the `PLAYPAL` lump and returns a [`Playpal`].
    ///
    /// The lump must be exactly `14 × 256 × 3 = 10 752` bytes.
    ///
    /// Returns [`WadError::LumpOutOfBounds`] if the lump data can't be read,
    /// or [`WadError::Parse`] if the lump is not exactly the expected size.
    pub fn parse_playpal(&self, lump: &WadLump) -> Result<Playpal, WadError> {
        let data = self.lump_data(lump)?;
        if data.len() != PLAYPAL_SIZE {
            return Err(binrw::Error::AssertFail {
                pos: data.len() as u64,
                message: format!(
                    "PLAYPAL lump is {} bytes; expected exactly {}",
                    data.len(),
                    PLAYPAL_SIZE,
                ),
            }
            .into());
        }

        // SAFETY: we will not use unsafe; build the nested array by reading
        // directly from the validated slice.
        let mut palettes = Box::new([[[0u8; 3]; COLORS_PER_PALETTE]; PALETTE_COUNT]);
        for (p, palette) in palettes.iter_mut().enumerate() {
            for (c, rgb) in palette.iter_mut().enumerate() {
                let offset = (p * COLORS_PER_PALETTE + c) * 3;
                rgb.copy_from_slice(&data[offset..offset + 3]);
            }
        }

        Ok(Playpal { palettes })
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

    fn playpal_name() -> [u8; 8] {
        let mut n = [0u8; 8];
        n[..7].copy_from_slice(b"PLAYPAL");
        n
    }

    #[test]
    fn rejects_wrong_size() {
        let name = playpal_name();
        // One byte short
        let data = vec![0u8; PLAYPAL_SIZE - 1];
        let wad = make_wad_with_lump(&name, &data);
        assert!(wad.parse_playpal(&wad.lumps()[0]).is_err());

        // One byte too many
        let data = vec![0u8; PLAYPAL_SIZE + 1];
        let wad = make_wad_with_lump(&name, &data);
        assert!(wad.parse_playpal(&wad.lumps()[0]).is_err());
    }

    #[test]
    fn roundtrip_known_values() {
        let name = playpal_name();
        let mut data = vec![0u8; PLAYPAL_SIZE];
        // Palette 0, colour 0 = red
        data[0] = 255;
        data[1] = 0;
        data[2] = 0;
        // Palette 1, colour 0 = green (offset = 1 * 256 * 3 = 768)
        data[768] = 0;
        data[769] = 255;
        data[770] = 0;
        // Last colour: palette 13, colour 255 = blue
        let last = (13 * 256 + 255) * 3;
        data[last] = 0;
        data[last + 1] = 0;
        data[last + 2] = 255;

        let wad = make_wad_with_lump(&name, &data);
        let pp = wad.parse_playpal(&wad.lumps()[0]).expect("parse failed");

        assert_eq!(pp.get(0, 0), Some([255, 0, 0]));
        assert_eq!(pp.get(1, 0), Some([0, 255, 0]));
        assert_eq!(pp.get(13, 255), Some([0, 0, 255]));
        assert_eq!(pp.get(14, 0), None, "palette 14 is out of range");
        assert_eq!(pp.get(0, 256), None, "colour 256 is out of range");
    }

    #[test]
    fn palette_accessor_returns_correct_slice() {
        let name = playpal_name();
        let mut data = vec![0u8; PLAYPAL_SIZE];
        // Palette 5, colour 100 = [10, 20, 30]
        let offset = (5 * 256 + 100) * 3;
        data[offset] = 10;
        data[offset + 1] = 20;
        data[offset + 2] = 30;

        let wad = make_wad_with_lump(&name, &data);
        let pp = wad.parse_playpal(&wad.lumps()[0]).expect("parse failed");

        let pal = pp.palette(5).expect("palette 5 exists");
        assert_eq!(pal[100], [10, 20, 30]);
        assert!(pp.palette(14).is_none());
    }
}
