use binrw::{BinRead, binrw};
use std::io::Cursor;

use super::Wad;
use super::WadError;
use super::WadLump;

/// A single entry from a Doom (vanilla/Doom 2) `VERTEXES` lump.
///
/// Each vertex is exactly 4 bytes on disk, little-endian:
/// - 2 bytes: X position (signed, in map units)
/// - 2 bytes: Y position (signed, in map units)
#[binrw]
#[derive(Debug, Clone, PartialEq, Eq)]
#[brw(little)]
pub struct Vertex {
    pub x: i16,
    pub y: i16,
}

/// The size of a single `Vertex` record on disk.
const VERTEX_SIZE: usize = 4;

impl Wad {
    /// Parses the `VERTEXES` lump and returns a `Vec<Vertex>`.
    ///
    /// Returns [`WadError::LumpOutOfBounds`] if the lump data can't be read,
    /// or [`WadError::Parse`] if the bytes are malformed (e.g. not a multiple
    /// of 4 bytes).
    pub fn parse_vertexes(&self, lump: &WadLump) -> Result<Vec<Vertex>, WadError> {
        let data = self.lump_data(lump)?;
        if data.len() % VERTEX_SIZE != 0 {
            return Err(binrw::Error::AssertFail {
                pos: data.len() as u64,
                message: format!(
                    "VERTEXES lump size {} is not a multiple of {} bytes",
                    data.len(),
                    VERTEX_SIZE
                ),
            }
            .into());
        }
        let count = data.len() / VERTEX_SIZE;
        let mut cursor = Cursor::new(data);
        (0..count)
            .map(|_| Vertex::read(&mut cursor).map_err(WadError::from))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wad::Wad;

    fn make_vertex_bytes(x: i16, y: i16) -> [u8; 4] {
        let mut b = [0u8; 4];
        b[0..2].copy_from_slice(&x.to_le_bytes());
        b[2..4].copy_from_slice(&y.to_le_bytes());
        b
    }

    fn make_wad_with_vertexes(vertex_data: &[u8]) -> Wad {
        let lump_offset: u32 = 12;
        let lump_size: u32 = vertex_data.len() as u32;
        let dir_offset: u32 = lump_offset + lump_size;

        let mut bytes = Vec::new();
        bytes.extend_from_slice(b"IWAD");
        bytes.extend_from_slice(&1u32.to_le_bytes());
        bytes.extend_from_slice(&dir_offset.to_le_bytes());
        bytes.extend_from_slice(vertex_data);
        bytes.extend_from_slice(&lump_offset.to_le_bytes());
        bytes.extend_from_slice(&lump_size.to_le_bytes());
        bytes.extend_from_slice(b"VERTEXES");

        Wad::from_bytes(bytes).unwrap()
    }

    #[test]
    fn parse_vertexes_returns_correct_count() {
        let v = make_vertex_bytes(0, 0);
        let data: Vec<u8> = v.iter().chain(v.iter()).chain(v.iter()).copied().collect();
        let wad = make_wad_with_vertexes(&data);
        let vertexes = wad.parse_vertexes(&wad.lumps()[0]).unwrap();
        assert_eq!(vertexes.len(), 3);
    }

    #[test]
    fn parse_vertexes_decodes_fields_correctly() {
        let data = make_vertex_bytes(-512, 1024);
        let wad = make_wad_with_vertexes(&data);
        let vertexes = wad.parse_vertexes(&wad.lumps()[0]).unwrap();
        assert_eq!(vertexes[0].x, -512);
        assert_eq!(vertexes[0].y, 1024);
    }

    #[test]
    fn parse_vertexes_handles_extreme_coordinates() {
        let data = make_vertex_bytes(i16::MIN, i16::MAX);
        let wad = make_wad_with_vertexes(&data);
        let vertexes = wad.parse_vertexes(&wad.lumps()[0]).unwrap();
        assert_eq!(vertexes[0].x, i16::MIN);
        assert_eq!(vertexes[0].y, i16::MAX);
    }

    #[test]
    fn parse_vertexes_handles_empty_lump() {
        let wad = make_wad_with_vertexes(&[]);
        let vertexes = wad.parse_vertexes(&wad.lumps()[0]).unwrap();
        assert!(vertexes.is_empty());
    }

    #[test]
    fn parse_vertexes_rejects_non_multiple_of_4() {
        // 6 bytes — not a multiple of 4.
        let wad = make_wad_with_vertexes(&[0u8; 6]);
        assert!(matches!(
            wad.parse_vertexes(&wad.lumps()[0]),
            Err(WadError::Parse(_))
        ));
    }
}
