//! Converts actor-selected sound delays into scope-owned sound requests.
//!
//! Actor execution captures the sound identifier and invocation owner. Fixed
//! countdown continues during visual pause. Expiry leaves stereo placement and
//! voice lifetime to the sound submission and audio systems.

use super::{SoundAnchor, SoundRequest, VoiceMode, VoiceSlot};
use crate::{
    actor::program::{ActorProgram, ProgramId},
    presentation::action::{ActionPlayback, PlaybackFault},
};

use bevy::prelude::*;
use lifestream_formats::battle::ActorPresentation;

/// Retains an actor sound cue until its fixed delay expires.
#[derive(Component)]
pub(crate) struct DelayedSound {
    /// Scheduling actor invocation authoritative until sound submission or replacement.
    owner: ProgramId,
    /// Stream-selected sound identifier in the sound atlas.
    pub sound: u16,
    /// Worker-owned delay in battle frames; observing zero submits the sound.
    pub remaining: u8,
}

/// Schedules an actor-panned sound under the executing action scope.
///
/// Other presentation operations return false for their scheduling adapter.
pub(crate) fn schedule(
    commands: &mut Commands,
    scope: Entity,
    owner: &ProgramId,
    operation: &ActorPresentation,
) -> bool {
    let ActorPresentation::DelayedSound { delay, sound } = operation else {
        return false;
    };
    commands.spawn((
        DelayedSound {
            owner: *owner,
            sound: *sound,
            remaining: *delay,
        },
        ChildOf(scope),
    ));
    true
}

/// Expires sound delays after actor execution in [`FixedUpdate`].
///
/// The birth update decrements a nonzero delay. Visual pause permits countdown;
/// playback faults hold it. Invocation replacement cancels pending sounds. Expiry
/// produces [`SoundRequest`] for the actor's current render-time stereo placement.
pub(crate) fn advance(
    mut commands: Commands,
    scopes: Query<&ChildOf, With<ActionPlayback>>,
    faults: Query<&PlaybackFault>,
    actors: Query<&ActorProgram>,
    mut workers: Query<(Entity, &mut DelayedSound, &ChildOf)>,
) {
    for (entity, mut worker, parent) in &mut workers {
        let Ok(root) = scopes.get(parent.parent()) else {
            commands.entity(entity).despawn();
            continue;
        };
        if actors
            .get(worker.owner.actor)
            .map_or(true, |program| program.id != worker.owner)
        {
            commands.entity(entity).despawn();
            continue;
        }
        if faults.get(root.parent()).is_ok() {
            continue;
        }
        if worker.remaining != 0 {
            worker.remaining -= 1;
            continue;
        }
        commands.spawn((
            SoundRequest {
                anchor: SoundAnchor::Actor {
                    actor: worker.owner.actor,
                },
                sound: worker.sound,
                // Looping sounds repeat until replaced, such as the helicopter
                // 0xc0 of Rufus's exit stream.
                mode: VoiceMode::Atlas,
                slot: VoiceSlot::Effect,
            },
            ChildOf(parent.parent()),
        ));
        commands.entity(entity).despawn();
    }
}
