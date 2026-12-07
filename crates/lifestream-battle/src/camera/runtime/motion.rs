//! Advances finite camera motions from captured endpoints or live attachments.
//!
//! Lane execution owns the workers and applies them in creation order after
//! instruction fetching. Snapshot motion uses floating linear or cosine curves.
//! Live tracking samples actor points on every fixed update. Completion releases
//! the worker after its last coordinate publication.

use super::binding::{self, CameraActors, PointRecipe};

use anyhow::{ensure, Result};
use bevy::prelude::*;
use std::f32::consts::PI;

/// Owns a finite camera coordinate motion.
pub enum CameraMotion {
    /// Interpolates between instruction-captured endpoints.
    Move {
        /// Worker-captured source in Bevy battle world units.
        source: Vec3,
        /// Instruction-resolved destination in Bevy battle world units.
        destination: Vec3,
        /// Worker-owned elapsed battle frames; starts at zero and stays below duration.
        elapsed: u16,
        /// Instruction-owned positive duration in battle frames.
        duration: u16,
        /// Instruction-latched curve; false uses cosine easing and true uses linear motion.
        linear: bool,
    },
    /// Publishes a live actor attachment for a finite duration.
    Track {
        /// Instruction-bound points and offset adjustment retained throughout tracking.
        recipe: PointRecipe,
        /// Worker-owned positive remaining battle frames.
        remaining: u16,
    },
    /// Publishes a live actor attachment until the camera scope ends.
    ///
    /// The worker does not hold camera completion.
    Follow {
        /// Instruction-bound points and offset adjustment retained throughout tracking.
        recipe: PointRecipe,
    },
    /// Moves eye X/Z around the focus lane while advancing eye height and radius.
    Spiral {
        /// Worker-owned unwrapped angle in radians, advanced before coordinate publication.
        angle: f32,
        /// Instruction-converted angular step in radians per battle frame.
        angular_step: f32,
        /// Worker-owned orbit radius in Bevy battle world units, advanced after publication.
        radius: f32,
        /// Instruction-converted radius step in world units per battle frame.
        radius_step: f32,
        /// Instruction-converted eye Y step in Bevy world units per battle frame.
        vertical_step: f32,
        /// Worker-owned positive remaining battle frames.
        remaining: u16,
    },
}

/// Publishes a motion's current coordinate and reports final-update completion.
pub(super) fn advance(
    motion: &mut CameraMotion,
    position: &mut Vec3,
    actors: &CameraActors,
    focus: Vec3,
) -> Result<bool> {
    let finished = match motion {
        CameraMotion::Move {
            source,
            destination,
            elapsed,
            duration,
            linear,
        } => {
            ensure!(
                *duration != 0 && *elapsed < *duration,
                "camera motion age is invalid"
            );
            if *elapsed + 1 == *duration {
                *position = *destination;
                true
            } else {
                // Linear motion adds its per-frame step on every update, including the
                // first. Cosine motion publishes the source on its first update.
                let progress = if *linear {
                    f32::from(*elapsed + 1) / f32::from(*duration)
                } else {
                    let progress = f32::from(*elapsed) / f32::from(*duration);
                    (1.0 - (PI * progress).cos()) * 0.5
                };
                *position = source.lerp(*destination, progress);
                *elapsed += 1;
                false
            }
        }
        CameraMotion::Track { recipe, remaining } => {
            ensure!(*remaining != 0, "camera tracking duration is zero");
            *position = binding::sample(recipe, actors)?;
            *remaining -= 1;
            *remaining == 0
        }
        CameraMotion::Follow { recipe } => {
            *position = binding::sample(recipe, actors)?;
            false
        }
        CameraMotion::Spiral {
            angle,
            angular_step,
            radius,
            radius_step,
            vertical_step,
            remaining,
        } => {
            ensure!(
                *remaining != 0 && focus.is_finite(),
                "camera spiral inputs are invalid"
            );
            *angle += *angular_step;
            position.x = focus.x + angle.sin() * *radius;
            position.z = focus.z - angle.cos() * *radius;
            position.y += *vertical_step;
            *radius += *radius_step;
            *remaining -= 1;
            ensure!(
                angle.is_finite() && radius.is_finite(),
                "camera spiral state is non-finite"
            );
            *remaining == 0
        }
    };
    ensure!(position.is_finite(), "camera motion position is non-finite");
    Ok(finished)
}
