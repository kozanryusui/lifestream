//! Runs model visibility fades requested by actor streams.
//!
//! Requests wait until the next actor pass and sample the scene wait preset at
//! initialization. Scope-owned workers change tint on the fixed clock and retain
//! temporary mesh suppression on actors after their terminal update. Both
//! directions draw the body additively; an appear fade restores the ordinary
//! blend at its end, while a vanished model keeps the additive pass.

use crate::{
    actor::{
        appearance::{ActorDisplay, ActorTint, TintPass},
        program::WaitPreset,
    },
    presentation::action::{ActionPlayback, PlaybackFault},
    turn::clock::TimerHolds,
};

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use log::error;
use std::{collections::BTreeSet, num::NonZeroU8};

/// Selects the tint direction and terminal suppression of a model fade.
#[derive(Clone, Copy)]
pub(crate) enum VisibilityDirection {
    /// Reveals the mesh and reduces tint weight before restoring ordinary color.
    Appear,
    /// Increases tint weight before suppressing the mesh.
    Disappear,
}

/// Retains an actor's visibility-fade request until its next fixed actor pass.
#[derive(Component)]
pub(crate) struct ModelVisibilityRequest {
    /// Scene-owned actor receiving tint and temporary suppression changes.
    pub(super) actor: Entity,
    /// Request-owned fade direction consumed during worker creation.
    pub(super) direction: VisibilityDirection,
}

/// Retains fixed model-fade timing and initialization-derived color steps.
#[derive(Component)]
pub(crate) struct ModelVisibilityFade {
    /// Scene-owned actor receiving this worker's presentation changes.
    pub actor: Entity,
    /// Worker-owned remaining 15 Hz mutations, at most duration; zero finishes on the next update.
    pub remaining: u8,
    /// Initialization-sampled nonzero duration in battle frames.
    duration: NonZeroU8,
    /// Initialization-derived display RGB byte increments per mutation.
    rgb_step: [u8; 3],
    /// Worker-owned fade direction authoritative through cleanup.
    pub(crate) direction: VisibilityDirection,
}

impl ModelVisibilityFade {
    /// Initializes fixed tint samples and temporary suppression for a visibility fade.
    ///
    /// Both directions start the [`TintPass::Fade`] pass of the body, so an
    /// appear fade rises from transparency and a disappear fade sinks into it.
    pub(crate) fn new(
        actor: Entity,
        direction: VisibilityDirection,
        duration: NonZeroU8,
        tint: &mut ActorTint,
        display: &mut ActorDisplay,
    ) -> Self {
        tint.pass = TintPass::Fade;
        let appear = matches!(direction, VisibilityDirection::Appear);
        let rgb_step = [tint.current.x, tint.current.y, tint.current.z]
            .map(|channel| ((channel * 255.0).round() as u8) / duration.get());
        tint.current.w = if appear { 1.0 } else { 0.0 };
        tint.previous = tint.current;
        if appear {
            display.suppressed = false;
        }
        Self {
            actor,
            remaining: duration.get(),
            duration,
            rgb_step,
            direction,
        }
    }

    /// Advances tint by a fixed mutation and reports terminal cleanup.
    ///
    /// The caller advances once per eligible battle frame. Observing zero clears
    /// tint weight and suppresses a disappeared model without changing
    /// eligibility. A finished appear fade ends the [`TintPass::Fade`] pass; a
    /// disappeared model keeps it.
    pub(crate) fn step(&mut self, tint: &mut ActorTint, display: &mut ActorDisplay) -> bool {
        let appear = matches!(self.direction, VisibilityDirection::Appear);
        if self.remaining == 0 {
            tint.current.w = 0.0;
            if appear {
                tint.pass = TintPass::Darken;
            } else {
                display.suppressed = true;
            }
            return true;
        }
        let channels = [tint.current.x, tint.current.y, tint.current.z];
        let mut next = [0.0; 3];
        for ((output, channel), step) in next.iter_mut().zip(channels).zip(self.rgb_step) {
            let byte = (channel * 255.0).round() as u8;
            *output = f32::from(if appear {
                byte.wrapping_add(step)
            } else {
                byte.wrapping_sub(step)
            }) / 255.0;
        }
        self.remaining -= 1;
        // Raw Q12 steps truncate before accumulating; packed tint weight truncates through >>4.
        let duration = u16::from(self.duration.get());
        let elapsed = duration.saturating_sub(u16::from(self.remaining));
        let change = (0x1000 / duration) * elapsed;
        let fade = if appear { 0x1000 - change } else { change };
        let weight = f32::from((fade >> 4).min(255)) / 255.0;
        tint.current = Vec4::new(next[0], next[1], next[2], weight);
        false
    }
}

