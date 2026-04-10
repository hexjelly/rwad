use binrw::{BinRead, binrw};
use std::io::Cursor;

use super::WadError;
use super::WadLump;
use super::Wad;

/// A single entry from a Doom (vanilla/Doom 2) `THINGS` lump.
///
/// Each thing is exactly 10 bytes on disk, little-endian:
/// - 2 bytes: X position (signed)
/// - 2 bytes: Y position (signed)
/// - 2 bytes: angle in degrees (0 = east, 90 = north)
/// - 2 bytes: DoomEd type number
/// - 2 bytes: spawn flags
#[binrw]
#[derive(Debug, Clone, PartialEq, Eq)]
#[brw(little)]
pub struct Thing {
    pub x:     i16,
    pub y:     i16,
    pub angle: u16,
    pub kind:  u16,
    pub flags: u16,
}

/// The size of a single `Thing` record on disk.
const THING_SIZE: usize = 10;

impl Wad {
    /// Parses the `THINGS` lump of the given map and returns a `Vec<Thing>`.
    ///
    /// Returns [`WadError::LumpOutOfBounds`] if the lump data can't be read,
    /// or [`WadError::Parse`] if the bytes are malformed (e.g. not a multiple
    /// of 10 bytes).
    pub fn parse_things(&self, lump: &WadLump) -> Result<Vec<Thing>, WadError> {
        let data = self.lump_data(lump)?;
        if data.len() % THING_SIZE != 0 {
            return Err(binrw::Error::AssertFail {
                pos: data.len() as u64,
                message: format!(
                    "THINGS lump size {} is not a multiple of {} bytes",
                    data.len(),
                    THING_SIZE
                ),
            }
            .into());
        }
        let count = data.len() / THING_SIZE;
        let mut cursor = Cursor::new(data);
        (0..count)
            .map(|_| Thing::read(&mut cursor).map_err(WadError::from))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wad::Wad;

    fn make_thing_bytes(x: i16, y: i16, angle: u16, kind: u16, flags: u16) -> [u8; 10] {
        let mut b = [0u8; 10];
        b[0..2].copy_from_slice(&x.to_le_bytes());
        b[2..4].copy_from_slice(&y.to_le_bytes());
        b[4..6].copy_from_slice(&angle.to_le_bytes());
        b[6..8].copy_from_slice(&kind.to_le_bytes());
        b[8..10].copy_from_slice(&flags.to_le_bytes());
        b
    }

    fn make_wad_with_things(things_data: &[u8]) -> Wad {
        // Build a minimal WAD: header + payload + directory entry.
        let lump_offset: u32 = 12;
        let lump_size: u32 = things_data.len() as u32;
        let dir_offset: u32 = lump_offset + lump_size;

        let mut bytes = Vec::new();
        bytes.extend_from_slice(b"IWAD");
        bytes.extend_from_slice(&1u32.to_le_bytes());
        bytes.extend_from_slice(&dir_offset.to_le_bytes());
        bytes.extend_from_slice(things_data);
        bytes.extend_from_slice(&lump_offset.to_le_bytes());
        bytes.extend_from_slice(&lump_size.to_le_bytes());
        bytes.extend_from_slice(b"THINGS\0\0");

        Wad::from_bytes(bytes).unwrap()
    }

    #[test]
    fn parse_things_returns_correct_count() {
        let thing = make_thing_bytes(0, 0, 0, 1, 7);
        let data: Vec<u8> = thing.iter().chain(thing.iter()).copied().collect();
        let wad = make_wad_with_things(&data);
        let things = wad.parse_things(&wad.lumps()[0]).unwrap();
        assert_eq!(things.len(), 2);
    }

    #[test]
    fn parse_things_decodes_fields_correctly() {
        let data = make_thing_bytes(100, -200, 90, 3004, 7);
        let wad = make_wad_with_things(&data);
        let things = wad.parse_things(&wad.lumps()[0]).unwrap();
        assert_eq!(things[0].x,     100);
        assert_eq!(things[0].y,    -200);
        assert_eq!(things[0].angle,  90);
        assert_eq!(things[0].kind, 3004);
        assert_eq!(things[0].flags,   7);
    }

    #[test]
    fn parse_things_handles_empty_lump() {
        let wad = make_wad_with_things(&[]);
        let things = wad.parse_things(&wad.lumps()[0]).unwrap();
        assert!(things.is_empty());
    }

    #[test]
    fn parse_things_rejects_non_multiple_of_10() {
        // 13 bytes — not a multiple of 10.
        let wad = make_wad_with_things(&[0u8; 13]);
        assert!(matches!(wad.parse_things(&wad.lumps()[0]), Err(WadError::Parse(_))));
    }

    #[test]
    fn parse_things_handles_negative_coordinates() {
        let data = make_thing_bytes(i16::MIN, i16::MAX, 270, 1, 0);
        let wad = make_wad_with_things(&data);
        let things = wad.parse_things(&wad.lumps()[0]).unwrap();
        assert_eq!(things[0].x, i16::MIN);
        assert_eq!(things[0].y, i16::MAX);
    }
}
