//! Defines the shuffle of world map entrances that the world map and the
//! fields apply.
//!
//! [`WorldEntranceShuffle`] maps each shuffled trigger destination to the area
//! that it enters. The world map applies it to every field request before the
//! locks, the overrides and the destination table. The fields apply the
//! inverse to world arrivals, so the party leaves an area through the trigger
//! it entered by. The vanilla game leaves it empty. [`WorldEntranceChecked`]
//! reports each trigger that the party tries to enter.

use bevy::prelude::*;
use lifestream_formats::world::{FieldEntrySelection, WorldFieldDestination};
use log::error;
use std::collections::BTreeMap;

/// Reports a world map entrance that the party tried to enter.
///
/// The world map writes it when the party reaches a field trigger, also when
/// a lock refuses the entrance. Repeated tries write it again. The
/// randomizer reads it to list the found entrances.
#[derive(Message, Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorldEntranceChecked {
    /// Trigger destination, 1 to 64 as the world scripts number them, before
    /// the shuffle maps it to an area.
    pub trigger: u8,
}

/// Lists the shuffled world map entrances.
///
/// The owner, for example a randomizer session, writes it at any time. The
/// world map reads it before each script pass; field exits read it when they
/// hand the party to the world map.
#[derive(Resource, Debug, Clone, Default, PartialEq, Eq)]
pub struct WorldEntranceShuffle {
    /// Area destination per trigger destination, both 1 to 64 as the world
    /// scripts number them. The map is a permutation of its keys; a
    /// destination without an entry enters its own area.
    pub areas: BTreeMap<u8, u8>,
    /// Entrance of an area for triggers that lead to another area. The
    /// owner keeps it equal to the entrance that the area's own trigger
    /// selects at the current game state; areas without an entry use the
    /// first entrance.
    pub selections: BTreeMap<u8, FieldEntrySelection>,
}

impl WorldEntranceShuffle {
    /// Returns the destination that a field request of a trigger enters.
    ///
    /// A shuffled trigger enters its area with the selection of
    /// [`Self::selections`]; other triggers keep their request.
    pub fn area(&self, trigger: &WorldFieldDestination) -> WorldFieldDestination {
        let Some(area) = self
            .areas
            .get(&trigger.number())
            .filter(|area| **area != trigger.number())
        else {
            return trigger.clone();
        };
        let second = self.selections.get(area) == Some(&FieldEntrySelection::Second);
        let code = (u16::from(*area) << 8) | u16::from(second);
        WorldFieldDestination::try_from(code).unwrap_or_else(|failure| {
            error!("Shuffled world entrance {area}: {failure:#}");
            trigger.clone()
        })
    }

    /// Returns the world arrival of a field exit to arrival `exit`, 1 to 63.
    ///
    /// An exit of an area arrives at the trigger that leads to the area;
    /// other arrivals stay.
    pub fn arrival(&self, exit: u16) -> u16 {
        self.areas
            .iter()
            .find(|(_, area)| u16::from(**area) == exit)
            .map_or(exit, |(trigger, _)| u16::from(*trigger))
    }
}
