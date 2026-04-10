use binrw::{BinRead, binrw};
use std::io::Cursor;

use super::Wad;
use super::WadError;
use super::WadLump;

/// A single entry from a Doom (vanilla/Doom 2) `SIDEDEFS` lump.
///
/// Each sidedef is exactly 30 bytes on disk, little-endian:
/// - 2 bytes: X texture offset (signed)
/// - 2 bytes: Y texture offset (signed)
/// - 8 bytes: upper texture name (null-padded; `"-"` = no texture)
/// - 8 bytes: lower texture name (null-padded; `"-"` = no texture)
/// - 8 bytes: middle texture name (null-padded; `"-"` = no texture)
/// - 2 bytes: sector index this sidedef faces
#[binrw]
#[derive(Debug, Clone, PartialEq, Eq)]
#[brw(little)]
pub struct SideDef {
    pub x_offset: i16,
    pub y_offset: i16,
    pub upper_tex: [u8; 8],
    pub lower_tex: [u8; 8],
    pub mid_tex: [u8; 8],
    pub sector: u16,
}

impl SideDef {
    /// Returns the upper texture name, trimmed of null padding.
    pub fn upper_tex_str(&self) -> &str {
        tex_name_str(&self.upper_tex)
    }

    /// Returns the lower texture name, trimmed of null padding.
    pub fn lower_tex_str(&self) -> &str {
        tex_name_str(&self.lower_tex)
    }

    /// Returns the middle texture name, trimmed of null padding.
    pub fn mid_tex_str(&self) -> &str {
        tex_name_str(&self.mid_tex)
    }
}

/// Trims trailing null bytes and converts a texture-name byte array to `&str`.
/// Doom texture names are always valid ASCII, so this will not fail in practice.
fn tex_name_str(name: &[u8; 8]) -> &str {
    let trimmed = match name.iter().position(|&b| b == 0) {
        Some(pos) => &name[..pos],
        None => name.as_slice(),
    };
    std::str::from_utf8(trimmed).unwrap_or("-")
}

/// The size of a single `SideDef` record on disk.
const SIDEDEF_SIZE: usize = 30;

