//! Defines the world arrival that field, world and save loaders request.
//!
//! The scene stack in [`crate::scene`] records which scene owns gameplay.

use bevy::prelude::*;
use lifestream_state::{WorldMapKind, WorldResourceSelection};

/// Retains a requested world arrival until acceptance and then for the active session.
/// Transition and save loaders insert it; lifecycle acceptance consumes the resource.
#[derive(Resource, Debug, Clone)]
pub enum WorldArrival {
    /// A field or world transition supplies an incoming world destination.
    Field {
        /// Incoming world destination, distinct from a packed outgoing field code.
        destination: u16,
    },
    /// A submarine dive or surface request replaces the world family with context zero.
    FamilyTransition {
        /// Destination family selected by the travel owner.
        family: WorldMapKind,
    },
    /// Another module returns to the saved world family.
    Other {
        /// Family retained by the previous world session.
        family: WorldMapKind,
    },
    /// A world return after a battle restores saved scene placement with script context one.
    Return {
        /// Family retained by the world snapshot.
        family: WorldMapKind,
        /// Whether the battle ended as an escape or with every enemy fled or removed;
        /// world scripts read it as system variable `0x0a`.
        escaped: bool,
    },
    /// A world-position save restores the selected resources and placement.
    Resume {
        /// Resource choices captured from the accepted world scene.
        selection: WorldResourceSelection,
    },
}
