//! Walkmesh parsing for FF7 field files.
//!
//! The walkmesh defines the navigable surface of a field as a triangle mesh.
//! Each [`Sector`] is a triangle with up to 3 neighbor indices (one per edge).
//! A neighbor index of `0xFFFF` means that edge is a wall (no adjacent sector).
//!
//! The binary format stores triangles and connections in two parallel arrays.
//! [`WalkmeshSection`] keeps both arrays as stored and writes them back
//! without loss; [`WalkmeshSection::sectors`] zips them for consumers.
//!
use crate::common::geometry::TriangleI16;
use binrw::binrw;

#[binrw]
#[derive(Debug)]
/// Walkmesh section with sector geometry and connections.
pub struct WalkmeshSection {
    #[br(temp)]
    #[bw(try_calc = u32::try_from(triangles.len()))]
    triangle_count: u32,
    /// Triangles in native field coordinates.
    #[br(count = triangle_count)]
    pub triangles: Vec<TriangleI16>,
    /// Adjacent triangle index for each edge of each triangle; `0xFFFF` marks
    /// a wall. Has the same length as [`WalkmeshSection::triangles`].
    #[br(count = triangle_count)]
    #[bw(assert(access.len() == triangles.len(), "walkmesh access list differs from the triangle list"))]
    pub access: Vec<[u16; 3]>,
}

impl WalkmeshSection {
    /// Returns the triangles with their neighbors as sectors.
    pub fn sectors(&self) -> Vec<Sector> {
        std::iter::zip(&self.triangles, &self.access)
            .map(|(s, c)| Sector {
                area: s.clone(),
                connections: c
                    .iter()
                    .map(|&c| if c == 0xFFFF { None } else { Some(c) })
                    .collect(),
            })
            .collect()
    }
}

#[derive(Debug)]
/// Walkmesh sector with triangle geometry and neighbor indices.
pub struct Sector {
    /// Triangle area for the sector.
    pub area: TriangleI16,
    /// Neighbor indices for each edge (None if no neighbor).
    pub connections: Vec<Option<u16>>,
}
