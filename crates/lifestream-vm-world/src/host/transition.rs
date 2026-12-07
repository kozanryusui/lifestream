//! Defines module and vehicle operations that remain owned by the world host.
//!
//! Requests latch synchronously. The VM waits only where its instruction contract
//! requires it; module completion and vehicle simulation follow their own phases.

use anyhow::{bail, Result};
use lifestream_formats::world::WorldFieldDestination;

/// Selects how the chocobo route actors follow a computed path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChocoboRouteChoice {
    /// Choice 1 moves the group forward along the route.
    GroupForward,
    /// Choice 2 moves the group backward along the route.
    GroupReverse,
    /// Choice 3 moves the lone chocobo forward along the route.
    SoloChocobo,
}

impl ChocoboRouteChoice {
    /// Decodes a script route choice.
    pub fn from_raw(raw: i32) -> Result<Self> {
        Ok(match raw {
            1 => Self::GroupForward,
            2 => Self::GroupReverse,
            3 => Self::SoloChocobo,
            _ => bail!("chocobo route choice outside 1..=3"),
        })
    }
}

/// Selects a vehicle operation that may change the player-controlled entity.
#[derive(Debug, Clone, Copy)]
pub enum VehicleCommand {
    /// Starts interaction with another enabled entity when native gates permit it.
    Interact,
    /// Requests vehicle dismount or landing.
    Dismount,
}

/// Describes a native world transition or control change.
#[derive(Debug, Clone)]
pub enum TransitionCommand {
    /// Sets the player-control gate owned by world scripts.
    Control(
        /// Whether script owner 3 permits player controls.
        bool,
    ),
    /// Stages a battle, enabling world music and selecting music state 4.
    Battle(
        /// Native battle argument before the battle owner adds mode flags.
        i32,
    ),
    /// Stages a validated field destination.
    Field(
        /// Destination pair and entrance selected by the script.
        WorldFieldDestination,
    ),
    /// Enables the Midgar Zolom, initializing its trail when previously disabled.
    EnableZolom,
    /// Enables ordinary random encounters.
    Encounters(
        /// Whether the random-encounter latch is enabled.
        bool,
    ),
    /// Sets chocobo sequence state 3 after suppressing the selected script owner.
    ChocoboStateThree,
    /// Sets Tiny Bronco flight permission.
    TinyBroncoFlight(
        /// Whether scripted flight is permitted.
        bool,
    ),
    /// Starts the special surfacing transition.
    Surface,
    /// Requests world reinitialization with an incoming field destination.
    Reinitialize(
        /// Incoming world destination in 0 through 64 retained by the module owner.
        u8,
    ),
    /// Requests chocobo route construction after terrain availability.
    ChocoboRoute,
    /// Changes chocobo encounter sequence behavior.
    ChocoboChoice(
        /// Selected route actor group and direction.
        ChocoboRouteChoice,
    ),
    /// Sets battle timer seconds and enables its outgoing battle-argument flag.
    BattleTimer(
        /// Native timer seconds supplied by the script.
        i32,
    ),
}
