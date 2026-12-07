//! Replaces an actor's model during battle, for Vincent's transformations and Frog.
//!
//! Actor construction inserts [`ModelForms`] on every actor. The actor program
//! selects Vincent's next form and requests the replacement through [`ModelSwap`];
//! [`frog`] requests the Frog model from displayed statuses. [`apply`] rebuilds the
//! model instance and moves the program to the new model's stream before the next
//! program update.
//!
//! | Selector | Model |
//! | --- | --- |
//! | 0 through 3 | Vincent's forms: Galian Beast, Death Gigas, Hellmasker, Chaos |
//! | Other values (`0x0a` in vanilla) | The actor's own model with its weapon |
//!
//! The Frog model replaces either and shows no weapon.

use super::{
    assets::ActorModels,
    instance,
    motion::{ActorMotion, MotionClock},
    placement::ActorRole,
    points::PointBindings,
    program::{step::stream_entry, ActorProgram, AnimationBinding},
    weapon,
};
use crate::{
    actor::appearance::{ActorDisplay, ActorTint, AdditiveRestore, TintPass},
    presentation::{appearance::ModelVisibilityFade, resources::DisplayedActor},
};
use lifestream_render::model::ModelMaterial;

use anyhow::{Context as ContextExt, Result};
use bevy::prelude::*;
use lifestream_formats::StatusEffect;
use log::error;

/// Lists the models that a replacement can select for a party actor.
///
/// Actor construction inserts it; the actor program writes the selection; it stays
/// authoritative until scene teardown.
#[derive(Component)]
pub(crate) struct ModelForms {
    /// Model index of the actor's own package.
    pub original: usize,
    /// Weapon asset index that the actor's own model shows.
    pub weapon: Option<usize>,
    /// Model indices of the forms in selector order.
    pub forms: Vec<usize>,
    /// Selector that the next replacement loads, latched by the actor program.
    pub selected: u8,
}

/// Requests a model replacement before the actor's next program update.
///
/// The actor program and [`frog`] insert it; [`apply`] removes it.
#[derive(Component)]
pub(crate) struct ModelSwap {
    /// Stream of the new model that the program continues in; absence restarts the
    /// current stream, and engine-defined instructions continue unchanged.
    pub stream: Option<u8>,
    /// Loads the Frog model instead of the form that [`ModelForms::selected`] names.
    pub frog: bool,
    /// Ends the old model's visibility fades and keeps the new model hidden
    /// until the appear fade that the form change requests starts.
    ///
    /// The actor program sets it for a form change, which ends a disappearance;
    /// the original loads the model, then requests its appear fade.
    pub reveal: bool,
}

/// Requests Frog model swaps from displayed statuses in [`FixedUpdate`] before [`apply`].
///
/// A displayed Frog status loads the Frog model at stream 5. Its removal returns to
/// the selected form or the actor's own model and restarts the current stream.
/// Hidden actors keep their model until they are displayed again.
pub(crate) fn frog(
    mut commands: Commands,
    catalogs: Query<&ActorModels>,
    actors: Query<
        (Entity, &DisplayedActor, &ActorDisplay, &AnimationBinding),
        (With<ModelForms>, Without<ModelSwap>),
    >,
) {
    let Some(frog) = catalogs.single().ok().and_then(|catalog| catalog.frog) else {
        return;
    };
    for (actor, displayed, display, binding) in &actors {
        if !display.eligible {
            continue;
        }
        let frogged = binding.model == frog;
        if displayed.snapshot.statuses.contains(&StatusEffect::Frog) != frogged {
            commands.entity(actor).insert(ModelSwap {
                stream: (!frogged).then_some(5),
                frog: !frogged,
                reveal: false,
            });
        }
    }
}

