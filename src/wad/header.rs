use binrw::binread;

#[binread]
#[derive(Debug)]
#[br(little)]
pub struct WadHeader {
    pub magic: [u8; 4],
    pub lump_count: u32,
    pub directory_offset: u32,
}

#[cfg(test)]
mod tests {
    use super::*;
    use binrw::BinRead;
    use std::io::Cursor;

    /// Minimal valid WAD header bytes (12 bytes).
    fn make_header(magic: &[u8; 4], lump_count: u32, directory_offset: u32) -> Vec<u8> {
        let mut bytes = magic.to_vec();
        bytes.extend_from_slice(&lump_count.to_le_bytes());
        bytes.extend_from_slice(&directory_offset.to_le_bytes());
        bytes
    }

    #[test]
    fn parses_iwad_header() {
        let bytes = make_header(b"IWAD", 1234, 12);
        let mut cursor = Cursor::new(bytes.as_slice());
        let header = WadHeader::read(&mut cursor).unwrap();
        assert_eq!(&header.magic, b"IWAD");
        assert_eq!(header.lump_count, 1234);
        assert_eq!(header.directory_offset, 12);
    }

    #[test]
    fn parses_pwad_header() {
        let bytes = make_header(b"PWAD", 5, 12);
        let mut cursor = Cursor::new(bytes.as_slice());
        let header = WadHeader::read(&mut cursor).unwrap();
        assert_eq!(&header.magic, b"PWAD");
    }

    #[test]
    fn fails_on_truncated_header() {
        // Only 6 bytes — not enough for a full 12-byte header.
        let bytes = &b"IWAD\x01"[..];
        let mut cursor = Cursor::new(bytes);
        assert!(WadHeader::read(&mut cursor).is_err());
    }
}
