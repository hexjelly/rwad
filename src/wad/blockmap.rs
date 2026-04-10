use super::Wad;
use super::WadError;
use super::WadLump;

/// The spatial acceleration structure used for Doom's collision detection.
///
/// The BLOCKMAP divides the map into a grid of 128×128-unit cells. For each
/// cell the engine stores the set of linedefs that pass through it, allowing
/// collision and hitscan tests to be narrowed down from "all linedefs" to only
/// the few that are relevant for a given map position.
///
/// Layout on disk:
/// ```text
/// offset  field         type        description
///  0      origin_x      i16         x of the grid's lower-left corner
///  2      origin_y      i16         y of the grid's lower-left corner
///  4      cols          u16         number of grid columns
///  6      rows          u16         number of grid rows
///  8…     offsets       u16 × C×R   word offsets into this lump, one per cell
///  …      lists         variable    0xFFFF-terminated linedef index lists
/// ```
///
/// Each offset is a *word* (u16) index from the start of the lump, so
/// `byte_position = offset × 2`. Each list may begin with a `0x0000` preamble
/// (emitted by vanilla BSP tools) that is stripped during parsing.
#[derive(Debug, Clone)]
pub struct Blockmap {
    /// X coordinate of the grid's lower-left corner (map units).
    pub origin_x: i16,
    /// Y coordinate of the grid's lower-left corner (map units).
    pub origin_y: i16,
    /// Number of grid columns.
    pub cols: u16,
    /// Number of grid rows.
    pub rows: u16,
    /// Linedef lists for every cell, indexed by `row * cols + col`.
    pub lists: Vec<Vec<u16>>,
}

impl Blockmap {
    /// Returns the linedef indices that touch the cell at `(col, row)`, or
    /// `None` if the coordinates are outside the grid.
    pub fn block_linedefs(&self, col: u16, row: u16) -> Option<&[u16]> {
        if col >= self.cols || row >= self.rows {
            return None;
        }
        let idx = row as usize * self.cols as usize + col as usize;
        self.lists.get(idx).map(Vec::as_slice)
    }
}