/// Rebuilds replaced actor models in [`FixedUpdate`] after actor program execution.
///
/// The old model instance and weapon are removed. The new instance starts at its
/// initial pose; a running program continues at the requested stream, and an idle
/// actor starts the new model's idle loop.
/// Leaving the Frog model restarts party streams `0x1d..=0x21` at stream `0x10`.
/// A revealing swap ends the actor's model visibility fades and keeps the new
/// model hidden for its appear fade.
pub(crate) fn apply(
    mut commands: Commands,
    catalogs: Query<&ActorModels>,
    motions: Res<Assets<ActorMotion>>,
    mut materials: ResMut<Assets<ModelMaterial>>,
    fades: Query<(Entity, &ModelVisibilityFade)>,
    mut actors: Query<(
        Entity,
        &ModelForms,
        &ModelSwap,
        &ActorRole,
        &mut AnimationBinding,
        Option<&mut ActorProgram>,
        &PointBindings,
        &mut ActorDisplay,
        &mut ActorTint,
    )>,
) {
    let Ok(catalog) = catalogs.single() else {
        return;
    };
    for (actor, forms, swap, role, mut binding, mut program, points, mut display, mut tint) in
        &mut actors
    {
        commands.entity(actor).remove::<ModelSwap>();
        let outcome = (|| -> Result<()> {
            let original = !swap.frog && !matches!(forms.selected, 0..=3);
            let model = if swap.frog {
                catalog.frog.context("Frog model is not loaded")?
            } else if original {
                forms.original
            } else {
                *forms
                    .forms
                    .get(usize::from(forms.selected))
                    .context("replacement form is not loaded")?
            };
            let assets = catalog
                .models
                .get(model)
                .context("replacement model is absent")?;
            let scripts = assets
                .animation
                .program
                .as_ref()
                .context("replacement model has no program")?;
            // An idle actor has no program; its new model starts in its idle loop.
            let cursor = match program.as_deref() {
                Some(program) => {
                    // Leaving the Frog model redirects party action streams before fetching
                    // resumes. Entry first selects stream 5, which lies outside that range.
                    let stream = if matches!(role, ActorRole::Party)
                        && !swap.frog
                        && catalog.frog == Some(binding.model)
                        && matches!(program.cursor.stream, 0x1d..=0x21)
                        && program.cursor.internal.is_none()
                    {
                        0x10
                    } else {
                        swap.stream.unwrap_or(program.cursor.stream)
                    };
                    Some((stream, stream_entry(scripts, stream)?))
                }
                None => None,
            };
            let instance = instance::spawn(
                &mut commands,
                actor,
                assets,
                &motions,
                &mut materials,
                // A held clock lets the program fetch its next instruction at once.
                if cursor.is_some() {
                    MotionClock::Held
                } else {
                    MotionClock::Loop
                },
            )?;
            commands.entity(binding.player).despawn();
            if let Some(weapon) = points.weapon {
                commands.entity(weapon).despawn();
            }
            let mut bindings = instance.bindings;
            let mut visible = instance.materials;
            let weapon = forms
                .weapon
                .filter(|_| original)
                .and_then(|index| catalog.weapons.get(index));
            let track = assets
                .animation
                .initial
                .checked_add(role.weapon_track_offset())
                .and_then(|slot| assets.animation.motions.get(slot))
                .and_then(|outcome| outcome.as_ref().ok());
            if let (Some(weapon), Some(track)) = (weapon, track) {
                bindings.weapon = weapon::spawn(
                    &mut commands,
                    actor,
                    instance.player,
                    weapon,
                    track,
                    &motions,
                    &mut materials,
                    &mut visible,
                );
            }
            commands.entity(actor).insert((bindings, visible));
            if let Some(metadata) = &assets.metadata {
                commands.entity(actor).insert((
                    metadata.camera.clone(),
                    metadata.shadow,
                    metadata.attachments.clone(),
                    metadata.extent,
                    metadata.markers,
                    metadata.appearance.clone(),
                ));
            }
            binding.model = model;
            binding.player = instance.player;
            if swap.reveal {
                // The new materials use their ordinary blend, so the old fade pass ends
                // here. The mesh stays hidden until the requested appear fade starts on
                // the next actor pass.
                display.suppressed = true;
                tint.current.w = 0.0;
                tint.previous = tint.current;
                tint.pass = TintPass::Darken;
                commands.entity(actor).insert(AdditiveRestore::default());
                // A finished disappearance would suppress the new model on its cleanup update.
                for (worker, fade) in &fades {
                    if fade.actor == actor {
                        commands.entity(worker).despawn();
                    }
                }
            }
            if let (Some(mut program), Some((stream, entry))) = (program.take(), cursor) {
                // Engine-defined instructions do not read model streams, so they continue.
                if swap.stream.is_some() || program.cursor.internal.is_none() {
                    program.cursor.stream = stream;
                    program.cursor.entry = entry;
                    program.cursor.internal = None;
                    program.cursor.pc = 0;
                }
            }
            Ok(())
        })();
        if let Err(failure) = outcome {
            error!("Battle model replacement failed: {failure:#}");
        }
    }
}
