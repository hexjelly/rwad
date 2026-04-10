use binrw::BinRead;
use std::fs;
use std::io::Cursor;
use std::path::Path;

use super::Wad;
use super::WadError;
use super::header::WadHeader;
use super::kind::WadKind;
use super::lump::WadLump;
use super::map::MapLumps;

/// Number of bytes per directory entry on disk.
const LUMP_ENTRY_SIZE: usize = 16;

impl Wad {
    pub fn load<P: AsRef<Path>>(path: P) -> Result<Self, WadError> {
        Self::from_bytes(fs::read(path)?)
    }

    /// Parses a `Wad` from any owned or convertible byte source.
    ///
    /// Accepts anything that implements `Into<Vec<u8>>`, so callers can pass
    /// a `Vec<u8>` (zero-cost), a `Box<[u8]>`, etc.
    pub fn from_bytes(raw_data: impl Into<Vec<u8>>) -> Result<Self, WadError> {
        let raw_data = raw_data.into();
        let mut cursor = Cursor::new(&raw_data);
        let header = WadHeader::read(&mut cursor)?;
        let kind = WadKind::from_magic(&header.magic);

        // Reject unknown magic immediately — callers should never silently
        // proceed with a file that isn't a WAD.
        if let WadKind::Unknown(magic) = kind {
            return Err(WadError::InvalidMagic(magic));
        }

        // Verify the entire directory fits within the file before seeking.
        let dir_offset = header.directory_offset as usize;
        let dir_required = (header.lump_count as usize)
            .checked_mul(LUMP_ENTRY_SIZE)
            .and_then(|n| n.checked_add(dir_offset))
            .ok_or(WadError::DirectoryOutOfBounds {
                offset: dir_offset,
                required: usize::MAX,
                file_len: raw_data.len(),
            })?;
        if dir_required > raw_data.len() {
            return Err(WadError::DirectoryOutOfBounds {
                offset: dir_offset,
                required: dir_required,
                file_len: raw_data.len(),
            });
        }

        cursor.set_position(header.directory_offset as u64);
        let lumps = (0..header.lump_count)
            .map(|_| WadLump::read(&mut cursor))
            .collect::<Result<Vec<_>, _>>()?;

        Ok(Wad {
            header,
            raw_data,
            kind,
            lumps,
        })
    }

    /// Returns the raw bytes of the loaded WAD file.
    pub fn as_bytes(&self) -> &[u8] {
        &self.raw_data
    }

    /// Returns the WAD's lump directory.
    pub fn lumps(&self) -> &[WadLump] {
        &self.lumps
    }

    /// Returns the raw byte slice for `lump`'s data.
    ///
    /// Marker lumps (`size == 0`) return `Ok(&[])` without validating
    /// `file_pos`, matching the behaviour of the original Doom engine.
    /// Returns [`WadError::LumpOutOfBounds`] if `file_pos + size` exceeds
    /// the length of the loaded file data.
    pub fn lump_data(&self, lump: &WadLump) -> Result<&[u8], WadError> {
        if lump.size == 0 {
            return Ok(&[]);
        }
        let start = lump.file_pos as usize;
        let end = start
            .checked_add(lump.size as usize)
            .filter(|&e| e <= self.raw_data.len())
            .ok_or_else(|| WadError::LumpOutOfBounds {
                name: lump.name_str().to_owned(),
                offset: start,
                size: lump.size as usize,
                file_len: self.raw_data.len(),
            })?;
        Ok(&self.raw_data[start..end])
    }

    /// Returns the last lump whose name matches `name` (case-insensitive),
    /// or `None` if no such lump exists.
    ///
    /// Using the *last* match is intentional: it mirrors the Doom engine's
    /// PWAD override rule, where a later entry shadows an earlier one of the
    /// same name.
    pub fn find_lump(&self, name: &str) -> Option<&WadLump> {
        self.lumps
            .iter()
            .rfind(|l| l.name_str().eq_ignore_ascii_case(name))
    }

