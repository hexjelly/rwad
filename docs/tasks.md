# rwad — Implementation Tasks

A full read/write WAD library. Tasks are ordered so that each step builds on the
previous one. The long-term goal is to also support rendering textures and maps in
a separate binary.

---

## Completed

- [x] WAD header, kind, and lump directory parsing
- [x] Load-time validation (`InvalidMagic`, `DirectoryOutOfBounds`)
- [x] `Wad::from_bytes`, `as_bytes`, `lumps`, `lump_data`
- [x] `find_lump`, `find_lump_index` (PWAD last-match semantics)
- [x] `lumps_between` (namespace grouping)
- [x] `MapLumps` + `map_lumps` + `all_maps` (structural BSP detection)
- [x] Map geometry parsers: `THINGS`, `LINEDEFS`, `SIDEDEFS`, `VERTEXES`, `SECTORS`, `SEGS`
- [x] `SSECTORS` — `SSector { count, first_seg }`, `parse_ssectors`
- [x] `NODES` — `Node` with partition line, bounding boxes, child flags; `parse_nodes`, `right_is_subsector`, `left_is_subsector`, `right_index`, `left_index`, `CHILD_IS_SUBSECTOR`
- [x] `BLOCKMAP` — `Blockmap { origin_x, origin_y, cols, rows, lists }`, `parse_blockmap`, `block_linedefs`
- [x] `REJECT` — `RejectTable`, `parse_reject(lump, sector_count)`, `can_see(a, b) -> bool`

---

## Phase 1 — Finish the BSP geometry layer ✓ DONE

These three lumps complete the BSP tree that Doom's renderer walks at runtime.
All are fixed-record and follow the same `binrw` pattern already established.

### 1.1 `SSECTORS` (4 bytes per record)
Each subsector is a convex leaf of the BSP tree: a contiguous run of segs.
- `count: u16` — number of segs in this subsector
- `first_seg: u16` — index into the `SEGS` array

### 1.2 `NODES` (28 bytes per record)
The inner nodes of the BSP tree. Each node stores a partition line (used to
split the map into two halves) and precomputed bounding boxes for both child
subtrees. Required for Doom's renderer to determine which subsectors are visible.
- `partition_x: i16`, `partition_y: i16` — point on the partition line
- `delta_x: i16`, `delta_y: i16` — direction vector of the partition line
- `bbox_right: [i16; 4]`, `bbox_left: [i16; 4]` — right/left child bounding boxes (`top, bottom, left, right`)
- `child_right: u16`, `child_left: u16` — child indices; high bit set means the child is a subsector (leaf)

### 1.3 `BLOCKMAP` (variable length)
A spatial acceleration structure used for collision detection (not BSP traversal).
The lump begins with a short header, followed by a flat array of offsets, followed
by variable-length lists of linedef indices. Requires a custom parser (not fixed-record).
- Header: `origin_x: i16`, `origin_y: i16`, `cols: u16`, `rows: u16`
- Offset table: `cols × rows` entries of `u16`, each pointing to a linedef list
- Linedef lists: `0x0000`-terminated sequences of `u16` linedef indices

### 1.4 `REJECT` (variable length — packed bit array)
A precomputed line-of-sight table between every pair of sectors used by the AI.
Stored as a packed bit matrix of `ceil(sector_count² / 8)` bytes. Bit `i*n + j`
is set when sector `i` cannot see sector `j`. Requires knowing the sector count to
interpret. The parser should return a `RejectTable` that supports an efficient
`can_see(sector_a, sector_b) -> bool` query.

---

## Phase 2 — Palette and colormap ✓ DONE

These two lumps are the root of all colour in Doom. They must be parsed before
any image data can be decoded.

### 2.1 `PLAYPAL` ✓
- [x] `Playpal` wrapping `Box<[[[u8;3];256];14]>`, `parse_playpal`, `get(palette, color)`, `palette(p)`, `palettes()`

### 2.2 `COLORMAP` ✓
- [x] `Colormap` wrapping `Box<[[u8;256];34]>`, `parse_colormap`, `get(map, color)`, `map(m)`, `maps()`

---

## Phase 3 — Texture composition system ✓ DONE

Doom's "composed texture" system builds wall textures by layering named patches
on a canvas. All three lumps must be understood together before any wall texture
can be decoded.

### 3.1 `PNAMES` ✓
- [x] `Pnames` newtype wrapping `Vec<[u8;8]>`, `parse_pnames`, `len`, `is_empty`, `get`, `name_str`, `iter`

### 3.2 `TEXTURE1` / `TEXTURE2` ✓
- [x] `PatchDef { origin_x, origin_y, pname_index, step_dir, colormap }` (10-byte binread)
- [x] `WadTexture { name, masked, width, height, patches: Vec<PatchDef> }`, `name_str()`
- [x] `parse_textures` handles both lumps; validates offset table and per-texture patch list bounds

---

## Phase 4 — Image decoders ✓ DONE

With palette, colormap, and texture definitions in hand, actual pixel data can be
decoded into palette-index images suitable for rendering or export.

### 4.1 Doom picture format (patches, sprites, HUD graphics) ✓
Column-based run-length encoded format. Header: `width: u16`, `height: u16`,
`left_offset: i16`, `top_offset: i16`; followed by `width` column offsets (`u32`);
then for each column a sequence of posts (`top_delta`, `length`, skip, pixels, skip).
- [x] `DoomPicture { width, height, left_offset, top_offset, pixels: Vec<Option<u8>> }`
- [x] `Wad::parse_picture(lump) -> Result<DoomPicture, WadError>` — column-major RLE decoder
- [x] `DoomPicture::get(col, row) -> Option<u8>`

