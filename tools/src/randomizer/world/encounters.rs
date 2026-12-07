//! Collects the world encounter areas that the components of a flood cover.
//!
//! A random encounter rolls only on a triangle whose special value permits
//! encounters, and its formations come from the encounter area of that
//! triangle. Wild chocobo formations need the chocobo flag of the triangle
//! as well. [`by_component`] collects both per flood component with the
//! terrain types, which select the table of an area; [`super::enemies`]
//! derives the world enemies of a region from them.

use super::flood::Labels;
use super::grid::Grid;
use super::surface::Surface;

use lifestream_formats::world::terrain::attributes::{TerrainType, TriangleSpecial};
use std::collections::{BTreeSet, HashMap};

/// Names the travel modes in which random encounters roll.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Travel {
    /// On foot; wild chocobo formations need the Chocobo Lure.
    Foot,
    /// In the Buggy, which meets no wild chocobos.
    Buggy,
}

/// Holds the encounter areas of the covered triangles that permit encounters.
#[derive(Clone, Default)]
pub struct Coverage {
    /// Encounter areas 0 to 31.
    pub areas: BTreeSet<u8>,
    /// Encounter areas of the triangles with the chocobo flag.
    pub chocobo_areas: BTreeSet<u8>,
    /// Encounter area and terrain type pairs of the covered triangles.
    pub terrains: BTreeSet<(u8, TerrainType)>,
    /// Encounter area and terrain type pairs of the covered triangles with
    /// the chocobo flag.
    pub chocobo_terrains: BTreeSet<(u8, TerrainType)>,
}

impl Coverage {
    /// Adds the areas of another coverage.
    pub fn add(&mut self, other: &Coverage) {
        self.areas.extend(&other.areas);
        self.chocobo_areas.extend(&other.chocobo_areas);
        self.terrains.extend(&other.terrains);
        self.chocobo_terrains.extend(&other.chocobo_terrains);
    }
}

/// Returns the coverage of every component of a flood.
///
/// A component without triangles that permit encounters has no entry.
pub fn by_component(grid: &Grid, surface: &Surface, labels: &Labels) -> HashMap<u32, Coverage> {
    let mut found: HashMap<u32, Coverage> = HashMap::new();
    for (node, data) in grid.nodes.iter().enumerate() {
        let (Some(component), Some(face)) = (labels.of(node), surface.face(data.face)) else {
            continue;
        };
        if face.special != TriangleSpecial::EncounterEligible {
            continue;
        }
        let coverage = found.entry(component).or_default();
        let pair = (face.encounter_area, face.terrain);
        coverage.areas.insert(face.encounter_area);
        coverage.terrains.insert(pair);
        if face.chocobo {
            coverage.chocobo_areas.insert(face.encounter_area);
            coverage.chocobo_terrains.insert(pair);
        }
    }
    found
}
