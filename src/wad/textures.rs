use binrw::BinRead;
use binrw::binread;
use std::io::Cursor;

use super::Wad;
use super::WadError;
use super::WadLump;
use super::pnames::trim_name;

/// A single patch composited onto a `WadTexture` canvas.
///
/// Each patch descriptor is exactly 10 bytes on disk, little-endian:
/// ```text
/// offset  field        type  description
///  0      origin_x     i16   x offset into the texture canvas
///  2      origin_y     i16   y offset into the texture canvas
///  4      pname_index  u16   index into the PNAMES table
///  6      step_dir     u16   unused in PC Doom (always 1)
///  8      colormap     u16   unused in PC Doom (always 0)
/// ```
#[binread]
#[derive(Debug, Clone, PartialEq, Eq)]
#[br(little)]
pub struct PatchDef {
    /// X pixel offset where the patch is placed on the texture canvas.
    pub origin_x: i16,
    /// Y pixel offset where the patch is placed on the texture canvas.
    pub origin_y: i16,
    /// Index into the `PNAMES` list; identifies which lump holds the patch picture.
    pub pname_index: u16,
    /// Unused by PC Doom (always 1 in vanilla WADs).
    pub step_dir: u16,
    /// Unused by PC Doom (always 0 in vanilla WADs).
    pub colormap: u16,
}

/// Size of a single `PatchDef` record on disk.
const PATCH_DEF_SIZE: usize = 10;

/// A composed wall texture definition from `TEXTURE1` or `TEXTURE2`.
///
/// A Doom wall texture is not stored as raw pixels — it is described as a
/// canvas of `width × height` pixels onto which one or more named patches
/// are blitted at specified offsets. The actual pixel data lives in those
/// individual patch lumps; this struct only holds the assembly instructions.
#[derive(Debug, Clone)]
pub struct WadTexture {
    /// Null-padded, uppercase ASCII name (up to 8 characters).
    pub name: [u8; 8],
    /// When `true` the texture has transparent (masked) pixels.
    /// Vanilla Doom ignores this flag for wall textures but it is preserved
    /// for correctness.
    pub masked: bool,
    /// Canvas width in pixels.
    pub width: u16,
    /// Canvas height in pixels.
    pub height: u16,
    /// The ordered list of patches that make up this texture.
    pub patches: Vec<PatchDef>,
}

impl WadTexture {
    /// Returns the null-trimmed texture name as a `&str`.
    pub fn name_str(&self) -> &str {
        trim_name(&self.name)
    }
}

/// Size of the texture header on disk (before the patch list).
const TEXTURE_HEADER_SIZE: usize = 22;

