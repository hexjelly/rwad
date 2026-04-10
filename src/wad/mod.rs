mod blockmap;
mod builder;
mod colormap;
mod error;
mod flat;
mod header;
mod kind;
mod linedefs;
mod loader;
mod lump;
mod map;
mod nodes;
mod picture;
mod playpal;
mod pnames;
mod reject;
mod render;
mod sectors;
mod segs;
mod sidedefs;
mod ssectors;
mod textures;
mod things;
mod vertexes;

pub use blockmap::Blockmap;
pub use builder::WadBuilder;
pub use colormap::{COLORMAP_COUNT, COLORMAP_SIZE, Colormap, ENTRIES_PER_MAP};
pub use error::WadError;
pub use flat::{FLAT_DIM, FLAT_SIZE, Flat};
pub use header::WadHeader;
pub use kind::WadKind;
pub use linedefs::LineDef;
pub use lump::WadLump;
pub use map::MapLumps;
pub use nodes::{CHILD_IS_SUBSECTOR, Node};
pub use picture::DoomPicture;
pub use playpal::{COLORS_PER_PALETTE, PALETTE_COUNT, PLAYPAL_SIZE, Playpal};
pub use pnames::Pnames;
pub use reject::RejectTable;
pub use render::RenderedTexture;
pub use sectors::Sector;
pub use segs::Seg;
pub use sidedefs::SideDef;
pub use ssectors::SSector;
pub use textures::{PatchDef, WadTexture};
pub use things::Thing;
pub use vertexes::Vertex;

pub struct Wad {
    pub header: WadHeader,
    pub kind: WadKind,
    lumps: Vec<WadLump>,
    raw_data: Vec<u8>,
}
