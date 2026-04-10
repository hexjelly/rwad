use super::Wad;
use super::WadError;
use super::WadLump;

/// Number of colormaps stored in the COLORMAP lump.
pub const COLORMAP_COUNT: usize = 34;
/// Number of entries per colormap.
pub const ENTRIES_PER_MAP: usize = 256;
/// Total byte size of the COLORMAP lump.
pub const COLORMAP_SIZE: usize = COLORMAP_COUNT * ENTRIES_PER_MAP;

/// All 34 Doom colormaps, each mapping a palette index to a dimmer palette index.
///
/// The COLORMAP lump is exactly `34 × 256 = 8 704` bytes.
///
/// Maps 0–31 implement sector lighting / distance fog: map 0 is full-bright
/// (identity mapping); map 31 is nearly-black. The renderer picks a map based
/// on the sector light level and the distance to the wall or sprite.
///
/// Map 32 is all-black, used for the effect when the player has the INVULN
/// powerup and the screen inverts.
///
/// Map 33 is all-index-0 (unused in vanilla Doom; present as a sentinel).
#[derive(Clone)]
pub struct Colormap {
    /// `maps[m][i]` is the palette index that the renderer uses in place of
    /// palette index `i` when lighting level `m` applies.
    maps: Box<[[u8; ENTRIES_PER_MAP]; COLORMAP_COUNT]>,
}

impl Colormap {
    /// Returns the remapped palette index for `color` under `map`.
    ///
    /// Returns `None` when `map >= 34` or `color >= 256`.
    pub fn get(&self, map: usize, color: usize) -> Option<u8> {
        self.maps.get(map)?.get(color).copied()
    }

    /// Returns the full 256-entry slice for `map` (0–33).
    pub fn map(&self, map: usize) -> Option<&[u8; ENTRIES_PER_MAP]> {
        self.maps.get(map)
    }

    /// Returns a reference to all 34 colormaps.
    pub fn maps(&self) -> &[[u8; ENTRIES_PER_MAP]; COLORMAP_COUNT] {
        &self.maps
    }
}

impl std::fmt::Debug for Colormap {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Colormap")
            .field("map_count", &COLORMAP_COUNT)
            .field("entries_per_map", &ENTRIES_PER_MAP)
            .finish()
    }
}

impl Wad {
    /// Parses the `COLORMAP` lump and returns a [`Colormap`].
    ///
    /// The lump must be exactly `34 × 256 = 8 704` bytes.
    ///
    /// Returns [`WadError::LumpOutOfBounds`] if the lump data can't be read,
    /// or [`WadError::Parse`] if the lump is not exactly the expected size.
    pub fn parse_colormap(&self, lump: &WadLump) -> Result<Colormap, WadError> {
        let data = self.lump_data(lump)?;
        if data.len() != COLORMAP_SIZE {
            return Err(binrw::Error::AssertFail {
                pos: data.len() as u64,
                message: format!(
                    "COLORMAP lump is {} bytes; expected exactly {}",
                    data.len(),
                    COLORMAP_SIZE,
                ),
            }
            .into());
        }

        let mut maps = Box::new([[0u8; ENTRIES_PER_MAP]; COLORMAP_COUNT]);
        for (m, map) in maps.iter_mut().enumerate() {
            let offset = m * ENTRIES_PER_MAP;
            map.copy_from_slice(&data[offset..offset + ENTRIES_PER_MAP]);
        }

        Ok(Colormap { maps })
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

    fn colormap_name() -> [u8; 8] {
        let mut n = [0u8; 8];
        n[..8].copy_from_slice(b"COLORMAP");
        n
    }

    #[test]
    fn rejects_wrong_size() {
        let name = colormap_name();
        let data = vec![0u8; COLORMAP_SIZE - 1];
        let wad = make_wad_with_lump(&name, &data);
        assert!(wad.parse_colormap(&wad.lumps()[0]).is_err());

        let data = vec![0u8; COLORMAP_SIZE + 1];
        let wad = make_wad_with_lump(&name, &data);
        assert!(wad.parse_colormap(&wad.lumps()[0]).is_err());
    }

    #[test]
    fn roundtrip_known_values() {
        let name = colormap_name();
        let mut data = vec![0u8; COLORMAP_SIZE];
        // Map 0 (full-bright): identity mapping for the first few colours
        data[0] = 0;
        data[1] = 1;
        data[255] = 255;
        // Map 31 (near-black): everything maps to index 7
        let base = 31 * 256;
        for i in 0..256 {
            data[base + i] = 7;
        }
        // Map 33 (sentinel): everything maps to index 0
        let base33 = 33 * 256;
        for i in 0..256 {
            data[base33 + i] = 0;
        }

        let wad = make_wad_with_lump(&name, &data);
        let cm = wad.parse_colormap(&wad.lumps()[0]).expect("parse failed");

        assert_eq!(cm.get(0, 0), Some(0));
        assert_eq!(cm.get(0, 1), Some(1));
        assert_eq!(cm.get(0, 255), Some(255));
        assert_eq!(cm.get(31, 128), Some(7));
        assert_eq!(cm.get(33, 200), Some(0));
        assert_eq!(cm.get(34, 0), None, "map 34 is out of range");
        assert_eq!(cm.get(0, 256), None, "colour 256 is out of range");
    }

    #[test]
    fn map_accessor_returns_correct_slice() {
        let name = colormap_name();
        let mut data = vec![0u8; COLORMAP_SIZE];
        // Map 2, colour 50 → 99
        data[2 * 256 + 50] = 99;

        let wad = make_wad_with_lump(&name, &data);
        let cm = wad.parse_colormap(&wad.lumps()[0]).expect("parse failed");

        let m = cm.map(2).expect("map 2 exists");
        assert_eq!(m[50], 99);
        assert!(cm.map(34).is_none());
    }
}
