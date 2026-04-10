use binrw::{BinRead, binrw};
use std::io::Cursor;

use super::Wad;
use super::WadError;
use super::WadLump;

/// A single entry from a Doom (vanilla/Doom 2) `LINEDEFS` lump.
///
/// Each linedef is exactly 14 bytes on disk, little-endian:
/// - 2 bytes: start vertex index
/// - 2 bytes: end vertex index
/// - 2 bytes: flags
/// - 2 bytes: special type
/// - 2 bytes: sector tag
/// - 2 bytes: front sidedef index
/// - 2 bytes: back sidedef index (0xFFFF = one-sided / no back sidedef)
#[binrw]
#[derive(Debug, Clone, PartialEq, Eq)]
#[brw(little)]
pub struct LineDef {
    pub v1:            u16,
    pub v2:            u16,
    pub flags:         u16,
    pub special:       u16,
    pub tag:           u16,
    pub sidedef_front: u16,
    /// `None` when the linedef is one-sided (on-disk value `0xFFFF`).
    #[br(map = |v: u16| if v == 0xFFFF { None } else { Some(v) })]
    #[bw(map = |v: &Option<u16>| v.unwrap_or(0xFFFF))]
    pub sidedef_back:  Option<u16>,
}

/// The size of a single `LineDef` record on disk.
const LINEDEF_SIZE: usize = 14;

impl Wad {
    /// Parses the `LINEDEFS` lump and returns a `Vec<LineDef>`.
    ///
    /// Returns [`WadError::LumpOutOfBounds`] if the lump data can't be read,
    /// or [`WadError::Parse`] if the bytes are malformed (e.g. not a multiple
    /// of 14 bytes).
    pub fn parse_linedefs(&self, lump: &WadLump) -> Result<Vec<LineDef>, WadError> {
        let data = self.lump_data(lump)?;
        if data.len() % LINEDEF_SIZE != 0 {
            return Err(binrw::Error::AssertFail {
                pos: data.len() as u64,
                message: format!(
                    "LINEDEFS lump size {} is not a multiple of {} bytes",
                    data.len(),
                    LINEDEF_SIZE
                ),
            }
            .into());
        }
        let count = data.len() / LINEDEF_SIZE;
        let mut cursor = Cursor::new(data);
        (0..count)
            .map(|_| LineDef::read(&mut cursor).map_err(WadError::from))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wad::Wad;

    fn make_linedef_bytes(
        v1: u16,
        v2: u16,
        flags: u16,
        special: u16,
        tag: u16,
        sidedef_front: u16,
        sidedef_back: u16,
    ) -> [u8; 14] {
        let mut b = [0u8; 14];
        b[0..2].copy_from_slice(&v1.to_le_bytes());
        b[2..4].copy_from_slice(&v2.to_le_bytes());
        b[4..6].copy_from_slice(&flags.to_le_bytes());
        b[6..8].copy_from_slice(&special.to_le_bytes());
        b[8..10].copy_from_slice(&tag.to_le_bytes());
        b[10..12].copy_from_slice(&sidedef_front.to_le_bytes());
        b[12..14].copy_from_slice(&sidedef_back.to_le_bytes());
        b
    }

    fn make_wad_with_linedefs(linedef_data: &[u8]) -> Wad {
        let lump_offset: u32 = 12;
        let lump_size: u32 = linedef_data.len() as u32;
        let dir_offset: u32 = lump_offset + lump_size;

        let mut bytes = Vec::new();
        bytes.extend_from_slice(b"IWAD");
        bytes.extend_from_slice(&1u32.to_le_bytes());
        bytes.extend_from_slice(&dir_offset.to_le_bytes());
        bytes.extend_from_slice(linedef_data);
        bytes.extend_from_slice(&lump_offset.to_le_bytes());
        bytes.extend_from_slice(&lump_size.to_le_bytes());
        bytes.extend_from_slice(b"LINEDEFS");

        Wad::from_bytes(bytes).unwrap()
    }

    #[test]
    fn parse_linedefs_returns_correct_count() {
        let ld = make_linedef_bytes(0, 1, 0, 0, 0, 0, 0xFFFF);
        let data: Vec<u8> = ld.iter().chain(ld.iter()).copied().collect();
        let wad = make_wad_with_linedefs(&data);
        let linedefs = wad.parse_linedefs(&wad.lumps()[0]).unwrap();
        assert_eq!(linedefs.len(), 2);
    }

    #[test]
    fn parse_linedefs_decodes_fields_correctly() {
        let data = make_linedef_bytes(10, 20, 0x0004, 1, 5, 3, 7);
        let wad = make_wad_with_linedefs(&data);
        let linedefs = wad.parse_linedefs(&wad.lumps()[0]).unwrap();
        assert_eq!(linedefs[0].v1,            10);
        assert_eq!(linedefs[0].v2,            20);
        assert_eq!(linedefs[0].flags,      0x0004);
        assert_eq!(linedefs[0].special,        1);
        assert_eq!(linedefs[0].tag,            5);
        assert_eq!(linedefs[0].sidedef_front,  3);
        assert_eq!(linedefs[0].sidedef_back, Some(7));
    }

    #[test]
    fn parse_linedefs_one_sided_has_no_back_sidedef() {
        let data = make_linedef_bytes(0, 1, 0, 0, 0, 0, 0xFFFF);
        let wad = make_wad_with_linedefs(&data);
        let linedefs = wad.parse_linedefs(&wad.lumps()[0]).unwrap();
        assert_eq!(linedefs[0].sidedef_back, None);
    }

    #[test]
    fn parse_linedefs_two_sided_has_back_sidedef() {
        let data = make_linedef_bytes(0, 1, 0x0004, 0, 0, 2, 5);
        let wad = make_wad_with_linedefs(&data);
        let linedefs = wad.parse_linedefs(&wad.lumps()[0]).unwrap();
        assert_eq!(linedefs[0].sidedef_back, Some(5));
    }

    #[test]
    fn parse_linedefs_handles_empty_lump() {
        let wad = make_wad_with_linedefs(&[]);
        let linedefs = wad.parse_linedefs(&wad.lumps()[0]).unwrap();
        assert!(linedefs.is_empty());
    }

    #[test]
    fn parse_linedefs_rejects_non_multiple_of_14() {
        // 13 bytes — not a multiple of 14.
        let wad = make_wad_with_linedefs(&[0u8; 13]);
        assert!(matches!(
            wad.parse_linedefs(&wad.lumps()[0]),
            Err(WadError::Parse(_))
        ));
    }
}
