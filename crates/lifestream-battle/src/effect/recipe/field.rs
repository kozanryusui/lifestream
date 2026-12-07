//! Defines finite particle force phases and their position sources.
//!
//! Scripts start a field under an invocation and bind particle births by slot.
//! Fixed field updates follow actor publication and select force phases before
//! particle integration. Field exhaustion and faults release its ownership.

use super::EffectAnchor;

use anyhow::{ensure, Result};
use bevy::prelude::*;
use std::borrow::Cow;

/// Identifies a particle field within an invocation's recipient context.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct FieldSlot(
    /// Definition-owned identity selected by particle births after field declaration.
    pub usize,
);

/// Selects the coordinate basis of a force vector.
#[derive(Clone, Debug)]
pub enum FieldVector {
    /// Uses a vector in Bevy world axes.
    World(
        /// Definition-owned finite acceleration vector in world units per second squared.
        Vec3,
    ),
    /// Captures the field anchor's coordinate frame when the field starts.
    Frame(
        /// Definition-owned acceleration in frame axes and world units per second squared.
        Vec3,
    ),
    /// Follows the bound actor point's orientation and scale.
    Anchor(
        /// Definition-owned acceleration in Bevy actor-point-local axes and units per second squared.
        Vec3,
    ),
}

/// Defines a force evaluated against each particle's current world position.
#[derive(Clone, Debug)]
pub enum FieldForce {
    /// Adds an acceleration vector to every bound particle.
    Uniform(
        /// Definition-owned acceleration vector and its coordinate basis.
        FieldVector,
    ),
    /// Accelerates along the normalized direction toward the bound center.
    Attraction {
        /// Definition-owned finite XYZ coefficients in world units per second squared; negative values repel.
        strength: Vec3,
    },
    /// Accelerates perpendicular to the center direction and the force vector.
    Swirl(
        /// Definition-owned vector crossed with the normalized direction toward the center.
        FieldVector,
    ),
}

impl FieldForce {
    /// Reports whether evaluation uses a position or actor-point basis.
    pub(crate) fn needs_source(&self) -> bool {
        !matches!(
            self,
            Self::Uniform(FieldVector::World(_) | FieldVector::Frame(_))
        )
    }
}

/// Selects force inputs beginning at a fixed field age.
#[derive(Clone, Debug)]
pub struct FieldPhase {
    /// Definition-owned start age in battle frames, increasing from zero.
    pub tick: u16,
    /// Definition-owned forces active until the next phase or field exhaustion, bounded to eight.
    pub forces: Cow<'static, [FieldForce]>,
}

/// Starts a particle field with a finite clock and ordered force phases.
#[derive(Clone, Debug)]
pub struct FieldRecipe {
    /// Definition-owned slot selected by later particle births in this recipient context.
    pub slot: FieldSlot,
    /// Definition-owned lifetime in battle frames, in `1..=4096`.
    pub ticks: u16,
    /// Definition-owned center source followed while a spatial force is active.
    pub anchor: EffectAnchor,
    /// Definition-owned ordered phases, bounded to 64 and beginning at zero.
    pub phases: Cow<'static, [FieldPhase]>,
}

impl FieldRecipe {
    /// Checks finite forces and bounds phase ages before the operation starts.
    pub(super) fn check(&self) -> Result<()> {
        self.anchor.check()?;
        ensure!(
            (1..=4096).contains(&self.ticks) && (1..=64).contains(&self.phases.len()),
            "effect field duration or phase count is invalid"
        );
        ensure!(
            self.phases.first().is_some_and(|phase| phase.tick == 0)
                && self.phases.iter().all(|phase| phase.tick < self.ticks)
                && self
                    .phases
                    .iter()
                    .zip(self.phases.iter().skip(1))
                    .all(|(from, to)| from.tick < to.tick),
            "effect field phase ages must increase from zero within its lifetime"
        );
        for phase in self.phases.iter() {
            ensure!(
                phase.forces.len() <= 8,
                "effect field exceeds eight forces per phase"
            );
            for force in phase.forces.iter() {
                let value = match force {
                    FieldForce::Uniform(
                        FieldVector::World(value)
                        | FieldVector::Frame(value)
                        | FieldVector::Anchor(value),
                    )
                    | FieldForce::Swirl(
                        FieldVector::World(value)
                        | FieldVector::Frame(value)
                        | FieldVector::Anchor(value),
                    ) => value,
                    FieldForce::Attraction { strength } => strength,
                };
                ensure!(value.is_finite(), "effect field force is non-finite");
            }
        }
        Ok(())
    }

    /// Supplies the path duration required by spatial phases, in battle frames.
    pub(crate) fn source_ticks(&self) -> u16 {
        let mut ticks = 0;
        for (index, phase) in self.phases.iter().enumerate() {
            if phase.forces.iter().any(FieldForce::needs_source) {
                ticks = self
                    .phases
                    .get(index + 1)
                    .map_or(self.ticks, |next| next.tick);
            }
        }
        ticks
    }
}
