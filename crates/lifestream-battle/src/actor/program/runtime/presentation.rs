//! Executes actor presentation instructions.
//!
//! Display operations apply to the actor's display controls. Sound volume,
//! palette, presentation latch, cue latch and screen ramp operations need no
//! playback scope; the cue latch changes only inside one. The other operations go to the first owner that accepts them: white
//! flash, common appearance, action message, flash, delayed impact, trail,
//! delayed sound, result cue, appearance, camera variant, presentation hold,
//! visual state and appearance mode. An operation without an owner fails.

use super::{ProgramParams, Root};
use crate::actor::placement::{PlacementDataItem, PlacementDataReadOnlyItem};
use crate::{
    actor::{
        appearance as actor_appearance, palette::PaletteWrite, program::state::ActorProgram,
        replace::ModelForms,
    },
    camera::{runtime::CameraRuntime, CameraContinuation},
    combatant::{status::StatusState, ActorIdentity, ActorSource},
    effect::{
        common::appearance as common_appearance,
        dispatch::visual::VisualModeRequest,
        screen::{DelayedScreenFlash, ScreenRamp},
    },
    message::action as action_message,
    presentation::{appearance, cue, flash, impact::delayed, reveal::CueLatch, sound, trail},
};
use lifestream_formats::StatusEffect;
use lifestream_media::audio::AudioSetSoundChannelVolumeMessage;

