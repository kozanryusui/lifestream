//! Decides what happens to caught chocobos.
//!
//! [`WorldChocoboCatch`] is written by plugins and read before each script
//! pass. In the vanilla game a caught chocobo goes to the farm pens when the
//! player sends it there on dismount, or runs off. A kept chocobo stays on the
//! map instead. A stable chocobo out on the map always wins over a wild one:
//! when the world map starts with a stable chocobo color set, the wild
//! chocobo and a pending catch are removed. Chocobos ridden out of the farm
//! stables do not use the transfer.

use lifestream_vm_world::CaughtChocobo;

use bevy::prelude::*;

/// Selects what a dismounted wild chocobo does.
///
/// Plugins write it at any time; the world map copies it before each script
/// pass. The default is the vanilla farm transfer.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorldChocoboCatch {
    /// What a dismounted wild chocobo does; [`CaughtChocobo::Kept`] also
    /// makes a stable chocobo on the map remove the wild one at world start.
    pub caught: CaughtChocobo,
}

impl Default for WorldChocoboCatch {
    fn default() -> Self {
        Self {
            caught: CaughtChocobo::FarmTransfer,
        }
    }
}
