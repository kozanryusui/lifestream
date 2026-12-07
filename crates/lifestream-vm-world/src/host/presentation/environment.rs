//! Defines environmental zone, palette, and terrain presentation changes.
//!
//! The host retains the selected zone across requests. Lighting and geometry
//! consume this state in their later world phases.

use anyhow::{bail, Result};
pub use lifestream_formats::world::terrain::stage::TerrainStage;

/// Selects the ridden chocobo palette and terrain access.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChocoboColor {
    /// Selector 0 uses yellow coloring.
    Yellow,
    /// Selector 1 uses green coloring.
    Green,
    /// Selector 2 uses blue coloring.
    Blue,
    /// Selector 3 uses black coloring.
    Black,
    /// Selector 4 uses gold coloring.
    Gold,
}

impl ChocoboColor {
    /// Decodes the color selector used by world scripts.
    pub fn from_raw(raw: i32) -> Result<Self> {
        Ok(match raw {
            0 => Self::Yellow,
            1 => Self::Green,
            2 => Self::Blue,
            3 => Self::Black,
            4 => Self::Gold,
            _ => bail!("chocobo color outside 0..=4"),
        })
    }
}

/// Selects the displayed submarine palette.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SubmarineColor {
    /// Selector 0 uses red coloring.
    Red,
    /// Selector 1 uses gray coloring.
    Gray,
}

impl SubmarineColor {
    /// Decodes the color selector used by world scripts.
    pub fn from_raw(raw: i32) -> Result<Self> {
        Ok(match raw {
            0 => Self::Red,
            1 => Self::Gray,
            _ => bail!("submarine color outside 0..=1"),
        })
    }
}

/// Selects an environmental mutation and its native argument units.
#[derive(Debug, Clone)]
pub enum EnvironmentCommand {
    /// Selects zone 0 through 15 and optionally changes color activity.
    SelectZone {
        /// Native zone ID checked by the host.
        zone: i32,
        /// New zone activity; absence preserves the current state.
        active: Option<bool>,
    },
    /// Sets the selected zone's coarse position within 36 by 28 meshes.
    ZoneMesh {
        /// Native X mesh coordinate checked by the host.
        x: i32,
        /// Native Z mesh coordinate checked by the host.
        z: i32,
    },
    /// Sets the selected zone's low thirteen coordinate bits.
    ZoneLocal {
        /// Native X within-mesh units.
        x: u16,
        /// Native Z within-mesh units.
        z: u16,
    },
    /// Sets selected zone light RGB bytes.
    Light(
        /// Red, green, and blue in 0 through 255.
        [u8; 3],
    ),
    /// Sets selected zone transition dimensions scaled by 0x400 by its consumer.
    Radii {
        /// Native transition-width argument before world-unit scaling.
        width: i32,
        /// Native inner-radius argument before world-unit scaling.
        inner: i32,
    },
    /// Sets a selected zone's upper or lower sky-gradient RGB bytes.
    Sky {
        /// Whether this changes the upper rather than lower gradient.
        upper: bool,
        /// Red, green, and blue in 0 through 255.
        color: [u8; 3],
    },
    /// Sets script-controlled terrain replacement independently of model theme.
    TerrainStage(
        /// Effective surface geometry selected by the replacement command.
        TerrainStage,
    ),
    /// Sets the ridden chocobo color and terrain access.
    ChocoboColor(
        /// Selected chocobo palette and terrain access.
        ChocoboColor,
    ),
    /// Selects the submarine color.
    SubmarineColor(
        /// Selected submarine palette.
        SubmarineColor,
    ),
    /// Enables Meteor presentation.
    Meteor(
        /// Whether the Meteor visibility latch is enabled.
        bool,
    ),
}
