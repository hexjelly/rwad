use super::Wad;
use super::WadError;
use super::WadLump;

/// The `PNAMES` lump: an ordered list of patch lump names.
///
/// Each entry is a null-padded, uppercase ASCII name of up to 8 characters
/// that identifies a lump in the WAD containing a Doom picture (patch).
/// The index of a name in this list is the `pname_index` field used inside
/// `TEXTURE1`/`TEXTURE2` patch descriptors.
///
/// On disk:
/// ```text
/// offset  field   type         description
///  0      count   u32          number of entries
///  4…     names   [u8;8]×N    null-padded 8-byte names
/// ```
#[derive(Debug, Clone)]
pub struct Pnames(Vec<[u8; 8]>);

impl Pnames {
    /// Number of patch names in this list.
    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// Returns `true` when the list contains no entries.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Returns the raw 8-byte name at `index`, or `None` if out of range.
    pub fn get(&self, index: usize) -> Option<&[u8; 8]> {
        self.0.get(index)
    }

    /// Returns the null-trimmed ASCII name at `index`, or `None` if out of range.
    pub fn name_str(&self, index: usize) -> Option<&str> {
        let raw = self.0.get(index)?;
        Some(trim_name(raw))
    }

    /// Iterates over all raw 8-byte name entries.
    pub fn iter(&self) -> impl Iterator<Item = &[u8; 8]> {
        self.0.iter()
    }
}

/// Trims trailing null bytes and interprets as UTF-8 (all valid PNAMES are ASCII).
pub(crate) fn trim_name(raw: &[u8; 8]) -> &str {
    let end = raw.iter().position(|&b| b == 0).unwrap_or(8);
    std::str::from_utf8(&raw[..end]).unwrap_or("-")
}

impl Wad {
    /// Parses the `PNAMES` lump and returns a [`Pnames`].
    ///
    /// Returns [`WadError::LumpOutOfBounds`] if the lump data can't be read,
    /// or [`WadError::Parse`] if the lump is too short for the declared entry count.
    pub fn parse_pnames(&self, lump: &WadLump) -> Result<Pnames, WadError> {
        let data = self.lump_data(lump)?;

        if data.len() < 4 {
            return Err(binrw::Error::AssertFail {
                pos: 0,
                message: format!(
                    "PNAMES lump is only {} bytes; need at least 4 for the count",
                    data.len()
                ),
            }
            .into());
        }

        let count = u32::from_le_bytes([data[0], data[1], data[2], data[3]]) as usize;
        let required = 4 + count * 8;
        if data.len() < required {
            return Err(binrw::Error::AssertFail {
                pos: 4,
                message: format!(
                    "PNAMES lump is {} bytes but count={count} requires at least {required} bytes",
                    data.len(),
                ),
            }
            .into());
        }

        let names = (0..count)
            .map(|i| {
                let offset = 4 + i * 8;
                let mut name = [0u8; 8];
                name.copy_from_slice(&data[offset..offset + 8]);
                name
            })
            .collect();

        Ok(Pnames(names))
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

    fn pnames_lump_name() -> [u8; 8] {
        let mut n = [0u8; 8];
        n[..6].copy_from_slice(b"PNAMES");
        n
    }

    fn make_pnames_lump(names: &[&[u8; 8]]) -> Vec<u8> {
        let mut data = Vec::new();
        data.extend_from_slice(&(names.len() as u32).to_le_bytes());
        for name in names {
            data.extend_from_slice(*name);
        }
        data
    }

    #[test]
    fn empty_pnames() {
        let name = pnames_lump_name();
        let data = make_pnames_lump(&[]);
        let wad = make_wad_with_lump(&name, &data);
        let pnames = wad.parse_pnames(&wad.lumps()[0]).expect("parse failed");
        assert!(pnames.is_empty());
        assert_eq!(pnames.len(), 0);
    }

    #[test]
    fn roundtrip_two_names() {
        let name = pnames_lump_name();
        let patch_a: [u8; 8] = *b"WALL01\0\0";
        let patch_b: [u8; 8] = *b"WALL02\0\0";
        let data = make_pnames_lump(&[&patch_a, &patch_b]);
        let wad = make_wad_with_lump(&name, &data);
        let pnames = wad.parse_pnames(&wad.lumps()[0]).expect("parse failed");

        assert_eq!(pnames.len(), 2);
        assert_eq!(pnames.get(0), Some(&patch_a));
        assert_eq!(pnames.get(1), Some(&patch_b));
        assert_eq!(pnames.get(2), None);
        assert_eq!(pnames.name_str(0), Some("WALL01"));
        assert_eq!(pnames.name_str(1), Some("WALL02"));
        assert_eq!(pnames.name_str(2), None);
    }

    #[test]
    fn full_8_char_name_no_null() {
        let name = pnames_lump_name();
        let patch: [u8; 8] = *b"WALL0123";
        let data = make_pnames_lump(&[&patch]);
        let wad = make_wad_with_lump(&name, &data);
        let pnames = wad.parse_pnames(&wad.lumps()[0]).expect("parse failed");
        assert_eq!(pnames.name_str(0), Some("WALL0123"));
    }

    #[test]
    fn rejects_truncated_lump() {
        let name = pnames_lump_name();
        // Claims 2 entries but only provides 1 complete one (4 + 8 = 12 bytes, need 20)
        let mut data = Vec::new();
        data.extend_from_slice(&2u32.to_le_bytes());
        data.extend_from_slice(b"WALL01\0\0");
        let wad = make_wad_with_lump(&name, &data);
        assert!(wad.parse_pnames(&wad.lumps()[0]).is_err());
    }
}
