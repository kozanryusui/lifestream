//! Advances finite particle fields after actor point publication.
//!
//! Invocations own named bindings. Each particle latches its controller at birth.
//! Controllers own their particle hierarchy and resolve force phases in world axes before integration.
//! Expiry and faults remove the controller and its named binding; followers abort
//! with their controller. Scene pause holds field clocks and samples.

use crate::effect::runtime::result::LastSample;
use crate::{
    actor::ModelPoints,
    effect::{
        position::PositionBinding,
        recipe::{FieldForce, FieldRecipe, FieldSlot, FieldVector},
    },
    presentation::action::PlaybackFault,
    turn::clock::TimerHolds,
};

use anyhow::{bail, ensure, Context as ContextExt, Result};
use bevy::{math::Affine3A, prelude::*};
use log::error;
use std::collections::BTreeMap;

/// Maps field slots to controllers until their expiry or invocation cancellation.
///
/// Execution writes bindings in operation order. Recipient-local slots take
/// precedence over global slots. Replacing a slot affects subsequent births;
/// existing particles retain their controller.
#[derive(Component, Default)]
pub(crate) struct FieldBindings {
    /// Invocation-owned controllers keyed by recipient occurrence and definition slot.
    pub slots: BTreeMap<(Option<usize>, FieldSlot), Entity>,
}

/// Latches a particle's field controller until either entity retires.
#[derive(Component)]
pub(crate) struct FieldFollower {
    /// Birth-bound field whose current sample supplies acceleration each fixed tick.
    pub entity: Entity,
}

/// Owns a field's finite clock, position source and current force sample.
///
/// Execution creates this under an invocation. [`advance`] samples it before
/// particle motion. Its entity holds invocation drainage until expiry or failure.
#[derive(Component)]
pub(crate) struct ParticleField {
    /// Scene root supplying pause and pending cancellation state.
    pub root: Entity,
    /// Invocation-bound position source, absent when every force uses world vectors.
    ///
    /// Source operations can rebind it for the next fixed field update without
    /// changing the field clock or its existing followers.
    pub source: Option<PositionBinding>,
    /// Definition-owned lifetime, slot and ordered phases.
    pub recipe: FieldRecipe,
    /// Birth-bound recipient occurrence, absent for global declarations.
    pub recipient: Option<usize>,
    /// Last sampled age in battle frames, beginning at zero.
    pub age: u16,
    /// Fixed sample consumed by particles until the next field update.
    pub sample: FieldSample,
}

/// Supplies a finite center and world-space forces for a fixed field age.
pub(crate) struct FieldSample {
    /// Fixed source position in Bevy world units, used by spatial forces.
    center: Vec3,
    /// Phase-owned forces resolved to Bevy world acceleration units per second squared.
    forces: Vec<ResolvedForce>,
}

/// Evaluates a phase force after its coordinate basis has been resolved.
enum ResolvedForce {
    /// Adds acceleration in world axes.
    Uniform(
        /// Fixed acceleration in world units per second squared.
        Vec3,
    ),
    /// Scales the normalized center direction by signed axis coefficients.
    Attraction(
        /// Fixed world-axis coefficients in units per second squared.
        Vec3,
    ),
    /// Crosses the normalized center direction with a world vector.
    Swirl(
        /// Fixed cross-product vector in world units per second squared.
        Vec3,
    ),
}

impl FieldSample {
    /// Sums the field's acceleration at a particle position in Bevy world units.
    pub(crate) fn acceleration(&self, position: Vec3) -> Result<Vec3> {
        let displacement = self.center - position;
        ensure!(
            displacement.is_finite(),
            "effect field center direction is non-finite"
        );
        let direction = displacement
            .try_normalize()
            .map_or(Vec3::ZERO, |value| value);
        let mut acceleration = Vec3::ZERO;
        for force in &self.forces {
            acceleration += match force {
                ResolvedForce::Uniform(value) => *value,
                ResolvedForce::Attraction(value) => direction * value,
                ResolvedForce::Swirl(value) => direction.cross(*value),
            };
        }
        ensure!(
            acceleration.is_finite(),
            "effect field acceleration is non-finite"
        );
        Ok(acceleration)
    }
}

