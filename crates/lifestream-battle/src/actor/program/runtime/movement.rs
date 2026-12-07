//! Executes actor movement instructions.
//!
//! An actor in a playback scope tries, in order, cover movement, links, target
//! placement and target movement tracks. Other movements schedule a movement
//! track or apply the placement directly. Cue placement also sets the scope's
//! [`CueLatch`]. The first arrangement movement of the battle plays the centered
//! run sound.

use super::{ProgramParams, Root};
use crate::actor::placement::PlacementDataItem;
use crate::actor::{placement, program::state::ActorProgram, tracks};
use crate::presentation::{
    reveal::CueLatch,
    sound::{SoundAnchor, SoundRequest, VoiceMode, VoiceSlot},
};

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_formats::battle::ActorMovement;
use lifestream_types::{SoundChannel, SoundPan};

/// Executes a movement instruction of the actor.
pub(super) fn movement(
    params: &mut ProgramParams,
    state: &mut Root,
    program: &ActorProgram,
    actor: Entity,
    operation: &ActorMovement,
) -> Result<()> {
    let ProgramParams {
        ref mut commands,
        ref participants,
        ref scopes,
        ref cover_subjects,
        ref mut placements,
        ref extents,
        ..
    } = *params;
    let Root {
        entity: root,
        arrangement,
        ref mut run_sound,
        first_side_cleared,
        ..
    } = *state;
    if let Ok(participant) = participants.get(actor) {
        let (bindings, playback, _, _) = scopes
            .get(participant.scope)
            .context("actor playback scope is absent")?;
        if let Ok(subject) = cover_subjects.get(actor) {
            if subject.owner == program.id
                && placement::cover::apply(
                    operation,
                    subject,
                    bindings.acting,
                    placements,
                    extents,
                )?
            {
                return Ok(());
            }
        }
        if placement::link::apply(commands, operation, actor, bindings, placements)? {
            return Ok(());
        }
        // Cue placement also stops the hit turn for the rest of the action.
        if matches!(operation, ActorMovement::PlaceWithCue { .. }) {
            commands.entity(participant.scope).insert(CueLatch);
        }
        if placement::target::apply(
            operation,
            actor,
            &arrangement.layout,
            bindings,
            &playback.plan,
            placements,
            extents,
        )? {
            return Ok(());
        }
        if tracks::schedule_target(
            commands,
            &program.id,
            operation,
            bindings,
            placements,
            extents,
        )? {
            return Ok(());
        }
    }
    // The first arrangement movement of the battle plays the centered run sound.
    if matches!(operation, ActorMovement::MoveArrangementX { .. }) && !*run_sound {
        *run_sound = true;
        commands.entity(root).insert(tracks::ArrangementRunSound);
        commands.spawn((
            SoundRequest {
                anchor: SoundAnchor::Fixed {
                    pan: SoundPan::center(),
                },
                sound: 0x185,
                mode: VoiceMode::Once,
                slot: VoiceSlot::Channel(SoundChannel::Channel1),
            },
            ChildOf(root),
        ));
    }
    let PlacementDataItem {
        role,
        mut home,
        samples: mut pose,
        ..
    } = placements
        .get_mut(actor)
        .context("actor placement is absent")?;
    if !tracks::schedule(
        commands,
        &program.id,
        operation,
        &arrangement.layout,
        first_side_cleared,
        &home,
        &mut pose,
    )? {
        placement::apply(operation, &arrangement.layout, role, &mut home, &mut pose)?;
    }
    Ok(())
}
