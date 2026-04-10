use binrw::{BinRead, binrw};
use std::io::Cursor;

use super::Wad;
use super::WadError;
use super::WadLump;

/// A single entry from a Doom `SSECTORS` lump.
///
/// A subsector is a convex leaf in the BSP tree: a contiguous run of segs that
/// together form a convex polygon. The renderer fills each subsector with the
/// floor/ceiling textures of its parent sector.
///
/// Each record is exactly 4 bytes on disk, little-endian:
/// - 2 bytes: number of segs in this subsector
/// - 2 bytes: index of the first seg in the map's `SEGS` array
#[binrw]
#[derive(Debug, Clone, PartialEq, Eq)]
#[brw(little)]
pub struct SSector {
    /// Number of segs that belong to this subsector.
    pub count: u16,
    /// Index of the first seg in the map's `SEGS` array.
    /// The segs run from `first_seg` to `first_seg + count - 1`.
    pub first_seg: u16,
}

/// The size of a single `SSector` record on disk.
const SSECTOR_SIZE: usize = 4;

impl Wad {
    /// Parses the `SSECTORS` lump and returns a `Vec<SSector>`.
    ///
    /// Returns [`WadError::LumpOutOfBounds`] if the lump data can't be read,
    /// or [`WadError::Parse`] if the bytes are malformed (e.g. not a multiple
    /// of 4 bytes).
    pub fn parse_ssectors(&self, lump: &WadLump) -> Result<Vec<SSector>, WadError> {
        let data = self.lump_data(lump)?;
        if data.len() % SSECTOR_SIZE != 0 {
            return Err(binrw::Error::AssertFail {
                pos: data.len() as u64,
                message: format!(
                    "SSECTORS lump size {} is not a multiple of {} bytes",
                    data.len(),
                    SSECTOR_SIZE
                ),
            }
            .into());
        }
        let count = data.len() / SSECTOR_SIZE;
        let mut cursor = Cursor::new(data);
        (0..count)
            .map(|_| SSector::read(&mut cursor).map_err(WadError::from))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_ssectors_lump(records: &[(u16, u16)]) -> Vec<u8> {
        records
            .iter()
            .flat_map(|&(count, first_seg)| {
                [count.to_le_bytes(), first_seg.to_le_bytes()]
                    .into_iter()
                    .flatten()
            })
            .collect()
    }

    #[test]
    fn roundtrip_two_ssectors() {
        // Header: "IWAD", lump_count = 1, dir_offset = 12 + 8 (after the lump data)
        let lump_data = make_ssectors_lump(&[(3, 0), (5, 3)]);
        let lump_size = lump_data.len() as u32;

        // Build a minimal WAD: header + lump data + directory (1 entry)
        let mut raw = Vec::new();
        raw.extend_from_slice(b"IWAD");
        raw.extend_from_slice(&1u32.to_le_bytes()); // lump_count
        let dir_offset = 12u32 + lump_size;
        raw.extend_from_slice(&dir_offset.to_le_bytes());
        raw.extend_from_slice(&lump_data);
        // Directory entry: file_pos=12, size=lump_size, name="SSECTORS"
        raw.extend_from_slice(&12u32.to_le_bytes());
        raw.extend_from_slice(&lump_size.to_le_bytes());
        let mut name = [0u8; 8];
        name[..8].copy_from_slice(b"SSECTORS");
        raw.extend_from_slice(&name);

        let wad = Wad::from_bytes(raw).expect("valid WAD");
        let lump = &wad.lumps()[0];
        let ssectors = wad.parse_ssectors(lump).expect("parse_ssectors failed");

        assert_eq!(ssectors.len(), 2);
        assert_eq!(ssectors[0], SSector { count: 3, first_seg: 0 });
        assert_eq!(ssectors[1], SSector { count: 5, first_seg: 3 });
    }

    #[test]
    fn rejects_bad_size() {
        // 5 bytes is not divisible by 4
        let mut raw = Vec::new();
        raw.extend_from_slice(b"IWAD");
        raw.extend_from_slice(&1u32.to_le_bytes());
        let dir_offset = 12u32 + 5;
        raw.extend_from_slice(&dir_offset.to_le_bytes());
        raw.extend_from_slice(&[0u8; 5]);
        raw.extend_from_slice(&12u32.to_le_bytes());
        raw.extend_from_slice(&5u32.to_le_bytes());
        let mut name = [0u8; 8];
        name[..8].copy_from_slice(b"SSECTORS");
        raw.extend_from_slice(&name);

        let wad = Wad::from_bytes(raw).expect("valid WAD");
        let lump = &wad.lumps()[0];
        assert!(wad.parse_ssectors(lump).is_err());
    }
}