    /// Returns the index of the last lump whose name matches `name`
    /// (case-insensitive), or `None` if no such lump exists.
    ///
    /// Useful when you need a positional anchor — e.g. to collect all
    /// lumps in a map group that follow their marker.
    pub fn find_lump_index(&self, name: &str) -> Option<usize> {
        self.lumps
            .iter()
            .rposition(|l| l.name_str().eq_ignore_ascii_case(name))
    }

    /// Returns the slice of lumps that lie between `start` and `end` markers
    /// (exclusive of the markers themselves), or `&[]` if either marker is
    /// absent or `end` does not follow `start`.
    ///
    /// Uses the *first* occurrence of each marker. Namespace markers
    /// (`S_START`/`S_END`, `P_START`/`P_END`, `F_START`/`F_END`) are not
    /// subject to PWAD override — the whole namespace block is replaced, so
    /// the first instance is always the authoritative one.
    pub fn lumps_between(&self, start: &str, end: &str) -> &[WadLump] {
        let start_idx = self
            .lumps
            .iter()
            .position(|l| l.name_str().eq_ignore_ascii_case(start));
        let Some(start_idx) = start_idx else {
            return &[];
        };
        let end_idx = self.lumps[start_idx + 1..]
            .iter()
            .position(|l| l.name_str().eq_ignore_ascii_case(end))
            .map(|rel| start_idx + 1 + rel);
        let Some(end_idx) = end_idx else {
            return &[];
        };
        &self.lumps[start_idx + 1..end_idx]
    }

