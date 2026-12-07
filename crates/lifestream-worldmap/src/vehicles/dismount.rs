//! Restores a retained playable actor only after checked terrain placement.
//!
//! The vehicle and rider remain unchanged when any footprint or height probe
//! fails. Stock scripts receive event 5 only after this operation succeeds.
//! A chocobo's rider starts at the chocobo in its riding pose; the checked
//! spot becomes the return position that the chocobo's script moves it to.
//!
//! A Tiny Bronco or Submarine probes 800 units along its displayed heading,
//! like the original's dismount move through the movement resolver, which
//! turns the probe in steps of 160 heading units (`0x1000` per turn) up to
//! 1120 to either side. The first candidate on exit terrain that no actor
//! blocks wins. Lifestream tries the turns alternately to the left and right;
//! the original's side preference counter is not reproduced.

use super::{RiderState, VehicleKind, WorldSimulation};
use crate::model::{animation::AnimationSelection, WorldModel};
use crate::{
    coordinates, movement,
    terrain::{TerrainAccess, WorldTerrain},
};
use bevy::prelude::*;
use lifestream_fixed::Angle;
use lifestream_formats::world::terrain::attributes::TriangleSpecial;
use lifestream_vm_world::entity::EntityRef;
use std::f32::consts::FRAC_PI_2;

impl WorldSimulation {
    /// Places the retained rider beside a grounded vehicle and restores control.
    pub(crate) fn dismount_vehicle(&mut self, terrain: &WorldTerrain) -> Option<EntityRef> {
        let vehicle_id = self.controlled?;
        let rider_id = match &self.riders {
            RiderState::Unattached => return None,
            RiderState::Mounted { rider } => *rider,
            RiderState::Stacked { chocobo, .. } => *chocobo,
        };
        let vehicle = self.actors.get(&vehicle_id)?;
        let rider = self.actors.get(&rider_id)?;
        let model = vehicle.model.as_ref()?;
        if vehicle.airborne || !model.is_boardable() {
            return None;
        }
        let ground = vehicle.terrain.as_ref()?;
        let gate = match model {
            WorldModel::Chocobo | WorldModel::RiddenChocobo => TerrainAccess::ChocoboDismount,
            _ => VehicleKind::from_model(model)?.dismount_access(),
        };
        if !gate.allows(&ground.attributes.terrain) {
            return None;
        }
        let boat = matches!(model, WorldModel::TinyBronco | WorldModel::Submarine);
        let rider_model = rider.model.as_ref()?;
        let candidate_access = match model {
            WorldModel::Chocobo | WorldModel::RiddenChocobo => TerrainAccess::Chocobo,
            WorldModel::TinyBronco => TerrainAccess::TinyBroncoExit,
            WorldModel::Highwind | WorldModel::Buggy => TerrainAccess::LargeVehicleExit,
            WorldModel::Submarine => TerrainAccess::OnFoot,
            _ => return None,
        };
        // Boats turn the probe in 160-unit steps; other vehicles use one probe.
        let turns: &[i32] = if boat {
            &[
                0, 160, -160, 320, -320, 480, -480, 640, -640, 800, -800, 960, -960, 1120, -1120,
            ]
        } else {
            &[0]
        };
        let mut placed = turns.iter().find_map(|turn| {
            let (heading, distance) = if boat {
                (
                    vehicle.heading + Angle::radians_from_units(*turn as f32),
                    800.0,
                )
            } else {
                (vehicle.target_heading + FRAC_PI_2, 300.0)
            };
            let candidate = coordinates::canonical(&Vec3::new(
                vehicle.position.x + heading.sin() * distance,
                ground.height,
                vehicle.position.z + heading.cos() * distance,
            ));
            let mut placed = rider.clone();
            placed.retained = false;
            movement::place(&mut placed, rider_model, candidate, terrain).ok()?;
            let hit = placed.terrain.as_ref()?;
            if !candidate_access.allows(&hit.attributes.terrain)
                || movement::blocks_actor(
                    &rider_id,
                    &placed,
                    &vehicle.position,
                    &candidate,
                    &self.actors,
                )
            {
                return None;
            }
            // Boats skip the height and event checks, which the original applies
            // only to land vehicles and chocobos.
            if boat {
                return Some(placed);
            }
            if (matches!(
                model,
                WorldModel::Highwind
                    | WorldModel::Chocobo
                    | WorldModel::Buggy
                    | WorldModel::RiddenChocobo
            ) && hit.attributes.special == TriangleSpecial::MeshEvent4)
                || (hit.height - ground.height).abs() >= 200.0
            {
                return None;
            }
            for offset in [
                Vec3::ZERO,
                Vec3::new(200.0, 0.0, 0.0),
                Vec3::new(-200.0, 0.0, 0.0),
                Vec3::new(0.0, 0.0, 200.0),
                Vec3::new(0.0, 0.0, -200.0),
            ] {
                let probe = terrain.sample(&(candidate + offset), ground.height)?;
                if (probe.height - ground.height).abs() >= 200.0
                    || probe.attributes.special == TriangleSpecial::MeshEvent4
                {
                    return None;
                }
            }
            Some(placed)
        })?;
        placed.heading = vehicle.heading;
        placed.previous_heading = vehicle.heading;
        placed.target_heading = vehicle.target_heading;
        placed.movement_heading = vehicle.movement_heading;
        let stacked = placed.model.as_ref() == Some(&WorldModel::RiddenChocobo)
            && model == &WorldModel::Highwind;
        let checked = placed.position;
        let wild = model == &WorldModel::Chocobo;
        if model.carries_rider() {
            // The rider leaves from the saddle in its riding pose. The chocobo's
            // script plays the jump-off and then moves it to the checked spot.
            placed.position = vehicle.position;
            placed.previous_position = vehicle.position;
            placed.terrain = vehicle.terrain.clone();
            placed.animation.selection = AnimationSelection::Forced(2);
        }
        if let Some(vehicle) = self.actors.get_mut(&vehicle_id) {
            vehicle.contact = None;
        }
        self.actors.insert(rider_id, placed);
        self.remembered_return_position = Some(checked);
        // A wild chocobo runs off along a path searched from the player's triangle.
        self.release_requested |= wild;
        self.controlled = Some(rider_id);
        let previous = std::mem::replace(&mut self.riders, RiderState::Unattached);
        if let (true, RiderState::Stacked { leader, .. }) = (stacked, previous) {
            self.riders = RiderState::Mounted { rider: leader };
        }
        Some(rider_id)
    }
}
