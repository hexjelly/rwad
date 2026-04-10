use binrw::{BinRead, binrw};
use std::io::Cursor;

use super::Wad;
use super::WadError;
use super::WadLump;

/// A single entry from a Doom (vanilla/Doom 2) `SEGS` lump.
///
/// Each seg is exactly 12 bytes on disk, little-endian:
/// - 2 bytes: start vertex index
/// - 2 bytes: end vertex index
/// - 2 bytes: angle (binary angle measurement, 0x0000 = east, 0x4000 = north)
/// - 2 bytes: linedef index
/// - 2 bytes: direction (0 = same as linedef, 1 = opposite)
/// - 2 bytes: offset (distance along linedef to start of seg, in map units)
#[binrw]
#[derive(Debug, Clone, PartialEq, Eq)]
#[brw(little)]
pub struct Seg {
    pub v1:        u16,
    pub v2:        u16,
    pub angle:     u16,
    pub linedef:   u16,
    /// `false` = same direction as linedef, `true` = opposite.
    #[br(map = |v: u16| v != 0)]
    #[bw(map = |b: &bool| *b as u16)]
    pub flip:      bool,
    pub offset:    u16,
}

/// The size of a single `Seg` record on disk.
const SEG_SIZE: usize = 12;

impl Wad {
    /// Parses the `SEGS` lump and returns a `Vec<Seg>`.
    ///
    /// Returns [`WadError::LumpOutOfBounds`] if the lump data can't be read,
    /// or [`WadError::Parse`] if the bytes are malformed (e.g. not a multiple
    /// of 12 bytes).
    pub fn parse_segs(&self, lump: &WadLump) -> Result<Vec<Seg>, WadError> {
        let data = self.lump_data(lump)?;
        if data.len() % SEG_SIZE != 0 {
            return Err(binrw::Error::AssertFail {
                pos: data.len() as u64,
                message: format!(
                    "SEGS lump size {} is not a multiple of {} bytes",
                    data.len(),
                    SEG_SIZE
                ),
            }
            .into());
        }
        let count = data.len() / SEG_SIZE;
        let mut cursor = Cursor::new(data);
        (0..count)
            .map(|_| Seg::read(&mut cursor).map_err(WadError::from))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wad::Wad;

    fn make_seg_bytes(v1: u16, v2: u16, angle: u16, linedef: u16, flip: u16, offset: u16) -> [u8; 12] {
        let mut b = [0u8; 12];
        b[0..2].copy_from_slice(&v1.to_le_bytes());
        b[2..4].copy_from_slice(&v2.to_le_bytes());
        b[4..6].copy_from_slice(&angle.to_le_bytes());
        b[6..8].copy_from_slice(&linedef.to_le_bytes());
        b[8..10].copy_from_slice(&flip.to_le_bytes());
        b[10..12].copy_from_slice(&offset.to_le_bytes());
        b
    }

    fn make_wad_with_segs(seg_data: &[u8]) -> Wad {
        let lump_offset: u32 = 12;
        let lump_size: u32 = seg_data.len() as u32;
        let dir_offset: u32 = lump_offset + lump_size;

        let mut bytes = Vec::new();
        bytes.extend_from_slice(b"IWAD");
        bytes.extend_from_slice(&1u32.to_le_bytes());
        bytes.extend_from_slice(&dir_offset.to_le_bytes());
        bytes.extend_from_slice(seg_data);
        bytes.extend_from_slice(&lump_offset.to_le_bytes());
        bytes.extend_from_slice(&lump_size.to_le_bytes());
        bytes.extend_from_slice(b"SEGS\0\0\0\0");

        Wad::from_bytes(bytes).unwrap()
    }

    #[test]
    fn parse_segs_returns_correct_count() {
        let s = make_seg_bytes(0, 1, 0, 0, 0, 0);
        let data: Vec<u8> = s.iter().chain(s.iter()).chain(s.iter()).copied().collect();
        let wad = make_wad_with_segs(&data);
        let segs = wad.parse_segs(&wad.lumps()[0]).unwrap();
        assert_eq!(segs.len(), 3);
    }

    #[test]
    fn parse_segs_decodes_fields_correctly() {
        let data = make_seg_bytes(10, 20, 0x4000, 5, 0, 128);
        let wad = make_wad_with_segs(&data);
        let segs = wad.parse_segs(&wad.lumps()[0]).unwrap();
        assert_eq!(segs[0].v1,      10);
        assert_eq!(segs[0].v2,      20);
        assert_eq!(segs[0].angle,   0x4000);
        assert_eq!(segs[0].linedef, 5);
        assert_eq!(segs[0].flip,    false);
        assert_eq!(segs[0].offset,  128);
    }

    #[test]
    fn parse_segs_flip_zero_is_false() {
        let data = make_seg_bytes(0, 1, 0, 0, 0, 0);
        let wad = make_wad_with_segs(&data);
        let segs = wad.parse_segs(&wad.lumps()[0]).unwrap();
        assert_eq!(segs[0].flip, false);
    }

    #[test]
    fn parse_segs_flip_nonzero_is_true() {
        let data = make_seg_bytes(0, 1, 0, 0, 1, 0);
        let wad = make_wad_with_segs(&data);
        let segs = wad.parse_segs(&wad.lumps()[0]).unwrap();
        assert_eq!(segs[0].flip, true);
    }

    #[test]
    fn parse_segs_handles_empty_lump() {
        let wad = make_wad_with_segs(&[]);
        let segs = wad.parse_segs(&wad.lumps()[0]).unwrap();
        assert!(segs.is_empty());
    }

    #[test]
    fn parse_segs_rejects_non_multiple_of_12() {
        // 11 bytes — not a multiple of 12.
        let wad = make_wad_with_segs(&[0u8; 11]);
        assert!(matches!(
            wad.parse_segs(&wad.lumps()[0]),
            Err(WadError::Parse(_))
        ));
    }
}
