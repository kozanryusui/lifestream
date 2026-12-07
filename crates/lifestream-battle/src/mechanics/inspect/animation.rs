//! Reports actor motion catalogs and instruction execution for offscreen captures.
//!
//! Reporting reads scene-owned assets and fixed playback state after capture.
//! Program faults fail the inspection with the invocation and cursor retained.

use crate::{
    actor::{
        self,
        program::{ActorProgram, ReleaseLevel},
    },
    camera::{CameraContinuation, CameraGate, PREVIOUS_CAMERA},
    combatant::ActorIdentity,
    effect::control::{delayed::DelayedEffectStart, EffectControl},
    presentation::{action::PlaybackActor, cue::CueSchedule, TransformSamples},
};

use anyhow::{bail, Context as ContextExt, Result};
use bevy::prelude::*;

/// Prints retained motion coverage, published frames and actor instruction cursors.
pub(super) fn report(world: &mut World) -> Result<()> {
    let mut catalogs = world.query::<&actor::ActorModels>();
    let catalog = catalogs.single(world).context("actor catalog is absent")?;
    for (index, model) in catalog.models.iter().enumerate() {
        let supported = model
            .animation
            .motions
            .iter()
            .filter(|slot| slot.is_ok())
            .count();
        println!(
            "model {index}: {supported}/{} motion slots, {} body slots, actor program {}",
            model.animation.motions.len(),
            model.animation.body_count,
            model.animation.program.is_some()
        );
        for reason in model
            .animation
            .motions
            .iter()
            .filter_map(|slot| slot.as_ref().err())
        {
            println!("model {index}: unsupported {reason}");
        }
    }
    let mut placements = world.query::<(
        &ActorIdentity,
        &actor::placement::ActorHome,
        &actor::placement::ApproachFacing,
        &TransformSamples,
    )>();
    for (identity, home, approach, pose) in placements.iter(world) {
        println!(
            "actor {} placement: previous {:?}, current {:?}, home {:?}, base facing {:?}, approach {:?}",
            identity.id.value, pose.previous, pose.current, home.position, home.facing, approach.rotation
        );
    }
    let mut tracks = world.query::<&actor::tracks::PlacementTrack>();
    println!(
        "active actor placement tracks: {}",
        tracks.iter(world).count()
    );
    let mut cues = world.query::<&CueSchedule>();
    println!(
        "active actor result schedules: {}",
        cues.iter(world).count()
    );
    let mut participants = world.query::<(&ActorIdentity, &PlaybackActor)>();
    for (identity, binding) in participants.iter(world) {
        println!(
            "actor {} playback scope: {:?}",
            identity.id.value, binding.scope
        );
    }
    let mut controls = world.query::<(Entity, &EffectControl, &CameraContinuation, &CameraGate)>();
    for (scope, effect, camera, gate) in controls.iter(world) {
        let selected = match camera {
            CameraContinuation::KeepCurrent => None,
            CameraContinuation::Previous => Some(PREVIOUS_CAMERA),
            CameraContinuation::Selected { camera } => Some(*camera),
            // Inspection lists presets after the 0x8000 boundary.
            CameraContinuation::Preset { selector } => Some(0x8000 | u16::from(*selector)),
            // Camera id -3 as an unsigned word.
            CameraContinuation::Result { .. } => Some(0xfffd),
        };
        println!(
            "scope {scope:?} effect: {effect:?}, camera {selected:?}, camera gate held {}",
            gate.held
        );
    }
    let mut effect_delays = world.query::<&DelayedEffectStart>();
    for worker in effect_delays.iter(world) {
        println!(
            "delayed effect start: {:?}, remaining {}",
            worker.owner, worker.remaining
        );
    }
    let mut players = world
        .query_filtered::<(&actor::MotionPlayback, &ChildOf), Without<actor::motion::MotionPause>>(
        );
    for (player, parent) in players.iter(world) {
        let identity = world
            .get::<ActorIdentity>(parent.parent())
            .context("motion actor is missing")?;
        println!(
            "actor {} motion: frame {}, clock {:?}",
            identity.id.value, player.frame, player.clock
        );
    }
    let mut programs = world.query::<(
        &ActorIdentity,
        &actor::program::AnimationBinding,
        &ActorProgram,
        &actor::program::state::ActorWait,
        &actor::program::ProgramState,
    )>();
    let catalog = catalogs.single(world).context("actor catalog is absent")?;
    for (identity, binding, program, wait, state) in programs.iter(world) {
        let scripts = catalog
            .models
            .get(binding.model)
            .and_then(|model| model.animation.program.as_ref())
            .context("actor program arena is absent")?;
        if let Some(internal) = program.cursor.internal {
            println!(
                "actor {} engine instructions: {} steps",
                identity.id.value,
                internal.len()
            );
        } else {
            let end = program
                .cursor
                .entry
                .saturating_add(24)
                .min(scripts.bytes.len());
            let bytes = scripts
                .bytes
                .get(program.cursor.entry..end)
                .context("actor stream entry is absent")?;
            println!("actor {} stream bytes: {:02x?}", identity.id.value, bytes);
        }
        println!(
            "actor {} program {:?}: stream {}, PC {:#x}, wait {}, released {}, state {:?}",
            identity.id.value,
            program.id,
            program.cursor.stream,
            program.cursor.pc,
            wait.remaining,
            program.release != ReleaseLevel::Bound,
            state
        );
        if let actor::program::ProgramState::Fault { description } = state {
            bail!("actor {} program failed: {description}", identity.id.value);
        }
    }

    Ok(())
}
