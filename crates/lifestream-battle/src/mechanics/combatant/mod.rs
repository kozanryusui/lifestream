//! Identifies battle actors and preserves their formation origin.
//!
//! Scene construction assigns identities for the accepted roster. Presentation
//! and later combat systems bind through those identities. The battle scene owns
//! the roster; teardown removes its entities and identity mappings together.

pub(crate) mod affinities;
pub(crate) mod cover;
pub(crate) mod enemy;
pub(crate) mod limit;
pub(crate) mod modifiers;
pub(crate) mod party;
pub(crate) mod reward;
pub(crate) mod script_stats;
pub(crate) mod state;
pub(crate) mod status;
pub(crate) mod support;
pub(crate) mod transform;

use bevy::prelude::*;
use lifestream_formats::CharacterId;
use lifestream_state::ActivePartySlot;
use std::collections::BTreeMap;

/// Identifies an actor within the accepted battle session.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct ActorId {
    /// Scene-assigned roster index, stable throughout the actor's lifetime.
    pub value: u16,
}

/// Identifies the source of a scene actor.
#[derive(Clone, Debug)]
pub(crate) enum ActorSource {
    /// Displays a caller-selected model outside formation placement.
    Preview,
    /// Binds a character occupying a persistent party slot.
    Party {
        /// Persistent party position, retained across battle roster ordering.
        slot: ActivePartySlot,
        /// Playable identity used for persistent result updates.
        character: CharacterId,
    },
    /// Binds an occupied enemy formation slot.
    Enemy {
        /// Zero-based scene formation slot, constrained to zero through five.
        slot: u8,
        /// Enemy definition ID supplied by the formation.
        enemy: u16,
    },
}

impl ActorSource {
    /// Returns the original's actor index: party slots 0..=2, enemy formation slots `4 + slot`.
    ///
    /// Preview models have no index.
    pub(crate) fn original_index(&self) -> Option<u16> {
        match self {
            Self::Party { slot, .. } => Some(slot.index() as u16),
            Self::Enemy { slot, .. } => Some(4 + u16::from(*slot)),
            Self::Preview => None,
        }
    }
}

/// Binds the scene entity to an actor identity and its formation source.
#[derive(Component)]
pub(crate) struct ActorIdentity {
    /// Roster-owned identity, authoritative until scene teardown.
    pub id: ActorId,
    /// Formation-owned source, preserved when presentation is replaced.
    pub source: ActorSource,
}

/// Holds scene entities in actor identity order.
#[derive(Component)]
pub(crate) struct BattleRoster {
    /// Scene-owned entities keyed by identities, authoritative until teardown.
    pub actors: BTreeMap<ActorId, Entity>,
}
