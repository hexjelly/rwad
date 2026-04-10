use super::Wad;
use super::lump::WadLump;

/// The ordered sub-lumps that follow a map marker lump in a Doom WAD.
///
/// The Doom engine requires them in exactly this sequence. All fields are
/// references into the parent `Wad`'s lump list, so the lifetime `'wad`
/// ties them to the `Wad` they were borrowed from.
#[derive(Debug)]
pub struct MapLumps<'wad> {
    pub marker: &'wad WadLump,
    pub things: &'wad WadLump,
    pub linedefs: &'wad WadLump,
    pub sidedefs: &'wad WadLump,
    pub vertexes: &'wad WadLump,
    pub segs: &'wad WadLump,
    pub ssectors: &'wad WadLump,
    pub nodes: &'wad WadLump,
    pub sectors: &'wad WadLump,
    pub reject: &'wad WadLump,
    pub blockmap: &'wad WadLump,
}

/// The fixed names of the ten sub-lumps that follow a map marker, in order.
const MAP_SUBLUMP_NAMES: [&str; 10] = [
    "THINGS", "LINEDEFS", "SIDEDEFS", "VERTEXES", "SEGS", "SSECTORS", "NODES", "SECTORS", "REJECT",
    "BLOCKMAP",
];

impl Wad {
    /// Returns the [`MapLumps`] for the map whose marker matches `name`
    /// (case-insensitive), or `None` if no such marker exists.
    ///
    /// Looks for the *last* lump with that name (consistent with PWAD
    /// override semantics) and expects the ten standard sub-lumps to follow
    /// it in order, with the correct names. Returns `None` if the marker is
    /// found but the subsequent lumps do not form a well-named complete group.
    pub fn map_lumps(&self, name: &str) -> Option<MapLumps<'_>> {
        let marker_idx = self.find_lump_index(name)?;
        let sub = self
            .lumps
            .get(marker_idx + 1..marker_idx + 1 + MAP_SUBLUMP_NAMES.len())?;

        // Validate that every sub-lump has the expected name in sequence.
        // A WAD with a stray extra lump between the marker and THINGS would
        // otherwise silently produce a MapLumps with wrong contents.
        let all_match = sub
            .iter()
            .zip(MAP_SUBLUMP_NAMES.iter())
            .all(|(lump, &expected)| lump.name_str().eq_ignore_ascii_case(expected));

        if !all_match {
            return None;
        }

        Some(MapLumps {
            marker: &self.lumps[marker_idx],
            things: &sub[0],
            linedefs: &sub[1],
            sidedefs: &sub[2],
            vertexes: &sub[3],
            segs: &sub[4],
            ssectors: &sub[5],
            nodes: &sub[6],
            sectors: &sub[7],
            reject: &sub[8],
            blockmap: &sub[9],
        })
    }
}

#[cfg(test)]
mod tests {
    use crate::wad::Wad;

    /// Builds a minimal IWAD from (name, payload) pairs.
    fn make_wad(lumps: &[(&[u8; 8], &[u8])]) -> Wad {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(b"IWAD");
        bytes.extend_from_slice(&(lumps.len() as u32).to_le_bytes());
        bytes.extend_from_slice(&0u32.to_le_bytes()); // dir_offset placeholder

        let mut offsets: Vec<u32> = Vec::new();
        for (_, payload) in lumps {
            offsets.push(bytes.len() as u32);
            bytes.extend_from_slice(payload);
        }

        let dir_offset = bytes.len() as u32;
        bytes[8..12].copy_from_slice(&dir_offset.to_le_bytes());

        for ((name, payload), offset) in lumps.iter().zip(&offsets) {
            bytes.extend_from_slice(&offset.to_le_bytes());
            bytes.extend_from_slice(&(payload.len() as u32).to_le_bytes());
            bytes.extend_from_slice(*name);
        }

        Wad::from_bytes(bytes).unwrap()
    }

