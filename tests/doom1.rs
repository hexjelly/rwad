use rwad::wad::{
    COLORMAP_COUNT, COLORMAP_SIZE, COLORS_PER_PALETTE, ENTRIES_PER_MAP, FLAT_SIZE, PALETTE_COUNT,
    PLAYPAL_SIZE, Wad, WadKind,
};
use std::sync::OnceLock;

mod common;

// Loaded once for the entire test binary run.
static FREEDOOM1: OnceLock<Wad> = OnceLock::new();

fn freedoom1() -> &'static Wad {
    FREEDOOM1.get_or_init(|| {
        Wad::load(common::get_test_wad_path("freedoom1.wad"))
            .expect("failed to load freedoom1.wad fixture")
    })
}

#[test]
fn header_has_iwad_magic() {
    assert_eq!(&freedoom1().header.magic, b"IWAD");
}

#[test]
fn header_has_nonzero_lump_count() {
    assert!(freedoom1().header.lump_count > 0);
}

#[test]
fn header_directory_offset_is_after_header() {
    // The WAD header is 12 bytes, so the directory can never live before it.
    assert!(freedoom1().header.directory_offset >= 12);
}

#[test]
fn header_directory_offset_is_within_file() {
    let wad = freedoom1();
    assert!(
        (wad.header.directory_offset as usize) < wad.as_bytes().len(),
        "directory offset points past end of file"
    );
}

#[test]
fn lump_count_matches_header() {
    let wad = freedoom1();
    assert_eq!(wad.lumps().len(), wad.header.lump_count as usize);
}

#[test]
fn lump_count_is_known_value() {
    assert_eq!(freedoom1().header.lump_count, 3163);
}

#[test]
fn first_lump_is_e1m1_marker() {
    let lump = &freedoom1().lumps()[0];
    assert_eq!(lump.name_str(), "E1M1");
    assert_eq!(lump.size, 0, "map marker lumps must be zero-size");
}

#[test]
fn second_lump_is_things_with_known_values() {
    let lump = &freedoom1().lumps()[1];
    assert_eq!(lump.name_str(), "THINGS");
    assert_eq!(lump.size, 2920);
    assert_eq!(lump.file_pos, 0x0c);
}

#[test]
fn wad_kind_is_iwad() {
    assert_eq!(freedoom1().kind, WadKind::Iwad);
}

#[test]
fn all_lump_data_is_within_file() {
    let wad = freedoom1();
    for lump in wad.lumps() {
        if lump.size == 0 {
            continue;
        }
        let end = lump.file_pos as usize + lump.size as usize;
        assert!(
            end <= wad.as_bytes().len(),
            "lump '{}' (pos={:#x}, size={}) extends past end of file",
            lump.name_str(),
            lump.file_pos,
            lump.size,
        );
    }
}

