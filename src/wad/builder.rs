use super::Wad;
use super::WadKind;

/// An owned lump entry held by a [`WadBuilder`].
#[derive(Debug, Clone)]
struct BuildLump {
    /// Null-padded, uppercase ASCII name (up to 8 bytes).
    name: [u8; 8],
    /// Raw lump data.  Empty for marker lumps.
    data: Vec<u8>,
}

/// Converts a lump name string to the 8-byte null-padded representation used
/// on disk.  Names longer than 8 bytes are silently truncated; names shorter
/// than 8 bytes are zero-padded.  The Doom specification uses ASCII uppercase,
/// but case conversion is left to the caller.
fn pad_name(name: &str) -> [u8; 8] {
    let mut padded = [0u8; 8];
    let bytes = name.as_bytes();
    let len = bytes.len().min(8);
    padded[..len].copy_from_slice(&bytes[..len]);
    padded
}

/// A mutable in-memory WAD assembler.
///
/// Lumps can be added, replaced, and removed freely before calling
/// [`build`](WadBuilder::build) to produce a canonical, valid byte stream.
///
/// The canonical layout produced by `build` is:
/// - 12-byte header (magic, lump count, directory offset)
/// - All lump data packed contiguously, in lump order, starting at byte 12
/// - WAD directory at the end, one 16-byte entry per lump
///
/// This is the same layout used by most WAD-building tools and is a valid
/// representation of any correctly formed WAD.
#[derive(Debug, Clone)]
pub struct WadBuilder {
    kind: WadKind,
    lumps: Vec<BuildLump>,
}

impl WadBuilder {
    /// Creates an empty builder that will produce a WAD of the given kind.
    pub fn new(kind: WadKind) -> Self {
        WadBuilder {
            kind,
            lumps: Vec::new(),
        }
    }

    /// Appends a lump with the given name and data.
    ///
    /// The name is null-padded to 8 bytes. Names longer than 8 bytes are
    /// truncated. The returned `&mut Self` allows method chaining.
    pub fn add_lump(&mut self, name: &str, data: Vec<u8>) -> &mut Self {
        self.lumps.push(BuildLump {
            name: pad_name(name),
            data,
        });
        self
    }

    /// Appends a zero-size marker lump (e.g. `E1M1`, `P_START`).
    pub fn add_marker(&mut self, name: &str) -> &mut Self {
        self.add_lump(name, Vec::new())
    }

    /// Replaces the data of the **last** lump whose name matches `name`
    /// (case-insensitive), following PWAD override semantics.
    ///
    /// Returns `true` if a matching lump was found and replaced, `false` if
    /// no lump with that name exists (nothing is changed).
    pub fn replace_lump(&mut self, name: &str, data: Vec<u8>) -> bool {
        let needle = pad_name(name);
        if let Some(lump) = self
            .lumps
            .iter_mut()
            .rfind(|l| l.name.eq_ignore_ascii_case(&needle))
        {
            lump.data = data;
            true
        } else {
            false
        }
    }

    /// Removes the **last** lump whose name matches `name` (case-insensitive).
    ///
    /// Returns `true` if a lump was removed, `false` if none was found.
    pub fn remove_lump(&mut self, name: &str) -> bool {
        let needle = pad_name(name);
        if let Some(pos) = self
            .lumps
            .iter()
            .rposition(|l| l.name.eq_ignore_ascii_case(&needle))
        {
            self.lumps.remove(pos);
            true
        } else {
            false
        }
    }

    /// Returns the number of lumps currently in the builder.
    pub fn lump_count(&self) -> usize {
        self.lumps.len()
    }