/// Resolves the active phase with a center in Bevy world units and optional actor-point basis.
///
/// Actor-point-local vectors require a live actor source. Fixed captures and paths
/// supply positions for world vectors and attraction coefficients.
pub(crate) fn sample(
    recipe: &FieldRecipe,
    age: u16,
    center: Vec3,
    basis: Option<Affine3A>,
) -> Result<FieldSample> {
    ensure!(center.is_finite(), "effect field center is non-finite");
    let phase = recipe
        .phases
        .iter()
        .rev()
        .find(|phase| phase.tick <= age)
        .context("effect field phase is absent")?;
    let mut forces = Vec::with_capacity(phase.forces.len());
    for force in phase.forces.iter() {
        let force = match force {
            FieldForce::Attraction { strength } => ResolvedForce::Attraction(*strength),
            FieldForce::Uniform(vector) | FieldForce::Swirl(vector) => {
                let value = match vector {
                    FieldVector::World(value) => *value,
                    FieldVector::Frame(_) => {
                        bail!("effect field frame vector was not bound at birth")
                    }
                    FieldVector::Anchor(value) => basis
                        .as_ref()
                        .context("effect field local vector requires a live actor point")?
                        .transform_vector3(*value),
                };
                ensure!(value.is_finite(), "effect field vector is non-finite");
                match force {
                    FieldForce::Uniform(_) => ResolvedForce::Uniform(value),
                    _ => ResolvedForce::Swirl(value),
                }
            }
        };
        forces.push(force);
    }
    Ok(FieldSample { center, forces })
}

/// Advances field clocks after actor publication and before particle motion in [`FixedUpdate`].
///
/// Pause holds phase selection and position sampling. Missing sources, expired
/// paths and nonfinite vectors log and retire the controller so its owner drains.
pub(crate) fn advance(
    mut commands: Commands,
    roots: Query<(Option<&TimerHolds>, Option<&PlaybackFault>)>,
    actors: Query<&ModelPoints>,
    mut owners: Query<&mut FieldBindings>,
    mut fields: Query<(Entity, &ChildOf, &mut ParticleField)>,
) {
    for (entity, parent, mut field) in &mut fields {
        let state = roots.get(field.root);
        if state
            .as_ref()
            .is_ok_and(|(holds, fault)| fault.is_some() || holds.is_some_and(|holds| holds.paused))
        {
            continue;
        }
        let age = field.age + 1;
        let next = if state.is_err() || age >= field.recipe.ticks {
            None
        } else {
            Some((|| -> Result<FieldSample> {
                let phase = field
                    .recipe
                    .phases
                    .iter()
                    .rev()
                    .find(|phase| phase.tick <= age)
                    .context("effect field phase is absent")?;
                let mut center = Vec3::ZERO;
                let mut basis = None;
                if phase.forces.iter().any(FieldForce::needs_source) {
                    let source = field
                        .source
                        .as_ref()
                        .context("effect field position source is absent")?;
                    center = source.sample(usize::from(age), &actors)?;
                    if let PositionBinding::Actor { entity, point, .. } = source {
                        basis = Some(
                            actors
                                .get(*entity)
                                .context("effect field actor is absent")?
                                .fixed_pose(point)
                                .context("effect field actor point is absent")?
                                .affine(),
                        );
                    }
                }
                sample(&field.recipe, age, center, basis)
            })())
        };
        match next {
            Some(Ok(sample)) => {
                field.age = age;
                field.sample = sample;
            }
            result => {
                if let Some(Err(failure)) = result {
                    error!("Battle particle field aborted: {failure:#}");
                }
                if let Ok(mut bindings) = owners.get_mut(parent.parent()) {
                    let key = (field.recipient, field.recipe.slot);
                    if bindings.slots.get(&key) == Some(&entity) {
                        bindings.slots.remove(&key);
                    }
                }
                commands.entity(entity).despawn();
            }
        }
    }
}

impl LastSample for ParticleField {
    fn last_sample(&self) -> bool {
        self.age.saturating_add(1) >= self.recipe.ticks
    }
}
