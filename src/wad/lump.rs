use binrw::binread;

/// A single entry in the WAD directory.
///
/// Each entry is 16 bytes on disk (little-endian):
/// - 4 bytes: offset to lump data from start of file
/// - 4 bytes: size of lump data in bytes
/// - 8 bytes: null-padded ASCII name
#[binread]
#[derive(Debug, Clone)]
#[br(little)]
pub struct WadLump {
    pub file_pos: u32,
    pub size: u32,
    pub name: [u8; 8],
}

impl WadLump {
    /// Returns the lump name as a `&str`, trimmed at the first null byte.
    ///
    /// Returns `"<invalid>"` if the name bytes are not valid UTF-8, which
    /// should never happen in a well-formed WAD but is handled defensively.
    pub fn name_str(&self) -> &str {
        let end = self.name.iter().position(|&b| b == 0).unwrap_or(8);
        std::str::from_utf8(&self.name[..end]).unwrap_or("<invalid>")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use binrw::BinRead;
    use std::io::Cursor;

    fn make_lump(file_pos: u32, size: u32, name: &[u8; 8]) -> Vec<u8> {
        let mut bytes = file_pos.to_le_bytes().to_vec();
        bytes.extend_from_slice(&size.to_le_bytes());
        bytes.extend_from_slice(name);
        bytes
    }

    #[test]
    fn parses_lump_entry() {
        let bytes = make_lump(4096, 10240, b"PLAYPAL\0");
        let mut cursor = Cursor::new(bytes.as_slice());
        let lump = WadLump::read(&mut cursor).unwrap();
        assert_eq!(lump.file_pos, 4096);
        assert_eq!(lump.size, 10240);
        assert_eq!(lump.name_str(), "PLAYPAL");
    }

    #[test]
    fn name_str_trims_null_padding() {
        let bytes = make_lump(0, 0, b"E1M1\0\0\0\0");
        let mut cursor = Cursor::new(bytes.as_slice());
        let lump = WadLump::read(&mut cursor).unwrap();
        assert_eq!(lump.name_str(), "E1M1");
    }

    #[test]
    fn name_str_handles_full_8_char_name() {
        let bytes = make_lump(0, 0, b"STBAR000");
        let mut cursor = Cursor::new(bytes.as_slice());
        let lump = WadLump::read(&mut cursor).unwrap();
        assert_eq!(lump.name_str(), "STBAR000");
    }
}