impl Wad {
    /// Parses the `BLOCKMAP` lump and returns a [`Blockmap`].
    ///
    /// Returns [`WadError::LumpOutOfBounds`] if the lump data can't be read,
    /// or [`WadError::Parse`] if the lump is shorter than expected or any
    /// block offset points outside the lump.
    pub fn parse_blockmap(&self, lump: &WadLump) -> Result<Blockmap, WadError> {
        let data = self.lump_data(lump)?;

        // The header is 4 i16/u16 fields = 8 bytes minimum.
        if data.len() < 8 {
            return Err(binrw::Error::AssertFail {
                pos: 0,
                message: format!(
                    "BLOCKMAP lump is only {} bytes; need at least 8 for the header",
                    data.len()
                ),
            }
            .into());
        }

        let origin_x = i16::from_le_bytes([data[0], data[1]]);
        let origin_y = i16::from_le_bytes([data[2], data[3]]);
        let cols = u16::from_le_bytes([data[4], data[5]]);
        let rows = u16::from_le_bytes([data[6], data[7]]);

        let block_count = cols as usize * rows as usize;

        // The offset table immediately follows the 8-byte header.
        let offset_table_end = 8 + block_count * 2;
        if data.len() < offset_table_end {
            return Err(binrw::Error::AssertFail {
                pos: 8,
                message: format!(
                    "BLOCKMAP lump ({} bytes) is too small to hold the {}×{} offset table ({} bytes needed)",
                    data.len(),
                    cols,
                    rows,
                    offset_table_end,
                ),
            }
            .into());
        }

        let mut lists = Vec::with_capacity(block_count);

        for i in 0..block_count {
            let off_pos = 8 + i * 2;
            // Offsets are word (u16) indices from the start of the lump.
            let word_offset = u16::from_le_bytes([data[off_pos], data[off_pos + 1]]) as usize;
            let byte_offset = word_offset * 2;

            if byte_offset + 2 > data.len() {
                return Err(binrw::Error::AssertFail {
                    pos: byte_offset as u64,
                    message: format!(
                        "BLOCKMAP block {} has word offset {} that points outside the lump",
                        i, word_offset,
                    ),
                }
                .into());
            }

            let mut pos = byte_offset;

            // Skip the 0x0000 preamble emitted by vanilla BSP builders.
            // Linedef 0 is always valid, so 0x0000 at the list head is
            // unambiguously a preamble rather than a real linedef index.
            let first = u16::from_le_bytes([data[pos], data[pos + 1]]);
            if first == 0x0000 {
                pos += 2;
            }

            // Collect linedef indices until the 0xFFFF terminator.
            let mut linedefs = Vec::new();
            loop {
                if pos + 2 > data.len() {
                    return Err(binrw::Error::AssertFail {
                        pos: pos as u64,
                        message: format!(
                            "BLOCKMAP block {} linedef list is unterminated before end of lump",
                            i,
                        ),
                    }
                    .into());
                }
                let val = u16::from_le_bytes([data[pos], data[pos + 1]]);
                if val == 0xFFFF {
                    break;
                }
                linedefs.push(val);
                pos += 2;
            }

            lists.push(linedefs);
        }

        Ok(Blockmap {
            origin_x,
            origin_y,
            cols,
            rows,
            lists,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Builds a self-consistent BLOCKMAP lump for a 2×1 grid with one linedef
    /// per block, plus a vanilla 0x0000 preamble in front of each list.
    fn make_blockmap_lump(origin_x: i16, origin_y: i16, linedefs: &[&[u16]]) -> Vec<u8> {
        let cols = linedefs.len() as u16;
        let rows = 1u16;
        // Word layout:
        //   word 0: origin_x
        //   word 1: origin_y
        //   word 2: cols
        //   word 3: rows
        //   words 4..4+cols*rows: offset table
        //   words 4+block_count..: lists
        let block_count = cols as usize * rows as usize;
        let header_words = 4usize;
        let table_words = block_count;

        // Compute list offsets (as word indices from start of lump).
        let mut list_start_word = header_words + table_words;
        let mut offsets = Vec::new();
        let mut list_data: Vec<u8> = Vec::new();

        for lds in linedefs {
            offsets.push(list_start_word as u16);
            // [0x0000 preamble] + linedef indices + [0xFFFF terminator]
            list_data.extend_from_slice(&0x0000u16.to_le_bytes());
            for &ld in *lds {
                list_data.extend_from_slice(&ld.to_le_bytes());
            }
            list_data.extend_from_slice(&0xFFFFu16.to_le_bytes());
            list_start_word += 1 + lds.len() + 1; // preamble + linedefs + terminator
        }

        let mut lump = Vec::new();
        lump.extend_from_slice(&origin_x.to_le_bytes());
        lump.extend_from_slice(&origin_y.to_le_bytes());
        lump.extend_from_slice(&cols.to_le_bytes());
        lump.extend_from_slice(&rows.to_le_bytes());
        for o in &offsets {
            lump.extend_from_slice(&o.to_le_bytes());
        }
        lump.extend(list_data);
        lump
    }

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

    #[test]
    fn parses_two_block_grid() {
        let lump_data = make_blockmap_lump(-64, -64, &[&[1, 2], &[3]]);
        let mut name = [0u8; 8];
        name[..8].copy_from_slice(b"BLOCKMAP");
        let wad = make_wad_with_lump(&name, &lump_data);
        let bm = wad.parse_blockmap(&wad.lumps()[0]).expect("parse failed");

        assert_eq!(bm.origin_x, -64);
        assert_eq!(bm.origin_y, -64);
        assert_eq!(bm.cols, 2);
        assert_eq!(bm.rows, 1);
        assert_eq!(bm.block_linedefs(0, 0), Some([1u16, 2].as_slice()));
        assert_eq!(bm.block_linedefs(1, 0), Some([3u16].as_slice()));
        assert_eq!(bm.block_linedefs(2, 0), None);
    }

    #[test]
    fn empty_block_works() {
        let lump_data = make_blockmap_lump(0, 0, &[&[], &[5]]);
        let mut name = [0u8; 8];
        name[..8].copy_from_slice(b"BLOCKMAP");
        let wad = make_wad_with_lump(&name, &lump_data);
        let bm = wad.parse_blockmap(&wad.lumps()[0]).expect("parse failed");

        assert_eq!(bm.block_linedefs(0, 0), Some([].as_slice()));
        assert_eq!(bm.block_linedefs(1, 0), Some([5u16].as_slice()));
    }
}
