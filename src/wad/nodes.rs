use binrw::{BinRead, binrw};
use std::io::Cursor;

use super::Wad;
use super::WadError;
use super::WadLump;

/// Bit mask applied to a BSP child index to test whether it is a subsector.
///
/// When the high bit of `child_right` or `child_left` is set, the lower 15 bits
/// are an index into the `SSECTORS` array. When the high bit is clear, they are
/// an index into the `NODES` array — a recursive interior node.
pub const CHILD_IS_SUBSECTOR: u16 = 0x8000;

/// A single entry from a Doom `NODES` lump.
///
/// The `NODES` lump stores the binary space partition (BSP) tree used by the
/// renderer to decide which subsectors (and therefore which walls) are visible
/// from the player's position. Each node splits the map in half with a
/// partition line and records precomputed bounding boxes for both halves so
/// the renderer can quickly cull invisible subtrees.
///
/// Each record is exactly 28 bytes on disk, little-endian:
/// ```text
/// offset  field          type   description
///  0      partition_x    i16    x of a point on the partition line
///  2      partition_y    i16    y of a point on the partition line
///  4      delta_x        i16    dx direction of the partition line
///  6      delta_y        i16    dy direction of the partition line
///  8      bbox_right[4]  i16×4  right child AABBs: [top, bottom, left, right]
/// 16      bbox_left[4]   i16×4  left  child AABBs: [top, bottom, left, right]
/// 24      child_right    u16    right child index (bit 15 → subsector)
/// 26      child_left     u16    left  child index (bit 15 → subsector)
/// ```
#[binrw]
#[derive(Debug, Clone, PartialEq, Eq)]
#[brw(little)]
pub struct Node {
    /// X coordinate of the point on the partition line.
    pub partition_x: i16,
    /// Y coordinate of the point on the partition line.
    pub partition_y: i16,
    /// X component of the partition line direction vector.
    pub delta_x: i16,
    /// Y component of the partition line direction vector.
    pub delta_y: i16,
    /// Axis-aligned bounding box of the right subtree: `[top, bottom, left, right]`.
    pub bbox_right: [i16; 4],
    /// Axis-aligned bounding box of the left subtree: `[top, bottom, left, right]`.
    pub bbox_left: [i16; 4],
    /// Right child index.  High bit set → subsector leaf; clear → interior node.
    pub child_right: u16,
    /// Left child index.  High bit set → subsector leaf; clear → interior node.
    pub child_left: u16,
}

impl Node {
    /// Returns `true` if the right child is a subsector (BSP leaf).
    #[inline]
    pub fn right_is_subsector(&self) -> bool {
        self.child_right & CHILD_IS_SUBSECTOR != 0
    }

    /// Returns `true` if the left child is a subsector (BSP leaf).
    #[inline]
    pub fn left_is_subsector(&self) -> bool {
        self.child_left & CHILD_IS_SUBSECTOR != 0
    }

    /// The right child index with the subsector flag stripped out.
    #[inline]
    pub fn right_index(&self) -> u16 {
        self.child_right & !CHILD_IS_SUBSECTOR
    }

    /// The left child index with the subsector flag stripped out.
    #[inline]
    pub fn left_index(&self) -> u16 {
        self.child_left & !CHILD_IS_SUBSECTOR
    }
}

/// The size of a single `Node` record on disk.
const NODE_SIZE: usize = 28;

impl Wad {
    /// Parses the `NODES` lump and returns a `Vec<Node>`.
    ///
    /// Returns [`WadError::LumpOutOfBounds`] if the lump data can't be read,
    /// or [`WadError::Parse`] if the bytes are malformed (e.g. not a multiple
    /// of 28 bytes).
    pub fn parse_nodes(&self, lump: &WadLump) -> Result<Vec<Node>, WadError> {
        let data = self.lump_data(lump)?;
        if data.len() % NODE_SIZE != 0 {
            return Err(binrw::Error::AssertFail {
                pos: data.len() as u64,
                message: format!(
                    "NODES lump size {} is not a multiple of {} bytes",
                    data.len(),
                    NODE_SIZE
                ),
            }
            .into());
        }
        let count = data.len() / NODE_SIZE;
        let mut cursor = Cursor::new(data);
        (0..count)
            .map(|_| Node::read(&mut cursor).map_err(WadError::from))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write_i16_le(v: i16) -> [u8; 2] {
        v.to_le_bytes()
    }

    fn write_u16_le(v: u16) -> [u8; 2] {
        v.to_le_bytes()
    }

    fn make_node_bytes(node: &Node) -> Vec<u8> {
        let mut b = Vec::with_capacity(NODE_SIZE);
        b.extend_from_slice(&write_i16_le(node.partition_x));
        b.extend_from_slice(&write_i16_le(node.partition_y));
        b.extend_from_slice(&write_i16_le(node.delta_x));
        b.extend_from_slice(&write_i16_le(node.delta_y));
        for &v in &node.bbox_right {
            b.extend_from_slice(&write_i16_le(v));
        }
        for &v in &node.bbox_left {
            b.extend_from_slice(&write_i16_le(v));
        }
        b.extend_from_slice(&write_u16_le(node.child_right));
        b.extend_from_slice(&write_u16_le(node.child_left));
        b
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
    fn roundtrip_single_node() {
        let expected = Node {
            partition_x: 100,
            partition_y: -200,
            delta_x: 64,
            delta_y: 0,
            bbox_right: [512, -512, -256, 256],
            bbox_left: [512, -512, -512, 0],
            child_right: 0x8001, // subsector 1
            child_left: 0,       // node 0
        };
        let data = make_node_bytes(&expected);
        let mut name = [0u8; 8];
        name[..5].copy_from_slice(b"NODES");
        let wad = make_wad_with_lump(&name, &data);
        let nodes = wad.parse_nodes(&wad.lumps()[0]).expect("parse failed");

        assert_eq!(nodes.len(), 1);
        assert_eq!(nodes[0], expected);
        assert!(nodes[0].right_is_subsector());
        assert!(!nodes[0].left_is_subsector());
        assert_eq!(nodes[0].right_index(), 1);
        assert_eq!(nodes[0].left_index(), 0);
    }

    #[test]
    fn child_flag_helpers() {
        let node = Node {
            partition_x: 0,
            partition_y: 0,
            delta_x: 1,
            delta_y: 0,
            bbox_right: [0; 4],
            bbox_left: [0; 4],
            child_right: CHILD_IS_SUBSECTOR | 42,
            child_left: 7,
        };
        assert!(node.right_is_subsector());
        assert!(!node.left_is_subsector());
        assert_eq!(node.right_index(), 42);
        assert_eq!(node.left_index(), 7);
    }

    #[test]
    fn rejects_bad_size() {
        let mut name = [0u8; 8];
        name[..5].copy_from_slice(b"NODES");
        // 30 bytes is not divisible by 28
        let data = vec![0u8; 30];
        let wad = make_wad_with_lump(&name, &data);
        assert!(wad.parse_nodes(&wad.lumps()[0]).is_err());
    }
}