impl Wad {
    /// Parses a `TEXTURE1` or `TEXTURE2` lump and returns a `Vec<WadTexture>`.
    ///
    /// Both lumps share the same binary format:
    /// - A `u32` count followed by `count` × `u32` offsets from the lump start.
    /// - At each offset: a 22-byte texture header, then `patch_count` × 10-byte
    ///   patch descriptors.
    ///
    /// Returns [`WadError::LumpOutOfBounds`] if the lump data can't be read,
    /// or [`WadError::Parse`] if any offset or size is out of bounds.
    pub fn parse_textures(&self, lump: &WadLump) -> Result<Vec<WadTexture>, WadError> {
        let data = self.lump_data(lump)?;

        if data.len() < 4 {
            return Err(binrw::Error::AssertFail {
                pos: 0,
                message: format!(
                    "texture lump '{}' is only {} bytes; need at least 4 for the count",
                    lump.name_str(),
                    data.len(),
                ),
            }
            .into());
        }

        let count = u32::from_le_bytes([data[0], data[1], data[2], data[3]]) as usize;

        // Validate that the entire offset table fits.
        let offset_table_end = 4 + count * 4;
        if data.len() < offset_table_end {
            return Err(binrw::Error::AssertFail {
                pos: 4,
                message: format!(
                    "texture lump '{}' ({} bytes) is too small for {count} offsets ({offset_table_end} bytes needed)",
                    lump.name_str(),
                    data.len(),
                ),
            }
            .into());
        }

        let mut textures = Vec::with_capacity(count);

        for i in 0..count {
            let off_pos = 4 + i * 4;
            let tex_offset =
                u32::from_le_bytes([data[off_pos], data[off_pos + 1], data[off_pos + 2], data[off_pos + 3]])
                    as usize;

            if data.len() < tex_offset + TEXTURE_HEADER_SIZE {
                return Err(binrw::Error::AssertFail {
                    pos: tex_offset as u64,
                    message: format!(
                        "texture lump '{}': texture {i} offset {tex_offset:#x} leaves insufficient room for the header",
                        lump.name_str(),
                    ),
                }
                .into());
            }

            // Parse texture header fields directly from the slice.
            let h = &data[tex_offset..tex_offset + TEXTURE_HEADER_SIZE];
            let mut name = [0u8; 8];
            name.copy_from_slice(&h[0..8]);
            let masked = u32::from_le_bytes([h[8], h[9], h[10], h[11]]) != 0;
            let width = u16::from_le_bytes([h[12], h[13]]);
            let height = u16::from_le_bytes([h[14], h[15]]);
            // h[16..20] is the unused "columndirectory" pad — skip it.
            let patch_count = u16::from_le_bytes([h[20], h[21]]) as usize;

            // Validate that all patch descriptors fit within the lump.
            let patches_start = tex_offset + TEXTURE_HEADER_SIZE;
            let patches_end = patches_start + patch_count * PATCH_DEF_SIZE;
            if data.len() < patches_end {
                return Err(binrw::Error::AssertFail {
                    pos: patches_start as u64,
                    message: format!(
                        "texture lump '{}': texture {i} '{}' claims {patch_count} patches but lump ends at {}",
                        lump.name_str(),
                        trim_name(&name),
                        data.len(),
                    ),
                }
                .into());
            }

            let mut cursor = Cursor::new(&data[patches_start..patches_end]);
            let patches = (0..patch_count)
                .map(|_| PatchDef::read(&mut cursor).map_err(WadError::from))
                .collect::<Result<Vec<_>, _>>()?;

            textures.push(WadTexture {
                name,
                masked,
                width,
                height,
                patches,
            });
        }

        Ok(textures)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_wad_with_lump(name_bytes: &[u8; 8], data: &[u8]) -> Wad {
        let mut raw = Vec::new();
        raw.extend_from_slice(b"IWAD");
        raw.extend_from_slice(&1u32.to_le_bytes());
        let dir_offset = 12u32 + data.len() as u32;
        raw.extend_from_slice(&dir_offset.to_le_bytes());
        raw.extend_from_slice(data);
        raw.extend_from_slice(&12u32.to_le_bytes());
        raw.extend_from_slice(&(data.len() as u32).to_le_bytes());
        raw.extend_from_slice(name_bytes);
        Wad::from_bytes(raw).expect("valid test WAD")
    }

    fn texture1_name() -> [u8; 8] {
        let mut n = [0u8; 8];
        n[..8].copy_from_slice(b"TEXTURE1");
        n
    }

    /// Builds a minimal TEXTURE1/TEXTURE2 lump with one texture containing
    /// `patches` patch descriptors.
    fn make_texture_lump(
        tex_name: &[u8; 8],
        width: u16,
        height: u16,
        masked: bool,
        patches: &[(i16, i16, u16)], // (origin_x, origin_y, pname_index)
    ) -> Vec<u8> {
        let count: u32 = 1;
        // Layout:
        //   4 bytes count
        //   4 bytes offset[0]  → points to the texture header
        //   22 bytes header
        //   N × 10 bytes patch descriptors
        let tex_offset: u32 = 4 + 4; // immediately after count + one offset
        let mut lump = Vec::new();
        lump.extend_from_slice(&count.to_le_bytes());
        lump.extend_from_slice(&tex_offset.to_le_bytes());
        // Texture header (22 bytes)
        lump.extend_from_slice(tex_name);                          // name [u8;8]
        lump.extend_from_slice(&(masked as u32).to_le_bytes());    // masked u32
        lump.extend_from_slice(&width.to_le_bytes());              // width u16
        lump.extend_from_slice(&height.to_le_bytes());             // height u16
        lump.extend_from_slice(&0u32.to_le_bytes());               // pad u32 (unused)
        lump.extend_from_slice(&(patches.len() as u16).to_le_bytes()); // patch_count u16
        // Patch descriptors (10 bytes each)
        for &(ox, oy, pi) in patches {
            lump.extend_from_slice(&ox.to_le_bytes());
            lump.extend_from_slice(&oy.to_le_bytes());
            lump.extend_from_slice(&pi.to_le_bytes());
            lump.extend_from_slice(&1u16.to_le_bytes()); // step_dir
            lump.extend_from_slice(&0u16.to_le_bytes()); // colormap
        }
        lump
    }

    #[test]
    fn roundtrip_single_texture_two_patches() {
        let tex_name = *b"STARTAN2";
        let lump_data = make_texture_lump(&tex_name, 128, 128, false, &[(0, 0, 3), (64, 0, 7)]);
        let wad = make_wad_with_lump(&texture1_name(), &lump_data);
        let textures = wad.parse_textures(&wad.lumps()[0]).expect("parse failed");

        assert_eq!(textures.len(), 1);
        let t = &textures[0];
        assert_eq!(t.name, tex_name);
        assert_eq!(t.name_str(), "STARTAN2");
        assert!(!t.masked);
        assert_eq!(t.width, 128);
        assert_eq!(t.height, 128);
        assert_eq!(t.patches.len(), 2);
        assert_eq!(t.patches[0], PatchDef { origin_x: 0,  origin_y: 0, pname_index: 3, step_dir: 1, colormap: 0 });
        assert_eq!(t.patches[1], PatchDef { origin_x: 64, origin_y: 0, pname_index: 7, step_dir: 1, colormap: 0 });
    }

    #[test]
    fn texture_with_no_patches() {
        let tex_name = *b"EMPTY\0\0\0";
        let lump_data = make_texture_lump(&tex_name, 64, 64, false, &[]);
        let wad = make_wad_with_lump(&texture1_name(), &lump_data);
        let textures = wad.parse_textures(&wad.lumps()[0]).expect("parse failed");
        assert_eq!(textures.len(), 1);
        assert!(textures[0].patches.is_empty());
    }

    #[test]
    fn masked_flag_is_preserved() {
        let tex_name = *b"MASKED\0\0";
        let lump_data = make_texture_lump(&tex_name, 32, 32, true, &[(0, 0, 0)]);
        let wad = make_wad_with_lump(&texture1_name(), &lump_data);
        let textures = wad.parse_textures(&wad.lumps()[0]).expect("parse failed");
        assert!(textures[0].masked);
    }

    #[test]
    fn two_textures_in_lump() {
        let tex_a = *b"TEX_A\0\0\0";
        let tex_b = *b"TEX_B\0\0\0";
        // Build a two-texture lump manually.
        //   4 bytes count=2
        //   4 bytes offset[0]
        //   4 bytes offset[1]
        //  22 bytes tex_a header  + 1×10 bytes patch
        //  22 bytes tex_b header  + 0 patches
        let count: u32 = 2;
        let off_a: u32 = 4 + 4 + 4; // after count + 2 offsets
        let size_a: u32 = 22 + 10;   // header + 1 patch
        let off_b: u32 = off_a + size_a;

        let mut lump = Vec::new();
        lump.extend_from_slice(&count.to_le_bytes());
        lump.extend_from_slice(&off_a.to_le_bytes());
        lump.extend_from_slice(&off_b.to_le_bytes());
        // tex_a header
        lump.extend_from_slice(&tex_a);
        lump.extend_from_slice(&0u32.to_le_bytes()); // masked
        lump.extend_from_slice(&64u16.to_le_bytes()); // width
        lump.extend_from_slice(&64u16.to_le_bytes()); // height
        lump.extend_from_slice(&0u32.to_le_bytes()); // pad
        lump.extend_from_slice(&1u16.to_le_bytes()); // patch_count
        // tex_a patch descriptor
        lump.extend_from_slice(&0i16.to_le_bytes()); // origin_x
        lump.extend_from_slice(&0i16.to_le_bytes()); // origin_y
        lump.extend_from_slice(&2u16.to_le_bytes()); // pname_index
        lump.extend_from_slice(&1u16.to_le_bytes()); // step_dir
        lump.extend_from_slice(&0u16.to_le_bytes()); // colormap
        // tex_b header (no patches)
        lump.extend_from_slice(&tex_b);
        lump.extend_from_slice(&0u32.to_le_bytes());
        lump.extend_from_slice(&128u16.to_le_bytes());
        lump.extend_from_slice(&128u16.to_le_bytes());
        lump.extend_from_slice(&0u32.to_le_bytes());
        lump.extend_from_slice(&0u16.to_le_bytes()); // patch_count = 0

        let wad = make_wad_with_lump(&texture1_name(), &lump);
        let textures = wad.parse_textures(&wad.lumps()[0]).expect("parse failed");

        assert_eq!(textures.len(), 2);
        assert_eq!(textures[0].name_str(), "TEX_A");
        assert_eq!(textures[0].patches.len(), 1);
        assert_eq!(textures[1].name_str(), "TEX_B");
        assert!(textures[1].patches.is_empty());
    }

    #[test]
    fn rejects_truncated_patch_list() {
        let tex_name = *b"BAD\0\0\0\0\0";
        let mut lump_data = make_texture_lump(&tex_name, 64, 64, false, &[(0, 0, 0)]);
        // Truncate the last 2 bytes of the patch descriptor.
        let len = lump_data.len();
        lump_data.truncate(len - 2);
        let wad = make_wad_with_lump(&texture1_name(), &lump_data);
        assert!(wad.parse_textures(&wad.lumps()[0]).is_err());
    }
}
