//! Selects traversal rules for the surface vehicles.
//!
//! World input and terrain resolution use these values on the same fixed tick.
//! Script flags and event dispatch remain in the VM host.

use crate::{model::WorldModel, terrain::TerrainAccess};

/// Names the drivable surface models whose movement differs from foot travel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum VehicleKind {
    /// Model 3: airborne Highwind with terrain-zero landing.
    Highwind,
    /// Model 5: shallow-water Tiny Bronco with optional flight.
    TinyBronco,
    /// Model 6: river-crossing Buggy.
    Buggy,
    /// Model 13: surface and underwater submarine.
    Submarine,
}

impl VehicleKind {
    /// Identifies a drivable model without accepting unrelated world entities.
    pub(crate) fn from_model(model: &WorldModel) -> Option<Self> {
        match model {
            WorldModel::Highwind => Some(Self::Highwind),
            WorldModel::TinyBronco => Some(Self::TinyBronco),
            WorldModel::Buggy => Some(Self::Buggy),
            WorldModel::Submarine => Some(Self::Submarine),
            _ => None,
        }
    }

    /// Returns grounded X/Z movement magnitude in world units per 30 Hz tick.
    pub fn speed(&self) -> f32 {
        match self {
            Self::Highwind => 240.0,
            Self::TinyBronco => 120.0,
            Self::Buggy => 90.0,
            Self::Submarine => 60.0,
        }
    }

    /// Returns the normal grounded terrain permission policy.
    pub(crate) fn terrain_access(&self) -> TerrainAccess {
        match self {
            Self::Highwind => TerrainAccess::Highwind,
            Self::TinyBronco => TerrainAccess::TinyBronco,
            Self::Buggy => TerrainAccess::Buggy,
            Self::Submarine => TerrainAccess::Submarine,
        }
    }

    /// Returns the center-to-edge terrain probe distance in world units.
    pub(crate) fn terrain_radius(&self) -> f32 {
        match self {
            Self::TinyBronco => 350.0,
            Self::Highwind | Self::Buggy | Self::Submarine => 200.0,
        }
    }

    /// Returns the terrain gate for starting a dismount or landing request.
    pub(crate) fn dismount_access(&self) -> TerrainAccess {
        match self {
            Self::Highwind => TerrainAccess::Highwind,
            Self::TinyBronco => TerrainAccess::TinyBronco,
            Self::Buggy => TerrainAccess::BuggyDismount,
            Self::Submarine => TerrainAccess::SubmarineDismount,
        }
    }
}