/// Starts pending model fades before actor execution in [`FixedUpdate`].
///
/// The scene wait preset must be nonzero. Repeated pending requests coalesce by
/// actor and direction; disappear requests initialize before appear requests.
/// Playback faults retain requests. Initialization resets the tint weight and
/// enables appearance visibility without changing display eligibility.
pub(crate) fn spawn(
    mut commands: Commands,
    presets: Query<&WaitPreset>,
    requests: Query<(Entity, &ModelVisibilityRequest, &ChildOf)>,
    scopes: Query<(&ActionPlayback, &ChildOf)>,
    faults: Query<&PlaybackFault>,
    mut actors: Query<(&mut ActorTint, &mut ActorDisplay)>,
) {
    let mut ordered: Vec<_> = requests.iter().collect();
    ordered.sort_unstable_by_key(|(_, request, _)| {
        (
            request.actor.to_bits(),
            matches!(request.direction, VisibilityDirection::Appear),
        )
    });
    let mut initialized = BTreeSet::new();
    for (entity, request, parent) in ordered {
        let Ok((action, root)) = scopes.get(parent.parent()) else {
            commands.entity(entity).despawn();
            continue;
        };
        if faults.get(root.parent()).is_ok() {
            continue;
        }
        let appear = matches!(request.direction, VisibilityDirection::Appear);
        if initialized.contains(&(request.actor, appear)) {
            commands.entity(entity).despawn();
            continue;
        }
        let prepared = (|| -> Result<_> {
            let preset = presets
                .single()
                .context("model fade scene wait preset is absent")?;
            let duration =
                NonZeroU8::new(preset.duration).context("model fade duration is zero")?;
            let (mut tint, mut display) = actors
                .get_mut(request.actor)
                .context("model fade actor presentation is absent")?;
            Ok(ModelVisibilityFade::new(
                request.actor,
                if appear {
                    VisibilityDirection::Appear
                } else {
                    VisibilityDirection::Disappear
                },
                duration,
                &mut tint,
                &mut display,
            ))
        })();
        match prepared {
            Ok(worker) => {
                commands.spawn((worker, ChildOf(parent.parent())));
                initialized.insert((request.actor, appear));
                commands.entity(entity).despawn();
            }
            Err(failure) => {
                let description = format!("actor model fade failed: {failure:#}");
                error!("{description}");
                commands.entity(root.parent()).insert(PlaybackFault {
                    action: action.resolved.id,
                    description,
                });
            }
        }
    }
}

/// Advances visibility fades after disappearance workers in [`FixedUpdate`].
///
/// Birth performs the first mutation. Battle pause and playback faults hold
/// workers. Cleanup resets tint weight and changes temporary mesh
/// suppression while preserving actor display eligibility and placement. Appear
/// cleanup also ends the additive pass.
pub(crate) fn advance(
    mut commands: Commands,
    scopes: Query<&ChildOf, With<ActionPlayback>>,
    faults: Query<&PlaybackFault>,
    holds: Query<&TimerHolds>,
    mut workers: Query<(Entity, &mut ModelVisibilityFade, &ChildOf)>,
    mut actors: Query<(&mut ActorTint, &mut ActorDisplay)>,
) {
    for (entity, mut worker, parent) in &mut workers {
        let Ok(root) = scopes.get(parent.parent()) else {
            commands.entity(entity).despawn();
            continue;
        };
        // Battle pause holds every disappearance worker with the actor animation pool.
        if faults.get(root.parent()).is_ok()
            || holds.get(root.parent()).is_ok_and(|holds| holds.paused)
        {
            continue;
        }
        let Ok((mut tint, mut display)) = actors.get_mut(worker.actor) else {
            commands.entity(entity).despawn();
            continue;
        };
        if worker.step(&mut tint, &mut display) {
            commands.entity(entity).despawn();
        }
    }
}