### 4.2 Flat decoder (`F_START`/`F_END` namespace) ✓
Always 64 × 64 = 4096 raw palette-index bytes. No header, no compression.
- [x] `Flat { pixels: Box<[u8; 4096]> }` — boxed to avoid stack pressure
- [x] `FLAT_DIM`, `FLAT_SIZE` constants
- [x] `Wad::parse_flat(lump) -> Result<Flat, WadError>`
- [x] `Flat::get(col, row) -> Option<u8>`

### 4.3 Sprite namespace (`S_START`/`S_END`) ✓
Sprites use the same Doom picture format as patches — no separate implementation.
The decoder is identical to 4.1; the distinction is only in lump naming convention
(e.g. `TROOA1`, `TROOA2A8`).
- [x] Covered by `parse_picture`; integration-tested against all S_START/S_END lumps

### 4.4 Composite texture renderer ✓
Combines `WadTexture` patch definitions with the picture decoder to produce a
fully composited palette-index canvas.
- [x] `RenderedTexture { width, height, pixels: Vec<Option<u8>> }` — `None` = transparent
- [x] `Wad::render_texture(texture, pnames) -> Result<RenderedTexture, WadError>`
- [x] `RenderedTexture::get(col, row) -> Option<u8>`
- [x] Patches clipped to canvas bounds; later patches overwrite earlier ones

---

## Phase 5 — Write support ✓ DONE

Enables creating and modifying WAD files in memory, then serialising back to bytes.

### 5.1 `Wad::builder` / in-memory mutation ✓
- [x] `WadBuilder::new(kind)` — empty builder
- [x] `Wad::builder()` — pre-populated from all existing lumps
- [x] `add_lump(name, data)`, `add_marker(name)` — append lumps
- [x] `replace_lump(name, data) -> bool` — replaces last match (PWAD semantics)
- [x] `remove_lump(name) -> bool` — removes last match
- [x] `lump_count() -> usize`

### 5.2 WAD serialisation ✓
- [x] `WadBuilder::build() -> Vec<u8>` — canonical layout: header → data → directory
- [x] `Wad::to_bytes() -> Vec<u8>` — shorthand for `self.builder().build()`
- [x] `WadKind::magic() -> [u8; 4]`

### 5.3 Individual lump serialisers ✓
- [x] `#[binrw]` + `#[brw(little)]` on all geometry structs: `Thing`, `LineDef`, `SideDef`, `Vertex`, `Sector`, `Seg`, `SSector`, `Node`
- [x] Write-side maps for the two mapped fields: `Seg::flip` (`bool → u16`) and `LineDef::sidedef_back` (`Option<u16> → u16`)

---

## Phase 6 — CLI enhancements ✓ DONE

Expose the library's capabilities through the `rwad` binary.

### 6.1 `dump <file> <lump>` subcommand ✓
Prints a human-readable table of all records in any supported lump. Lump type is
auto-detected from the name; falls back to a summary for unknown lumps.
- [x] `THINGS` — IDX / X / Y / ANGLE / TYPE / FLAGS
- [x] `LINEDEFS` — IDX / V1 / V2 / FLAGS / SPECIAL / TAG / FRONT / BACK
- [x] `SIDEDEFS` — IDX / X_OFF / Y_OFF / SECTOR / UPPER / LOWER / MIDDLE
- [x] `VERTEXES` — IDX / X / Y
- [x] `SECTORS` — IDX / FLOOR / CEIL / LIGHT / SPECIAL / TAG / FLOOR_TEX / CEIL_TEX
- [x] `SEGS` — IDX / V1 / V2 / ANGLE / LINEDEF / FLIP / OFFSET
- [x] `SSECTORS` — IDX / COUNT / FIRST_SEG
- [x] `NODES` — IDX / PART_X / PART_Y / DX / DY / CHILD_R (`SS:n` or `ND:n`) / CHILD_L
- [x] `BLOCKMAP` — grid summary + non-empty block linedef lists
- [x] `PNAMES` — IDX / NAME
- [x] `TEXTURE1` / `TEXTURE2` — IDX / NAME / WIDTH / HEIGHT / MASKED / PATCHES
- [x] `PLAYPAL` — palette preview (first 8 colours per palette)
- [x] `COLORMAP` — map preview (first 16 remapped indices per map)
- [x] Unknown lumps — name + size printed with no-decoder note

### 6.2 `export-flat <file> <name>` / `export-patch <file> <name>` subcommands ✓
Decode and export a named lump to a PNG using PLAYPAL palette 0 for colour mapping.
Falls back to a greyscale ramp if PLAYPAL is absent.
- [x] `export-flat` — 64×64 RGBA PNG (opaque)
- [x] `export-patch` — width×height RGBA PNG (transparent pixels have alpha = 0)
- [x] `-o / --output <path>` optional flag; defaults to `<name>.png` (lowercased)

### 6.3 `export-texture <file> <name>` subcommand ✓
Composites all patches via `render_texture` and writes a RGBA PNG.
- [x] Searches TEXTURE1 then TEXTURE2 for the named texture
- [x] Loads PNAMES automatically
- [x] Transparent texels (no patch coverage) → alpha = 0
- [x] `-o / --output <path>` optional flag; defaults to `<name>.png`

### 6.4 `export-map <file> <name>` subcommand ✓
Renders a top-down automap wireframe of the map geometry as a PNG.
- [x] Tight AABB scaling with 3 % padding; square canvas (default 1024 px)
- [x] `--size N` flag to override canvas size
- [x] Colour key: one-sided = white, two-sided = dark grey, secret (flag `0x20`) = gold
- [x] Bresenham line rasteriser (no external drawing crate)
- [x] `-o / --output <path>` optional flag; defaults to `<name>.png`
