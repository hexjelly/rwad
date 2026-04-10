use binrw::{BinRead, binrw};
use std::io::Cursor;

use super::Wad;
use super::WadError;
use super::WadLump;

/// A single entry from a Doom (vanilla/Doom 2) `SECTORS` lump.
///
/// Each sector is exactly 26 bytes on disk, little-endian:
/// - 2 bytes: floor height (signed, in map units)
/// - 2 bytes: ceiling height (signed, in map units)
/// - 8 bytes: floor flat name (null-padded)
/// - 8 bytes: ceiling flat name (null-padded)
/// - 2 bytes: light level (0–255, stored as u16)
/// - 2 bytes: sector special type
/// - 2 bytes: sector tag
#[binrw]
#[derive(Debug, Clone, PartialEq, Eq)]
#[brw(little)]
pub struct Sector {
    pub floor_height: i16,
    pub ceil_height: i16,
    pub floor_tex: [u8; 8],
    pub ceil_tex: [u8; 8],
    pub light: u16,
    pub special: u16,
    pub tag: u16,
}

impl Sector {
    /// Returns the floor flat name, trimmed of null padding.
    pub fn floor_tex_str(&self) -> &str {
        flat_name_str(&self.floor_tex)
    }

    /// Returns the ceiling flat name, trimmed of null padding.
    pub fn ceil_tex_str(&self) -> &str {
        flat_name_str(&self.ceil_tex)
    }
}

/// Trims trailing null bytes and converts a flat-name byte array to `&str`.
fn flat_name_str(name: &[u8; 8]) -> &str {
    let trimmed = match name.iter().position(|&b| b == 0) {
        Some(pos) => &name[..pos],
        None => name.as_slice(),
    };
    std::str::from_utf8(trimmed).unwrap_or("-")
}

/// The size of a single `Sector` record on disk.
const SECTOR_SIZE: usize = 26;

impl Wad {
    /// Parses the `SECTORS` lump and returns a `Vec<Sector>`.
    ///
    /// Returns [`WadError::LumpOutOfBounds`] if the lump data can't be read,
    /// or [`WadError::Parse`] if the bytes are malformed (e.g. not a multiple
    /// of 26 bytes).
    pub fn parse_sectors(&self, lump: &WadLump) -> Result<Vec<Sector>, WadError> {
        let data = self.lump_data(lump)?;
        if data.len() % SECTOR_SIZE != 0 {
            return Err(binrw::Error::AssertFail {
                pos: data.len() as u64,
                message: format!(
                    "SECTORS lump size {} is not a multiple of {} bytes",
                    data.len(),
                    SECTOR_SIZE
                ),
            }
            .into());
        }
        let count = data.len() / SECTOR_SIZE;
        let mut cursor = Cursor::new(data);
        (0..count)
            .map(|_| Sector::read(&mut cursor).map_err(WadError::from))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wad::Wad;

    fn make_sector_bytes(
        floor_height: i16,
        ceil_height: i16,
        floor_tex: &[u8; 8],
        ceil_tex: &[u8; 8],
        light: u16,
        special: u16,
        tag: u16,
    ) -> [u8; 26] {
        let mut b = [0u8; 26];
        b[0..2].copy_from_slice(&floor_height.to_le_bytes());
        b[2..4].copy_from_slice(&ceil_height.to_le_bytes());
        b[4..12].copy_from_slice(floor_tex);
        b[12..20].copy_from_slice(ceil_tex);
        b[20..22].copy_from_slice(&light.to_le_bytes());
        b[22..24].copy_from_slice(&special.to_le_bytes());
        b[24..26].copy_from_slice(&tag.to_le_bytes());
        b
    }

    fn make_wad_with_sectors(sector_data: &[u8]) -> Wad {
        let lump_offset: u32 = 12;
        let lump_size: u32 = sector_data.len() as u32;
        let dir_offset: u32 = lump_offset + lump_size;

        let mut bytes = Vec::new();
        bytes.extend_from_slice(b"IWAD");
        bytes.extend_from_slice(&1u32.to_le_bytes());
        bytes.extend_from_slice(&dir_offset.to_le_bytes());
        bytes.extend_from_slice(sector_data);
        bytes.extend_from_slice(&lump_offset.to_le_bytes());
        bytes.extend_from_slice(&lump_size.to_le_bytes());
        bytes.extend_from_slice(b"SECTORS\0");

        Wad::from_bytes(bytes).unwrap()
    }

    const FLOOR_FLAT: [u8; 8] = *b"FLOOR4_8";
    const CEIL_FLAT: [u8; 8] = *b"CEIL3_5\0";

    #[test]
    fn parse_sectors_returns_correct_count() {
        let s = make_sector_bytes(0, 128, &FLOOR_FLAT, &CEIL_FLAT, 160, 0, 0);
        let data: Vec<u8> = s.iter().chain(s.iter()).copied().collect();
        let wad = make_wad_with_sectors(&data);
        let sectors = wad.parse_sectors(&wad.lumps()[0]).unwrap();
        assert_eq!(sectors.len(), 2);
    }

    #[test]
    fn parse_sectors_decodes_fields_correctly() {
        let data = make_sector_bytes(-16, 256, &FLOOR_FLAT, &CEIL_FLAT, 200, 9, 42);
        let wad = make_wad_with_sectors(&data);
        let sectors = wad.parse_sectors(&wad.lumps()[0]).unwrap();
        assert_eq!(sectors[0].floor_height, -16);
        assert_eq!(sectors[0].ceil_height, 256);
        assert_eq!(sectors[0].floor_tex, FLOOR_FLAT);
        assert_eq!(sectors[0].ceil_tex, CEIL_FLAT);
        assert_eq!(sectors[0].light, 200);
        assert_eq!(sectors[0].special, 9);
        assert_eq!(sectors[0].tag, 42);
    }

    #[test]
    fn parse_sectors_flat_name_str_trims_nulls() {
        let data = make_sector_bytes(0, 128, &FLOOR_FLAT, &CEIL_FLAT, 160, 0, 0);
        let wad = make_wad_with_sectors(&data);
        let sectors = wad.parse_sectors(&wad.lumps()[0]).unwrap();
        assert_eq!(sectors[0].floor_tex_str(), "FLOOR4_8");
        assert_eq!(sectors[0].ceil_tex_str(), "CEIL3_5");
    }

    #[test]
    fn parse_sectors_handles_empty_lump() {
        let wad = make_wad_with_sectors(&[]);
        let sectors = wad.parse_sectors(&wad.lumps()[0]).unwrap();
        assert!(sectors.is_empty());
    }

    #[test]
    fn parse_sectors_rejects_non_multiple_of_26() {
        // 25 bytes — not a multiple of 26.
        let wad = make_wad_with_sectors(&[0u8; 25]);
        assert!(matches!(
            wad.parse_sectors(&wad.lumps()[0]),
            Err(WadError::Parse(_))
        ));
    }
}