    /// Returns an iterator over every structurally valid map group in the WAD.
    ///
    /// A map group is any zero-size lump followed immediately by the ten
    /// canonical sub-lumps (`THINGS` through `BLOCKMAP`) with matching names.
    /// Detection is purely structural — no assumptions are made about the
    /// marker's name, so `ExMy`, `MAPxx`, `TITLEMAP`, or any custom name
    /// used by source ports will all be found.
    pub fn all_maps(&self) -> impl Iterator<Item = MapLumps<'_>> {
        self.lumps
            .iter()
            .filter(|l| l.size == 0)
            .filter_map(|l| self.map_lumps(l.name_str()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Builds a minimal WAD with N lumps of the given `(name, payload)` pairs.
    /// Layout: [header 12B][all payloads...][directory N*16B]
    fn make_wad_bytes_multi(lumps: &[(&[u8; 8], &[u8])]) -> Vec<u8> {
        let mut bytes = Vec::new();

        // Placeholder header — will patch dir_offset below.
        bytes.extend_from_slice(b"IWAD");
        bytes.extend_from_slice(&(lumps.len() as u32).to_le_bytes());
        bytes.extend_from_slice(&0u32.to_le_bytes()); // dir_offset placeholder

        // Lump payloads & track their offsets.
        let mut offsets: Vec<u32> = Vec::new();
        for (_, payload) in lumps {
            offsets.push(bytes.len() as u32);
            bytes.extend_from_slice(payload);
        }

        // Patch dir_offset.
        let dir_offset = bytes.len() as u32;
        bytes[8..12].copy_from_slice(&dir_offset.to_le_bytes());

        // Directory entries.
        for ((name, payload), offset) in lumps.iter().zip(&offsets) {
            bytes.extend_from_slice(&offset.to_le_bytes());
            bytes.extend_from_slice(&(payload.len() as u32).to_le_bytes());
            bytes.extend_from_slice(*name);
        }

        bytes
    }

    #[test]
    fn lump_data_returns_correct_bytes() {
        let payload = b"hello wad";
        let wad = Wad::from_bytes(make_wad_bytes_multi(&[(b"TESTLUMP", payload)])).unwrap();
        let data = wad.lump_data(&wad.lumps[0]).unwrap();
        assert_eq!(data, payload);
    }

    #[test]
    fn zero_size_lump_returns_empty_slice() {
        let wad = Wad::from_bytes(make_wad_bytes_multi(&[(b"TESTLUMP", b"ignored")])).unwrap();
        let mut marker = wad.lumps[0].clone();
        marker.size = 0;
        let data = wad.lump_data(&marker).unwrap();
        assert!(data.is_empty());
    }

    #[test]
    fn out_of_bounds_lump_returns_error() {
        let wad = Wad::from_bytes(make_wad_bytes_multi(&[(b"TESTLUMP", b"data")])).unwrap();
        let mut bad = wad.lumps[0].clone();
        bad.file_pos = 0;
        bad.size = wad.as_bytes().len() as u32 + 1; // one byte past EOF
        assert!(matches!(
            wad.lump_data(&bad),
            Err(WadError::LumpOutOfBounds { .. })
        ));
    }

    #[test]
    fn overflow_in_end_calculation_returns_error() {
        let wad = Wad::from_bytes(make_wad_bytes_multi(&[(b"TESTLUMP", b"x")])).unwrap();
        let mut bad = wad.lumps[0].clone();
        bad.file_pos = u32::MAX;
        bad.size = u32::MAX;
        assert!(matches!(
            wad.lump_data(&bad),
            Err(WadError::LumpOutOfBounds { .. })
        ));
    }

    #[test]
    fn find_lump_returns_matching_lump() {
        let bytes = make_wad_bytes_multi(&[(b"PLAYPAL\0", b"pal"), (b"COLORMAP", b"cmap")]);
        let wad = Wad::from_bytes(bytes).unwrap();
        assert_eq!(wad.find_lump("PLAYPAL").unwrap().name_str(), "PLAYPAL");
        assert_eq!(wad.find_lump("COLORMAP").unwrap().name_str(), "COLORMAP");
    }

    #[test]
    fn find_lump_is_case_insensitive() {
        let bytes = make_wad_bytes_multi(&[(b"PLAYPAL\0", b"pal")]);
        let wad = Wad::from_bytes(bytes).unwrap();
        assert!(wad.find_lump("playpal").is_some());
        assert!(wad.find_lump("Playpal").is_some());
    }

    #[test]
    fn find_lump_returns_none_for_missing_name() {
        let bytes = make_wad_bytes_multi(&[(b"PLAYPAL\0", b"pal")]);
        let wad = Wad::from_bytes(bytes).unwrap();
        assert!(wad.find_lump("MISSING\0").is_none());
    }

    #[test]
    fn find_lump_returns_last_occurrence() {
        // Simulates a PWAD overriding a lump — last entry must win.
        let bytes =
            make_wad_bytes_multi(&[(b"PLAYPAL\0", b"original"), (b"PLAYPAL\0", b"override")]);
        let wad = Wad::from_bytes(bytes).unwrap();
        let lump = wad.find_lump("PLAYPAL").unwrap();
        assert_eq!(wad.lump_data(lump).unwrap(), b"override");
    }

    #[test]
    fn find_lump_index_returns_correct_position() {
        let bytes = make_wad_bytes_multi(&[(b"E1M1\0\0\0\0", b""), (b"THINGS\0\0", b"things")]);
        let wad = Wad::from_bytes(bytes).unwrap();
        assert_eq!(wad.find_lump_index("E1M1"), Some(0));
        assert_eq!(wad.find_lump_index("THINGS"), Some(1));
    }

    #[test]
    fn find_lump_index_returns_last_for_duplicates() {
        let bytes = make_wad_bytes_multi(&[
            (b"PLAYPAL\0", b"first"),
            (b"COLORMAP", b"mid"),
            (b"PLAYPAL\0", b"last"),
        ]);
        let wad = Wad::from_bytes(bytes).unwrap();
        assert_eq!(wad.find_lump_index("PLAYPAL"), Some(2));
    }

    // --- load-time validation ---

    fn make_raw_header(magic: &[u8; 4], lump_count: u32, dir_offset: u32) -> Vec<u8> {
        let mut v = magic.to_vec();
        v.extend_from_slice(&lump_count.to_le_bytes());
        v.extend_from_slice(&dir_offset.to_le_bytes());
        v
    }

    #[test]
    fn load_rejects_unknown_magic() {
        // Build a technically-parseable WAD with garbage magic.
        let bytes = make_raw_header(b"XWAD", 0, 12);
        // dir_offset 12 == right after the header, 0 lumps → empty dir — valid otherwise.
        let result = Wad::from_bytes(bytes);
        assert!(matches!(result, Err(WadError::InvalidMagic(_))));
    }

    #[test]
    fn load_rejects_directory_past_eof() {
        // Header says dir is at offset 9999 but file is only 12 bytes.
        let bytes = make_raw_header(b"IWAD", 1, 9999);
        let result = Wad::from_bytes(bytes);
        assert!(matches!(result, Err(WadError::DirectoryOutOfBounds { .. })));
    }

    #[test]
    fn load_rejects_directory_overflow() {
        // lump_count near u32::MAX → dir_count * 16 overflows usize.
        let bytes = make_raw_header(b"IWAD", u32::MAX, 12);
        let result = Wad::from_bytes(bytes);
        assert!(matches!(result, Err(WadError::DirectoryOutOfBounds { .. })));
    }

    #[test]
    fn load_accepts_valid_iwad_and_pwad_magic() {
        let iwad = make_wad_bytes_multi(&[(b"PLAYPAL\0", b"data")]);
        assert!(Wad::from_bytes(iwad).is_ok());

        let mut pwad = make_wad_bytes_multi(&[(b"PLAYPAL\0", b"data")]);
        pwad[0..4].copy_from_slice(b"PWAD");
        assert!(Wad::from_bytes(pwad).is_ok());
    }

    // --- lumps_between ---

    #[test]
    fn lumps_between_returns_lumps_inside_markers() {
        let bytes = make_wad_bytes_multi(&[
            (b"S_START\0", b"" as &[u8]),
            (b"SPRITE1\0", b"s1"),
            (b"SPRITE2\0", b"s2"),
            (b"S_END\0\0\0", b""),
        ]);
        let wad = Wad::from_bytes(bytes).unwrap();
        let lumps = wad.lumps_between("S_START", "S_END");
        assert_eq!(lumps.len(), 2);
        assert_eq!(lumps[0].name_str(), "SPRITE1");
        assert_eq!(lumps[1].name_str(), "SPRITE2");
    }

    #[test]
    fn lumps_between_returns_empty_when_start_missing() {
        let bytes = make_wad_bytes_multi(&[(b"SPRITE1\0", b"s1"), (b"S_END\0\0\0", b"")]);
        let wad = Wad::from_bytes(bytes).unwrap();
        assert!(wad.lumps_between("S_START", "S_END").is_empty());
    }

    #[test]
    fn lumps_between_returns_empty_when_end_missing() {
        let bytes = make_wad_bytes_multi(&[(b"S_START\0", b""), (b"SPRITE1\0", b"s1")]);
        let wad = Wad::from_bytes(bytes).unwrap();
        assert!(wad.lumps_between("S_START", "S_END").is_empty());
    }

    #[test]
    fn lumps_between_returns_empty_for_empty_namespace() {
        let bytes = make_wad_bytes_multi(&[(b"S_START\0", b"" as &[u8]), (b"S_END\0\0\0", b"")]);
        let wad = Wad::from_bytes(bytes).unwrap();
        assert!(wad.lumps_between("S_START", "S_END").is_empty());
    }

    #[test]
    fn lumps_between_is_case_insensitive() {
        let bytes = make_wad_bytes_multi(&[
            (b"S_START\0", b"" as &[u8]),
            (b"SPRITE1\0", b"s1"),
            (b"S_END\0\0\0", b""),
        ]);
        let wad = Wad::from_bytes(bytes).unwrap();
        assert_eq!(wad.lumps_between("s_start", "s_end").len(), 1);
    }

    #[test]
    fn lumps_between_excludes_markers_themselves() {
        let bytes = make_wad_bytes_multi(&[
            (b"F_START\0", b"" as &[u8]),
            (b"FLAT1\0\0\0", b"fl"),
            (b"F_END\0\0\0", b""),
        ]);
        let wad = Wad::from_bytes(bytes).unwrap();
        let lumps = wad.lumps_between("F_START", "F_END");
        assert!(lumps.iter().all(|l| l.name_str() != "F_START"));
        assert!(lumps.iter().all(|l| l.name_str() != "F_END"));
    }

    // --- all_maps ---

    fn make_full_map_wad(marker: &[u8; 8]) -> Vec<u8> {
        make_wad_bytes_multi(&[
            (marker, b"" as &[u8]),
            (b"THINGS\0\0", b"th"),
            (b"LINEDEFS", b"li"),
            (b"SIDEDEFS", b"si"),
            (b"VERTEXES", b"ve"),
            (b"SEGS\0\0\0\0", b"sg"),
            (b"SSECTORS", b"ss"),
            (b"NODES\0\0\0", b"no"),
            (b"SECTORS\0", b"se"),
            (b"REJECT\0\0", b"re"),
            (b"BLOCKMAP", b"bl"),
        ])
    }

    #[test]
    fn all_maps_finds_single_map() {
        let wad = Wad::from_bytes(make_full_map_wad(b"E1M1\0\0\0\0")).unwrap();
        let maps: Vec<_> = wad.all_maps().collect();
        assert_eq!(maps.len(), 1);
        assert_eq!(maps[0].marker.name_str(), "E1M1");
    }

    #[test]
    fn all_maps_finds_multiple_maps() {
        let bytes = make_wad_bytes_multi(&[
            (b"E1M1\0\0\0\0", b"" as &[u8]),
            (b"THINGS\0\0", b"th"),
            (b"LINEDEFS", b"li"),
            (b"SIDEDEFS", b"si"),
            (b"VERTEXES", b"ve"),
            (b"SEGS\0\0\0\0", b"sg"),
            (b"SSECTORS", b"ss"),
            (b"NODES\0\0\0", b"no"),
            (b"SECTORS\0", b"se"),
            (b"REJECT\0\0", b"re"),
            (b"BLOCKMAP", b"bl"),
            (b"E1M2\0\0\0\0", b""),
            (b"THINGS\0\0", b"th"),
            (b"LINEDEFS", b"li"),
            (b"SIDEDEFS", b"si"),
            (b"VERTEXES", b"ve"),
            (b"SEGS\0\0\0\0", b"sg"),
            (b"SSECTORS", b"ss"),
            (b"NODES\0\0\0", b"no"),
            (b"SECTORS\0", b"se"),
            (b"REJECT\0\0", b"re"),
            (b"BLOCKMAP", b"bl"),
        ]);
        let wad = Wad::from_bytes(bytes).unwrap();
        let maps: Vec<_> = wad.all_maps().collect();
        assert_eq!(maps.len(), 2);
        assert_eq!(maps[0].marker.name_str(), "E1M1");
        assert_eq!(maps[1].marker.name_str(), "E1M2");
    }

    #[test]
    fn all_maps_skips_non_map_zero_size_lumps() {
        // S_START is zero-size but is not followed by map sub-lumps.
        let bytes = make_wad_bytes_multi(&[
            (b"S_START\0", b"" as &[u8]),
            (b"SPRITE1\0", b"sp"),
            (b"S_END\0\0\0", b""),
        ]);
        let wad = Wad::from_bytes(bytes).unwrap();
        assert_eq!(wad.all_maps().count(), 0);
    }

    #[test]
    fn all_maps_returns_empty_for_wad_with_no_maps() {
        let bytes = make_wad_bytes_multi(&[(b"PLAYPAL\0", b"pal")]);
        let wad = Wad::from_bytes(bytes).unwrap();
        assert_eq!(wad.all_maps().count(), 0);
    }
}