    /// Serialises all lumps into a canonical WAD byte stream.
    ///
    /// Layout:
    /// ```text
    /// bytes   field
    ///  0- 3   magic (IWAD / PWAD / custom)
    ///  4- 7   lump count   (u32 little-endian)
    ///  8-11   directory offset (u32 little-endian)
    /// 12-…    lump data, packed contiguously
    ///  …-end  directory (16 bytes × lump count)
    /// ```
    pub fn build(&self) -> Vec<u8> {
        let lump_count = self.lumps.len();

        // Pre-compute each lump's file position and total data size.
        let mut positions: Vec<u32> = Vec::with_capacity(lump_count);
        let mut current_pos: u32 = 12; // right after the header
        for lump in &self.lumps {
            positions.push(current_pos);
            current_pos += lump.data.len() as u32;
        }
        let directory_offset = current_pos;

        let total = 12 + self.lumps.iter().map(|l| l.data.len()).sum::<usize>() + lump_count * 16;
        let mut out = Vec::with_capacity(total);

        // Header
        out.extend_from_slice(&self.kind.magic());
        out.extend_from_slice(&(lump_count as u32).to_le_bytes());
        out.extend_from_slice(&directory_offset.to_le_bytes());

        // Lump data
        for lump in &self.lumps {
            out.extend_from_slice(&lump.data);
        }

        // Directory
        for (lump, &file_pos) in self.lumps.iter().zip(positions.iter()) {
            out.extend_from_slice(&file_pos.to_le_bytes());
            out.extend_from_slice(&(lump.data.len() as u32).to_le_bytes());
            out.extend_from_slice(&lump.name);
        }

        out
    }
}

impl Wad {
    /// Creates a [`WadBuilder`] pre-populated with all lumps from this WAD.
    ///
    /// Each lump's raw data is copied from the loaded file, so the builder
    /// starts as a faithful copy that can then be mutated before calling
    /// [`WadBuilder::build`].
    pub fn builder(&self) -> WadBuilder {
        let mut builder = WadBuilder::new(self.kind.clone());
        for lump in self.lumps() {
            let data = self.lump_data(lump).unwrap_or(&[]).to_vec();
            builder.add_lump(lump.name_str(), data);
        }
        builder
    }

