//! Names spatial feedback categories accepted by the console host.
//!
//! Answers are supplied by the operator and logged with the actual query target.
//! They do not establish terrain or heading implementation coverage.

use anyhow::{bail, Result};

/// Selects the query family receiving an explicit inspection answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum SpatialAnswer {
    /// Supplies zone distance in native world units divided by 32.
    ZoneDistance,
    /// Supplies model distance in native world units divided by 16.
    ModelDistance,
    /// Supplies point distance in native world units divided by 16.
    PointDistance,
    /// Supplies zone heading in 256 units per revolution.
    ZoneHeading,
}

impl SpatialAnswer {
    /// Resolves an explicit console query-family name.
    pub(super) fn parse(name: &str) -> Result<Self> {
        Ok(match name {
            "zone-distance" => Self::ZoneDistance,
            "model-distance" => Self::ModelDistance,
            "point-distance" => Self::PointDistance,
            "zone-heading" => Self::ZoneHeading,
            _ => bail!("unknown spatial feedback {name}"),
        })
    }
}
