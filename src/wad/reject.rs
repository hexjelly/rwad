use super::Wad;
use super::WadError;
use super::WadLump;

/// A precomputed line-of-sight rejection table between every pair of sectors.
///
/// The REJECT lump is a packed bit matrix of `⌈sector_count² / 8⌉` bytes.
/// Each bit at position `i * sector_count + j` (LSB-first within the byte)
/// records whether the AI is allowed to skip line-of-sight tests between sector
/// `i` and sector `j`: when the bit is **set** the sectors definitively cannot
/// see each other; when the bit is **clear** (or the table is empty) a full
/// LOS check is required.
///
/// An all-zero (or absent) REJECT table is valid: it means the engine must run
/// full LOS checks for every monster/player pair, which is slower but correct.
#[derive(Debug, Clone)]
pub struct RejectTable {
    sector_count: usize,
    data: Vec<u8>,
}

impl RejectTable {
    /// Returns `true` when `sector_a` *may* be able to see `sector_b`, i.e.
    /// a full line-of-sight check is required.
    ///
    /// Returns `false` when the REJECT table definitively rules out visibility —
    /// monster AI can unconditionally skip any action that requires LOS.
    ///
    /// Out-of-range sector indices and an empty REJECT table both return `true`
    /// (the conservative, always-visible assumption).
    pub fn can_see(&self, sector_a: usize, sector_b: usize) -> bool {
        if sector_a >= self.sector_count || sector_b >= self.sector_count {
            return true;
        }
        if self.data.is_empty() {
            // Empty table: no rejection — all sectors are considered visible.
            return true;
        }
        let bit_idx = sector_a * self.sector_count + sector_b;
        let byte_idx = bit_idx / 8;
        let bit_pos = bit_idx % 8;
        if byte_idx >= self.data.len() {
            return true;
        }
        // Bit set → rejected (cannot see) → can_see is false.
        (self.data[byte_idx] >> bit_pos) & 1 == 0
    }

    /// The number of sectors this table covers.
    pub fn sector_count(&self) -> usize {
        self.sector_count
    }
}

impl Wad {
    /// Parses the `REJECT` lump and returns a [`RejectTable`].
    ///
    /// `sector_count` must equal the number of sectors in this map (available
    /// from the length of the [`parse_sectors`](Wad::parse_sectors) result).
    ///
    /// An empty lump is accepted and produces a table where every pair of
    /// sectors is treated as potentially visible, which is the safe default.
    ///
    /// Returns [`WadError::LumpOutOfBounds`] if the lump data can't be read,
    /// or [`WadError::Parse`] if the lump is shorter than the expected packed
    /// bit matrix for the given sector count.
    pub fn parse_reject(
        &self,
        lump: &WadLump,
        sector_count: usize,
    ) -> Result<RejectTable, WadError> {
        let data = self.lump_data(lump)?;

        if sector_count == 0 || data.is_empty() {
            return Ok(RejectTable {
                sector_count,
                data: Vec::new(),
            });
        }

        let expected_bytes = (sector_count * sector_count + 7) / 8;
        if data.len() < expected_bytes {
            return Err(binrw::Error::AssertFail {
                pos: data.len() as u64,
                message: format!(
                    "REJECT lump is {} bytes but {} sectors require at least {} bytes",
                    data.len(),
                    sector_count,
                    expected_bytes,
                ),
            }
            .into());
        }

        Ok(RejectTable {
            sector_count,
            data: data[..expected_bytes].to_vec(),
        })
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

    fn reject_lump_name() -> [u8; 8] {
        let mut n = [0u8; 8];
        n[..6].copy_from_slice(b"REJECT");
        n
    }

    #[test]
    fn empty_lump_means_all_visible() {
        let name = reject_lump_name();
        let wad = make_wad_with_lump(&name, &[]);
        let lump = &wad.lumps()[0];
        let rt = wad.parse_reject(lump, 4).expect("parse failed");
        assert!(rt.can_see(0, 3));
        assert!(rt.can_see(3, 0));
        assert!(rt.can_see(1, 2));
        assert_eq!(rt.sector_count(), 4);
    }

    #[test]
    fn zero_sector_count_succeeds() {
        let name = reject_lump_name();
        let wad = make_wad_with_lump(&name, &[]);
        let lump = &wad.lumps()[0];
        let rt = wad.parse_reject(lump, 0).expect("parse failed");
        assert_eq!(rt.sector_count(), 0);
    }

    #[test]
    fn all_zero_table_means_all_visible() {
        // 4 sectors → 16 bits → 2 bytes, all zero = no rejection.
        let name = reject_lump_name();
        let data = [0u8; 2];
        let wad = make_wad_with_lump(&name, &data);
        let lump = &wad.lumps()[0];
        let rt = wad.parse_reject(lump, 4).expect("parse failed");
        for a in 0..4 {
            for b in 0..4 {
                assert!(rt.can_see(a, b), "expected can_see({a},{b}) == true");
            }
        }
    }

    #[test]
    fn set_bits_mean_rejected() {
        // 2 sectors → 4 bits.  We mark (0,1) as non-visible.
        // Bit layout (LSB first):
        //   byte 0, bit 0  → sector 0 vs sector 0  (bit index 0)
        //   byte 0, bit 1  → sector 0 vs sector 1  (bit index 1)  ← set this
        //   byte 0, bit 2  → sector 1 vs sector 0  (bit index 2)
        //   byte 0, bit 3  → sector 1 vs sector 1  (bit index 3)
        let name = reject_lump_name();
        let data = [0b0000_0010u8]; // bit 1 set
        let wad = make_wad_with_lump(&name, &data);
        let lump = &wad.lumps()[0];
        let rt = wad.parse_reject(lump, 2).expect("parse failed");

        assert!(rt.can_see(0, 0), "sector sees itself");
        assert!(!rt.can_see(0, 1), "bit set → rejected");
        assert!(rt.can_see(1, 0), "only (0,1) is set");
        assert!(rt.can_see(1, 1), "sector sees itself");
    }

    #[test]
    fn out_of_range_returns_visible() {
        let name = reject_lump_name();
        let data = [0xFFu8; 1]; // all sectors rejected
        let wad = make_wad_with_lump(&name, &data);
        let lump = &wad.lumps()[0];
        let rt = wad.parse_reject(lump, 2).expect("parse failed");
        // Sector 99 is out of range — must return true (safe fallback).
        assert!(rt.can_see(0, 99));
        assert!(rt.can_see(99, 0));
    }

    #[test]
    fn too_short_returns_error() {
        // 3 sectors need ⌈9/8⌉ = 2 bytes, but we only provide 1.
        let name = reject_lump_name();
        let data = [0u8; 1];
        let wad = make_wad_with_lump(&name, &data);
        let lump = &wad.lumps()[0];
        assert!(wad.parse_reject(lump, 3).is_err());
    }
}