    /// Produces a canonical WAD byte stream from this WAD's current contents.
    ///
    /// The output is always a valid WAD with:
    /// - A correctly sized header
    /// - Lump data packed contiguously from byte 12
    /// - The directory at the end with recalculated offsets
    ///
    /// For unmodified, well-formed WADs this will match the original bytes.
    /// WADs with gaps between lumps or mid-file directories will be
    /// repackaged into the canonical layout.
    pub fn to_bytes(&self) -> Vec<u8> {
        self.builder().build()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wad::WadKind;

    fn parse(bytes: Vec<u8>) -> Wad {
        Wad::from_bytes(bytes).expect("valid WAD bytes")
    }

    #[test]
    fn empty_iwad_roundtrip() {
        let builder = WadBuilder::new(WadKind::Iwad);
        let bytes = builder.build();
        assert_eq!(&bytes[..4], b"IWAD");
        assert_eq!(u32::from_le_bytes(bytes[4..8].try_into().unwrap()), 0);
        // directory offset = 12 (no lumps → directory immediately after header)
        assert_eq!(u32::from_le_bytes(bytes[8..12].try_into().unwrap()), 12);
        assert_eq!(bytes.len(), 12);

        // Reload and verify
        let wad = parse(bytes);
        assert_eq!(wad.lumps().len(), 0);
    }

    #[test]
    fn single_lump_layout() {
        let mut builder = WadBuilder::new(WadKind::Pwad);
        builder.add_lump("THINGS", vec![0xAA, 0xBB, 0xCC, 0xDD]);
        let bytes = builder.build();

        // magic
        assert_eq!(&bytes[..4], b"PWAD");
        // lump_count = 1
        assert_eq!(u32::from_le_bytes(bytes[4..8].try_into().unwrap()), 1);
        // directory_offset = 12 + 4 = 16
        assert_eq!(u32::from_le_bytes(bytes[8..12].try_into().unwrap()), 16);
        // lump data at offset 12
        assert_eq!(&bytes[12..16], &[0xAA, 0xBB, 0xCC, 0xDD]);
        // directory entry at offset 16: file_pos=12, size=4, name="THINGS\0\0"
        assert_eq!(u32::from_le_bytes(bytes[16..20].try_into().unwrap()), 12); // file_pos
        assert_eq!(u32::from_le_bytes(bytes[20..24].try_into().unwrap()), 4); // size
        assert_eq!(&bytes[24..32], b"THINGS\0\0");
    }

    #[test]
    fn marker_lump_has_zero_size() {
        let mut builder = WadBuilder::new(WadKind::Iwad);
        builder.add_marker("E1M1");
        let bytes = builder.build();
        // directory offset = 12 (marker has no data)
        assert_eq!(u32::from_le_bytes(bytes[8..12].try_into().unwrap()), 12);
        // size field in directory = 0
        let size = u32::from_le_bytes(bytes[16..20].try_into().unwrap());
        assert_eq!(size, 0);
    }

    #[test]
    fn replace_lump() {
        let mut builder = WadBuilder::new(WadKind::Pwad);
        builder.add_lump("THINGS", vec![1, 2, 3]);
        let replaced = builder.replace_lump("THINGS", vec![4, 5, 6, 7]);
        assert!(replaced);
        let bytes = builder.build();
        let wad = parse(bytes);
        let data = wad.lump_data(wad.find_lump("THINGS").unwrap()).unwrap();
        assert_eq!(data, &[4, 5, 6, 7]);
    }

    #[test]
    fn replace_nonexistent_returns_false() {
        let mut builder = WadBuilder::new(WadKind::Pwad);
        assert!(!builder.replace_lump("THINGS", vec![]));
    }

    #[test]
    fn remove_lump() {
        let mut builder = WadBuilder::new(WadKind::Pwad);
        builder.add_lump("A", vec![1]);
        builder.add_lump("B", vec![2]);
        builder.add_lump("A", vec![3]);
        // remove_lump removes the *last* match
        assert!(builder.remove_lump("A"));
        assert_eq!(builder.lump_count(), 2);
        let bytes = builder.build();
        let wad = parse(bytes);
        // The remaining "A" lump is the first one (data=[1])
        let data = wad.lump_data(wad.find_lump("A").unwrap()).unwrap();
        assert_eq!(data, &[1]);
    }

    #[test]
    fn remove_nonexistent_returns_false() {
        let mut builder = WadBuilder::new(WadKind::Pwad);
        assert!(!builder.remove_lump("NOPE"));
    }

    #[test]
    fn wad_to_builder_then_build_is_reloadable() {
        // Create a small WAD and round-trip through builder().
        let mut original_builder = WadBuilder::new(WadKind::Iwad);
        original_builder.add_marker("E1M1");
        original_builder.add_lump(
            "THINGS",
            vec![0x01, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00],
        );
        let original_bytes = original_builder.build();
        let original_wad = parse(original_bytes);

        let rebuilt_bytes = original_wad.to_bytes();
        let rebuilt_wad = parse(rebuilt_bytes);

        assert_eq!(rebuilt_wad.lumps().len(), original_wad.lumps().len());
        assert_eq!(rebuilt_wad.kind, original_wad.kind);
        for (a, b) in original_wad.lumps().iter().zip(rebuilt_wad.lumps().iter()) {
            assert_eq!(a.name_str(), b.name_str());
            let da = original_wad.lump_data(a).unwrap();
            let db = rebuilt_wad.lump_data(b).unwrap();
            assert_eq!(da, db);
        }
    }

    #[test]
    fn name_longer_than_8_chars_is_truncated() {
        let mut builder = WadBuilder::new(WadKind::Pwad);
        builder.add_lump("TOOLONGNAME", vec![]);
        let bytes = builder.build();
        // Layout: 12-byte header, 0-byte data, then directory entry (16 bytes).
        // Directory entry: file_pos (4) + size (4) + name (8) → name at bytes 20..28.
        assert_eq!(&bytes[20..28], b"TOOLONGN");
    }
}
