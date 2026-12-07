//! Map-domain commands.

use crate::command::common::FieldRotation;
use crate::opcode::{MapDisplayMode, MinigameType, MinigameValue};

/// Spawn placement carried by a field transition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MapJumpSpawn {
    /// Target X coordinate in field units in Bevy field space.
    pub x: i16,
    /// Target Y coordinate in field units in Bevy field space.
    pub y: i16,
    /// Target walkmesh triangle id in the destination field.
    pub walkmesh: u16,
    /// Target facing direction using the raw `0..=255` full-turn representation.
    pub direction: FieldRotation,
}

/// A map command for the host.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MapCommand {
    /// Start a field transition.
    MapJump {
        /// Target map id indexed into the map list.
        field: u16,
        /// Target spawn placement, or [`None`] when destination init scripts place the player.
        spawn: Option<MapJumpSpawn>,
    },
    /// Set whether automatic exit-line transitions may start.
    SetExitTriggersEnabled {
        /// Whether exit triggers may emit field transitions.
        enabled: bool,
    },
    /// Start a minigame with a return destination.
    StartMinigame {
        /// Return map id indexed into the map list.
        map_id: u16,
        /// Return X coordinate in field units in Bevy field space.
        x: i16,
        /// Return Y coordinate in field units in Bevy field space.
        y: i16,
        /// Return walkmesh triangle id in the destination field.
        walkmesh: u16,
        /// Minigame parameter byte also used as the raw return direction.
        game_value: MinigameValue,
        /// Minigame module requested by the script.
        game_type: MinigameType,
    },
    /// Shows or hides the map presentation helpers; `MPDSP` sends it.
    SetMapDisplayMode {
        /// Visibility-helper presentation mode selected by the script.
        mode: MapDisplayMode,
    },
}