use anyhow::{bail, Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_formats::battle::ActorPresentation;
use lifestream_types::SoundChannel;

/// Executes a presentation instruction of the actor.
pub(super) fn presentation(
    params: &mut ProgramParams,
    state: &mut Root,
    program: &ActorProgram,
    actor: Entity,
    lane: usize,
    identity: &ActorIdentity,
    statuses: Option<&StatusState>,
    operation: &ActorPresentation,
) -> Result<()> {
    let ProgramParams {
        ref mut commands,
        ref mut displays,
        ref participants,
        ref mut scopes,
        ref mut placements,
        ref displayed,
        ..
    } = *params;
    let Root {
        entity: root,
        ref mut holds,
        ref mut label_hold,
        ..
    } = *state;
    let mut display = displays
        .get_mut(actor)
        .context("actor display controls are absent")?;
    if actor_appearance::apply_display(&mut display, operation) {
        return Ok(());
    }
    match operation {
        ActorPresentation::SetSoundVolume { .. } | ActorPresentation::RestoreSoundVolume => {
            let volume = match operation {
                ActorPresentation::SetSoundVolume { volume } => (*volume).min(0x7f),
                _ => 0x7f,
            };
            // Sound-effect channel 1 volume 0x7f is full volume.
            let value = f32::from(volume) / 127.0;
            commands.queue(move |world: &mut World| {
                if let Some(mut messages) =
                    world.get_resource_mut::<Messages<AudioSetSoundChannelVolumeMessage>>()
                {
                    messages.write(AudioSetSoundChannelVolumeMessage {
                        channel: SoundChannel::Channel1,
                        value,
                    });
                }
            });
            return Ok(());
        }
        ActorPresentation::SetObjectColor { object, color } => {
            if let Some(write) = PaletteWrite::new(lane, *object, *color) {
                commands.queue(move |world: &mut World| {
                    write.apply(world, root);
                });
            }
            return Ok(());
        }
        ActorPresentation::SetPresentationLatch => {
            if let Some(holds) = holds.as_mut() {
                holds.effect = true;
            }
            return Ok(());
        }
        ActorPresentation::SetCueLatch | ActorPresentation::ClearCueLatch => {
            // Outside an action no result arrives before the next action starts unlatched.
            if let Ok(participant) = participants.get(actor) {
                let mut scope = commands.entity(participant.scope);
                if matches!(operation, ActorPresentation::SetCueLatch) {
                    scope.insert(CueLatch);
                } else {
                    scope.remove::<CueLatch>();
                }
            }
            return Ok(());
        }
        ActorPresentation::RampScreenColor => {
            commands.spawn((
                ScreenRamp::default(),
                Transform::default(),
                Visibility::default(),
                ChildOf(root),
            ));
            return Ok(());
        }
        _ => {}
    }
    let participant = participants
        .get(actor)
        .context("actor presentation has no playback scope")?;
    if let ActorPresentation::WhiteFlash { delay } = operation {
        commands.spawn((
            DelayedScreenFlash { remaining: *delay },
            ChildOf(participant.scope),
        ));
        return Ok(());
    }
    if common_appearance::schedule(commands, participant.scope, &program.id, operation) {
        return Ok(());
    }
    if action_message::schedule(commands, participant.scope, &program.id, operation) {
        return Ok(());
    }
    let (_, playback, mut flag, mut delivery) = scopes
        .get_mut(participant.scope)
        .context("actor playback scope is absent")?;
    let PlacementDataReadOnlyItem { samples: pose, .. } = placements
        .get(actor)
        .context("actor flash placement is absent")?;
    if flash::schedule(commands, participant.scope, &program.id, operation, pose)? {
        return Ok(());
    }
    if delayed::schedule(commands, participant.scope, &program.id, operation)? {
        return Ok(());
    }
    if trail::schedule(commands, participant.scope, &program.id, operation)? {
        return Ok(());
    }
    if sound::delayed::schedule(commands, participant.scope, &program.id, operation) {
        return Ok(());
    }
    let frog_enemy = matches!(identity.source, ActorSource::Enemy { .. })
        && statuses.is_some_and(|status| status.settled.contains(&StatusEffect::Frog));
    // Tifa's Limit visual modes reveal their target's result at a fixed
    // age of the mode's owner, which a target event reproduces. Final
    // Heaven reveals it when the target lands, about 23 updates after it
    // starts to rise at age 89. The visual itself plays as a cosmetic
    // invocation.
    let stand_in;
    let operation = match operation {
        ActorPresentation::VisualFamily { mode } => {
            commands.spawn((
                VisualModeRequest { mode: *mode, actor },
                ChildOf(participant.scope),
            ));
            let delay = [12, 13, 6, 43, 11, 55, 112]
                .get(usize::from(*mode))
                .copied()
                .unwrap_or(12);
            stand_in = ActorPresentation::TargetEventWithoutCue { delay };
            &stand_in
        }
        operation => operation,
    };
    if cue::schedule(
        commands,
        participant.scope,
        &program.id,
        &identity.id,
        operation,
        playback,
        &mut flag,
        &mut delivery,
        frog_enemy,
    )? {
        return Ok(());
    }
    if appearance::schedule(
        commands,
        participant.scope,
        actor,
        operation,
        displayed.get(actor).ok(),
    )? {
        return Ok(());
    }
    match operation {
        // A camera variant restarts the action camera on a preset script.
        ActorPresentation::CameraVariant { variant } => {
            commands
                .entity(participant.scope)
                .insert(CameraContinuation::Preset { selector: *variant })
                .remove::<CameraRuntime>();
            return Ok(());
        }
        // The presentation flag hides the target labels; the first
        // begin of the battle sets it, later begins do nothing.
        ActorPresentation::BeginPresentation => {
            if let Some(hold) = label_hold.as_mut() {
                if !hold.used {
                    hold.used = true;
                    hold.active = true;
                }
            }
            return Ok(());
        }
        ActorPresentation::EndPresentation => {
            if let Some(hold) = label_hold.as_mut() {
                hold.active = false;
            }
            return Ok(());
        }
        // Visual-control byte 0 holds the battle timers while nonzero.
        ActorPresentation::VisualState { index, value } => {
            if *index == 0 {
                if let Some(holds) = holds.as_mut() {
                    holds.visual = *value != 0;
                }
            }
            return Ok(());
        }
        _ => {}
    }
    // The model selection latches for the next replacement and the
    // displayed facing returns to the base facing.
    if let ActorPresentation::AppearanceMode { mode } = operation {
        let mode = *mode;
        commands
            .entity(actor)
            .entry::<ModelForms>()
            .and_modify(move |mut forms| forms.selected = mode);
        let PlacementDataItem {
            home,
            samples: mut pose,
            ..
        } = placements
            .get_mut(actor)
            .context("actor placement is absent")?;
        pose.current.rotation = home.facing;
        return Ok(());
    }
    bail!("actor presentation {operation:?} requires its runtime owner");
}
