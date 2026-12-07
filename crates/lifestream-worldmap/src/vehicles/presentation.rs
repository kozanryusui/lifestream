//! Derives vehicle display orientation from accepted physical terrain and input.
//!
//! Terrain normals affect Buggy tilt but never its X/Z collision. Flight bank
//! affects the camera and model pose without moving the authoritative actor.
//!
//! The Buggy tilts toward the slope of its triangle only while it is controlled
//! and moving; otherwise it keeps its tilt, as the original holds its two tilt
//! globals (`00e3a848`, `00e3a84c`). Stock terrain normals point down (a flat
//! triangle stores native `(0, -4096, 0)`), so the summed normal is negated.

use super::WorldSimulation;
use crate::{model::WorldModel, terrain::WorldTerrain};
use bevy::prelude::*;
use lifestream_fixed::Angle;
use std::f32::consts::TAU;

/// Highwind display pitch offset in native model angle units (256 per turn).
const HIGHWIND_PITCH_OFFSET: i32 = 4;

impl WorldSimulation {
    /// Advances vehicle-only display angles after terrain has accepted motion.
    pub(crate) fn update_vehicle_pose(&mut self, terrain: &WorldTerrain) {
        let flight = self.flight.as_ref();
        let controlled = self.controlled.as_ref();
        for (id, actor) in self.actors.iter_mut() {
            let moving = actor.position.x != actor.previous_position.x
                || actor.position.z != actor.previous_position.z;
            if actor.model.as_ref() == Some(&WorldModel::Buggy)
                && !(controlled == Some(id) && moving)
            {
                continue;
            }
            let target = match actor.model.as_ref() {
                Some(WorldModel::Buggy) => actor.terrain.as_ref().and_then(|hit| {
                    let (_, mesh) = terrain.mesh(hit.mesh);
                    let face = mesh.faces.get(hit.triangle)?;
                    let normal = -face
                        .vertices
                        .iter()
                        .filter_map(|index| mesh.normals.get(usize::from(*index)))
                        .copied()
                        .sum::<Vec3>()
                        .normalize_or_zero();
                    if normal.length_squared() == 0.0 {
                        return None;
                    }
                    let angle = actor.heading;
                    let forward = Vec3::new(angle.sin(), 0.0, angle.cos());
                    let side = Vec3::new(angle.cos(), 0.0, -angle.sin());
                    Some(Vec3::new(
                        normal.dot(forward).atan2(normal.y),
                        0.0,
                        -normal.dot(side).atan2(normal.y),
                    ))
                }),
                // The nose leads into the turn by four times the bank and the
                // model rolls by twice the bank against it; the pitch uses
                // native model units of 256 per turn.
                Some(WorldModel::Highwind) => {
                    if let Some(flight) = flight {
                        actor.display_angles = Vec3::new(
                            (flight.pitch + HIGHWIND_PITCH_OFFSET) as f32 * TAU / 256.0,
                            Angle::radians_from_units((flight.bank * 4) as f32),
                            Angle::radians_from_units((flight.bank * -2) as f32),
                        );
                        continue;
                    }
                    None
                }
                _ => None,
            };
            if let Some(target) = target {
                actor.display_angles += (target - actor.display_angles) / 4.0;
            } else if actor.model.as_ref() == Some(&WorldModel::Highwind) {
                // Touchdown clears the bank and pitch at once; a fading nose lead
                // would turn the landed ship.
                actor.display_angles = Vec3::ZERO;
            }
        }
    }
}