impl Wad {
    /// Parses the `SIDEDEFS` lump and returns a `Vec<SideDef>`.
    ///
    /// Returns [`WadError::LumpOutOfBounds`] if the lump data can't be read,
    /// or [`WadError::Parse`] if the bytes are malformed (e.g. not a multiple
    /// of 30 bytes).
    pub fn parse_sidedefs(&self, lump: &WadLump) -> Result<Vec<SideDef>, WadError> {
        let data = self.lump_data(lump)?;
        if data.len() % SIDEDEF_SIZE != 0 {
            return Err(binrw::Error::AssertFail {
                pos: data.len() as u64,
                message: format!(
                    "SIDEDEFS lump size {} is not a multiple of {} bytes",
                    data.len(),
                    SIDEDEF_SIZE
                ),
            }
            .into());
        }
        let count = data.len() / SIDEDEF_SIZE;
        let mut cursor = Cursor::new(data);
        (0..count)
            .map(|_| SideDef::read(&mut cursor).map_err(WadError::from))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wad::Wad;

    fn make_sidedef_bytes(
        x_offset: i16,
        y_offset: i16,
        upper_tex: &[u8; 8],
        lower_tex: &[u8; 8],
        mid_tex: &[u8; 8],
        sector: u16,
    ) -> [u8; 30] {
        let mut b = [0u8; 30];
        b[0..2].copy_from_slice(&x_offset.to_le_bytes());
        b[2..4].copy_from_slice(&y_offset.to_le_bytes());
        b[4..12].copy_from_slice(upper_tex);
        b[12..20].copy_from_slice(lower_tex);
        b[20..28].copy_from_slice(mid_tex);
        b[28..30].copy_from_slice(&sector.to_le_bytes());
        b
    }

    fn make_wad_with_sidedefs(sidedef_data: &[u8]) -> Wad {
        let lump_offset: u32 = 12;
        let lump_size: u32 = sidedef_data.len() as u32;
        let dir_offset: u32 = lump_offset + lump_size;

        let mut bytes = Vec::new();
        bytes.extend_from_slice(b"IWAD");
        bytes.extend_from_slice(&1u32.to_le_bytes());
        bytes.extend_from_slice(&dir_offset.to_le_bytes());
        bytes.extend_from_slice(sidedef_data);
        bytes.extend_from_slice(&lump_offset.to_le_bytes());
        bytes.extend_from_slice(&lump_size.to_le_bytes());
        bytes.extend_from_slice(b"SIDEDEFS");

        Wad::from_bytes(bytes).unwrap()
    }

    const EMPTY_TEX: [u8; 8] = *b"-\0\0\0\0\0\0\0";
    const STONE_TEX: [u8; 8] = *b"STONE\0\0\0";

    #[test]
    fn parse_sidedefs_returns_correct_count() {
        let sd = make_sidedef_bytes(0, 0, &EMPTY_TEX, &EMPTY_TEX, &STONE_TEX, 0);
        let data: Vec<u8> = sd.iter().chain(sd.iter()).copied().collect();
        let wad = make_wad_with_sidedefs(&data);
        let sidedefs = wad.parse_sidedefs(&wad.lumps()[0]).unwrap();
        assert_eq!(sidedefs.len(), 2);
    }

    #[test]
    fn parse_sidedefs_decodes_fields_correctly() {
        let data = make_sidedef_bytes(-8, 16, &EMPTY_TEX, &EMPTY_TEX, &STONE_TEX, 3);
        let wad = make_wad_with_sidedefs(&data);
        let sidedefs = wad.parse_sidedefs(&wad.lumps()[0]).unwrap();
        assert_eq!(sidedefs[0].x_offset, -8);
        assert_eq!(sidedefs[0].y_offset, 16);
        assert_eq!(sidedefs[0].upper_tex, EMPTY_TEX);
        assert_eq!(sidedefs[0].lower_tex, EMPTY_TEX);
        assert_eq!(sidedefs[0].mid_tex, STONE_TEX);
        assert_eq!(sidedefs[0].sector, 3);
    }

    #[test]
    fn parse_sidedefs_tex_name_str_trims_nulls() {
        let data = make_sidedef_bytes(0, 0, &EMPTY_TEX, &EMPTY_TEX, &STONE_TEX, 0);
        let wad = make_wad_with_sidedefs(&data);
        let sidedefs = wad.parse_sidedefs(&wad.lumps()[0]).unwrap();
        assert_eq!(sidedefs[0].upper_tex_str(), "-");
        assert_eq!(sidedefs[0].lower_tex_str(), "-");
        assert_eq!(sidedefs[0].mid_tex_str(), "STONE");
    }

    #[test]
    fn parse_sidedefs_handles_full_8_char_texture_name() {
        // Texture names can be up to 8 chars with no null terminator.
        let tex: [u8; 8] = *b"FLOOR4_8";
        let data = make_sidedef_bytes(0, 0, &tex, &tex, &tex, 0);
        let wad = make_wad_with_sidedefs(&data);
        let sidedefs = wad.parse_sidedefs(&wad.lumps()[0]).unwrap();
        assert_eq!(sidedefs[0].mid_tex_str(), "FLOOR4_8");
    }

    #[test]
    fn parse_sidedefs_handles_empty_lump() {
        let wad = make_wad_with_sidedefs(&[]);
        let sidedefs = wad.parse_sidedefs(&wad.lumps()[0]).unwrap();
        assert!(sidedefs.is_empty());
    }

    #[test]
    fn parse_sidedefs_rejects_non_multiple_of_30() {
        // 29 bytes — not a multiple of 30.
        let wad = make_wad_with_sidedefs(&[0u8; 29]);
        assert!(matches!(
            wad.parse_sidedefs(&wad.lumps()[0]),
            Err(WadError::Parse(_))
        ));
    }
}