#[test]
fn e1m1_map_lumps_all_present() {
    let wad = freedoom1();
    let map = wad.map_lumps("E1M1").expect("E1M1 not found");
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
fn e1m1_map_lump_data_is_accessible() {
    let wad = freedoom1();
    let map = wad.map_lumps("E1M1").expect("E1M1 not found");
    // THINGS lump for E1M1 is known to be 2920 bytes (10 bytes per thing).
    let things = wad.lump_data(map.things).expect("failed to read THINGS");
    assert_eq!(things.len(), 2920);
    assert_eq!(
        things.len() % 10,
        0,
        "THINGS data must be a multiple of 10 bytes"
    );
}

#[test]
fn unknown_map_returns_none() {
    assert!(freedoom1().map_lumps("E9M9").is_none());
}

#[test]
fn all_maps_finds_all_maps() {
    let wad = freedoom1();
    let maps: Vec<_> = wad.all_maps().collect();
    // freedoom1 has 36 maps across 4 episodes including secret maps.
    assert_eq!(maps.len(), 36);
}

#[test]
fn all_maps_first_is_e1m1() {
    let first = freedoom1().all_maps().next().expect("no maps found");
    assert_eq!(first.marker.name_str(), "E1M1");
}

#[test]
fn all_maps_things_parse_correctly() {
    let wad = freedoom1();
    for map in wad.all_maps() {
        let things = wad.parse_things(map.things).unwrap_or_else(|e| {
            panic!("map {}: failed to parse THINGS: {e}", map.marker.name_str())
        });
        assert!(
            things.iter().all(|t| t.kind != 0),
            "map {}: found thing with kind 0",
            map.marker.name_str(),
        );
    }
}

#[test]
fn all_maps_linedefs_parse_correctly() {
    let wad = freedoom1();
    for map in wad.all_maps() {
        let linedefs = wad.parse_linedefs(map.linedefs).unwrap_or_else(|e| {
            panic!(
                "map {}: failed to parse LINEDEFS: {e}",
                map.marker.name_str()
            )
        });
        assert!(
            !linedefs.is_empty(),
            "map {}: expected at least one linedef",
            map.marker.name_str(),
        );
    }
}

#[test]
fn all_maps_vertexes_parse_correctly() {
    let wad = freedoom1();
    for map in wad.all_maps() {
        let vertexes = wad.parse_vertexes(map.vertexes).unwrap_or_else(|e| {
            panic!(
                "map {}: failed to parse VERTEXES: {e}",
                map.marker.name_str()
            )
        });
        assert!(
            !vertexes.is_empty(),
            "map {}: expected at least one vertex",
            map.marker.name_str(),
        );
    }
}

#[test]
fn all_maps_sidedefs_parse_correctly() {
    let wad = freedoom1();
    for map in wad.all_maps() {
        let sidedefs = wad.parse_sidedefs(map.sidedefs).unwrap_or_else(|e| {
            panic!(
                "map {}: failed to parse SIDEDEFS: {e}",
                map.marker.name_str()
            )
        });
        assert!(
            !sidedefs.is_empty(),
            "map {}: expected at least one sidedef",
            map.marker.name_str(),
        );
    }
}

#[test]
fn all_maps_sectors_parse_correctly() {
    let wad = freedoom1();
    for map in wad.all_maps() {
        let sectors = wad.parse_sectors(map.sectors).unwrap_or_else(|e| {
            panic!(
                "map {}: failed to parse SECTORS: {e}",
                map.marker.name_str()
            )
        });
        assert!(
            !sectors.is_empty(),
            "map {}: expected at least one sector",
            map.marker.name_str(),
        );
    }
}

#[test]
fn all_maps_segs_parse_correctly() {
    let wad = freedoom1();
    for map in wad.all_maps() {
        let segs = wad
            .parse_segs(map.segs)
            .unwrap_or_else(|e| panic!("map {}: failed to parse SEGS: {e}", map.marker.name_str()));
        assert!(
            !segs.is_empty(),
            "map {}: expected at least one seg",
            map.marker.name_str(),
        );
    }
}

#[test]
fn all_maps_ssectors_parse_correctly() {
    let wad = freedoom1();
    for map in wad.all_maps() {
        let ssectors = wad.parse_ssectors(map.ssectors).unwrap_or_else(|e| {
            panic!(
                "map {}: failed to parse SSECTORS: {e}",
                map.marker.name_str()
            )
        });
        assert!(
            !ssectors.is_empty(),
            "map {}: expected at least one ssector",
            map.marker.name_str(),
        );
        // Every ssector's first_seg index must be plausible (< total segs).
        let segs = wad.parse_segs(map.segs).unwrap();
        for ss in &ssectors {
            let end = ss.first_seg as usize + ss.count as usize;
            assert!(
                end <= segs.len(),
                "map {}: ssector first_seg={} count={} overruns segs len={}",
                map.marker.name_str(),
                ss.first_seg,
                ss.count,
                segs.len(),
            );
        }
    }
}

#[test]
fn all_maps_nodes_parse_correctly() {
    let wad = freedoom1();
    for map in wad.all_maps() {
        let nodes = wad.parse_nodes(map.nodes).unwrap_or_else(|e| {
            panic!("map {}: failed to parse NODES: {e}", map.marker.name_str())
        });
        assert!(
            !nodes.is_empty(),
            "map {}: expected at least one node",
            map.marker.name_str(),
        );
    }
}

#[test]
fn all_maps_blockmap_parses_correctly() {
    let wad = freedoom1();
    for map in wad.all_maps() {
        let bm = wad.parse_blockmap(map.blockmap).unwrap_or_else(|e| {
            panic!(
                "map {}: failed to parse BLOCKMAP: {e}",
                map.marker.name_str()
            )
        });
        assert!(
            bm.cols > 0 && bm.rows > 0,
            "map {}: blockmap has zero dimensions ({}×{})",
            map.marker.name_str(),
            bm.cols,
            bm.rows,
        );
        let block_count = bm.cols as usize * bm.rows as usize;
        assert_eq!(
            bm.lists.len(),
            block_count,
            "map {}: blockmap lists length mismatch",
            map.marker.name_str(),
        );
    }
}

#[test]
fn all_maps_reject_parses_correctly() {
    let wad = freedoom1();
    for map in wad.all_maps() {
        let sectors = wad.parse_sectors(map.sectors).unwrap_or_else(|e| {
            panic!(
                "map {}: failed to parse SECTORS: {e}",
                map.marker.name_str()
            )
        });
        let rt = wad
            .parse_reject(map.reject, sectors.len())
            .unwrap_or_else(|e| {
                panic!("map {}: failed to parse REJECT: {e}", map.marker.name_str())
            });
        assert_eq!(
            rt.sector_count(),
            sectors.len(),
            "map {}: reject sector_count mismatch",
            map.marker.name_str(),
        );
        // A sector must always be able to see itself (no valid engine sets
        // the diagonal of the reject matrix).
        for i in 0..sectors.len() {
            assert!(
                rt.can_see(i, i),
                "map {}: sector {i} cannot see itself in REJECT",
                map.marker.name_str(),
            );
        }
    }
}

#[test]
fn playpal_parses_correctly() {
    let wad = freedoom1();
    let lump = wad.find_lump("PLAYPAL").expect("PLAYPAL lump not found");
    assert_eq!(lump.size as usize, PLAYPAL_SIZE);
    let pp = wad.parse_playpal(lump).expect("parse_playpal failed");
    // Spot-check: palette 0, colour 0 must be a valid RGB triple (all values 0–255).
    let rgb = pp.get(0, 0).expect("palette 0 colour 0 missing");
    // Just assert these are valid u8 values — any triple is legal.
    let _ = rgb;
    assert_eq!(pp.palettes().len(), PALETTE_COUNT);
    assert_eq!(pp.palette(0).expect("palette 0").len(), COLORS_PER_PALETTE);
    assert!(pp.palette(14).is_none());
}

#[test]
fn colormap_parses_correctly() {
    let wad = freedoom1();
    let lump = wad.find_lump("COLORMAP").expect("COLORMAP lump not found");
    assert_eq!(lump.size as usize, COLORMAP_SIZE);
    let cm = wad.parse_colormap(lump).expect("parse_colormap failed");
    assert_eq!(cm.maps().len(), COLORMAP_COUNT);
    assert_eq!(cm.map(0).expect("map 0").len(), ENTRIES_PER_MAP);
    // Map 0 (full-bright) should be close to an identity — colour 0 maps to
    // something, and the result must be a valid palette index (0–255).
    let idx = cm.get(0, 0).expect("map 0 colour 0 missing");
    // idx is a u8 palette index; just assert the value is usable
    let _ = idx;
    assert!(cm.map(34).is_none());
}

#[test]
fn pnames_parses_correctly() {
    let wad = freedoom1();
    let lump = wad.find_lump("PNAMES").expect("PNAMES lump not found");
    let pnames = wad.parse_pnames(lump).expect("parse_pnames failed");
    assert!(!pnames.is_empty(), "PNAMES must have at least one entry");
    // Every name must be valid ASCII (no NUL inside the printable characters).
    for (i, raw) in pnames.iter().enumerate() {
        let name = pnames
            .name_str(i)
            .expect("name_str must succeed for in-range index");
        assert!(!name.is_empty(), "PNAMES entry {i} has an empty name");
        assert!(
            name.is_ascii(),
            "PNAMES entry {i} '{name}' contains non-ASCII characters"
        );
        // The raw entry and the trimmed str must agree on the first non-null char
        assert_eq!(raw[0], name.as_bytes()[0]);
    }
}

#[test]
fn texture1_parses_correctly() {
    let wad = freedoom1();
    let lump = wad.find_lump("TEXTURE1").expect("TEXTURE1 lump not found");
    let textures = wad.parse_textures(lump).expect("parse_textures failed");
    assert!(
        !textures.is_empty(),
        "TEXTURE1 must contain at least one texture"
    );
    for t in &textures {
        assert!(t.width > 0, "texture '{}' has zero width", t.name_str());
        assert!(t.height > 0, "texture '{}' has zero height", t.name_str());
        assert!(!t.name_str().is_empty(), "texture has empty name");
    }
}

#[test]
fn texture2_parses_correctly() {
    let wad = freedoom1();
    // TEXTURE2 is optional; skip if absent.
    let Some(lump) = wad.find_lump("TEXTURE2") else {
        return;
    };
    let textures = wad
        .parse_textures(lump)
        .expect("parse_textures failed for TEXTURE2");
    for t in &textures {
        assert!(t.width > 0, "texture '{}' has zero width", t.name_str());
        assert!(t.height > 0, "texture '{}' has zero height", t.name_str());
    }
}

#[test]
fn texture_patch_indices_are_within_pnames() {
    let wad = freedoom1();
    let pnames_lump = wad.find_lump("PNAMES").expect("PNAMES not found");
    let pnames = wad.parse_pnames(pnames_lump).expect("parse_pnames failed");
    let tex_lump = wad.find_lump("TEXTURE1").expect("TEXTURE1 not found");
    let textures = wad.parse_textures(tex_lump).expect("parse_textures failed");
    for t in &textures {
        for p in &t.patches {
            assert!(
                (p.pname_index as usize) < pnames.len(),
                "texture '{}' patch references pname_index {} but PNAMES only has {} entries",
                t.name_str(),
                p.pname_index,
                pnames.len(),
            );
        }
    }
}

#[test]
fn to_bytes_produces_valid_reloadable_wad() {
    let wad = freedoom1();
    let bytes = wad.to_bytes();
    let rebuilt = Wad::from_bytes(bytes).expect("to_bytes produced invalid WAD");
    assert_eq!(rebuilt.kind, wad.kind);
    assert_eq!(rebuilt.lumps().len(), wad.lumps().len());
    // Every lump name and data must survive the round-trip.
    for (orig, new) in wad.lumps().iter().zip(rebuilt.lumps().iter()) {
        assert_eq!(orig.name_str(), new.name_str(), "lump name mismatch");
        let orig_data = wad.lump_data(orig).unwrap();
        let new_data = rebuilt.lump_data(new).unwrap();
        assert_eq!(
            orig_data, new_data,
            "lump '{}' data changed after round-trip",
            orig.name_str(),
        );
    }
}

#[test]
fn builder_add_and_replace_lump() {
    let wad = freedoom1();
    let mut builder = wad.builder();
    let original_count = builder.lump_count();
    // Add a new PWAD marker to verify add_lump works
    builder.add_lump("TESTLUMP", vec![0xDE, 0xAD]);
    assert_eq!(builder.lump_count(), original_count + 1);
    // Replace it
    let replaced = builder.replace_lump("TESTLUMP", vec![0xBE, 0xEF, 0x00]);
    assert!(replaced);
    let bytes = builder.build();
    let rebuilt = Wad::from_bytes(bytes).expect("builder output invalid");
    let data = rebuilt
        .lump_data(rebuilt.find_lump("TESTLUMP").expect("TESTLUMP not found"))
        .unwrap();
    assert_eq!(data, &[0xBE, 0xEF, 0x00]);
}

#[test]
fn builder_remove_lump() {
    let wad = freedoom1();
    let original_count = wad.lumps().len();
    let mut builder = wad.builder();
    let removed = builder.remove_lump("PLAYPAL");
    assert!(removed, "PLAYPAL must be present in freedoom1");
    assert_eq!(builder.lump_count(), original_count - 1);
    let bytes = builder.build();
    let rebuilt = Wad::from_bytes(bytes).expect("builder output invalid");
    assert!(rebuilt.find_lump("PLAYPAL").is_none(), "PLAYPAL should be absent after removal");
}

// ──────────────────────────────────────────────────────────────────────────────
// Phase 4 – Image decoders
// ──────────────────────────────────────────────────────────────────────────────

#[test]
fn all_pnames_patches_parse_as_pictures() {
    let wad = freedoom1();
    let pnames_lump = wad.find_lump("PNAMES").expect("PNAMES must exist");
    let pnames = wad.parse_pnames(pnames_lump).expect("PNAMES must parse");
    assert!(!pnames.is_empty(), "PNAMES must contain at least one entry");

    let mut parsed = 0usize;
    for i in 0..pnames.len() {
        let name = pnames.name_str(i).expect("name_str for valid index");
        let Some(lump) = wad.find_lump(name) else { continue };
        // Markers (size 0) are skipped — they are not picture lumps.
        if lump.size == 0 { continue; }
        let pic = wad
            .parse_picture(lump)
            .unwrap_or_else(|e| panic!("patch '{name}' failed to parse: {e}"));
        assert_eq!(
            pic.pixels.len(),
            pic.width as usize * pic.height as usize,
            "patch '{name}' pixel count"
        );
        parsed += 1;
    }
    assert!(parsed > 0, "at least one patch must exist in the WAD");
}

#[test]
fn all_sprites_parse_as_pictures() {
    let wad = freedoom1();
    let lumps = wad.lumps();
    let start = lumps
        .iter()
        .position(|l| l.name_str() == "S_START")
        .expect("S_START must exist");
    let end = lumps
        .iter()
        .position(|l| l.name_str() == "S_END")
        .expect("S_END must exist");

    let mut parsed = 0usize;
    for lump in &lumps[start + 1..end] {
        // Nested namespace markers (S_START/S_END variants) are zero-size.
        if lump.size == 0 { continue; }
        let pic = wad
            .parse_picture(lump)
            .unwrap_or_else(|e| panic!("sprite '{}' failed to parse: {e}", lump.name_str()));
        assert_eq!(
            pic.pixels.len(),
            pic.width as usize * pic.height as usize,
            "sprite '{}' pixel count",
            lump.name_str()
        );
        parsed += 1;
    }
    assert!(parsed > 0, "at least one sprite must exist between S_START..S_END");
}

#[test]
fn all_flats_parse_correctly() {
    let wad = freedoom1();
    let lumps = wad.lumps();
    let start = lumps
        .iter()
        .position(|l| l.name_str() == "F_START")
        .expect("F_START must exist");
    let end = lumps
        .iter()
        .position(|l| l.name_str() == "F_END")
        .expect("F_END must exist");

    let mut parsed = 0usize;
    for lump in &lumps[start + 1..end] {
        // Skip nested markers (F1_START, F1_END, etc.) which are zero-size.
        if lump.size == 0 { continue; }
        let flat = wad
            .parse_flat(lump)
            .unwrap_or_else(|e| panic!("flat '{}' failed to parse: {e}", lump.name_str()));
        assert_eq!(
            flat.pixels.len(),
            FLAT_SIZE,
            "flat '{}' must have {} pixels",
            lump.name_str(),
            FLAT_SIZE
        );
        parsed += 1;
    }
    assert!(parsed > 0, "at least one flat must exist between F_START..F_END");
}

#[test]
fn texture1_textures_render_correctly() {
    let wad = freedoom1();
    let pnames_lump = wad.find_lump("PNAMES").expect("PNAMES must exist");
    let pnames = wad.parse_pnames(pnames_lump).expect("PNAMES must parse");
    let tex_lump = wad.find_lump("TEXTURE1").expect("TEXTURE1 must exist");
    let textures = wad.parse_textures(tex_lump).expect("TEXTURE1 must parse");
    assert!(!textures.is_empty());

    for tex in &textures {
        let rt = wad
            .render_texture(tex, &pnames)
            .unwrap_or_else(|e| panic!("texture '{}' failed to render: {e}", tex.name_str()));
        assert_eq!(rt.width, tex.width, "'{}' width", tex.name_str());
        assert_eq!(rt.height, tex.height, "'{}' height", tex.name_str());
        assert_eq!(
            rt.pixels.len(),
            tex.width as usize * tex.height as usize,
            "'{}' pixel count",
            tex.name_str()
        );
    }
}
