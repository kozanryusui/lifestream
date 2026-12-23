//! Converts hit sounds into scope-owned sound requests after delayed script sounds.
//!
//! A hit sound and a delayed actor sound can fall on the same battle frame, as
//! in Cid's attack. Both play on channel 1, where the last request keeps the
//! channel. The hit sound is requested last, so it is the one that plays.

use super::{SoundAnchor, SoundRequest, VoiceMode, VoiceSlot};
use crate::presentation::reveal::ResultSound;

use bevy::prelude::*;

/// Requests the pending hit sounds in [`FixedUpdate`].
///
/// Runs after [`delayed::advance`](super::delayed::advance) and before effect
/// execution, on the frame that delivers the hit.
pub(crate) fn spawn(mut commands: Commands, sounds: Query<(Entity, &ResultSound)>) {
    for (entity, result) in &sounds {
        commands
            .entity(entity)
            .remove::<ResultSound>()
            .insert(SoundRequest {
                anchor: SoundAnchor::Actor {
                    actor: result.target,
                },
                sound: result.sound,
                mode: VoiceMode::Once,
                slot: VoiceSlot::Effect,
            });
    }
}