    fn make_full_map(marker: &[u8; 8]) -> Wad {
        make_wad(&[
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
    fn map_lumps_returns_correct_sub_lumps() {
        let wad = make_full_map(b"E1M1\0\0\0\0");
        let map = wad.map_lumps("E1M1").unwrap();
        assert_eq!(map.marker.name_str(), "E1M1");
        assert_eq!(map.things.name_str(), "THINGS");
        assert_eq!(map.linedefs.name_str(), "LINEDEFS");
        assert_eq!(map.sidedefs.name_str(), "SIDEDEFS");
        assert_eq!(map.vertexes.name_str(), "VERTEXES");
        assert_eq!(map.segs.name_str(), "SEGS");
        assert_eq!(map.ssectors.name_str(), "SSECTORS");
        assert_eq!(map.nodes.name_str(), "NODES");
        assert_eq!(map.sectors.name_str(), "SECTORS");
        assert_eq!(map.reject.name_str(), "REJECT");
        assert_eq!(map.blockmap.name_str(), "BLOCKMAP");
    }

    #[test]
    fn map_lumps_is_case_insensitive() {
        let wad = make_full_map(b"E1M1\0\0\0\0");
        assert!(wad.map_lumps("e1m1").is_some());
        assert!(wad.map_lumps("E1M1").is_some());
    }

    #[test]
    fn map_lumps_returns_none_for_missing_marker() {
        let wad = make_full_map(b"E1M1\0\0\0\0");
        assert!(wad.map_lumps("E2M1").is_none());
    }

    #[test]
    fn map_lumps_returns_none_when_truncated() {
        // Only marker + THINGS — not enough for a full group.
        let wad = make_wad(&[(b"E1M1\0\0\0\0", b"" as &[u8]), (b"THINGS\0\0", b"th")]);
        assert!(wad.map_lumps("E1M1").is_none());
    }

    #[test]
    fn map_lumps_uses_last_marker_for_pwad_override() {
        // Two E1M1 groups: the second (PWAD override) must be returned.
        let wad = make_wad(&[
            (b"E1M1\0\0\0\0", b"" as &[u8]),
            (b"THINGS\0\0", b"original"),
            (b"LINEDEFS", b"li"),
            (b"SIDEDEFS", b"si"),
            (b"VERTEXES", b"ve"),
            (b"SEGS\0\0\0\0", b"sg"),
            (b"SSECTORS", b"ss"),
            (b"NODES\0\0\0", b"no"),
            (b"SECTORS\0", b"se"),
            (b"REJECT\0\0", b"re"),
            (b"BLOCKMAP", b"bl"),
            // PWAD override group
            (b"E1M1\0\0\0\0", b""),
            (b"THINGS\0\0", b"override"),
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
        let map = wad.map_lumps("E1M1").unwrap();
        assert_eq!(wad.lump_data(map.things).unwrap(), b"override");
    }

    #[test]
    fn map_lumps_returns_none_when_sub_lump_names_are_wrong() {
        // Marker is present and there are 10 lumps after it, but the
        // sub-lump at position 0 has a garbage name instead of "THINGS".
        let wad = make_full_map_with_override(b"E1M1\0\0\0\0", b"GARBAGE\0", 0);
        assert!(wad.map_lumps("E1M1").is_none());
    }

    #[test]
    fn map_lumps_returns_none_when_middle_sub_lump_name_is_wrong() {
        // Corrupted lump at position 5 (SSECTORS).
        let wad = make_full_map_with_override(b"E1M1\0\0\0\0", b"GARBAGE\0", 5);
        assert!(wad.map_lumps("E1M1").is_none());
    }

    /// Builds a full map WAD where sub-lump at `override_idx` has `bad_name`.
    fn make_full_map_with_override(
        marker: &[u8; 8],
        bad_name: &[u8; 8],
        override_idx: usize,
    ) -> Wad {
        let names: [&[u8; 8]; 10] = [
            b"THINGS\0\0",
            b"LINEDEFS",
            b"SIDEDEFS",
            b"VERTEXES",
            b"SEGS\0\0\0\0",
            b"SSECTORS",
            b"NODES\0\0\0",
            b"SECTORS\0",
            b"REJECT\0\0",
            b"BLOCKMAP",
        ];
        let mut lumps: Vec<(&[u8; 8], &[u8])> = vec![(marker, b"" as &[u8])];
        for (i, name) in names.iter().enumerate() {
            let n: &[u8; 8] = if i == override_idx { bad_name } else { name };
            lumps.push((n, b"x"));
        }
        make_wad(&lumps)
    }
}
